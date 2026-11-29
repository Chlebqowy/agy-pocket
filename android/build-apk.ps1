<#
.SYNOPSIS
  Builds web/dist, copies it into Android assets, ensures Android SDK + Gradle exist (user-scope),
  and compiles both apps: app-web-debug.apk (Orbit, com.agypocket.app) and app-native-debug.apk
  (Orbit Native, com.orbit.app). Pass -Install to push both via adb (-Serial <adb serial> to pick
  a device).
#>
param(
  [switch]$Install,
  [string]$Serial = "",
  [ValidateSet("all", "arm", "arm64", "x86", "x86_64")]
  [string]$Abi = "all",
  [ValidateSet("native", "web", "all")]
  [string]$Flavor = "native"
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$RootDir = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$WebDir = Join-Path $RootDir "web"
$BridgeDir = Join-Path $RootDir "bridge"
$AndroidDir = Join-Path $RootDir "android"
$AssetsWeb = Join-Path $AndroidDir "app\src\main\assets\web"
$AssetsBridge = Join-Path $AndroidDir "app\src\main\assets\bridge"

$FnmDefault = Join-Path $env:APPDATA "fnm\aliases\default"
if (Test-Path $FnmDefault) { $env:Path = "$FnmDefault;$env:Path" }

if ($Flavor -in @("web", "all")) {
  Write-Host "=== 1. Building web UI ===" -ForegroundColor Cyan
  Push-Location $WebDir
  npm run build
  $webBuildExit = $LASTEXITCODE
  Pop-Location
  if ($webBuildExit -ne 0) {
    throw "Web build failed (exit $webBuildExit)"
  }

  Remove-Item -Recurse -Force $AssetsWeb -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force -Path $AssetsWeb | Out-Null
  Copy-Item -Recurse -Force (Join-Path $WebDir "dist\*") $AssetsWeb
} else {
  Write-Host "=== 1. Skipping web UI JS build (Flavor: $Flavor) ===" -ForegroundColor DarkCyan
}

Write-Host "=== 1b. Bundling bridge assets ===" -ForegroundColor Cyan
Remove-Item -Recurse -Force $AssetsBridge -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $AssetsBridge | Out-Null
$bridgeFiles = @("package.json", "server.mjs", "pty-helper.py", "termux-setup.sh", "install-agy.sh", "install-claude.sh", "install-codex.sh")
foreach ($bf in $bridgeFiles) {
  $src = Join-Path $BridgeDir $bf
  if (Test-Path $src) {
    # Bundle with LF line endings: a CRLF working copy (Windows editors, autocrlf) would break
    # bash on the phone ("set: pipefail: invalid option name").
    $text = [System.IO.File]::ReadAllText($src) -replace "`r`n", "`n"
    [System.IO.File]::WriteAllText((Join-Path $AssetsBridge $bf), $text, (New-Object System.Text.UTF8Encoding($false)))
  }
}
$gitSha = try { (git -C $RootDir rev-parse --short HEAD 2>$null).Trim() } catch { "dev" }
$pkgVer = try {
  $m = [regex]::Match((Get-Content (Join-Path $RootDir "android-egui\Cargo.toml") -Raw), '(?m)^version\s*=\s*"([^"]+)"')
  if ($m.Success) { $m.Groups[1].Value } else { "2.0.0" }
} catch { "2.0.0" }
$buildTag = "$pkgVer-$gitSha-$(Get-Date -Format 'yyyyMMddHHmm')"
[System.IO.File]::WriteAllText((Join-Path $AssetsBridge "bridge-version.txt"), $buildTag, (New-Object System.Text.UTF8Encoding($false)))
Write-Host "Bundled bridge build tag: $buildTag" -ForegroundColor DarkCyan

# 2. Ensure Android SDK (user-scope)
$SdkRoot = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { Join-Path $env:LOCALAPPDATA "Android\Sdk" }
$env:ANDROID_HOME = $SdkRoot
$env:ANDROID_SDK_ROOT = $SdkRoot
$SdkManager = Join-Path $SdkRoot "cmdline-tools\latest\bin\sdkmanager.bat"

if (-not (Test-Path $SdkManager)) {
  Write-Host "=== 2. Installing Android cmdline-tools (user-scope) ===" -ForegroundColor Cyan
  $zipPath = Join-Path $env:TEMP "android-cmdline-tools.zip"
  $extractDir = Join-Path $env:TEMP "android-cmdline-extract"
  curl.exe -fsSL "https://dl.google.com/android/repository/commandlinetools-win-11076708_latest.zip" -o $zipPath
  Remove-Item -Recurse -Force $extractDir -ErrorAction SilentlyContinue
  Expand-Archive -Path $zipPath -DestinationPath $extractDir -Force
  New-Item -ItemType Directory -Force -Path (Join-Path $SdkRoot "cmdline-tools") | Out-Null
  Move-Item -Force (Join-Path $extractDir "cmdline-tools") (Join-Path $SdkRoot "cmdline-tools\latest")
  Remove-Item $zipPath -Force -ErrorAction SilentlyContinue
  Remove-Item -Recurse -Force $extractDir -ErrorAction SilentlyContinue
}

if (-not (Test-Path (Join-Path $SdkRoot "platforms\android-35"))) {
  Write-Host "=== 3. Installing Android platform 35 & build-tools 35.0.0 ===" -ForegroundColor Cyan
  ("y`n" * 10) | & $SdkManager "--sdk_root=$SdkRoot" "platforms;android-35" "build-tools;35.0.0"
}

# 3. Ensure Gradle 8.11.1 (user-scope)
$GradleHome = Join-Path $env:LOCALAPPDATA "gradle-8.11.1"
$GradleBin = Join-Path $GradleHome "bin\gradle.bat"
if (-not (Test-Path $GradleBin)) {
  Write-Host "=== 4. Downloading Gradle 8.11.1 (user-scope) ===" -ForegroundColor Cyan
  $gZip = Join-Path $env:TEMP "gradle-8.11.1-bin.zip"
  curl.exe -fsSL "https://services.gradle.org/distributions/gradle-8.11.1-bin.zip" -o $gZip
  Expand-Archive -Path $gZip -DestinationPath $env:LOCALAPPDATA -Force
  Remove-Item $gZip -Force -ErrorAction SilentlyContinue
}

# Write local.properties for Gradle
$escapedSdk = $SdkRoot.Replace("\", "\\")
Set-Content -Path (Join-Path $AndroidDir "local.properties") -Value "sdk.dir=$escapedSdk"

if ($Flavor -in @("native", "all")) {
  # 4. Rust egui UI (EguiActivity): liborbit_egui.so for arm64 phones and/or x86_64 emulators.
  # Needs the NDK (Sdk\ndk\<ver>), rustup targets aarch64/x86_64-linux-android and cargo-ndk.
  $ndkTargets = switch ($Abi) {
    { $_ -in @("arm", "arm64") } { @("-t", "arm64-v8a") }
    { $_ -in @("x86", "x86_64") } { @("-t", "x86_64") }
    default { @("-t", "arm64-v8a", "-t", "x86_64") }
  }
  Write-Host "=== 4b. Building the egui UI (cargo ndk, ABI: $Abi) ===" -ForegroundColor Cyan
  $NdkDir = Get-ChildItem (Join-Path $SdkRoot "ndk") -Directory -ErrorAction SilentlyContinue | Sort-Object Name | Select-Object -Last 1
  if (-not $NdkDir) { throw "No Android NDK in $SdkRoot\ndk (see PLAN-egui-android.md S1)" }
  $env:ANDROID_NDK_HOME = $NdkDir.FullName
  Push-Location (Join-Path $RootDir "android-egui")
  cargo ndk @ndkTargets -P 26 -o (Join-Path $AndroidDir "app\src\native\jniLibs") build --release --lib
  $cargoExit = $LASTEXITCODE
  Pop-Location
  if ($cargoExit -ne 0) {
    throw "cargo ndk build failed (exit $cargoExit)"
  }
}

$gradleTasks = @(switch ($Flavor) {
  "web" { "assembleWebDebug" }
  "native" { "assembleNativeDebug" }
  default { "assembleWebDebug"; "assembleNativeDebug" }
})
Write-Host "=== 5. Building debug APK(s) ($Flavor) ===" -ForegroundColor Cyan
Push-Location $AndroidDir
& $GradleBin @gradleTasks --no-daemon
$gradleExit = $LASTEXITCODE
Pop-Location
if ($gradleExit -ne 0) {
  throw "Gradle build failed (exit $gradleExit)"
}

$ApkPaths = @(switch ($Flavor) {
  "web" { (Join-Path $AndroidDir "app\build\outputs\apk\web\debug\app-web-debug.apk") }
  "native" { (Join-Path $AndroidDir "app\build\outputs\apk\native\debug\app-native-debug.apk") }
  default {
    (Join-Path $AndroidDir "app\build\outputs\apk\web\debug\app-web-debug.apk")
    (Join-Path $AndroidDir "app\build\outputs\apk\native\debug\app-native-debug.apk")
  }
})
foreach ($apk in $ApkPaths) {
  if (-not (Test-Path $apk)) { throw "APK build did not produce $apk" }
  Write-Host "APK built successfully: $apk" -ForegroundColor Green
}

if ($Install) {
  $adbArgs = if ($Serial) { @("-s", $Serial) } else { @() }
  foreach ($apk in $ApkPaths) {
    Write-Host "Installing $apk via adb..." -ForegroundColor Cyan
    adb @adbArgs install -r $apk
  }
}

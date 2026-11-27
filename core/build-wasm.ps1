# Builds orbit-core for the web UI: Rust -> wasm32 -> wasm-bindgen glue in web/src/core-wasm.
# The output is committed (like web/public/micro), so web/APK builds don't need Rust.
# Needs: rustup target add wasm32-unknown-unknown; cargo install wasm-bindgen-cli --version 0.2.130
$ErrorActionPreference = 'Stop'
$core = $PSScriptRoot
$out = Join-Path $core '..\web\src\core-wasm'
Push-Location $core
try {
  cargo test -p orbit-core --quiet
  if ($LASTEXITCODE -ne 0) { throw "orbit-core tests failed" }
  cargo build -p orbit-core-wasm --release --target wasm32-unknown-unknown
  if ($LASTEXITCODE -ne 0) { throw "wasm build failed" }
  $bindgen = Get-Command wasm-bindgen -ErrorAction SilentlyContinue
  $bindgenExe = if ($bindgen) { $bindgen.Source } else { Join-Path $env:USERPROFILE '.cargo\bin\wasm-bindgen.exe' }
  & $bindgenExe --target web --out-dir $out `
    (Join-Path $core 'target\wasm32-unknown-unknown\release\orbit_core_wasm.wasm')
  if ($LASTEXITCODE -ne 0) { throw "wasm-bindgen failed" }
  Remove-Item (Join-Path $out '.gitignore') -ErrorAction SilentlyContinue
  $size = (Get-Item (Join-Path $out 'orbit_core_wasm_bg.wasm')).Length
  Write-Host ("orbit-core wasm: {0:N0} KB -> {1}" -f ($size / 1KB), (Resolve-Path $out))
} finally {
  Pop-Location
}

# Builds the Orbit micro engine to web/public/micro/{micro.wasm,wasm_exec.js} and runs the smoke test.
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$go = Join-Path $env:LOCALAPPDATA 'go\bin\go.exe'
if (-not (Test-Path $go)) { $go = 'go' }
$out = Join-Path $here '..\web\public\micro'
New-Item -ItemType Directory -Force $out | Out-Null
Push-Location $here
try {
  $env:GOOS = 'js'; $env:GOARCH = 'wasm'
  & $go build -trimpath -ldflags='-s -w' -o (Join-Path $out 'micro.wasm') .
  if ($LASTEXITCODE -ne 0) { throw 'go build failed' }
  $root = (& $go env GOROOT).Trim()
  Copy-Item (Join-Path $root 'lib\wasm\wasm_exec.js') $out -Force
} finally {
  Remove-Item Env:GOOS, Env:GOARCH -ErrorAction SilentlyContinue
  Pop-Location
}
$size = (Get-Item (Join-Path $out 'micro.wasm')).Length
Write-Host ("micro.wasm: {0:N1} MB" -f ($size / 1MB))
$node = Join-Path $env:APPDATA 'fnm\aliases\default\node.exe'
if (-not (Test-Path $node)) { $node = 'node' }
& $node (Join-Path $here 'test\smoke.mjs')
exit $LASTEXITCODE

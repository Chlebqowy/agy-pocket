<#
.SYNOPSIS
  Starts the Orbit PC bridge on Windows so Android devices or other PCs can connect over LAN or Tailscale.
#>
param(
  [ValidateRange(1, 65535)]
  [int]$Port = 8787,
  [string]$Token = "",
  [string]$Workspace = ""
)

$ErrorActionPreference = 'Stop'

if (-not $Workspace) {
  $defaultProjects = Join-Path $env:USERPROFILE "Projects"
  $Workspace = if (Test-Path $defaultProjects) { $defaultProjects } else { $env:USERPROFILE }
}

if (-not (Get-Command node -ErrorAction SilentlyContinue)) {
  $fnmDefault = Join-Path $env:APPDATA "fnm\aliases\default"
  if (Test-Path $fnmDefault) {
    $env:Path = "$fnmDefault;$env:Path"
  }
}
$BridgeDir = Split-Path -Parent $MyInvocation.MyCommand.Path

if (-not (Test-Path "$BridgeDir\node_modules")) {
  Write-Host "Installing bridge dependencies..."
  Push-Location $BridgeDir
  try {
    npm.cmd install --omit=dev
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
  } finally { Pop-Location }
}

if ([string]::IsNullOrWhiteSpace($Token)) {
  $bytes = New-Object byte[] 32
  $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
  try { $rng.GetBytes($bytes) } finally { $rng.Dispose() }
  $Token = [System.BitConverter]::ToString($bytes).Replace("-", "").ToLower()
}

$ips = Get-NetIPAddress -AddressFamily IPv4 |
  Where-Object { $_.IPAddress -notlike "127.*" -and $_.IPAddress -notlike "169.254.*" } |
  Select-Object -ExpandProperty IPAddress

Write-Host ""
Write-Host "=== agy-pocket PC bridge ===" -ForegroundColor Cyan
Write-Host "Port:      $Port"
Write-Host "Workspace: $Workspace"
Write-Host "Token:     $Token" -ForegroundColor Yellow
Write-Host "Connect from your phone using one of:"
foreach ($ip in $ips) {
  Write-Host "  http://${ip}:${Port}" -ForegroundColor Green
}
Write-Host ""

Push-Location $BridgeDir
$previousToken = $env:AGY_POCKET_TOKEN
try {
  $env:AGY_POCKET_TOKEN = $Token
  node server.mjs --lan --port $Port --workspace $Workspace
  if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
  $env:AGY_POCKET_TOKEN = $previousToken
  Pop-Location
}

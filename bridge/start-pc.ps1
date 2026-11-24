<#
.SYNOPSIS
  Starts the agy-pocket bridge on your Windows PC so your Android phone can connect over LAN or Tailscale.
#>
param(
  [int]$Port = 8787,
  [string]$Token = "",
  [string]$Workspace = "$env:USERPROFILE\Projects"
)

$env:Path = "C:\Users\Chlebqowy\AppData\Roaming\fnm\aliases\default;$env:Path"
$BridgeDir = Split-Path -Parent $MyInvocation.MyCommand.Path

if (-not (Test-Path "$BridgeDir\node_modules")) {
  Write-Host "Installing bridge dependencies..."
  Push-Location $BridgeDir
  npm install --omit=dev
  Pop-Location
}

if (-not $Token) {
  $bytes = New-Object byte[] 12
  [System.Security.Cryptography.RandomNumberGenerator]::Fill($bytes)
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
node server.mjs --lan --port $Port --token $Token --workspace $Workspace
Pop-Location

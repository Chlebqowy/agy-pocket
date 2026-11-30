<#
.SYNOPSIS
  Publishes site/ to https://chlebqowy.github.io/orbit/ (the orbit/ folder of the public
  Chlebqowy/chlebqowy.github.io repo; its root page is the owner's home page and is not touched here).
  Commits are authored by the repo owner without AI co-author lines.
#>
param([string]$Message = "Update the Orbit page")

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$Checkout = Join-Path $env:TEMP "chlebqowy.github.io"

if (Test-Path (Join-Path $Checkout ".git")) {
  git -C $Checkout pull --ff-only -q
} else {
  Remove-Item -Recurse -Force $Checkout -ErrorAction SilentlyContinue
  gh repo clone Chlebqowy/chlebqowy.github.io $Checkout -- -q
}
if ($LASTEXITCODE -ne 0) { throw "Could not update $Checkout" }

# Mirror site/ into orbit/ (removes files that site/ no longer has).
robocopy (Join-Path $Root "site") (Join-Path $Checkout "orbit") /MIR /NJH /NJS /NFL /NDL | Out-Null
if ($LASTEXITCODE -ge 8) { throw "robocopy failed ($LASTEXITCODE)" }

git -C $Checkout add -A
git -C $Checkout diff --cached --quiet
if ($LASTEXITCODE -eq 0) { Write-Host "Nothing to publish."; exit 0 }
git -C $Checkout commit -q -m $Message
git -C $Checkout push -q
if ($LASTEXITCODE -ne 0) { throw "git push failed" }
Write-Host "Published: https://chlebqowy.github.io/orbit/" -ForegroundColor Green

<#
.SYNOPSIS
  Builds NvidiaShieldControllerRemap-Setup-<version>-x64.exe with Inno Setup 6.
  Run scripts/fetch-windows-deps.ps1 and the cargo release build first.
#>
param([Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
function Find-Iscc {
  Get-ChildItem 'C:\Program Files*\Inno Setup 6\ISCC.exe' -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName
}
$iscc = Find-Iscc
if (-not $iscc) { choco install innosetup --version=6.4.3 --no-progress -y; $iscc = Find-Iscc }
if (-not $iscc) { throw 'Inno Setup 6 was not found' }
& $iscc "/DAppVersion=$Version" "/DBinDir=$PWD\target\x86_64-pc-windows-msvc\release" "/DDepsDir=$PWD\build\windows-deps" installers\windows\NvidiaShieldControllerRemap.iss
if ($LASTEXITCODE -ne 0) { throw "ISCC failed with exit code $LASTEXITCODE" }

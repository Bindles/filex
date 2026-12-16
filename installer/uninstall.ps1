# Removes the per-user install. Keeps the index unless -Purge is passed.
param([switch]$Purge)
$ErrorActionPreference = "Stop"
$bin = Join-Path $env:LOCALAPPDATA "Filex\bin"
$startMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Filex"
Get-Process Filex -ErrorAction SilentlyContinue | Stop-Process -Force
if (Test-Path $bin) { Remove-Item -Recurse -Force $bin }
if (Test-Path $startMenu) { Remove-Item -Recurse -Force $startMenu }
Remove-Item -Force -ErrorAction SilentlyContinue "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Filex"
if ($Purge) {
    $data = Join-Path $env:LOCALAPPDATA "Filex"
    if (Test-Path $data) { Remove-Item -Recurse -Force $data }
    Write-Host "Removed Filex and its index."
} else {
    Write-Host "Removed Filex. The index stays in $env:LOCALAPPDATA\Filex (use -Purge to delete it)."
}

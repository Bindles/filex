# Per-user install of Filex. No admin rights needed.
# Usage: powershell -ExecutionPolicy Bypass -File installer\install.ps1
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$release = Join-Path $root "target\release"
$dest = Join-Path $env:LOCALAPPDATA "Filex\bin"
New-Item -ItemType Directory -Force -Path $dest | Out-Null
foreach ($name in @("Filex.exe", "filexd.exe")) {
    $src = Join-Path $release $name
    if (-not (Test-Path $src)) { throw "Build first: cargo build --release ($src is missing)" }
    Copy-Item -Force $src (Join-Path $dest $name)
}
$startMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Filex"
New-Item -ItemType Directory -Force -Path $startMenu | Out-Null
$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut((Join-Path $startMenu "Filex.lnk"))
$shortcut.TargetPath = Join-Path $dest "Filex.exe"
$shortcut.WorkingDirectory = $dest
$shortcut.Save()
$uninstall = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Filex"
New-Item -Force -Path $uninstall | Out-Null
Set-ItemProperty -Path $uninstall -Name "DisplayName" -Value "Filex"
Set-ItemProperty -Path $uninstall -Name "DisplayVersion" -Value "0.1.0"
Set-ItemProperty -Path $uninstall -Name "InstallLocation" -Value $dest
Set-ItemProperty -Path $uninstall -Name "UninstallString" -Value "powershell -ExecutionPolicy Bypass -File `"$PSScriptRoot\uninstall.ps1`""
Write-Host "Installed Filex to $dest"
Write-Host "Start it from the Start Menu, or run: $dest\Filex.exe"

# Filex installer

Two ways to install Filex for one user, with no admin rights:

1. **MSI (WiX v4):** `installer/filex.wxs` builds a per-user MSI. It installs
   `Filex.exe` and `filexd.exe` under `%LOCALAPPDATA%\Filex\bin` and adds a
   Start Menu shortcut.
2. **Script:** `installer/install.ps1` does the same with plain PowerShell.
   `installer/uninstall.ps1` removes the files and the shortcut. Add `-Purge`
   to also delete the index in `%LOCALAPPDATA%\Filex`.

## Build and sign the MSI

```powershell
cargo build --release
wix build installer/filex.wxs -o Filex.msi
signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 /a Filex.msi
```

Install: `msiexec /i Filex.msi`. Uninstall: Settings > Apps > Filex, or
`msiexec /x Filex.msi`.

## State

- The WiX source and the PowerShell scripts are in the repo.
- The MSI was **not built or signed here**: this machine has no WiX toolchain
  and no code-signing certificate.
- A clean install, upgrade and uninstall on a fresh VM was **not run**.
- The update check is off by default. `filexd update --manifest <file>
  --payload <file>` checks a SHA-256 and the Windows Authenticode signature of
  a file you already have. It downloads nothing.

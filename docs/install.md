# Install

## Requirements

| | |
|---|---|
| OS | Windows 11 x64 |
| CPU | Intel with package thermal sensor (validated: i5-14600K) |
| Display | Jonsbo TH-240 / TH-360 connected through its USB header cable |
| Driver | [PawnIO](https://pawnio.eu) |

> [!IMPORTANT]
> Close the official Jonsbo PC Monitor app. Two programs must not write to the display.

### 1. Install PawnIO

```powershell
winget install namazso.PawnIO
```

PawnIO is a signed third-party driver. This project never bundles, installs or removes it. If it is missing, the GUI shows a first-run setup page with the same command.

## Installer

1. Download `jonsbo_th-<version>-setup.exe` from the [latest release](https://github.com/mewisme/jonsbo-th/releases/latest).
2. Run it as Administrator and accept the license.
3. Optional: leave **Open the Jonsbo TH tray icon when I sign in to Windows** ticked to get the tray icon after every sign-in.
4. Open **Jonsbo TH Settings** from the Start menu, or let the installer open it in the tray.

The installer is always machine-wide (`C:\Program Files\JonsboTH`). A LocalSystem service must never run from a user-writable folder, so there is no per-user mode. It installs both executables, registers the `JonsboTH` service (automatic start, LocalSystem) and starts it.

<details>
<summary>Silent install / uninstall</summary>

From an elevated prompt:

```powershell
.\jonsbo_th-<version>-setup.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART
& "C:\Program Files\JonsboTH\unins000.exe" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART
```

</details>

### Upgrade

Run the newer installer over the old one. A running GUI is closed, and the running service is replaced in place and your configuration is kept.

### Uninstall

Use **Settings → Apps → Installed apps → Jonsbo TH**. The service and the sign-in task are removed and a running GUI is closed. PawnIO and `%ProgramData%\JonsboTH` (config and logs) are left in place; delete the folder manually for a clean slate.

## Portable zip

`jonsbo_th-<version>-portable.zip` contains both executables and the license files. Extract it to a **protected folder** such as `C:\Program Files\JonsboTH`, then from an elevated terminal:

```powershell
.\jonsbo-th-service.exe install
.\jonsbo-th-service.exe start
.\jonsbo-th-gui.exe
```

> [!WARNING]
> Do not run the service from a folder that standard users can write to. The service runs as SYSTEM, so a replaceable executable is a privilege-escalation path.

## Build from source

```powershell
cargo build --release
# elevated terminal:
target\release\jonsbo-th-service.exe install
target\release\jonsbo-th-service.exe start
target\release\jonsbo-th-gui.exe
```

See [Development](development.md) for toolchain details.

## Verify a download

```powershell
(Get-FileHash .\jonsbo_th-<version>-setup.exe -Algorithm SHA256).Hash.ToLower()   # compare with SHA256SUMS.txt
gh attestation verify .\jonsbo_th-<version>-setup.exe --repo mewisme/jonsbo-th
```

## Next

[Usage](usage.md) · [Configuration](configuration.md) · [Troubleshooting](troubleshooting.md)

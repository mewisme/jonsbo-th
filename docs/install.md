# Install

## Requirements

| | |
|---|---|
| OS | Windows 11 x64 |
| CPU | Intel with package thermal sensor (validated: i5-14600K) |
| Display | Jonsbo TH-240 / TH-360 connected through its USB header cable |
| Driver | [PawnIO](https://pawnio.eu) (only for the CPU temperature source) |
| Rights | An administrator account; the app needs administrator rights |

> [!IMPORTANT]
> Close the official Jonsbo PC Monitor app. Two programs must not write to the display.

### 1. Install PawnIO

```powershell
winget install namazso.PawnIO
```

PawnIO is a signed third-party driver. This project never bundles, installs or removes it. If it is missing, the app shows a first-run setup page with the same command. The CPU usage source needs no driver.

## Installer

### One-line install

```powershell
irm https://get.mewis.me/jonsbo-th.ps1 | iex
```

`install.ps1` downloads `jonsbo-th_<version>_windows_amd64_setup.exe` from the latest release, checks it against `SHA256SUMS.txt`, runs it with `/VERYSILENT` and the sign-in task selected, and prints the PawnIO command if the driver is missing. Windows asks for administrator approval unless the shell is already elevated. Variables:

| Variable | Meaning |
|---|---|
| `JONSBO_TH_VERSION` | Release tag to install (default: latest) |
| `JONSBO_TH_SIGNIN` | `0` skips the sign-in task |
| `JONSBO_TH_UNINSTALL` | `1` removes Jonsbo TH (quit the app first) |

There is no install-directory variable: the app always installs to `C:\Program Files\JonsboTH`.

### Setup wizard

1. Download `jonsbo-th_<version>_windows_amd64_setup.exe` from the [latest release](https://github.com/mewisme/jonsbo-th/releases/latest).
2. Run it as Administrator and accept the license.
3. Optional: leave **Open the Jonsbo TH tray icon when I sign in to Windows** ticked (default) to get the tray icon after every sign-in, and **Open Jonsbo TH in the tray now** to start it right away.
4. Open **Jonsbo TH Settings** from the Start menu, or use the tray icon.

The installer is machine-wide only and fixed to `C:\Program Files\JonsboTH` (no directory page; `/DIR` with another path is refused), so an elevated app never runs from a user-writable folder. It installs `jonsbo-th.exe` and the license files, adds the Start menu shortcut **Jonsbo TH Settings**, and registers the sign-in task if the option is ticked.

<details>
<summary>Silent install / uninstall</summary>

From an elevated prompt:

```powershell
.\jonsbo-th_<version>_windows_amd64_setup.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART
& "C:\Program Files\JonsboTH\unins000.exe" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART
```

Setup registers or removes the sign-in task through `jonsbo-th.exe --autostart on|off` and exits with code 1 if that fails.

</details>

### Upgrade

Run the newer installer over the old one. A running app is closed by Setup through Restart Manager and is not restarted automatically (tick *Open Jonsbo TH in the tray now* on the last page). Configuration is kept.

Upgrading from the earlier service-based releases: setup stops (waits up to 15 s) and deletes the old `JonsboTH` service with `sc.exe` (it never runs the old executable) and removes `jonsbo-th-service.exe`, `jonsbo-th-gui.exe` and `startup-error.log`. If the service does not stop or cannot be deleted, setup stops with a message and changes nothing; stop the `JonsboTH` service (or restart Windows) and run setup again.

### Uninstall

Use **Settings → Apps → Installed apps → Jonsbo TH**. Uninstall refuses while the app runs: Quit it from its tray icon first. It deletes the sign-in task through Task Scheduler, then removes the files. PawnIO, `%ProgramData%\JonsboTH` (config and logs) and the theme file are left in place; delete them manually for a clean slate.

## Portable zip

`jonsbo-th_<version>_windows_amd64_portable.zip` contains `jonsbo-th.exe` and the license files. Extract it anywhere and run it:

```powershell
.\jonsbo-th.exe
```

A manual launch without administrator rights re-launches itself through UAC. From a portable copy the **Open this app at sign-in** switch reports "Sign-in startup requires the trusted Jonsbo TH installation in Program Files." and `--autostart` exits with code 1; use the installer if you want the sign-in task.

## Build from source

```powershell
cargo build --release
target\release\jonsbo-th.exe
```

Rust 1.95 or newer is required. See [Development](development.md) for toolchain details.

## Verify a download

```powershell
(Get-FileHash .\jonsbo-th_<version>_windows_amd64_setup.exe -Algorithm SHA256).Hash.ToLower()   # compare with SHA256SUMS.txt
gh attestation verify .\jonsbo-th_<version>_windows_amd64_setup.exe --repo mewisme/jonsbo-th
```

## Next

[Usage](usage.md) · [Configuration](configuration.md) · [Troubleshooting](troubleshooting.md)

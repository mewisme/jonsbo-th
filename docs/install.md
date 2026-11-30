# Installation

## Requirements
- Windows 11 x64, Intel CPU with package thermal sensor (i5-14600K validated target).
- Jonsbo TH-240/TH-360 connected through its USB header cable.
- [PawnIO](https://pawnio.eu) driver: `winget install namazso.PawnIO`. It is a signed third-party driver and is never bundled or removed by this project.
- Close the official Jonsbo PC Monitor app; two programs must not write to the display.

## Installer (release builds)
Run `jonsbo_th-<version>-setup.exe` as Administrator. It installs both executables, registers the `JonsboTH` service (automatic start, LocalSystem) and starts it. Uninstalling removes the service; PawnIO and `%ProgramData%\JonsboTH` are left in place.

## Portable / from source
```powershell
cargo build --release
# elevated terminal:
target\release\jonsbo-th-service.exe install
target\release\jonsbo-th-service.exe start
target\release\jonsbo-th-gui.exe     # optional GUI
```

## CLI
| Command | Needs elevation | Purpose |
|---|---|---|
| `install` / `uninstall` | yes | register / remove the service |
| `start` / `stop` / `restart` | yes | control the service |
| `status` | no | show state and start type |
| `autostart on\|off` | yes | automatic or manual start |
| `run [--mock-temp C] [--dry-run]` | admin for the real sensor | foreground mode; `--dry-run` prints frames, no hardware write |
| `probe` | no | list HID interfaces, validate descriptor, read sensor; never writes |
| `probe --write-test` | no | sends 42, 0, 99, 100 after typing `YES` |
| `bench [--write]` | admin for sensor | latency measurement |

## Configuration
`%ProgramData%\JonsboTH\config.toml` (the update interval and smoothing are set in the GUI; `transmit_ms` and `source` are for advanced use and are edited here):
```toml
version = 1
sample_ms = 1000     # 500..=5000
transmit_ms = 200    # 200..=250 (500 and 300 flicker on the TH-360)
smoothing = "off"    # off | light | medium
source = "cpu_temp"  # what the display shows: cpu_temp | cpu_usage (percent)
```
Logs: `%ProgramData%\JonsboTH\logs\jonsbo_th.log` (1 MiB rotation). `JONSBO_TH_LOG=debug` for more detail. `JONSBO_TH_DATA` overrides the data directory (development).

## GUI
`jonsbo-th-gui.exe` is one window: a status line (Working, Waiting for display, Sensor problem, Driver missing, Service stopped), the CPU temperature as a ring with a five-minute history, and four settings saved as soon as you change them: update interval (how often the temperature is read and the display number can change: 0.5, 1, 2 or 5 s; `sample_ms`), smoothing, start with Windows, and theme (System follows Windows). The theme is stored per user in `%LOCALAPPDATA%\Jonsbo TH\gui.toml`. "Details" holds technical information, Reconnect, Restart service, Open log folder and Copy diagnostics (a plain-text report for bug reports). Old `theme = ...` lines in `config.toml` are ignored.

### Tray
Closing the window keeps the GUI running in the notification area; the icon shows the current number on a colour that follows the reading. Click it to reopen the window. The right-click menu has: Open Jonsbo TH, the current reading, Reconnect display, Start with Windows (checkbox), Open log folder and Quit. Quit closes the GUI only; the service keeps updating the display. Starting the GUI again while it runs in the tray just shows its window.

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
`%ProgramData%\JonsboTH\config.toml` (edited through the GUI or IPC):
```toml
version = 1
sample_ms = 1000     # 500..=5000
transmit_ms = 200    # 200..=250 (500 and 300 flicker on the TH-360)
smoothing = "off"    # off | light | medium
theme = "system"     # system | light | dark
```
Logs: `%ProgramData%\JonsboTH\logs\jonsbo_th.log` (1 MiB rotation). `JONSBO_TH_LOG=debug` for more detail. `JONSBO_TH_DATA` overrides the data directory (development).

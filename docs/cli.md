# CLI reference

`jonsbo-th-service.exe` is both the Windows service and its command-line tool.

| Command | Elevation | Purpose |
|---|---|---|
| `install` / `uninstall` | yes | Register / remove the service |
| `start` / `stop` / `restart` | yes | Control the service |
| `status` | no | Show state and start type |
| `autostart on\|off` | yes | Automatic or manual start |
| `run [--mock-temp C] [--dry-run]` | admin for the real sensor | Foreground mode; `--dry-run` prints frames and never touches hardware |
| `probe` | no | List HID interfaces, validate the descriptor, read the sensor; **never writes** |
| `probe --write-test` | no | Send 42, 0, 99, 100 to a validated device after typing `YES` |
| `bench [--write]` | admin for sensor | Latency measurement; `--write` needs `YES` |

> [!CAUTION]
> `probe --write-test` and `bench --write` write to the display. Stop the service first, otherwise both write at once and the observation is meaningless.

## GUI switches

`jonsbo-th-gui.exe` accepts two switches:

| Switch | Purpose |
|---|---|
| `--minimized` | Start hidden in the tray (what the sign-in task uses) |
| `--autostart on\|off` | Register or remove the sign-in task, then exit (elevated) |

## Examples

```powershell
# Is it running?
jonsbo-th-service status

# See the GUI against a fake sensor, no hardware involved
jonsbo-th-service run --mock-temp 55 --dry-run
$env:JONSBO_TH_GUI_NO_ELEVATE = "1"; .\jonsbo-th-gui.exe

# Check that the display and driver are visible (read-only)
jonsbo-th-service probe
```

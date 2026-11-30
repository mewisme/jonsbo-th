# CLI reference

`jonsbo-th.exe` is the tray app and its command-line tool. It is a GUI-subsystem program: CLI modes attach to the parent console, so output works in a terminal and redirects normally.

Exit codes: `0` success, `1` runtime or permission error, `2` bad arguments. Unknown or extra tokens are errors.

| Command | Elevation | Purpose |
|---|---|---|
| `jonsbo-th.exe [--minimized]` | yes (a manual launch re-launches itself through UAC) | Run the app; `--minimized` starts hidden in the tray and never prompts |
| `--autostart on\|off` | yes | Register or remove the sign-in task, then exit. Installed copy in `C:\Program Files\JonsboTH` only; elsewhere it exits 1 |
| `probe` | only for the sensor reads | List HID interfaces (every one with VID `0x5131`), validate the descriptor of supported ones, read the sensor three times; **never writes** |
| `probe --write-test` | no | Send 42, 0, 99, 100 to a validated device after typing `YES` (3 s each, 500 ms cadence; it never reads the sensor) |
| `bench [--write]` | yes for the sensor | Sensor latency; `--write` measures HID write latency and needs `YES` |
| `--help`, `-h` | no | Usage |

> [!CAUTION]
> `probe --write-test` and `bench --write` write to the display. They take the machine-wide `Global\JonsboTH.Instance` lock first, so **Quit** the tray app (and the official Jonsbo app) before running them; otherwise they refuse.

## Development mode

For hardware-free runs:

```text
jonsbo-th.exe [--minimized] --dry-run --mock-temp <0..99> --data-dir <existing dir>
```

All three flags go together. The app uses a fixed temperature, logs each distinct frame to `<dir>\logs\jonsbo_th.log`, and never opens HID or PawnIO. It needs no administrator rights and does not re-launch itself, uses its own instance names (`Local\JonsboTH.Tray.Mock`), keeps config, log and theme inside the given directory (`source` must be `cpu_temp`) and disables the sign-in switch.

`JONSBO_TH_LOG=debug|trace` raises log verbosity in any mode.

## Examples

```powershell
# Check that the display and driver are visible (read-only)
jonsbo-th.exe probe

# Run the app against a fake sensor, no hardware involved
$d = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid())
New-Item -ItemType Directory $d | Out-Null
.\jonsbo-th.exe --dry-run --mock-temp 55 --data-dir $d

# Remove the sign-in task (elevated, installed copy)
& "C:\Program Files\JonsboTH\jonsbo-th.exe" --autostart off
```

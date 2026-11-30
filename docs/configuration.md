# Configuration

## Files and locations

| Item | Path |
|---|---|
| Service config | `%ProgramData%\JonsboTH\config.toml` |
| Service log | `%ProgramData%\JonsboTH\logs\jonsbo_th.log` (1 MiB rotation) |
| GUI settings | `%LOCALAPPDATA%\Jonsbo TH\gui.toml` |
| Startup failure report | `startup-error.log` next to `jonsbo-th-service.exe` |

Standard users can read but not modify the service data directory; change settings through the GUI. See [Security](security.md).

## `config.toml`

The update interval and smoothing are normally set in the GUI. `transmit_ms` and `source` are advanced options edited here.

```toml
version = 1
sample_ms = 1000     # 500..=5000
transmit_ms = 200    # 200..=250
smoothing = "off"    # off | light | medium
source = "cpu_temp"  # cpu_temp | cpu_usage (percent)
```

| Key | Range | Notes |
|---|---|---|
| `sample_ms` | 500 to 5000 | Sensor read interval |
| `transmit_ms` | 200 to 250 | Frame resend cadence. |
| `smoothing` | `off`, `light`, `medium` | Applied by the engine before transmit |
| `source` | `cpu_temp`, `cpu_usage` | Swapped at runtime without a service restart |

> [!WARNING]
> On the TH-360 the display **flickers at 300 ms and 500 ms** and is stable at 200 ms (the official app's cadence). Keep `transmit_ms` at 200 unless you have tested otherwise. 250 ms is allowed but untested on hardware.

An invalid file is reported as `config_error` in the GUI and the service runs with defaults. Delete `config.toml` to reset.

## Environment variables

| Variable | Effect |
|---|---|
| `JONSBO_TH_LOG` | Log level, e.g. `debug` |
| `JONSBO_TH_DATA` | Override the data directory (development; skips the data-dir ownership check) |
| `JONSBO_TH_GUI_NO_ELEVATE` | `1` skips the GUI's self-elevation prompt (development) |

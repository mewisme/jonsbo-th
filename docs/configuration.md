# Configuration

## Files and locations

| Item | Path |
|---|---|
| Config | `%ProgramData%\JonsboTH\config.toml` |
| Log | `%ProgramData%\JonsboTH\logs\jonsbo_th.log` (rotates at 1 MiB into `jonsbo_th.log.1`, one old file kept) |
| Theme | `%LOCALAPPDATA%\Jonsbo TH\gui.toml` |

Paths come from the Windows known-folder APIs, not from environment variables. Standard users can read but not modify the data folder; change settings through the app. See [Security](security.md).

## `config.toml`

`config.toml` does not exist until the first setting is saved; every key is optional and missing keys take the defaults shown. The update interval and smoothing are normally set in the window. `transmit_ms` and `source` are advanced options edited here.

```toml
version = 1
sample_ms = 1000     # 500..=5000
transmit_ms = 200    # 200..=250
smoothing = "off"    # off | light | medium
source = "cpu_temp"  # cpu_temp | cpu_usage (percent)
```

| Key | Range | Notes |
|---|---|---|
| `version` | `1` | Any other value is an error |
| `sample_ms` | 500 to 5000 | Sensor read interval |
| `transmit_ms` | 200 to 250 | Frame resend cadence; config only |
| `smoothing` | `off`, `light`, `medium` | Applied by the engine before transmit |
| `source` | `cpu_temp`, `cpu_usage` | Applied at next launch or when a setting is saved |

Unknown keys and any other `version` are errors.

> [!WARNING]
> On the TH-360 the display **flickers at 300 ms and 500 ms** and is stable at 200 ms (the official app's cadence). Keep `transmit_ms` at 200 unless you have tested otherwise. 250 ms is allowed but untested on hardware.

### How edits are applied

- The file is re-read on every change from the window, and only the edited setting (smoothing or update interval) is changed in it.
- Edits made by hand while the app runs are picked up at next launch or when a setting is saved. **Quit** the app before editing by hand.
- Saves go through a unique temporary file in the same folder, `fsync` and rename. If a save fails, the old file is kept and the window shows `Could not save: ...`.
- A config that cannot be used at startup: the app runs with defaults, the Details page shows `config: ... (running with defaults)`, and the file is not overwritten until a setting is saved successfully (the file must be valid then, otherwise the save fails). Delete `config.toml` to reset.

## Data folder checks

The folder is created with a protected DACL (SYSTEM and Administrators full control, Users read). The app **refuses to start** (an error dialog; silent with `--minimized`) if the folder, `logs`, `config.toml` or the log file is a link or reparse point, has several hard links, is owned by anything but SYSTEM, Administrators or TrustedInstaller, or grants anyone else more than read and execute. Nothing is renamed or repaired automatically. See [Security](security.md).

## Environment variables

| Variable | Effect |
|---|---|
| `JONSBO_TH_LOG` | Log level, `debug` or `trace` |

There are no variables to move the data folder or skip elevation; use the [development mode](cli.md#development-mode) for test runs.

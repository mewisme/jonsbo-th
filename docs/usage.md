# Usage

## Settings window

`jonsbo-th-gui.exe` (Start menu: **Jonsbo TH Settings**) is one window. It asks for administrator rights at launch because it starts, stops and reconfigures the service.

| Area | What it shows |
|---|---|
| Status line | **Working**, **Waiting for display**, **Sensor problem**, **Driver missing** or **Service stopped** |
| Ring | Current value with a five-minute history |
| Details | Technical information, *Reconnect*, *Restart service*, *Open log folder*, *Copy diagnostics* |

### Settings

Changes are saved as soon as you make them.

| Setting | Meaning |
|---|---|
| Update interval | How often the sensor is read and the displayed number may change: 0.5, 1, 2 or 5 s (`sample_ms`) |
| Smoothing | `off`, `light` or `medium` |
| Service starts with Windows | Service start type: automatic (on) or manual (off). Needs the service to be reachable |
| Open this app at sign-in | Opens the GUI minimized in the tray when a user signs in (a scheduled task, no UAC prompt at sign-in) |
| Theme | System (follows Windows), light or dark; stored per user in `%LOCALAPPDATA%\Jonsbo TH\gui.toml` |

> [!TIP]
> Reporting a bug? Open **Details → Copy diagnostics** and paste the result into the issue.

## Tray

Closing the window keeps the GUI running in the notification area. The icon shows the current number on a colour that follows the reading.

- **Left-click**: reopen the window.
- **Right-click menu**: Open Jonsbo TH, current reading, Reconnect display, Service starts with Windows, Open this app at sign-in, Open log folder, Quit.
- **Quit** closes the GUI only; the service keeps updating the display.
- The sign-in task needs an administrator account (the GUI needs elevation); limited accounts get no tray icon at sign-in.
- Starting the GUI while it runs in the tray just shows its window.

## What the display shows

| Value | Behaviour |
|---|---|
| Two digits | Readings above 99 are shown as 99 |
| No fresh sample | Transmission stops (sample older than 3x the update interval); no value is invented |
| Source | `cpu_temp` (default) or `cpu_usage` percent, set in [`config.toml`](configuration.md) |

## Next

[Configuration](configuration.md) · [CLI reference](cli.md) · [Troubleshooting](troubleshooting.md)

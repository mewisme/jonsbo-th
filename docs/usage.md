# Usage

## Settings window

`jonsbo-th.exe` (Start menu: **Jonsbo TH Settings**) is one resident app with one window. Launched by hand without administrator rights it asks for UAC and re-launches itself, because the sensor driver needs elevation.

| Area | What it shows |
|---|---|
| Status line | **Connecting...** (first read pending), **Working**, **Waiting for display**, **Sensor problem** or **Driver missing** (only for the temperature source) |
| Ring | Current value with a five-minute history; a line under it says what the display shows (for example *Display shows 42 °C*) |
| Problem card | Appears for **Waiting for display** (with a *Try again* button and hints: check the USB header cable, close the official app) and **Sensor problem** (with the actionable error) |
| Driver setup | Replaces the ring when PawnIO is missing: the `winget` command with a *Copy command* button and an *Open pawnio.eu* link, gated by a license checkbox. Reading starts by itself once PawnIO is installed |
| Details | Sensor, device IDs, product, device path, last update, last error, *Reconnect display*, *Open log folder*, *Copy diagnostics*. The footer shows the version and *Made by Mew* (a link to github.com/mewisme) |

### Settings

Changes are saved as soon as you make them. If a save fails the window shows `Could not save: ...` and the control returns to the applied value.

| Setting | Meaning |
|---|---|
| Update interval | How often the sensor is read and the displayed number may change: 0.5, 1, 2 or 5 s (`sample_ms`) |
| Smoothing | `off`, `light` or `medium` |
| Open this app at sign-in | Starts the app hidden in the tray when a user signs in (a scheduled task, no UAC prompt at sign-in). Disabled while a request is pending, in a dry run, and from a portable copy |
| Theme | System (follows Windows), light or dark; stored per user in `%LOCALAPPDATA%\Jonsbo TH\gui.toml` |

> [!TIP]
> Reporting a bug? Open **Details → Copy diagnostics** and paste the result into the issue.

## Tray

Closing the window hides it; the app keeps updating the display from the notification area. The icon and tooltip show the live value.

- **Left-click**: open the window.
- **Right-click menu**: Open Jonsbo TH, current reading, Reconnect display, Open this app at sign-in, Open log folder, Quit.
- **Quit** stops the tray and the display updates. Nothing updates the display until the app is started again; the display keeps its last digits (not hardware-verified).
- The sign-in launch (`--minimized`) never prompts for UAC; a limited account gets no tray icon.
- Starting the app again while it runs just shows its window (a second `--minimized` start does nothing).
- If the tray icon cannot be created, the window is shown and closing it quits.
- Only one session owns the display; after fast user switching the first session's app keeps running.

## What the display shows

| Value | Behaviour |
|---|---|
| Two digits | Readings above 99 are shown as 99 |
| No fresh sample | Transmission stops (sample older than 3x the update interval); no value is invented |
| Source | `cpu_temp` (default) or `cpu_usage` percent, set in [`config.toml`](configuration.md); `cpu_usage` needs no driver |

## Next

[Configuration](configuration.md) · [CLI reference](cli.md) · [Troubleshooting](troubleshooting.md)

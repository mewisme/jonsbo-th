# Troubleshooting

> [!TIP]
> Before filing an issue, open **Details → Copy diagnostics** in the app and attach the output.

## Quick checks

```powershell
jonsbo-th.exe probe     # display + descriptor + sensor, read-only (sensor needs an elevated terminal)
```

Is the app running? Look for its tray icon (it may sit in the hidden-icons overflow) or for `jonsbo-th.exe` in Task Manager.

## Symptoms

| Symptom | Cause and fix |
|---|---|
| Nothing updates after sign-in | The sign-in task needs an administrator account and the installed copy. Check **Open this app at sign-in** in the settings, or start **Jonsbo TH Settings** by hand. Nothing updates the display before sign-in, after sign-out or after **Quit**. |
| Message "Jonsbo TH is already running in another session, or the previous service is still running." | Another Windows session owns the display, or an old `JonsboTH` service is still installed. Quit the app in the other session, or run the newest installer, which removes the old service. |
| App does not start and shows an error about the data folder | `%ProgramData%\JonsboTH`, its `logs` folder, `config.toml` or the log file is a link, has several hard links, has an untrusted owner or is writable by non-administrators. Nothing is repaired automatically; fix the permissions or move the folder aside. See [Configuration](configuration.md#data-folder-checks). With `--minimized` the refusal is silent. |
| Sensor: "PawnIO driver not installed or not running" | `winget install namazso.PawnIO`. The app retries with backoff up to 60 s, or press **Reconnect display** (Details page or tray menu). |
| Sensor: "access to PawnIO denied" | The app is not elevated. Start it normally (it asks for UAC) or from an elevated terminal. |
| Sensor: "does not support package thermal readout" | Non-Intel CPU. Only Intel is supported. |
| Status "Waiting for display" | Check the USB header cable; close the official Jonsbo app; `jonsbo-th.exe probe` should list `5131:2007` with descriptor OK. |
| Display flickers | `transmit_ms` is not 200. See [Configuration](configuration.md#configtoml). |
| Display shows nothing or freezes after the sensor fails, or after Quit | By design the app stops transmitting instead of inventing a value, and the display keeps its last digits. The display's own behaviour when writes stop is **not yet hardware-verified**. |
| Value capped at 99 | The display has two digits; readings above 99 show 99. |
| Details page shows `config: ... (running with defaults)` | `config.toml` has an unknown key, a wrong `version` or an out-of-range value. Delete it to reset, or fix it and relaunch. |
| "Could not save: ..." | The config file could not be written; the old file is kept. Check the folder permissions and that the file is valid. |
| Sign-in switch says "Sign-in startup requires the trusted Jonsbo TH installation in Program Files." | You run a portable or source build. Use the installer for the sign-in task. |
| `probe --write-test` or `bench --write` refuses to run | The app (or the official app, or an old service) holds the display lock. **Quit** it first. |
| Display not updated after sleep | Real sleep/resume has not been tested on hardware. Press **Reconnect display** and report the log. |

## Logs

`%ProgramData%\JonsboTH\logs\jonsbo_th.log` (use **Open log folder**). Set `JONSBO_TH_LOG=debug` or `trace` for detail. See [Configuration](configuration.md).

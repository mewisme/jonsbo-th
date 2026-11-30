# Troubleshooting

> [!TIP]
> Before filing an issue, open **Details → Copy diagnostics** in the GUI and attach the output.

## Quick checks

```powershell
jonsbo-th-service status      # service state
jonsbo-th-service probe       # display + descriptor + sensor, read-only
```

## Symptoms

| Symptom | Cause and fix |
|---|---|
| GUI banner "Service not running" | `jonsbo-th-service status`; `jonsbo-th-service start` (elevated) or the GUI's Start button. Not installed: `jonsbo-th-service install`. |
| Sensor: "PawnIO driver not installed or not running" | `winget install namazso.PawnIO`. The service retries with backoff up to 60 s, or press **Reconnect**. |
| Sensor: "access to PawnIO denied" | Running as a normal user. Use the installed service (LocalSystem) or an elevated terminal. |
| Sensor: "does not support package thermal readout" | Non-Intel CPU. Only Intel is supported. |
| "Display not found" | Check the USB header cable; close the official Jonsbo app; `jonsbo-th-service probe` should list `5131:2007` with descriptor OK. |
| Display flickers | `transmit_ms` is not 200. See [Configuration](configuration.md#configtoml). |
| Display shows nothing or freezes after the sensor fails | By design the service stops transmitting instead of inventing a value. The display's own behaviour when writes stop is **not yet hardware-verified**. |
| Value capped at 99 | The display has two digits; readings above 99 show 99. |
| Service stops right after start, exit code 2 | It refused an untrustworthy `%ProgramData%\JonsboTH` (a link, or an ACL it could not repair). The reason is in `startup-error.log` next to `jonsbo-th-service.exe`. |
| A `JonsboTH.untrusted-<time>` folder appeared in `%ProgramData%` | The service found `JonsboTH` owned by someone else, moved it aside and created a clean one. Copy your old `config.toml` back if wanted, then delete the folder. |
| Config problems | The GUI reports `config_error` and the service runs with defaults. Delete `config.toml` to reset. |
| No tray icon after sign-in | The sign-in task needs an administrator account. Check **Open this app at sign-in** in the settings. Tray icons may sit in the hidden-icons overflow. |
| `cargo test` pipe test fails | A service instance already holds the pipe; stop it first. |

## Logs

`%ProgramData%\JonsboTH\logs\jonsbo_th.log`. Set `JONSBO_TH_LOG=debug` for detail. See [Configuration](configuration.md).

# Troubleshooting

| Symptom | Cause / fix |
|---|---|
| GUI banner "Service not running" | `jonsbo-th-service status`; `jonsbo-th-service start` (elevated) or use the GUI's Start button. Not installed: `jonsbo-th-service install`. |
| Sensor "PawnIO driver not installed or not running" | `winget install namazso.PawnIO`, then wait: the service retries with backoff up to 60 s, or press Reconnect. |
| Sensor "access to PawnIO denied" | Running as a normal user. Use the installed service (LocalSystem) or an elevated terminal. |
| Sensor "does not support package thermal readout" | Non-Intel CPU. Only Intel is supported. |
| "Display not found" | Check the USB header cable; close the official Jonsbo app; `jonsbo-th-service probe` should list `5131:2007` with descriptor OK. |
| Display shows nothing/freezes after the sensor fails | By design the service stops transmitting instead of inventing a value. The display's own behaviour when writes stop is **not yet hardware-verified**. |
| Value capped at 99 | The display has two digits; readings above 99 C show 99. |
| Config problems | The GUI/`GetStatus` reports `config_error`; the service runs with defaults. Delete `config.toml` to reset. |
| Pipe tests fail | A service instance is already running; stop it before `cargo test`. |

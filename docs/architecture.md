# Architecture

Three crates:
- `jonsbo-th-core`: protocol encoding, config, IPC wire types, smoothing. No Slint, no HID, no service code.
- `jonsbo-th-service`: `jonsbo-th-service.exe`, a Windows Service plus CLI. Never links Slint.
- `jonsbo-th-gui`: `jonsbo-th-gui.exe`, an optional Slint GUI that talks to the service over the named pipe `\\.\pipe\JonsboTH`.

Service threads (std only, no async runtime): SCM handler, engine worker, IPC server (one accept thread, plus one short-lived thread per connected client). The worker sleeps on `recv_timeout` until its next deadline.

Sources: what the display shows is a `SourceKind` in the config (`cpu_temp`, `cpu_usage`). Each kind has a unit and presentation limits in `jonsbo-th-core/src/source.rs` and an implementation of the service's `Source` trait (`jonsbo-th-service/src/source/`); the engine, config, IPC status and GUI are generic over the kind, and changing it in the config swaps the running source without a restart. To add one: a `SourceKind` variant, a `Source` implementation, and a match arm in `run::source_factory`.

Temperature: PawnIO signed driver with the IntelMSR module through raw IOCTLs. Package temperature = TjMax (MSR `0x1A2` bits 23:16) minus readout (MSR `0x1B1` bits 22:16). The service runs as LocalSystem because the PawnIO device allows only Administrators and SYSTEM.

Policy: no fabricated readings. With no fresh sample (older than 3x sample interval) the service stops transmitting. Display values saturate at 99.

No privileged operations over IPC. `jonsbo-th-gui.exe` relaunches itself elevated through UAC when started without admin rights and starts, stops and reconfigures the service through `jonsbo-th-service.exe`.

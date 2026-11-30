# Changelog

All notable changes are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.0] - 2026-11-30

First release.

### Added

- One resident tray app, `jonsbo-th.exe`, that reads the Intel CPU package temperature through the PawnIO `IntelMSR` module and drives the Jonsbo TH-240 / TH-360 display (USB `5131:2007`). A dedicated display thread owns the sensor, HID and config writes; no Windows service, no second process.
- Display sources `cpu_temp` and `cpu_usage`, switchable at runtime through `config.toml`.
- Single-window settings UI with status line, five-minute history ring, update interval, smoothing, theme, *Reconnect display*, *Open log folder*, *Copy diagnostics* and a tray icon with the live value. Closing the window hides it; tray **Quit** stops the app.
- "Open this app at sign-in" setting (also an installer task): a Task Scheduler task starts the app hidden in the tray, registered through the Task Scheduler COM API and only from the trusted installation in `C:\Program Files\JonsboTH`.
- Sleep/resume handling through a power-notification callback: HID and PawnIO handles are released on suspend and reopened on resume.
- Command-line modes in the same executable: `--minimized`, `--autostart on|off`, `probe`, `probe --write-test`, `bench`, `bench --write`, `--help`, and a hardware-free `--dry-run --mock-temp --data-dir` development mode.
- All-users installer (fixed to `C:\Program Files\JonsboTH`) and portable zip with SHA-256 checksums and build-provenance attestation. The installer stops and removes an old `JonsboTH` service if it finds one.
- One-line install, `irm https://get.mewis.me/jonsbo-th.ps1 | iex`: downloads the release setup, verifies its SHA-256 and installs silently (`JONSBO_TH_VERSION`, `JONSBO_TH_SIGNIN`, `JONSBO_TH_UNINSTALL`). Release assets are named `jonsbo-th_<version>_windows_amd64_{setup.exe,portable.zip}`.
- Fail-closed hardening: validated HID descriptor before any write, no fabricated readings, machine-wide single-instance lock, and refusal to use a `%ProgramData%\JonsboTH` folder, `logs` folder, config or log file that is a link, has several hard links, has an untrusted owner or is writable by non-administrators.

### Known limitations

- Verified end to end only on a TH-360 with an Intel Core i5-14600K, and only with the earlier two-process design. The one-process app is covered by unit tests, but real install/upgrade/uninstall, the logon trigger, sleep/resume and the physical display have not been re-run ([log](docs/hardware-validation.md)). TH-240 and other CPUs are untested. Intel only.
- Nothing updates the display before sign-in, after sign-out or after **Quit**; the display keeps showing its last digits (not hardware-verified).
- Long soak runs are not yet validated.
- `transmit_ms` must stay between 200 and 250 ms; 300 ms and 500 ms flicker on the TH-360.

[Unreleased]: https://github.com/mewisme/jonsbo-th/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/mewisme/jonsbo-th/releases/tag/v0.1.0

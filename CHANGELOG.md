# Changelog

All notable changes are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.0] - 2026-11-30

First release.

### Added

- Windows Service `jonsbo-th-service` that reads the Intel CPU package temperature through the PawnIO `IntelMSR` module and drives the Jonsbo TH-240 / TH-360 display (USB `5131:2007`).
- Display sources `cpu_temp` and `cpu_usage`, switchable at runtime.
- Optional single-window GUI `jonsbo-th-gui` with status line, five-minute history ring, update interval, smoothing, theme, diagnostics copy and a tray icon.
- "Service starts with Windows" and "Open this app at sign-in" settings; the latter (also an installer task) opens the GUI minimized in the tray through a scheduled task.
- Command-line tool: `install`, `uninstall`, `start`, `stop`, `restart`, `status`, `autostart`, `run`, `probe`, `bench`.
- All-users installer and portable zip with SHA-256 checksums and build-provenance attestation.
- Fail-closed hardening: validated HID descriptor before any write, no fabricated readings, restricted pipe and data-directory ACLs.

### Known limitations

- Verified end to end only on a TH-360 with an Intel Core i5-14600K; TH-240 and other CPUs are untested. Intel only.
- Sleep/resume, reboot without login and long soak runs are not yet validated ([log](docs/hardware-validation.md)).
- `transmit_ms` must stay between 200 and 250 ms; 300 ms and 500 ms flicker on the TH-360.

[Unreleased]: https://github.com/mewisme/jonsbo-th/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/mewisme/jonsbo-th/releases/tag/v0.1.0

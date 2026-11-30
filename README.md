<div align="center">

<img src="assets/logo/icon-256.png" alt="Jonsbo TH" width="128" height="128">

# Jonsbo TH

**A tiny, native Windows replacement for Jonsbo PC Monitor.**<br>
Shows your Intel CPU temperature on the Jonsbo TH-240 / TH-360 AIO display.

[![Release](https://img.shields.io/github/v/release/mewisme/jonsbo-th?style=flat-square&color=2ea043)](https://github.com/mewisme/jonsbo-th/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/mewisme/jonsbo-th/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/mewisme/jonsbo-th/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue?style=flat-square)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows-0078d4?style=flat-square)](docs/install.md)
[![CPU](https://img.shields.io/badge/CPU-Intel-0071c5?style=flat-square)](#requirements)
[![Made with Rust](https://img.shields.io/badge/made%20with-Rust-dea584?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)

[**Download**](https://github.com/mewisme/jonsbo-th/releases/latest) ·
[Install guide](docs/install.md) ·
[Documentation](docs/README.md) ·
[Troubleshooting](docs/troubleshooting.md) ·
[Changelog](CHANGELOG.md)

</div>

---

## Why

The official app is heavy for what it does. Jonsbo TH is a single small Windows Service that reads the CPU package temperature and pushes it to the display, plus an optional settings window.

| | |
|---|---|
| **Light** | About 1.5 MB private memory and ~0 % CPU for the service ([measurements](docs/performance.md)). |
| **Honest** | Real sensor values only. No fresh sample means no frame is sent; nothing is invented. |
| **Safe** | Read-only HID validation before any write, one 64-byte report type, no firmware commands ([security](docs/security.md)). |
| **Hands-off** | Runs as a Windows service that starts automatically; the GUI is not needed to keep the display updated. |
| **Native** | Rust, no async runtime, no Electron. The GUI is optional and never linked into the service. |

## Features

- **CPU Package temperature** read through the signed [PawnIO](https://pawnio.eu) driver (Intel `IntelMSR` module).
- **CPU usage** as an alternative display source.
- **Settings window** with status, a five-minute history ring, update interval, smoothing, service and sign-in startup, and light/dark/system theme.
- **Tray icon** showing the live number; closing the window keeps it running.
- **Diagnostics** in one click: *Copy diagnostics* produces a plain-text report for bug reports.
- **Installer** (all users) and a **portable zip**, both with SHA-256 checksums.

## Requirements

| | |
|---|---|
| OS | Windows 11 x64 |
| CPU | Intel with package thermal readout (validated: Core i5-14600K) |
| Display | Jonsbo TH-360 (validated) or TH-240 (same USB ID, unverified), connected via its USB header cable |
| Driver | [PawnIO](https://pawnio.eu), installed separately |

> [!IMPORTANT]
> Quit the official **Jonsbo PC Monitor** before using this app. Two programs must not write to the display at the same time.

## Quick start

1. Install the driver (once):

   ```powershell
   winget install namazso.PawnIO
   ```

2. Download `jonsbo_th-<version>-setup.exe` from the [latest release](https://github.com/mewisme/jonsbo-th/releases/latest) and run it as Administrator.
3. Open **Jonsbo TH Settings** from the Start menu. The status line should read **Working**.

The installer registers the `JonsboTH` service (automatic start, LocalSystem) and starts it. Prefer no installer? See [portable / from source](docs/install.md#portable-zip).

> [!NOTE]
> PawnIO is a third-party signed driver. It is deliberately **not** bundled, installed silently, or removed by this project.

## Verify your download

Each release ships `SHA256SUMS.txt` and a build-provenance attestation.

```powershell
(Get-FileHash .\jonsbo_th-<version>-setup.exe -Algorithm SHA256).Hash.ToLower()
gh attestation verify .\jonsbo_th-<version>-setup.exe --repo mewisme/jonsbo-th
```

## How it works

```mermaid
flowchart LR
    CPU[Intel CPU<br/>MSR 0x1A2 / 0x1B1] -->|PawnIO IntelMSR| SVC
    subgraph SVC [jonsbo-th-service · LocalSystem]
        direction TB
        S[Source] --> E[Engine<br/>smoothing · 200 ms cadence]
    end
    E -->|64-byte HID report| D[(Jonsbo TH display<br/>USB 5131:2007)]
    GUI[jonsbo-th-gui<br/>optional] <-->|named pipe<br/>JonsboTH| SVC
```

Details: [architecture](docs/architecture.md) · [HID protocol](docs/protocol.md).

## Status

Jonsbo TH `0.1.x` is verified end to end on one setup (TH-360, i5-14600K, Windows 11): install, sensor, display, service restart and USB replug. Sleep/resume, long soak and TH-240 are still open. See the [hardware validation log](docs/hardware-validation.md) for exactly what was and was not tested.

## Documentation

| Guide | What is in it |
|---|---|
| [Install](docs/install.md) | Requirements, installer, portable zip, upgrade, uninstall |
| [Usage](docs/usage.md) | Settings window, tray, status messages |
| [Configuration](docs/configuration.md) | `config.toml`, logs, environment variables |
| [CLI reference](docs/cli.md) | `jonsbo-th-service` commands |
| [Troubleshooting](docs/troubleshooting.md) | Symptoms and fixes |
| [Security](docs/security.md) | Privilege model, pipe and data-dir ACLs |
| [Architecture](docs/architecture.md) | Crates, threads, sources |
| [Protocol](docs/protocol.md) | TH-series HID report format |
| [Performance](docs/performance.md) | Measured CPU and memory |
| [Hardware validation](docs/hardware-validation.md) | Evidence log |
| [Development](docs/development.md) | Build, test, installer, release |
| [Licensing](docs/licenses.md) | Project and third-party licenses |

## Contributing

Issues and pull requests are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first; report vulnerabilities privately as described in [SECURITY.md](SECURITY.md).

## License

Project code and documentation are licensed under the [Apache License 2.0](LICENSE). See [NOTICE](NOTICE) and [third-party licensing details](docs/licenses.md) for scope and exceptions.

<div align="center">

Made by [Mew](https://github.com/mewisme)

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)

</div>

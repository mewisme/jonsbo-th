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

The official app is heavy for what it does. Jonsbo TH is one small tray app that reads the CPU package temperature and pushes it to the display. A settings window opens from the tray when you want it.

| | |
|---|---|
| **Light** | One process. An earlier two-process build measured about 1.5 MB private memory and ~0 % CPU for its engine; the one-process app is not measured yet ([measurements](docs/performance.md)). |
| **Honest** | Real sensor values only. No fresh sample means no frame is sent; nothing is invented. |
| **Safe** | Read-only HID validation before any write, one 64-byte report type, no firmware commands ([security](docs/security.md)). |
| **Hands-off** | A sign-in task starts it hidden in the tray; closing the window keeps the display updating. Quit from the tray menu stops it. |
| **Native** | Rust, no async runtime, no Electron, no service. The engine library never links the UI. |

## Features

- **CPU Package temperature** read through the signed [PawnIO](https://pawnio.eu) driver (Intel `IntelMSR` module).
- **CPU usage** as an alternative display source.
- **Settings window** with status, a five-minute history ring, update interval, smoothing, sign-in startup, and light/dark/system theme.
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

2. Install Jonsbo TH. One line in PowerShell (downloads the latest release, verifies its SHA-256 and installs silently; Windows asks for administrator approval):

   ```powershell
   irm https://get.mewis.me/jonsbo-th.ps1 | iex
   ```

   Or download `jonsbo-th_<version>_windows_amd64_setup.exe` from the [latest release](https://github.com/mewisme/jonsbo-th/releases/latest) and run it as Administrator.
3. Open **Jonsbo TH Settings** from the Start menu (or tick *Open Jonsbo TH in the tray now*). The status line should read **Working**.

The installer puts `jonsbo-th.exe` in `C:\Program Files\JonsboTH` and, by default, registers a sign-in task that opens it in the tray. Prefer no installer? See [portable / from source](docs/install.md#portable-zip). Windows only: there is no macOS or Linux build, so there is no `install.sh`.

> [!NOTE]
> PawnIO is a third-party signed driver. It is deliberately **not** bundled, installed silently, or removed by this project.

## Verify your download

Each release ships `SHA256SUMS.txt` and a build-provenance attestation.

```powershell
(Get-FileHash .\jonsbo-th_<version>_windows_amd64_setup.exe -Algorithm SHA256).Hash.ToLower()
gh attestation verify .\jonsbo-th_<version>_windows_amd64_setup.exe --repo mewisme/jonsbo-th
```

## How it works

```mermaid
flowchart LR
    CPU[Intel CPU<br/>MSR 0x1A2 / 0x1B1] -->|PawnIO IntelMSR| APP
    subgraph APP [jonsbo-th.exe · one elevated process]
        direction TB
        UI[Slint window + tray] -.->|config changes| S
        S[display thread<br/>source · engine<br/>smoothing · 200 ms cadence]
    end
    S -->|64-byte HID report| D[(Jonsbo TH display<br/>USB 5131:2007)]
```

Details: [architecture](docs/architecture.md) · [HID protocol](docs/protocol.md).

## Status

Jonsbo TH `0.1.x` was verified end to end on one setup (TH-360, i5-14600K, Windows 11) with the earlier two-process design; the one-process tray app has passed its unit tests but has not been re-run on hardware, installed over a real sign-in, or tested across sleep/resume yet. Long soak and TH-240 are also open. See the [hardware validation log](docs/hardware-validation.md) for exactly what was and was not tested.

## Documentation

| Guide | What is in it |
|---|---|
| [Install](docs/install.md) | Requirements, installer, portable zip, upgrade, uninstall |
| [Usage](docs/usage.md) | Settings window, tray, status messages |
| [Configuration](docs/configuration.md) | `config.toml`, logs, files |
| [CLI reference](docs/cli.md) | `jonsbo-th.exe` commands and switches |
| [Troubleshooting](docs/troubleshooting.md) | Symptoms and fixes |
| [Security](docs/security.md) | Privilege model, trust checks, sign-in task |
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

# Jonsbo TH

Rust replacement for Jonsbo PC Monitor on Windows 11 x64. A small Windows Service reads the Intel CPU Package temperature and shows it on a Jonsbo TH-240/TH-360 AIO display (USB `5131:2007`). An optional GUI configures it.

Status: early development; hardware behavior is not yet validated. See `docs/`.

- CPU Package temperature only; no fabricated values.
- Intel CPUs only; needs the [PawnIO](https://pawnio.eu) driver (`winget install namazso.PawnIO`).
- TH-240 is expected to work (same USB IDs as TH-360) but is unverified.

## Documentation
[Install](docs/install.md), [troubleshooting](docs/troubleshooting.md), [security](docs/security.md), [development](docs/development.md), [protocol](docs/protocol.md), [architecture](docs/architecture.md), [performance](docs/performance.md), [hardware validation](docs/hardware-validation.md).

## License

Project code and documentation are licensed under either the [MIT License](LICENSE-MIT)
or the [Apache License 2.0](LICENSE-APACHE), at your option (`MIT OR Apache-2.0`).
See [LICENSE](LICENSE) and [third-party licensing details](docs/licenses.md) for scope
and third-party exceptions.

Made by [Mew](https://mewis.me) ([GitHub](https://github.com/mewisme)).

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)

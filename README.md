# Jonsbo TH

Rust replacement for Jonsbo PC Monitor on Windows 11 x64. A small Windows Service reads the Intel CPU Package temperature and shows it on a Jonsbo TH-240/TH-360 AIO display (USB `5131:2007`). An optional GUI configures it.

Status: early development; hardware behavior is not yet validated. See `docs/`.

- CPU Package temperature only; no fabricated values.
- Intel CPUs only; needs the [PawnIO](https://pawnio.eu) driver (`winget install namazso.PawnIO`).
- TH-240 is expected to work (same USB IDs as TH-360) but is unverified.

Licensed under MIT OR Apache-2.0. GUI: Made with Slint.

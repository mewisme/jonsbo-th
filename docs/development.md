# Development

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release
```
- `cargo test` includes an end-to-end pipe test that spawns `jonsbo-th-service run --mock-temp 55 --dry-run` with `JONSBO_TH_DATA` pointing to a temp dir. It needs no hardware, but fails if a real service instance already holds the pipe.
- Hardware-free run: `jonsbo-th-service run --mock-temp 55 --dry-run` then start `jonsbo-th-gui.exe` to see the GUI against the mock service. Set `JONSBO_TH_GUI_NO_ELEVATE=1` to skip the self-elevation prompt while developing.
- Layout: `crates/jonsbo-th-core` (protocol, config, IPC types/client, smoothing), `crates/jonsbo-th-service` (service, CLI, engine, sensor, device), `crates/jonsbo-th-gui` (Slint GUI). The service crate must never depend on Slint (`cargo tree -p jonsbo-th-service | findstr /i slint` prints nothing).
- Adding a CPU vendor: implement `TemperatureProvider` in `sensor/`; nothing else changes. (AMD would use PawnIO's AMDFamily17 module.)
- Installer: `ISCC /DAppVersion=x.y.z installer\jonsbo_th.iss` (Inno Setup 6). Releases are built by `.github/workflows/release.yml` on `v*` tags.

## Installer
`cargo build --release`, then `ISCC /DAppVersion=<version> installer\jonsbo_th.iss` (output in `dist\`).
`installer\license.txt` is the agreement shown by the installer; keep it in sync with `docs/licenses.md`.
After a dependency change regenerate the Rust-crate notices:
`cargo about generate --config about.toml -o installer/THIRD-PARTY-NOTICES.txt about.hbs`
(Slint crates are clarified in `about.toml` but not rendered by cargo-about; their license text is `installer/LICENSE-Slint-Royalty-free-2.0.md`).

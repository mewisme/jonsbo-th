# Development

## Checks

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release
```

CI runs exactly these, plus `cargo audit`.

- `cargo test` includes an end-to-end pipe test that spawns `jonsbo-th-service run --mock-temp 55 --dry-run` with `JONSBO_TH_DATA` pointing at a temp dir. It needs no hardware but fails if a real service instance already holds the pipe (stop it, or `-- --skip status_and_config_over_the_pipe`).
- The service crate must never depend on Slint: `cargo tree -p jonsbo-th-service | findstr /i slint` prints nothing.

## Hardware-free run

```powershell
jonsbo-th-service run --mock-temp 55 --dry-run
$env:JONSBO_TH_GUI_NO_ELEVATE = "1"; .\jonsbo-th-gui.exe
```

`JONSBO_TH_GUI_NO_ELEVATE=1` skips the self-elevation prompt. Do not use a `requireAdministrator` manifest: it also applies to test executables and breaks `cargo test` with OS error 740.

## Layout

```
crates/
  jonsbo-th-core/      protocol, config, IPC types/client, smoothing
  jonsbo-th-service/   service, CLI, engine, sensor, device
  jonsbo-th-gui/       Slint GUI
installer/             Inno Setup script, licenses, third-party notices
assets/                logo, PawnIO module blob
docs/                  this documentation
```

Adding a CPU vendor: implement `TemperatureProvider` in `sensor/`; nothing else changes (AMD would use PawnIO's AMDFamily17 module).

## Installer

```powershell
cargo build --release
ISCC /DAppVersion=<version> installer\jonsbo_th.iss    # output in dist\
```

- Inno Setup 6 or 7.
- `installer\license.txt` is the agreement shown by the installer; keep it in sync with [Licensing](licenses.md).
- After a dependency change regenerate the Rust-crate notices:

  ```powershell
  cargo about generate --config about.toml -o installer/THIRD-PARTY-NOTICES.txt about.hbs
  ```

  Slint crates are clarified in `about.toml` but not rendered by cargo-about; their license text is `installer/LICENSE-Slint-Royalty-free-2.0.md`.

## Releasing

1. Move the `Unreleased` entries in [CHANGELOG.md](../CHANGELOG.md) under a new `## [x.y.z] - YYYY-MM-DD` heading and update the compare links at the bottom.
2. Bump `version` in the root `Cargo.toml` (`[workspace.package]`) and run `cargo build` so `Cargo.lock` follows.
3. Commit, then tag and push:

   ```powershell
   git tag -a vX.Y.Z -m "vX.Y.Z"
   git push origin main vX.Y.Z
   ```

4. `.github/workflows/release.yml` verifies the tag against `Cargo.toml`, builds, and publishes the installer, portable zip, `SHA256SUMS.txt` and an attestation, using the changelog section as release notes.

> [!WARNING]
> Pre-release tags (`vX.Y.Z-rc.1`) are published as GitHub pre-releases automatically.

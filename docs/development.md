# Development

## Checks

```powershell
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --locked --workspace --release
```

CI runs exactly these, plus `cargo audit`. The minimum supported Rust version is 1.95 (Slint requires it).

- Tests are hardware-free and take no machine-wide lock, so they run fine next to an installed copy of the app.
- The engine must never depend on Slint: `cargo tree -p jonsbo-th-engine | findstr /i slint` prints nothing.

## Hardware-free run

```powershell
$d = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid())
New-Item -ItemType Directory $d | Out-Null
cargo run -p jonsbo-th -- --dry-run --mock-temp 55 --data-dir $d
```

The dev mode needs no administrator rights, never opens HID or PawnIO and keeps config, log and theme in the given folder (see the [CLI reference](cli.md#development-mode)). Do not use a `requireAdministrator` manifest: it also applies to test executables and breaks `cargo test` with OS error 740.

## Layout

```
crates/
  jonsbo-th-core/      protocol, config, source kinds, smoothing
  jonsbo-th-engine/    HID device, engine, sensor backends, dry-run factories
  jonsbo-th/           jonsbo-th.exe: Slint window, tray, display thread, CLI, sign-in task
installer/             Inno Setup script, licenses, third-party notices
assets/                logo, PawnIO module blob
docs/                  this documentation
```

Adding a CPU vendor: implement a `Source` in `jonsbo-th-engine/src/source/` and add it to `factory::source_factory`; nothing else changes (AMD would use PawnIO's AMDFamily17 module).

## Installer

```powershell
cargo build --release
ISCC /DAppVersion=<version> installer\jonsbo_th.iss    # output in dist\
```

- Inno Setup 6 or 7.
- The installer is fixed to `C:\Program Files\JonsboTH` and ships only `jonsbo-th.exe`.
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

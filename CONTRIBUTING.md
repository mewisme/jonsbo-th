# Contributing

Thanks for helping. Bug reports, hardware reports (other CPUs, TH-240) and pull requests are welcome.

## Before you start

- Search existing [issues](https://github.com/mewisme/jonsbo-th/issues).
- For larger changes open an issue first so the direction can be agreed.
- Read the [architecture](docs/architecture.md) and [development](docs/development.md) guides.

## Ground rules

- **Never fabricate readings.** No fresh sample means no frame.
- **Hardware writes stay minimal.** Only the validated 64-byte report; no new HID traffic without hardware evidence.
- **No GPL code.** The protocol is documented from facts only; see [licenses](docs/licenses.md).
- Keep `jonsbo-th-core` and `jonsbo-th-engine` free of Slint.
- Claims about hardware need evidence in [hardware validation](docs/hardware-validation.md).

## Workflow

1. Fork and branch from `main`.
2. Make the change, with tests where behaviour changes.
3. Run the same checks as CI:

   ```powershell
   cargo fmt --all -- --check
   cargo clippy --locked --workspace --all-targets -- -D warnings
   cargo test --locked --workspace
   ```

4. Update the docs and the `Unreleased` section of [CHANGELOG.md](CHANGELOG.md) for user-visible changes.
5. Open a pull request using the template.

Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/) (`feat:`, `fix:`, `docs:`, `refactor:`, `chore:`).

## Licensing of contributions

Unless you state otherwise, contributions are licensed under the Apache License 2.0, like the project (see section 5 of the license).

# Security

For reporting vulnerabilities see [SECURITY.md](../SECURITY.md).

## Privilege model

| Component | Runs as | Why |
|---|---|---|
| `jonsbo-th-service.exe` | **LocalSystem** | The PawnIO device allows only Administrators and SYSTEM |
| `jonsbo-th-gui.exe` | Administrator (UAC at launch) | Starts, stops and reconfigures the service |

The installer is machine-wide only so the SYSTEM service never runs from a user-writable folder.

## Hardware access

- **MSRs**: PawnIO restricts the module to a whitelist. This project reads only `0x1A2` (TjMax) and `0x1B1` (package thermal status). Nothing is written to MSRs.
- **HID**: exactly one 64-byte output report type is ever sent, after the device's VID/PID/usage and report descriptor were validated. No feature reports, control transfers or firmware commands. `probe` never writes.
- **Rejected drivers**: WinRing0 and other vulnerable or unsigned drivers are intentionally unsupported.

## Named pipe `\\.\pipe\JonsboTH`

| Property | Value |
|---|---|
| SDDL | `D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;OW)(A;;0x12008B;;;IU)` |
| Interactive users | read and write data only; cannot create pipe instances, so nobody can plant a second server under the same name |
| Instances | first-instance flag; up to 8 clients at once (one thread each), further ones dropped |
| Remote clients | rejected |
| Limits | 4 KiB frame cap, 2 s read timeout, version handshake |
| Verbs | no privileged verbs; autostart, start and restart go through `jonsbo-th-service.exe` |

> [!NOTE]
> Any interactive user may change the configuration through the pipe. This is intentional; all values are validated.

## Data directory

`%ProgramData%\JonsboTH` is created with `D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FR;;;BU)` and the DACL is re-applied on every service start. The service **refuses to start** if the directory is owned by anyone other than SYSTEM or Administrators (the offending folder is renamed to `JonsboTH.untrusted-<time>`). Standard users can read but not modify configuration.

## Supply chain

- Releases are built by GitHub Actions from a tag, with SHA-256 checksums and a build-provenance attestation.
- `cargo audit` runs in CI; policy lives in `.cargo/audit.toml`.
- Third-party notices: [Licensing](licenses.md).

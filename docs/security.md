# Security

For reporting vulnerabilities see [SECURITY.md](../SECURITY.md).

## Privilege model

Jonsbo TH is **one elevated process**, `jonsbo-th.exe`. There is no service, no LocalSystem component and no IPC (no named pipe, no socket), so there is no second privilege boundary to cross.

| Aspect | Behaviour |
|---|---|
| Why administrator | The PawnIO device allows only Administrators and SYSTEM. The CPU usage source needs no driver and no PawnIO |
| Manual launch without admin | Re-launches itself through UAC and exits |
| Sign-in launch (`--minimized`) | Never prompts; a limited account just gets nothing |
| Installer | Machine-wide only, fixed to `C:\Program Files\JonsboTH`, so the elevated exe never runs from a user-writable folder |

## Hardware access

- **MSRs**: PawnIO restricts the module to a whitelist. This project reads only `0x1A2` (TjMax) and `0x1B1` (package thermal status). Nothing is written to MSRs.
- **HID**: exactly one 64-byte output report type is ever sent, after the device's VID/PID/usage and report descriptor were validated. No feature reports, control transfers or firmware commands. `probe` never writes.
- **Rejected drivers**: WinRing0 and other vulnerable or unsigned drivers are intentionally unsupported.
- **Single owner**: `Global\JonsboTH.Instance` (DACL SYSTEM/Administrators) is held while the hardware is owned. Diagnostic write tests take it too, so they never write next to the app.

## Trust checks

Because an elevated process reads and writes files that unprivileged users can reach, it verifies them first and **fails closed**; nothing is renamed, repaired or re-ACLed automatically.

- **Data folder** `%ProgramData%\JonsboTH` (path from the known-folder API) is created with `O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FR;;;BU)`. The app refuses to start (error dialog; silent with `--minimized`) if the folder, `logs`, `config.toml` or the log file is a link or reparse point, has several hard links, is owned by anything but SYSTEM, Administrators or TrustedInstaller, or grants anyone else more than read and execute.
- **Config** is strict: unknown keys and any version other than `1` are errors, and every value is range-checked. Saves go through a unique temp file in the same folder, `fsync` and rename.
- **Theme** `%LOCALAPPDATA%\Jonsbo TH\gui.toml` is user-owned and only holds the theme; it is written through a temp file and not written through a link.

## Sign-in task

The task `Jonsbo TH GUI` runs an elevated program, so its hardening matters:

- Registered through the Task Scheduler COM API (no `schtasks.exe`, no XML file on disk), for the Users group with highest privileges, a logon trigger with a 10 s delay, and a task ACL that gives Users read only.
- The action is the absolute path `C:\Program Files\JonsboTH\jonsbo-th.exe --minimized`.
- It is registered or removed **only** when the running exe is exactly that path and Program Files, the folder and the file pass the same checks as above: no links, a single hard link, owner SYSTEM, Administrators or TrustedInstaller, and no write, delete or ownership rights for anyone else. Otherwise the switch reports "Sign-in startup requires the trusted Jonsbo TH installation in Program Files." and the CLI exits 1.
- Turning the switch off deletes the task; it never stops a running instance.

## Installer behavior

- Fixed install folder; Program Files and the target folder are checked before files are written, and setup does not run an app taken from an unexpected folder.
- An old `JonsboTH` service is stopped and deleted with SCM calls, never by running the old executable.
- Uninstall refuses while the app runs, deletes the task through Task Scheduler first, then removes files. PawnIO, config, logs and the theme file stay.

## What is not protected

> [!NOTE]
> - Any administrator (or process already elevated) can change the config, the task or the display; that is outside the threat model.
> - Standard users can read config and logs.
> - Another Windows session that already owns the display keeps it during fast user switching.
> - PawnIO is a third-party kernel driver; its security belongs to its maintainers.
> - Manual edits of `config.toml` take effect at next launch or next saved setting; there is no file watcher.

## Supply chain

- Releases are built by GitHub Actions from a tag, with SHA-256 checksums and a build-provenance attestation.
- `cargo audit` runs in CI; policy lives in `.cargo/audit.toml`.
- Third-party notices: [Licensing](licenses.md).

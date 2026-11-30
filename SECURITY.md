# Security policy

## Supported versions

Only the latest release receives security fixes.

## Reporting a vulnerability

Please **do not open a public issue**. Report privately through
[GitHub private vulnerability reporting](https://github.com/mewisme/jonsbo-th/security/advisories/new).

Include the version, Windows build, steps to reproduce and the impact you expect. You can expect an acknowledgement within a few days.

## Scope

Jonsbo TH runs elevated and talks to a kernel driver and a USB device, so these are in scope:

- privilege escalation through the installer, the sign-in task, the trusted-install checks or `%ProgramData%\JonsboTH`;
- any path that makes the project write to hardware outside the validated HID report;
- tampering with configuration by users who should not have that right.

The threat model and mitigations are described in [docs/security.md](docs/security.md). Vulnerabilities in PawnIO itself belong to [its maintainers](https://pawnio.eu).

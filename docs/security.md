# Security notes

- The service runs as **LocalSystem**: the PawnIO device allows only Administrators and SYSTEM.
- The PawnIO module is restricted by PawnIO itself to a whitelist of MSRs; this project reads only `0x1A2` (TjMax) and `0x1B1` (package thermal status). Nothing is written to MSRs.
- HID: only one 64-byte output report is ever sent, after the device's VID/PID/usage and report descriptor were validated. No feature reports, control transfers or firmware commands. `probe` never writes.
- Named pipe `\\.\pipe\JonsboTH`: SDDL `D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;OW)(A;;0x12008B;;;IU)` (interactive users may read and write but not create pipe instances, so nobody can plant a second server under the same name), first-instance flag, up to 8 clients served at once (one thread each; further ones are dropped), remote clients rejected, 4 KiB frame cap, 2 s read timeout, version handshake. There are no privileged verbs over IPC: autostart, start and restart are done by `jonsbo-th-service.exe`, called from the GUI, which relaunches itself elevated (UAC prompt at launch).
- `%ProgramData%\JonsboTH` is created with `D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FR;;;BU)` and re-applied on every service start; the service refuses to start if the directory is owned by anyone other than SYSTEM or Administrators: standard users can read but not modify configuration. Config changes arrive through the pipe, which accepts only validated values.
- WinRing0 and other vulnerable/unsigned drivers are intentionally not supported.

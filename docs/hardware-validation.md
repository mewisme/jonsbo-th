# Hardware validation log

Device under test: Jonsbo TH-360 White, USB `5131:2007`. Host: i5-14600K, Windows 11.

## Passed (evidence)
| Check | Result |
|---|---|
| Read-only HID discovery (`jonsbo_th probe`, non-elevated) | One interface found: usage page `0xFF00`, usage `0x01`, product string `FBB`, profile matched. |
| Report descriptor | 34 bytes, **no Report ID**, one 64-byte vendor output report: `06 00 FF 09 01 A1 01 09 02 15 00 26 00 FF 75 08 95 40 81 06 09 02 15 00 26 00 FF 75 08 95 40 91 06 C0` (validated by `validate_descriptor`). |
| PawnIO driver present | `sc query PawnIO` reports RUNNING. |
| Elevated sensor access (UAC) | PawnIO opened, IntelMSR loaded, TjMax = 100 C. Readings: 50, 49, 37 C in one probe; engine frames over 60 s idle ranged about 37-51 C. Plausible for an idle 14600K but **not yet compared with HWiNFO**. |

## Pending (needs the user)
| Check | Status |
|---|---|
| Sensor read vs HWiNFO "CPU Package" (idle and load): needs simultaneous HWiNFO values | **pending** |
| `probe --write-test`: display shows 42, 0, 99, 100 (saturates to 99) | **pending** |
| Display behaviour 10 s / 60 s after writes stop | **pending** |
| Cadence 500 ms and 1000 ms stability (2 min) | **pending** |
| Service install, reboot without login, sleep/resume, USB unplug/replug | **pending** |
| TH-240 | not tested; expected compatible (same PID/protocol) |

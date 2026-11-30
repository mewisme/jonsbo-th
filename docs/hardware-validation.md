# Hardware validation log

Device under test: Jonsbo TH-360 White, USB `5131:2007`. Host: i5-14600K, Windows 11.

## Passed (evidence)
| Check | Result |
|---|---|
| Read-only HID discovery (`jonsbo-th-service probe`, non-elevated) | One interface found: usage page `0xFF00`, usage `0x01`, product string `FBB`, profile matched. |
| Report descriptor | 34 bytes, **no Report ID**, one 64-byte vendor output report: `06 00 FF 09 01 A1 01 09 02 15 00 26 00 FF 75 08 95 40 81 06 09 02 15 00 26 00 FF 75 08 95 40 91 06 C0` (validated by `validate_descriptor`). |
| PawnIO driver present | `sc query PawnIO` reports RUNNING. |
| Elevated sensor access (UAC) | PawnIO opened, IntelMSR loaded, TjMax = 100 C. Readings: 50, 49, 37 C in one probe; engine frames over 60 s idle ranged about 37-51 C. Plausible for an idle 14600K but **not yet compared with HWiNFO**. |
| Service installed (`install`, automatic start, LocalSystem), real PawnIO sensor and real display | Runs; `GetStatus` over the pipe reported connected, sensor OK, 51 C. Live `SetConfig` over the real pipe applied (`config applied` in the log). |
| Display cadence, service alone (user observation) | **500 ms: display flickers** (alternates full-bright and normal). **300 ms: flickers.** **200 ms: no flicker**, display showed 34-36 C and the GUI showed the same. Cause is the cadence, not the frame contents. |

Consequences: default `transmit_ms` is 200; allowed range is 200..=250. 250 ms has **not** been tested on hardware.

Note: an earlier `probe --write-test` ran while the service was also writing, so the 42/0/99/100 observation was contaminated and does not count.

## Pending (needs the user)
| Check | Status |
|---|---|
| Sensor read vs HWiNFO "CPU Package" (idle and load): needs simultaneous HWiNFO values | **pending** |
| Clean `probe --write-test` (service stopped): display shows 42, 0, 99, 99 | **pending** (first attempt contaminated by the running service) |
| Display behaviour 10 s / 60 s after writes stop | **pending** |
| 250 ms cadence stability | **pending** |
| Service install, reboot without login, sleep/resume, USB unplug/replug | **pending** |
| TH-240 | not tested; expected compatible (same PID/protocol) |

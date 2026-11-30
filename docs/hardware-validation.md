# Hardware validation log

Device under test: **Jonsbo TH-360 White**, USB `5131:2007`. Host: Intel Core i5-14600K, Windows 11.

> [!IMPORTANT]
> The rows below were measured on the earlier service-based design (two processes: a LocalSystem service plus a GUI). The current one-process tray app has not been re-run on hardware yet, so none of these results are claimed for it until the pending checks are repeated.

> [!NOTE]
> This is the evidence behind the "validated" claims in the README. Anything not listed as passed was **not** verified.

## Passed

| Check | Result |
|---|---|
| Read-only HID discovery (`probe` of the earlier build, non-elevated) | One interface: usage page `0xFF00`, usage `0x01`, product string `FBB`, profile matched. |
| Report descriptor | 34 bytes, **no Report ID**, one 64-byte vendor output report (validated by `validate_descriptor`). |
| PawnIO driver | `sc query PawnIO` reports RUNNING. |
| Elevated sensor access | PawnIO opened, IntelMSR loaded, TjMax = 100 °C. Idle readings about 37-51 °C over 60 s. Plausible for an idle 14600K. |
| Sensor responds to load | Reading rises under a synthetic CPU load and falls back afterwards. |
| Service installed (automatic start, LocalSystem) with real sensor and real display | Runs; `GetStatus` over the pipe reports connected, sensor OK. Live `SetConfig` over the real pipe applies. |
| Installer | Silent install, upgrade over a running service, and uninstall work. |
| USB unplug / replug | Simulated with `pnputil /disable-device` and `/enable-device` on `USB\VID_5131&PID_2007`; the service recovers. |
| Display cadence (user observation) | **500 ms and 300 ms flicker** (alternating full-bright and normal); **200 ms is stable**. Cause is cadence, not frame contents. |

Consequences: default `transmit_ms` is 200; allowed range is 200 to 250.

<details>
<summary>Note on an earlier write test</summary>

An early `probe --write-test` ran while the service was also writing, so its 42/0/99/100 observation was contaminated and does not count.

</details>

## Pending

| Check | Status |
|---|---|
| Sensor vs HWiNFO "CPU Package" (idle and load) | pending |
| Clean `probe --write-test` with the app quit: display shows 42, 0, 99, 99 | pending |
| Display behaviour 10 s and 60 s after writes stop | pending |
| 250 ms cadence stability | pending |
| Reboot without login | pending |
| Sleep / resume | pending (needs explicit consent) |
| Long soak (8 h) | pending |
| TH-240 | untested; expected compatible (same VID/PID) |

## Reproduce

Close the official app, **Quit** the Jonsbo TH tray app (the write test takes the same machine-wide lock and refuses while it runs), then run `jonsbo-th.exe probe --write-test` from an elevated terminal. See the [CLI reference](cli.md).

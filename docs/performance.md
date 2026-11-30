# Performance

All numbers were measured with `scripts/measure.ps1`. Anything not listed was **not measured**.

> [!IMPORTANT]
> The numbers below were measured on the earlier **service** build (`jonsbo-th-service`, a separate LocalSystem process). The one-process tray app, which also includes the Slint runtime and tray, has **not been measured yet**; expect its footprint to differ.

## Measured (earlier service build)

| Scenario | Whole-machine CPU | Private memory | Notes |
|---|---|---|---|
| `run --mock-temp 55 --dry-run` (release), 60 s, 5 s samples | avg 0.003 %, max 0.016 % | avg 1.59 MB, max 1.61 MB | 136 handles, 5 threads. Mock sensor and printing display: engine, scheduler and config were real; PawnIO and HID were **not** exercised. |
| `run --dry-run` with the **real PawnIO sensor** (elevated), 60 s | avg 0.000 %, max 0.000 % (below the script's 0.001 % resolution) | avg 1.49 MB, max 1.51 MB | 134 handles, 5 threads. No write reached the device. |
| `bench` sensor read, 1000 reads (elevated) | n/a | n/a | p50 about 1.2 µs, p99 about 1.4 µs, max about 11 µs. The sensor backend is unchanged. |

Host: i5-14600K, 20 logical cores, Windows 11.

## Targets

| Metric | Target |
|---|---|
| CPU idle | below 0.2 % |
| Private memory | below 15 MB (20 MB acceptable) |

The verdict for the one-process app, hidden in the tray and with real HID writes, is pending the measurements below.

## Not yet measured

- The one-process app with real sensor and display, hidden in the tray: 30 min idle and 8 h soak.
- Cost with the settings window open and after it is closed again.
- HID write latency (`bench --write`).
- Suspend/resume and reconnect behaviour over time.

## How to measure

```powershell
# app running (installed, or started by hand)
.\scripts\measure.ps1 -Name jonsbo-th -DurationSec 1800 -Csv idle.csv

# latency (elevated; --write sends 1000 frames after typing YES, Quit the app first)
jonsbo-th.exe bench
```

## Design notes

These are not measurements.

- One process with a few threads: Slint/main, `display`, a power-notification callback run by the system, and the sign-in controller. The display thread sleeps on `recv_timeout` until its next deadline; the Slint thread polls status once per second.
- The steady-state engine tick performs zero heap allocations (asserted by a counting-allocator unit test).

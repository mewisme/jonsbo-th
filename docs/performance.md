# Performance

All numbers below were measured with `scripts/measure.ps1`. Anything not listed was **not measured**.

## Measured

| Scenario | Host | CPU (whole machine) | Private memory | Notes |
|---|---|---|---|---|
| `jonsbo-th-service run --mock-temp 55 --dry-run` (release build), 60 s, 5 s samples | i5-14600K, 20 logical cores, Windows 11 | avg 0.003 %, max 0.016 % | avg 1.59 MB, max 1.61 MB | 136 handles, 5 threads. Mock sensor and printing display: the engine, scheduler, config and IPC server are real; PawnIO and HID are **not** exercised. |
| `jonsbo-th-service run --dry-run` with the **real PawnIO sensor** (elevated, release), 60 s | same | avg 0.000 %, max 0.000 % (below the 0.001 % resolution of the script) | avg 1.49 MB, max 1.51 MB | 134 handles, 5 threads. HID display replaced by the printing dry-run display: no write reached the device. |
| `jonsbo-th-service bench` sensor read, 1000 reads (elevated) | same | n/a | n/a | p50 about 1.2 us, p99 about 1.4 us, max about 11 us (console printed the micro sign garbled; values read as microseconds). |

## Not yet measured (requires hardware/admin)
- Installed service with the real PawnIO sensor and the real HID display, 30 min idle and 8 h soak (only 60 s dry-run done).
- HID write latency (`jonsbo-th-service bench --write`, typed YES).
- GUI open/close cost (`jonsbo_th_config`).
- Suspend/resume and reconnect behaviour over time.

## How to measure
```powershell
# service running (installed or `jonsbo-th-service run`)
.\scripts\measure.ps1 -Name jonsbo-th-service -DurationSec 1800 -Csv idle.csv
# latency (elevated terminal; --write sends 1000 frames after typing YES)
jonsbo-th-service bench
```

## Design notes (not measurements)
- Three threads: SCM/main, engine, IPC. The engine sleeps on `recv_timeout` until its next deadline; the IPC server blocks on overlapped waits.
- The steady-state engine tick performs zero heap allocations (asserted by a counting-allocator unit test).
- Targets: CPU below 0.2 % idle, private memory below 15 MB (20 MB acceptable). Verdict on the real service is pending the measurements above.

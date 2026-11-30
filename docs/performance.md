# Performance

All numbers were measured with `scripts/measure.ps1`. Anything not listed was **not measured**.

## Measured

| Scenario | Whole-machine CPU | Private memory | Notes |
|---|---|---|---|
| `run --mock-temp 55 --dry-run` (release), 60 s, 5 s samples | avg 0.003 %, max 0.016 % | avg 1.59 MB, max 1.61 MB | 136 handles, 5 threads. Mock sensor and printing display: engine, scheduler, config and IPC are real; PawnIO and HID are **not** exercised. |
| `run --dry-run` with the **real PawnIO sensor** (elevated), 60 s | avg 0.000 %, max 0.000 % (below the script's 0.001 % resolution) | avg 1.49 MB, max 1.51 MB | 134 handles, 5 threads. No write reached the device. |
| `bench` sensor read, 1000 reads (elevated) | n/a | n/a | p50 about 1.2 µs, p99 about 1.4 µs, max about 11 µs |

Host: i5-14600K, 20 logical cores, Windows 11.

## Targets

| Metric | Target |
|---|---|
| CPU idle | below 0.2 % |
| Private memory | below 15 MB (20 MB acceptable) |

The verdict for the installed service with real HID writes is pending the measurements below.

## Not yet measured

- Installed service with real sensor and display: 30 min idle and 8 h soak.
- HID write latency (`bench --write`).
- GUI open/close cost.
- Suspend/resume and reconnect behaviour over time.

## How to measure

```powershell
# service running (installed or `jonsbo-th-service run`)
.\scripts\measure.ps1 -Name jonsbo-th-service -DurationSec 1800 -Csv idle.csv

# latency (elevated; --write sends 1000 frames after typing YES)
jonsbo-th-service bench
```

## Design notes

These are not measurements.

- Three service threads: SCM/main, engine, IPC. The engine sleeps on `recv_timeout` until its next deadline; the IPC server blocks on overlapped waits.
- The steady-state engine tick performs zero heap allocations (asserted by a counting-allocator unit test).

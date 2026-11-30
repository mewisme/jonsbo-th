# Architecture

## Crates

| Crate | Binary | Role |
|---|---|---|
| `jonsbo-th-core` | n/a | Protocol encoding, config, source kinds, smoothing. No HID, no Slint, no Windows APIs. |
| `jonsbo-th-engine` | n/a | Library: HID device, sampling engine, sensor backends (PawnIO IntelMSR, CPU usage through `GetSystemTimes`), dry-run and mock factories. Never links Slint. |
| `jonsbo-th` | `jonsbo-th.exe` | The only executable: Slint window, tray, display thread, CLI and sign-in task. |

```mermaid
flowchart TB
    APP[jonsbo-th.exe<br/>window · tray · CLI] --> ENG[jonsbo-th-engine]
    ENG --> CORE[jonsbo-th-core]
    APP --> CORE
    ENG --> PIO[PawnIO driver]
    ENG --> HID[HID display]
```

There is no service, no named pipe and no second process.

## Threads

std only, no async runtime. One process:

| Thread | Job |
|---|---|
| Slint / main | Window and tray; polls the shared status once per second |
| `display` | Owns the engine, HID, PawnIO and every config write. Sleeps on `recv_timeout` until its next deadline, reads the source, smooths, transmits |
| Power callback | Run by the system (`PowerRegisterSuspendResumeNotification`, no window needed); only queues Suspend or Resume for the display thread |
| Sign-in controller | Runs the Task Scheduler COM calls serialized, off the UI thread |

The steady-state engine tick performs zero heap allocations (asserted by a counting-allocator unit test).

Closing the window only hides it. **Quit** in the tray menu stops the timers, the power subscription and the workers, then removes the tray icon. If the tray icon cannot be created the window is shown instead and closing it quits.

## Display sources

What the display shows is a `SourceKind` in the config (`cpu_temp`, `cpu_usage`). Each kind has a unit and presentation limits in `jonsbo-th-core/src/source.rs` and an implementation of the engine's `Source` trait (`jonsbo-th-engine/src/source/`). Engine, config, status and UI are generic over the kind, and changing it in the config swaps the running source at the next launch or settings save.

To add one:

1. a `SourceKind` variant,
2. a `Source` implementation,
3. a match arm in `factory::source_factory`.

## Temperature

PawnIO signed driver with the IntelMSR module, through raw IOCTLs.

```
package temperature = TjMax (MSR 0x1A2 bits 23:16) - readout (MSR 0x1B1 bits 22:16)
```

The app needs administrator rights because the PawnIO device allows only Administrators and SYSTEM. The CPU usage source needs neither PawnIO nor a driver.

## Sleep and resume

The power callback queues Suspend (the engine releases the HID and PawnIO handles) and Resume (it reopens them). Repeated Resume notifications and Reconnect requests while suspended are no-ops. This logic is unit-tested with a fake engine; real sleep/resume on hardware has **not** been tested.

## Single instance

- `Local\JonsboTH.Gui` per session: a second manual launch asks the first to show its window; a second `--minimized` launch does nothing.
- `Global\JonsboTH.Instance` machine-wide (DACL SYSTEM/Administrators), held while the hardware is owned. A second session, a still-running old service or a diagnostic write test conflicts with it.

Fast user switching keeps the first session's app running and owning the display.

## Policy

> [!IMPORTANT]
> No fabricated readings. With no fresh sample (older than 3x the sample interval) the engine stops transmitting. Display values saturate at 99.

See [Security](security.md) for the trust model.

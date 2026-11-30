# Architecture

## Crates

| Crate | Binary | Role |
|---|---|---|
| `jonsbo-th-core` | n/a | Protocol encoding, config, IPC wire types, smoothing. No Slint, no HID, no service code. |
| `jonsbo-th-service` | `jonsbo-th-service.exe` | Windows Service plus CLI. Never links Slint. |
| `jonsbo-th-gui` | `jonsbo-th-gui.exe` | Optional Slint GUI; talks to the service over the named pipe `\\.\pipe\JonsboTH`. |

```mermaid
flowchart TB
    GUI[jonsbo-th-gui] --> CORE[jonsbo-th-core]
    SVC[jonsbo-th-service] --> CORE
    GUI <-.->|named pipe| SVC
    SVC --> PIO[PawnIO driver]
    SVC --> HID[HID display]
```

## Service threads

std only, no async runtime.

| Thread | Job |
|---|---|
| SCM handler | Service control manager events |
| Engine worker | Sleeps on `recv_timeout` until its next deadline, reads the source, smooths, transmits |
| IPC server | One accept thread plus one short-lived thread per connected client |

The steady-state engine tick performs zero heap allocations (asserted by a counting-allocator unit test).

## Display sources

What the display shows is a `SourceKind` in the config (`cpu_temp`, `cpu_usage`). Each kind has a unit and presentation limits in `jonsbo-th-core/src/source.rs` and an implementation of the service's `Source` trait (`jonsbo-th-service/src/source/`). Engine, config, IPC status and GUI are generic over the kind, and changing it in the config swaps the running source without a restart.

To add one:

1. a `SourceKind` variant,
2. a `Source` implementation,
3. a match arm in `run::source_factory`.

## Temperature

PawnIO signed driver with the IntelMSR module, through raw IOCTLs.

```
package temperature = TjMax (MSR 0x1A2 bits 23:16) - readout (MSR 0x1B1 bits 22:16)
```

The service runs as LocalSystem because the PawnIO device allows only Administrators and SYSTEM.

## Policy

> [!IMPORTANT]
> No fabricated readings. With no fresh sample (older than 3x the sample interval) the service stops transmitting. Display values saturate at 99.

No privileged operations exist over IPC. `jonsbo-th-gui.exe` relaunches itself elevated through UAC when started without admin rights, and starts, stops and reconfigures the service through `jonsbo-th-service.exe`. See [Security](security.md).

# TH-series HID report format

> [!NOTE]
> Facts come from public third-party documentation. Items marked **unverified** have not been tested by this project on hardware.

## Device

| Field | Value |
|---|---|
| VID | `0x5131` |
| PID (supported) | `0x2007` (reference firmware) |
| PIDs not supported | `0x2009` (Ocypus), `0x200A` (Ruituo) |
| HID usage page / usage | `0xFF00` / `0x01` |
| Report ID | none |
| Output report | 64 bytes (Windows buffer: 65 bytes, byte 0 = `0x00` report-ID prefix) |
| Input report | 64 bytes declared, never read |
| Feature reports | none; this project never sends any |

TH-240 and TH-360 share VID/PID and cannot be told apart over USB (product string `FBB`). The project reports "Jonsbo TH-240/TH-360". TH-240 compatibility is **unverified**.

## Payload (64 bytes)

| Offset | Meaning |
|---|---|
| `0..=2` | header `00 01 02` |
| `3` | temperature, integer part (display shows two digits; max 99) |
| `4` | hundredths (always 0 here: sensor resolution is 1 °C) |
| `5` | unit, `0` = °C |
| `15` | copy of unit |
| others | irrelevant, zero |

Values are rounded half-up and saturate at 99. A NaN or negative reading is never sent.

> [!NOTE]
> The `cpu_usage` source sends the same report: the percentage goes in the integer byte and the unit byte stays `0`. How the display labels it is **not hardware-verified**.

## Cadence

No handshake, ACK or checksum. The official app resends every **200 ms**.

| Interval | Result on a TH-360 |
|---|---|
| 500 ms | flickers (alternates full-bright and normal) |
| 300 ms | flickers |
| 200 ms | stable |
| 250 ms | **untested** |

Behaviour when writes stop is **unverified**.

## Sources

- jonsbolite `PROTOCOL.md` (license not checked; no code used).
- htkhiem/jonsbo-th-linux README (GPL-3.0; no code used).

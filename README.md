# aquarea-geisha

[![CI](https://github.com/wouterharinghuizen/aquarea-geisha/actions/workflows/ci.yml/badge.svg)](https://github.com/wouterharinghuizen/aquarea-geisha/actions/workflows/ci.yml)
![no_std](https://img.shields.io/badge/no__std-yes-success)
![MSRV](https://img.shields.io/badge/MSRV-1.81-blue)
[![License: MIT](https://img.shields.io/badge/license-MIT-green)](LICENSE)

A **`no_std`, allocation-free Rust codec** for the wired wall controller of the Panasonic Aquarea
**WH-MDC05F3E5** heat pump (F series monobloc, also called "Geisha"), plus an `aquarea` command line tool
to decode captures, build messages and draw the line signal.

This is the Rust companion to
[panasonic-aquarea-wh-mdc05f3e5-esp32](https://github.com/wouterharinghuizen/panasonic-aquarea-wh-mdc05f3e5-esp32),
where the protocol was worked out with an ESP32 and a spare controller on a bench.

> [!WARNING]
> The protocol was tested with a **spare controller on a bench, not on a real heat pump**.
> The controller bus of the heat pump is pulled up to 12 V and its isolation from mains is unknown.
> Read the safety section of the ESP32 project before connecting anything.

## Features

- **Every layer of the protocol**, from the wire up:
  - 960 baud, 8E1, LSB first, **inverted** line coding (`line`): an encoder and an oversampling decoder
    that samples every bit in its middle, for ADC or GPIO input
  - 4-byte frames with header, register, value and checksum (`frame`)
  - a **re-synchronising stream decoder** that recovers from junk and half frames (`decoder`)
  - a typed register map with mode bits and the heating curve shift (`register`, `mode`)
- **Honest register map:** every register says whether it was *checked* on the bench or only *reported*
  by other projects.
- **Heat pump simulator** (`sim`) that answers the controller like the bench simulator did, so the controller
  does not show H76.
- `#![no_std]`, `#![forbid(unsafe_code)]`, no allocations and no dependencies, so it fits on an ESP32 or any
  other microcontroller. The CLI is behind the default `cli` feature.
- Tested against **every frame documented in the bench notes**, all 256 byte values through the line codec
  at several oversampling rates, and resynchronisation edge cases.

## Command line

```console
$ cargo install --git https://github.com/wouterharinghuizen/aquarea-geisha
$ aquarea decode AA 8A FB 2F 55 03 A5 FD
AA 8A FB 2F  controller → pump  138 curve_shift          -5                   checked
55 03 A5 FD  pump → controller    3 greeting             165 (0xA5)           checked
2 frame(s)

$ aquarea encode curve-shift +2
AA 8A 02 36
AA 8A 02 36  controller → pump  138 curve_shift          +2                   checked

$ aquarea encode mode --on --heat --quiet
AA 90 43 7D
AA 90 43 7D  controller → pump  144 mode                 on, heat, quiet      checked

$ aquarea encode curve-shift 7
error: 7 is out of range for curve_shift (0x8A)
```

Decode a capture. Timestamps and other text are skipped, and the decoder re-synchronises on bad bytes:

```console
$ aquarea log capture.txt --settings-only
AA 03 A5 52  controller → pump    3 greeting             165 (0xA5)           checked
AA 8A FB 2F  controller → pump  138 curve_shift          -5                   checked
55 8A FB DA  pump → controller  138 curve_shift          -5                   checked
```

See what actually goes over the wire:

```console
$ aquarea wave AA
960 baud, 8E1, LSB first, inverted (idle low). 1 bit = 1041.7 µs, 4-byte frame ≈ 45.8 ms
S = start bit, 0-7 = data bits, P = even parity, E = stop bit

AA  ▔▔▔▔▔▔   ▔▔▔   ▔▔▔   ▔▔▔   ▔▔▔
          ▁▁▁   ▁▁▁   ▁▁▁   ▁▁▁   ▁▁▁
     S  0  1  2  3  4  5  6  7  P  E
```

`aquarea registers` prints the full register map.

## Library

```rust
use aquarea_geisha::{commands, Frame, Register, StreamDecoder, Value};

// Build the message that shifts the heating curve by -5.
let frame = commands::curve_shift(-5)?;
assert_eq!(frame.to_bytes(), [0xAA, 0x8A, 0xFB, 0x2F]);

// Decode frames from a UART byte stream, whatever byte it starts on.
let mut decoder = StreamDecoder::new();
for byte in uart_bytes {
    if let Some(frame) = decoder.push(byte) {
        if frame.register() == Register::OutdoorTemp {
            if let Value::Celsius(t) = frame.decoded() {
                println!("outside: {t} °C");
            }
        }
    }
}
```

On a microcontroller without a hardware UART that can invert, feed sampled line levels into
`line::LineDecoder` and its bytes into `StreamDecoder`:

```mermaid
flowchart LR
    A[ADC / GPIO samples] -->|"bool per sample"| B[line::LineDecoder]
    B -->|"u8"| C[StreamDecoder]
    C -->|Frame| D[Register + Value]
    C -->|Frame| E[sim::HeatPumpSim]
    E -->|reply Frame| F[line::modulate]
    F -->|levels| G[GPIO out]
```

The [`bench_handshake`](examples/bench_handshake.rs) example runs the whole startup conversation of the
controller through this chain: 52 frames and 2.8 s of bus time.

```console
$ cargo run --example bench_handshake
controller   heat pump    register
AA 03 A5 52  55 03 A5 FD  greeting (0x03) = 165 (0xA5)
...
AA 90 43 7D  55 90 43 28  mode (0x90) = on, heat, quiet
AA 8A 02 36  55 8A 02 E1  curve_shift (0x8A) = +2
```

## Protocol in one table

| Byte | Controller → heat pump | Heat pump → controller |
|---|---|---|
| 1 | `AA` | `55` |
| 2 | register | register |
| 3 | value (`00` for a poll) | value |
| 4 | `(byte1 + byte2 + byte3) & 0xFF` | same |

Negative values use two's complement (`-5` is `FB`). Register 138 is the **heating curve shift, -5 to +5**.
Register 144 holds the mode bits: 0 on, 1 heat, 2 cool, 4 hot water tank, 6 QUIET. The full background,
including which registers were checked and how, is in the
[ESP32 project](https://github.com/wouterharinghuizen/panasonic-aquarea-wh-mdc05f3e5-esp32#protocol).

## Development

```console
cargo test                       # unit, integration and doc tests
cargo clippy --all-targets -- -D warnings
cargo build --lib --no-default-features --target thumbv7em-none-eabihf   # prove no_std
```

## Credits

The register map builds on [slqa/aquarea_esphome](https://github.com/slqa/aquarea_esphome),
[v-s-c-o-p-e/geisha_aquarea_panasonic_arduino_esp8266_proxy](https://github.com/v-s-c-o-p-e/geisha_aquarea_panasonic_arduino_esp8266_proxy),
[MuenchowT/Arduino-GeishaBridge](https://github.com/MuenchowT/Arduino-GeishaBridge) and the
[FHEM forum](https://forum.fhem.de/index.php?topic=80916.0).

This is not a Panasonic project. Panasonic and Aquarea are trademarks of their owner.

## License

[MIT](LICENSE)

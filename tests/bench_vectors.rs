//! Every frame documented in the bench notes must parse, decode and re-encode exactly.

use aquarea_geisha::{commands, Direction, Frame, Mode, Register, StreamDecoder, Value};

struct Vector {
    bytes: [u8; 4],
    direction: Direction,
    register: Register,
    value: Value,
}

const fn v(bytes: [u8; 4], direction: Direction, register: Register, value: Value) -> Vector {
    Vector {
        bytes,
        direction,
        register,
        value,
    }
}

use Direction::{ControllerToPump as C, PumpToController as P};

const VECTORS: &[Vector] = &[
    v(
        [0xAA, 0x03, 0xA5, 0x52],
        C,
        Register::Greeting,
        Value::Raw(0xA5),
    ),
    v(
        [0x55, 0x03, 0xA5, 0xFD],
        P,
        Register::Greeting,
        Value::Raw(0xA5),
    ),
    v(
        [0xAA, 0x90, 0x43, 0x7D],
        C,
        Register::RequestedMode,
        Value::Mode(Mode::from_bits(0x43)),
    ),
    v(
        [0xAA, 0x90, 0x42, 0x7C],
        C,
        Register::RequestedMode,
        Value::Mode(Mode::from_bits(0x42)),
    ),
    v(
        [0xAA, 0x90, 0x02, 0x3C],
        C,
        Register::RequestedMode,
        Value::Mode(Mode::from_bits(0x02)),
    ),
    v(
        [0xAA, 0x84, 0x2E, 0x5C],
        C,
        Register::WaterLo,
        Value::Celsius(46),
    ),
    v(
        [0xAA, 0x8A, 0xFB, 0x2F],
        C,
        Register::CurveShift,
        Value::CurveShift(-5),
    ),
    v(
        [0xAA, 0x8A, 0x00, 0x34],
        C,
        Register::CurveShift,
        Value::CurveShift(0),
    ),
    v(
        [0xAA, 0x8A, 0x05, 0x39],
        C,
        Register::CurveShift,
        Value::CurveShift(5),
    ),
];

#[test]
fn documented_frames() {
    for vec in VECTORS {
        let f = Frame::parse(&vec.bytes).unwrap_or_else(|e| panic!("{:02X?}: {e}", vec.bytes));
        assert_eq!(f.direction(), vec.direction);
        assert_eq!(f.register(), vec.register);
        assert_eq!(f.decoded(), vec.value);
        assert_eq!(f.to_bytes(), vec.bytes);
        assert_eq!(Value::decode(vec.register, vec.value.to_raw()), vec.value);
    }
}

#[test]
fn greeting_without_reply_repeats() {
    // Without an answer the controller repeats `AA 03 A5 52` about every 204 ms.
    let capture = "AA 03 A5 52\nAA 03 A5 52\nAA 03 A5 52\n";
    let bytes: Vec<u8> = capture
        .split_whitespace()
        .map(|t| u8::from_str_radix(t, 16).unwrap())
        .collect();
    let mut dec = StreamDecoder::new();
    let mut n = 0;
    dec.extend(&bytes, |f| {
        assert_eq!(f, commands::GREETING);
        n += 1;
    });
    assert_eq!(n, 3);
}

#[test]
fn single_bit_misreads_are_rejected() {
    // A weak pull-up made `AA 03 A5 52` read as `FF E0 BF FF`; that must never decode.
    let mut dec = StreamDecoder::new();
    assert!([0xFF, 0xE0, 0xBF, 0xFF]
        .iter()
        .all(|&b| dec.push(b).is_none()));
}

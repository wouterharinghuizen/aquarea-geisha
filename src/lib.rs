//! # aquarea-geisha
//!
//! A `no_std`, allocation-free codec for the wired wall controller protocol of the
//! Panasonic Aquarea **WH-MDC05F3E5** (F series monobloc, also called "Geisha").
//!
//! The protocol was worked out on a bench with a spare controller and an ESP32, see
//! [panasonic-aquarea-wh-mdc05f3e5-esp32](https://github.com/wouterharinghuizen/panasonic-aquarea-wh-mdc05f3e5-esp32).
//! It has **not** been verified against a real heat pump.
//!
//! The crate has four layers, from the wire up:
//!
//! | Module | What it does |
//! |---|---|
//! | [`line`] | 960 baud, 8E1, LSB first, **inverted** line coding (idle low) |
//! | [`frame`] | 4-byte frames: header (`AA`/`55`), register, value, checksum |
//! | [`decoder`] | Re-synchronising byte stream decoder |
//! | [`register`] / [`mode`] | Register map and typed values, e.g. the curve shift and mode bits |
//!
//! ```
//! use aquarea_geisha::{commands, Frame, Register, Value};
//!
//! // Build the message the controller sends to shift the heating curve by -5.
//! let frame = commands::curve_shift(-5).unwrap();
//! assert_eq!(frame.to_bytes(), [0xAA, 0x8A, 0xFB, 0x2F]);
//!
//! // And decode it again.
//! let parsed = Frame::parse(&[0xAA, 0x8A, 0xFB, 0x2F]).unwrap();
//! assert_eq!(parsed.register(), Register::CurveShift);
//! assert_eq!(parsed.decoded(), Value::CurveShift(-5));
//! ```
#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod commands;
pub mod decoder;
pub mod frame;
pub mod line;
pub mod mode;
pub mod register;
pub mod sim;

pub use decoder::StreamDecoder;
pub use frame::{Direction, Frame, FrameError};
pub use mode::Mode;
pub use register::{Confidence, Register, Value};

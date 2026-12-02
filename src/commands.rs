//! Ready-made controller messages.
//!
//! These build the frames the **wall controller** sends. They were observed on the
//! bench, but never sent to a real heat pump. Use at your own risk.

use core::fmt;

use crate::frame::Frame;
use crate::mode::Mode;
use crate::register::{Register, Value, CURVE_SHIFT_RANGE};

/// A value was outside the range the controller accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutOfRange {
    /// The register the value was meant for.
    pub register: Register,
    /// The rejected value.
    pub value: i16,
}

impl fmt::Display for OutOfRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} is out of range for {}", self.value, self.register)
    }
}

impl core::error::Error for OutOfRange {}

/// The startup greeting the controller repeats until it gets an answer: `AA 03 A5 52`.
pub const GREETING: Frame = Frame::from_controller(3, 0xA5);

/// Shift the heating curve, -5 to +5 (register 138).
///
/// ```
/// let f = aquarea_geisha::commands::curve_shift(5).unwrap();
/// assert_eq!(f.to_string(), "AA 8A 05 39");
/// ```
pub fn curve_shift(shift: i8) -> Result<Frame, OutOfRange> {
    if !CURVE_SHIFT_RANGE.contains(&shift) {
        return Err(OutOfRange {
            register: Register::CurveShift,
            value: shift.into(),
        });
    }
    Ok(Frame::from_controller(
        Register::CurveShift.address(),
        shift as u8,
    ))
}

/// Set the requested mode (register 144).
///
/// ```
/// use aquarea_geisha::{commands, Mode};
/// let mode = Mode::default().with_on(true).with_heat(true).with_quiet(true);
/// assert_eq!(commands::set_mode(mode).to_string(), "AA 90 43 7D");
/// ```
pub const fn set_mode(mode: Mode) -> Frame {
    Frame::from_controller(Register::RequestedMode.address(), mode.bits())
}

/// Set a temperature setting (registers 130-137), in °C.
///
/// ```
/// use aquarea_geisha::{commands, Register};
/// let f = commands::set_temperature(Register::WaterLo, 46).unwrap();
/// assert_eq!(f.to_string(), "AA 84 2E 5C");
/// ```
pub fn set_temperature(register: Register, celsius: i8) -> Result<Frame, OutOfRange> {
    let value = Value::Celsius(celsius);
    let is_temperature_setting =
        register.is_setting() && matches!(register.kind(), crate::register::Kind::Temperature);
    if !is_temperature_setting || !value.is_plausible() {
        return Err(OutOfRange {
            register,
            value: celsius.into(),
        });
    }
    Ok(Frame::from_controller(register.address(), value.to_raw()))
}

/// Poll a status register (the controller sends value `00`).
pub const fn poll(register: Register) -> Frame {
    Frame::from_controller(register.address(), 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_shift_vectors() {
        assert_eq!(
            curve_shift(-5).unwrap().to_bytes(),
            [0xAA, 0x8A, 0xFB, 0x2F]
        );
        assert_eq!(curve_shift(0).unwrap().to_bytes(), [0xAA, 0x8A, 0x00, 0x34]);
        assert_eq!(curve_shift(5).unwrap().to_bytes(), [0xAA, 0x8A, 0x05, 0x39]);
        assert!(curve_shift(6).is_err());
        assert!(curve_shift(-6).is_err());
    }

    #[test]
    fn greeting() {
        assert_eq!(GREETING.to_bytes(), [0xAA, 0x03, 0xA5, 0x52]);
    }

    #[test]
    fn temperature_only_for_settings() {
        assert!(set_temperature(Register::OutdoorTemp, 10).is_err());
        assert!(set_temperature(Register::CurveShift, 1).is_err());
        assert!(set_temperature(Register::OutdoorLo, -8).is_ok());
    }
}

//! 4-byte protocol frames.
//!
//! | Byte | Controller → heat pump | Heat pump → controller |
//! |---|---|---|
//! | 1 | `AA` | `55` |
//! | 2 | register | register |
//! | 3 | value (often `00` for a request) | value |
//! | 4 | low 8 bits of byte 1 + byte 2 + byte 3 | same |

use core::fmt;

use crate::register::{Register, Value};

/// Length of every frame on the wire.
pub const FRAME_LEN: usize = 4;

/// Header byte of a frame sent by the wall controller.
pub const CONTROLLER_HEADER: u8 = 0xAA;
/// Header byte of a frame sent by the heat pump.
pub const PUMP_HEADER: u8 = 0x55;

/// Who sent a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Wall controller to heat pump, header `AA`.
    ControllerToPump,
    /// Heat pump to wall controller, header `55`.
    PumpToController,
}

impl Direction {
    /// The header byte that starts a frame in this direction.
    pub const fn header(self) -> u8 {
        match self {
            Direction::ControllerToPump => CONTROLLER_HEADER,
            Direction::PumpToController => PUMP_HEADER,
        }
    }

    /// Recognise a header byte.
    pub const fn from_header(byte: u8) -> Option<Self> {
        match byte {
            CONTROLLER_HEADER => Some(Direction::ControllerToPump),
            PUMP_HEADER => Some(Direction::PumpToController),
            _ => None,
        }
    }

    /// The opposite direction, used for replies.
    pub const fn reverse(self) -> Self {
        match self {
            Direction::ControllerToPump => Direction::PumpToController,
            Direction::PumpToController => Direction::ControllerToPump,
        }
    }
}

impl fmt::Display for Direction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Direction::ControllerToPump => "controller → pump",
            Direction::PumpToController => "pump → controller",
        })
    }
}

/// Why a byte sequence is not a valid frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    /// Frames are always exactly [`FRAME_LEN`] bytes.
    Length {
        /// Number of bytes that was given.
        found: usize,
    },
    /// The first byte is neither `AA` nor `55`.
    Header(u8),
    /// The checksum byte does not match the sum of the first three bytes.
    Checksum {
        /// The checksum computed from the first three bytes.
        expected: u8,
        /// The checksum byte that was received.
        found: u8,
    },
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FrameError::Length { found } => {
                write!(f, "a frame is {FRAME_LEN} bytes, got {found}")
            }
            FrameError::Header(b) => write!(f, "unknown header byte {b:02X}, expected AA or 55"),
            FrameError::Checksum { expected, found } => {
                write!(
                    f,
                    "checksum mismatch: expected {expected:02X}, got {found:02X}"
                )
            }
        }
    }
}

impl core::error::Error for FrameError {}

/// One message on the bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Frame {
    direction: Direction,
    register: u8,
    value: u8,
}

impl Frame {
    /// Create a frame. The checksum is computed when the frame is serialised.
    pub const fn new(direction: Direction, register: u8, value: u8) -> Self {
        Frame {
            direction,
            register,
            value,
        }
    }

    /// A frame sent by the wall controller (`AA ..`).
    pub const fn from_controller(register: u8, value: u8) -> Self {
        Frame::new(Direction::ControllerToPump, register, value)
    }

    /// A frame sent by the heat pump (`55 ..`).
    pub const fn from_pump(register: u8, value: u8) -> Self {
        Frame::new(Direction::PumpToController, register, value)
    }

    /// Who sent the frame.
    pub const fn direction(&self) -> Direction {
        self.direction
    }

    /// The raw register address.
    pub const fn address(&self) -> u8 {
        self.register
    }

    /// The register, with its meaning if known.
    pub const fn register(&self) -> Register {
        Register::from_address(self.register)
    }

    /// The raw value byte.
    pub const fn value(&self) -> u8 {
        self.value
    }

    /// The value byte interpreted as 8-bit two's complement (`FB` is -5).
    pub const fn signed_value(&self) -> i8 {
        self.value as i8
    }

    /// The value decoded according to the register it belongs to.
    pub fn decoded(&self) -> Value {
        Value::decode(self.register(), self.value)
    }

    /// The checksum byte: the low 8 bits of the sum of the first three bytes.
    pub const fn checksum(&self) -> u8 {
        checksum(self.direction.header(), self.register, self.value)
    }

    /// Serialise to the 4 bytes that go on the wire.
    pub const fn to_bytes(&self) -> [u8; FRAME_LEN] {
        [
            self.direction.header(),
            self.register,
            self.value,
            self.checksum(),
        ]
    }

    /// A frame in the opposite direction for the same register.
    pub const fn reply(&self, value: u8) -> Self {
        Frame::new(self.direction.reverse(), self.register, value)
    }

    /// Parse exactly [`FRAME_LEN`] bytes.
    pub fn parse(bytes: &[u8]) -> Result<Self, FrameError> {
        let [header, register, value, sum] = *bytes else {
            return Err(FrameError::Length { found: bytes.len() });
        };
        let direction = Direction::from_header(header).ok_or(FrameError::Header(header))?;
        let expected = checksum(header, register, value);
        if expected != sum {
            return Err(FrameError::Checksum {
                expected,
                found: sum,
            });
        }
        Ok(Frame {
            direction,
            register,
            value,
        })
    }
}

impl TryFrom<[u8; FRAME_LEN]> for Frame {
    type Error = FrameError;

    fn try_from(bytes: [u8; FRAME_LEN]) -> Result<Self, Self::Error> {
        Frame::parse(&bytes)
    }
}

impl From<Frame> for [u8; FRAME_LEN] {
    fn from(frame: Frame) -> Self {
        frame.to_bytes()
    }
}

impl fmt::Display for Frame {
    /// Formats as space separated hex, e.g. `AA 8A FB 2F`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c, d] = self.to_bytes();
        write!(f, "{a:02X} {b:02X} {c:02X} {d:02X}")
    }
}

/// Low 8 bits of `header + register + value`.
pub const fn checksum(header: u8, register: u8, value: u8) -> u8 {
    header.wrapping_add(register).wrapping_add(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_wraps() {
        assert_eq!(checksum(0xAA, 0x8A, 0xFB), 0x2F);
        assert_eq!(checksum(0x55, 0x03, 0xA5), 0xFD);
    }

    #[test]
    fn rejects_wrong_length() {
        assert_eq!(
            Frame::parse(&[0xAA, 0x03]),
            Err(FrameError::Length { found: 2 })
        );
    }

    #[test]
    fn rejects_bad_header_and_checksum() {
        assert_eq!(
            Frame::parse(&[0x12, 0, 0, 0x12]),
            Err(FrameError::Header(0x12))
        );
        assert_eq!(
            Frame::parse(&[0xAA, 0x03, 0xA5, 0x53]),
            Err(FrameError::Checksum {
                expected: 0x52,
                found: 0x53
            })
        );
    }

    #[test]
    fn reply_reverses_direction() {
        let greeting = Frame::from_controller(0x03, 0xA5);
        assert_eq!(greeting.reply(0xA5).to_bytes(), [0x55, 0x03, 0xA5, 0xFD]);
    }

    #[test]
    fn every_frame_round_trips() {
        for dir in [Direction::ControllerToPump, Direction::PumpToController] {
            for reg in 0..=u8::MAX {
                for val in [0u8, 1, 0x7F, 0x80, 0xFB, 0xFF] {
                    let f = Frame::new(dir, reg, val);
                    assert_eq!(Frame::parse(&f.to_bytes()), Ok(f));
                }
            }
        }
    }
}

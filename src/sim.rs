//! A heat pump simulator for bench tests.
//!
//! Without replies, the controller keeps repeating its greeting and eventually shows
//! H76 (communication error). [`HeatPumpSim`] answers like the MicroPython simulator
//! used on the bench:
//!
//! - the greeting (register 3) is echoed back,
//! - status registers (< 128) return a stored value, or echo the request,
//! - settings (>= 128) are acknowledged by echoing them,
//! - a mode change (144) is reported back in the status register 27.
//!
//! A real heat pump may answer differently.

use crate::frame::{Direction, Frame};
use crate::register::Register;

/// A minimal, allocation-free heat pump.
#[derive(Debug, Clone)]
pub struct HeatPumpSim {
    status: [Option<u8>; 128],
    settings: [Option<u8>; 128],
    polling: bool,
}

impl Default for HeatPumpSim {
    fn default() -> Self {
        Self::new()
    }
}

impl HeatPumpSim {
    /// A heat pump with no stored values.
    pub const fn new() -> Self {
        HeatPumpSim {
            status: [None; 128],
            settings: [None; 128],
            polling: false,
        }
    }

    /// The bench example values: 8 °C outside, 37 °C outlet water, no errors.
    pub fn with_example_values() -> Self {
        let mut sim = Self::new();
        for (reg, val) in [
            (Register::Defrost, 0),
            (Register::OutdoorTemp, 8),
            (Register::OutletWaterTemp, 37),
            (Register::CurrentError, 0),
            (Register::InletWaterTemp, 33),
            (Register::TankTemp, 39),
            (Register::CompressorFrequency, 0),
            (Register::LastError, 0),
            (Register::Status, 0),
        ] {
            sim.set_status(reg, val);
        }
        sim
    }

    /// Store the value returned for a status register.
    ///
    /// # Panics
    /// If `register` is a setting (address >= 128).
    pub fn set_status(&mut self, register: Register, value: u8) {
        assert!(
            !register.is_setting(),
            "{register} is not a status register"
        );
        self.status[register.address() as usize] = Some(value);
    }

    /// The last value the controller sent for a setting, if any.
    pub fn setting(&self, register: Register) -> Option<u8> {
        let a = register.address();
        if a < 128 {
            None
        } else {
            self.settings[(a - 128) as usize]
        }
    }

    /// The value currently stored for a status register.
    pub fn status(&self, register: Register) -> Option<u8> {
        let a = register.address();
        if a < 128 {
            self.status[a as usize]
        } else {
            None
        }
    }

    /// Whether the controller has moved from its startup phase to polling.
    pub const fn is_polling(&self) -> bool {
        self.polling
    }

    /// Answer one controller frame. Frames from the pump side are ignored.
    pub fn handle(&mut self, frame: Frame) -> Option<Frame> {
        if frame.direction() != Direction::ControllerToPump {
            return None;
        }
        let reg = frame.address();
        let value = frame.value();
        let answer = match reg {
            3 => {
                self.polling = false;
                value
            }
            0..=127 => {
                self.polling = true;
                self.status[reg as usize].unwrap_or(value)
            }
            _ => {
                self.settings[(reg - 128) as usize] = Some(value);
                if reg == Register::RequestedMode.address() && self.polling {
                    self.status[Register::Status.address() as usize] = Some(value);
                }
                value
            }
        };
        Some(frame.reply(answer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands;

    #[test]
    fn answers_greeting() {
        let mut sim = HeatPumpSim::new();
        let r = sim.handle(commands::GREETING).unwrap();
        assert_eq!(r.to_bytes(), [0x55, 0x03, 0xA5, 0xFD]);
    }

    #[test]
    fn returns_status_and_tracks_settings() {
        let mut sim = HeatPumpSim::with_example_values();
        let r = sim
            .handle(commands::poll(Register::OutletWaterTemp))
            .unwrap();
        assert_eq!(r.value(), 37);
        assert!(sim.is_polling());

        sim.handle(commands::curve_shift(-3).unwrap());
        assert_eq!(sim.setting(Register::CurveShift), Some((-3i8) as u8));

        sim.handle(Frame::from_controller(144, 0x43));
        assert_eq!(sim.status(Register::Status), Some(0x43));
    }

    #[test]
    fn ignores_pump_frames() {
        let mut sim = HeatPumpSim::new();
        assert!(sim.handle(Frame::from_pump(3, 0xA5)).is_none());
    }
}

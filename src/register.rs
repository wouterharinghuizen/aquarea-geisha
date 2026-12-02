//! The register map and typed values.
//!
//! Registers below 128 are **status** values that the controller polls from the heat
//! pump. Registers from 128 are **settings** that the controller sends.
//!
//! Every register carries a [`Confidence`]: whether its meaning was checked on the
//! bench (on the controller's screen or buttons) or comes from other projects.

use core::fmt;

use crate::mode::Mode;

/// How sure we are about the meaning of a register.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Confidence {
    /// Checked on the bench with a spare controller, using its screen or buttons.
    Checked,
    /// Taken from other projects; not fully checked by us.
    Reported,
    /// No known meaning.
    Unknown,
}

impl fmt::Display for Confidence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Confidence::Checked => "checked",
            Confidence::Reported => "reported",
            Confidence::Unknown => "unknown",
        })
    }
}

/// How the value byte of a register should be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Signed degrees Celsius.
    Temperature,
    /// Heating curve shift, -5 to +5.
    CurveShift,
    /// The [`Mode`] bit field.
    Mode,
    /// 0 is false, anything else is true.
    Flag,
    /// Compressor frequency in Hz.
    Frequency,
    /// One byte of a 16-bit little-endian value.
    WordByte,
    /// Anything else.
    Raw,
}

macro_rules! registers {
    ($(
        $(#[$doc:meta])*
        $variant:ident = $addr:literal, $name:literal, $kind:ident, $conf:ident, $desc:literal;
    )*) => {
        /// A protocol register.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Register {
            $( $(#[$doc])* $variant, )*
            /// A register without a known meaning.
            Other(u8),
        }

        impl Register {
            /// Every register with a known meaning, in address order.
            pub const KNOWN: &'static [Register] = &[$(Register::$variant),*];

            /// Look up a register by address.
            pub const fn from_address(address: u8) -> Self {
                match address {
                    $( $addr => Register::$variant, )*
                    other => Register::Other(other),
                }
            }

            /// The register address.
            pub const fn address(self) -> u8 {
                match self {
                    $( Register::$variant => $addr, )*
                    Register::Other(a) => a,
                }
            }

            /// A short snake_case name, e.g. `curve_shift`.
            pub const fn name(self) -> &'static str {
                match self {
                    $( Register::$variant => $name, )*
                    Register::Other(_) => "unknown",
                }
            }

            /// A one-line description.
            pub const fn description(self) -> &'static str {
                match self {
                    $( Register::$variant => $desc, )*
                    Register::Other(_) => "No known meaning",
                }
            }

            /// How the value byte should be read.
            pub const fn kind(self) -> Kind {
                match self {
                    $( Register::$variant => Kind::$kind, )*
                    Register::Other(_) => Kind::Raw,
                }
            }

            /// Whether the meaning was checked on the bench.
            pub const fn confidence(self) -> Confidence {
                match self {
                    $( Register::$variant => Confidence::$conf, )*
                    Register::Other(_) => Confidence::Unknown,
                }
            }
        }
    };
}

registers! {
    /// Startup greeting, `AA 03 A5 52`.
    Greeting = 3, "greeting", Raw, Checked, "Startup greeting";
    /// The heat pump is defrosting.
    Defrost = 17, "defrost", Flag, Reported, "Defrosting";
    /// Outdoor temperature.
    OutdoorTemp = 18, "outdoor_temp", Temperature, Checked, "Outdoor temperature";
    /// Outlet water temperature.
    OutletWaterTemp = 19, "outlet_water_temp", Temperature, Checked, "Outlet water temperature";
    /// Current error code.
    CurrentError = 20, "current_error", Raw, Reported, "Current error";
    /// Inlet water temperature.
    InletWaterTemp = 21, "inlet_water_temp", Temperature, Reported, "Inlet water temperature";
    /// Hot water tank temperature.
    TankTemp = 22, "tank_temp", Temperature, Reported, "Hot water tank temperature";
    /// Compressor frequency.
    CompressorFrequency = 23, "compressor_hz", Frequency, Reported, "Compressor frequency";
    /// Last error code.
    LastError = 24, "last_error", Raw, Reported, "Last error";
    /// Current status; assumed to mirror register 144.
    Status = 27, "status", Mode, Reported, "Current status (assumed to mirror register 144)";
    /// Heating power, low byte.
    HeatingPowerLo = 29, "heating_power_lo", WordByte, Reported, "Heating power, low byte";
    /// Heating power, high byte.
    HeatingPowerHi = 30, "heating_power_hi", WordByte, Reported, "Heating power, high byte";
    /// Cooling power, low byte.
    CoolingPowerLo = 31, "cooling_power_lo", WordByte, Reported, "Cooling power, low byte";
    /// Cooling power, high byte.
    CoolingPowerHi = 32, "cooling_power_hi", WordByte, Reported, "Cooling power, high byte";
    /// Hot water power, low byte.
    TankPowerLo = 33, "tank_power_lo", WordByte, Reported, "Hot water power, low byte";
    /// Hot water power, high byte.
    TankPowerHi = 34, "tank_power_hi", WordByte, Reported, "Hot water power, high byte";
    /// Water pump speed.
    PumpSpeed = 35, "pump_speed", Raw, Reported, "Pump speed";
    /// Low outdoor temperature point of the heating curve (`out Lo`).
    OutdoorLo = 130, "outdoor_lo", Temperature, Checked, "Heating curve: low outdoor temperature (out Lo)";
    /// High outdoor temperature point of the heating curve (`out Hi`).
    OutdoorHi = 131, "outdoor_hi", Temperature, Reported, "Heating curve: high outdoor temperature (out Hi)";
    /// Water temperature in cold weather (`H2O Lo`).
    WaterLo = 132, "water_lo", Temperature, Checked, "Heating curve: water temperature in cold weather (H2O Lo)";
    /// Water temperature in milder weather (`H2O Hi`).
    WaterHi = 133, "water_hi", Temperature, Reported, "Heating curve: water temperature in mild weather (H2O Hi)";
    /// Heating turns off above this outdoor temperature.
    HeatingOffAbove = 134, "heating_off_above", Temperature, Reported, "Heating turns off above this outdoor temperature";
    /// The backup heater turns on below this outdoor temperature.
    BackupHeaterBelow = 135, "backup_heater_below", Temperature, Reported, "Backup heater turns on at this outdoor temperature";
    /// Cooling temperature setting.
    CoolingSetpoint = 136, "cooling_setpoint", Temperature, Reported, "Cooling temperature setting";
    /// Hot water tank temperature setting.
    TankSetpoint = 137, "tank_setpoint", Temperature, Reported, "Hot water tank temperature setting";
    /// Heating curve shift, -5 to +5.
    CurveShift = 138, "curve_shift", CurveShift, Checked, "Heating curve shift, -5 to +5";
    /// Requested operating mode, see [`Mode`].
    RequestedMode = 144, "mode", Mode, Checked, "Requested mode (on, heat, cool, tank, QUIET)";
}

impl Register {
    /// Settings (address 128 and up) are sent by the controller; status registers are polled.
    pub const fn is_setting(self) -> bool {
        self.address() >= 128
    }
}

impl fmt::Display for Register {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({:#04X})", self.name(), self.address())
    }
}

/// The highest and lowest valid heating curve shift.
pub const CURVE_SHIFT_RANGE: core::ops::RangeInclusive<i8> = -5..=5;

/// A decoded register value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Value {
    /// Degrees Celsius.
    Celsius(i8),
    /// Heating curve shift. Values outside -5..=5 are kept but flagged by [`Value::is_plausible`].
    CurveShift(i8),
    /// Operating mode bits.
    Mode(Mode),
    /// A boolean flag.
    Flag(bool),
    /// Frequency in Hz.
    Hertz(u8),
    /// A raw byte.
    Raw(u8),
}

impl Value {
    /// Decode a value byte for a register.
    pub const fn decode(register: Register, raw: u8) -> Self {
        match register.kind() {
            Kind::Temperature => Value::Celsius(raw as i8),
            Kind::CurveShift => Value::CurveShift(raw as i8),
            Kind::Mode => Value::Mode(Mode::from_bits(raw)),
            Kind::Flag => Value::Flag(raw != 0),
            Kind::Frequency => Value::Hertz(raw),
            Kind::WordByte | Kind::Raw => Value::Raw(raw),
        }
    }

    /// The byte that encodes this value.
    pub const fn to_raw(self) -> u8 {
        match self {
            Value::Celsius(c) | Value::CurveShift(c) => c as u8,
            Value::Mode(m) => m.bits(),
            Value::Flag(b) => b as u8,
            Value::Hertz(v) | Value::Raw(v) => v,
        }
    }

    /// `false` for values that cannot occur in normal operation, e.g. a curve shift of +9.
    pub fn is_plausible(self) -> bool {
        match self {
            Value::CurveShift(s) => CURVE_SHIFT_RANGE.contains(&s),
            Value::Celsius(c) => (-40..=90).contains(&c),
            _ => true,
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Celsius(c) => write!(f, "{c} °C"),
            Value::CurveShift(s) => write!(f, "{s:+}"),
            Value::Mode(m) => write!(f, "{m}"),
            Value::Flag(b) => write!(f, "{}", if *b { "yes" } else { "no" }),
            Value::Hertz(hz) => write!(f, "{hz} Hz"),
            Value::Raw(v) => write!(f, "{v} ({v:#04X})"),
        }
    }
}

/// Combine a little-endian pair, e.g. [`Register::HeatingPowerLo`] and [`Register::HeatingPowerHi`].
pub const fn word(lo: u8, hi: u8) -> u16 {
    u16::from_le_bytes([lo, hi])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_round_trip() {
        for addr in 0..=u8::MAX {
            assert_eq!(Register::from_address(addr).address(), addr);
        }
        for r in Register::KNOWN {
            assert_ne!(r.name(), "unknown");
            assert_eq!(Register::from_address(r.address()), *r);
        }
    }

    #[test]
    fn known_registers_are_sorted_and_unique() {
        assert!(Register::KNOWN
            .windows(2)
            .all(|w| w[0].address() < w[1].address()));
    }

    #[test]
    fn decodes_negative_temperatures() {
        assert_eq!(Value::decode(Register::OutdoorLo, 0xF8), Value::Celsius(-8));
        assert_eq!(Value::Celsius(-8).to_raw(), 0xF8);
    }

    #[test]
    fn plausibility() {
        assert!(Value::CurveShift(5).is_plausible());
        assert!(!Value::CurveShift(6).is_plausible());
    }

    #[test]
    fn settings_start_at_128() {
        assert!(Register::CurveShift.is_setting());
        assert!(!Register::OutdoorTemp.is_setting());
    }
}

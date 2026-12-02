//! The requested operating mode (register 144, `0x90`).
//!
//! Register 144 packs several settings into one byte. When you change one bit,
//! keep the others the same: start from the last value the controller sent.

use core::fmt;

/// Bit field of register 144.
///
/// | Bit | Meaning | Checked on the bench |
/// |---|---|---|
/// | 0 | on | yes |
/// | 1 | heat | yes (matched HEAT) |
/// | 2 | cool | no, from other projects |
/// | 4 | hot water tank | no, from other projects |
/// | 6 | QUIET | yes |
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Mode(u8);

impl Mode {
    /// Bit 0: the heat pump is on.
    pub const ON: u8 = 1 << 0;
    /// Bit 1: space heating.
    pub const HEAT: u8 = 1 << 1;
    /// Bit 2: cooling.
    pub const COOL: u8 = 1 << 2;
    /// Bit 4: hot water tank.
    pub const TANK: u8 = 1 << 4;
    /// Bit 6: QUIET mode.
    pub const QUIET: u8 = 1 << 6;

    const KNOWN: [(u8, &'static str); 5] = [
        (Mode::ON, "on"),
        (Mode::HEAT, "heat"),
        (Mode::COOL, "cool"),
        (Mode::TANK, "tank"),
        (Mode::QUIET, "quiet"),
    ];

    /// Wrap a raw register value. Unknown bits are kept.
    pub const fn from_bits(bits: u8) -> Self {
        Mode(bits)
    }

    /// The raw register value.
    pub const fn bits(self) -> u8 {
        self.0
    }

    const fn with(self, bit: u8, on: bool) -> Self {
        if on {
            Mode(self.0 | bit)
        } else {
            Mode(self.0 & !bit)
        }
    }

    /// Whether the heat pump is switched on.
    pub const fn is_on(self) -> bool {
        self.0 & Mode::ON != 0
    }
    /// Whether space heating is selected.
    pub const fn heat(self) -> bool {
        self.0 & Mode::HEAT != 0
    }
    /// Whether cooling is selected.
    pub const fn cool(self) -> bool {
        self.0 & Mode::COOL != 0
    }
    /// Whether the hot water tank is selected.
    pub const fn tank(self) -> bool {
        self.0 & Mode::TANK != 0
    }
    /// Whether QUIET mode is on.
    pub const fn quiet(self) -> bool {
        self.0 & Mode::QUIET != 0
    }

    /// Set or clear bit 0 (on).
    pub const fn with_on(self, on: bool) -> Self {
        self.with(Mode::ON, on)
    }
    /// Set or clear bit 1 (heat).
    pub const fn with_heat(self, on: bool) -> Self {
        self.with(Mode::HEAT, on)
    }
    /// Set or clear bit 2 (cool).
    pub const fn with_cool(self, on: bool) -> Self {
        self.with(Mode::COOL, on)
    }
    /// Set or clear bit 4 (hot water tank).
    pub const fn with_tank(self, on: bool) -> Self {
        self.with(Mode::TANK, on)
    }
    /// Set or clear bit 6 (QUIET).
    pub const fn with_quiet(self, on: bool) -> Self {
        self.with(Mode::QUIET, on)
    }

    /// Bits that are set but have no known meaning.
    pub const fn unknown_bits(self) -> u8 {
        self.0 & !(Mode::ON | Mode::HEAT | Mode::COOL | Mode::TANK | Mode::QUIET)
    }
}

impl fmt::Display for Mode {
    /// Formats as e.g. `on, heat, quiet` or `off, heat`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.is_on() { "on" } else { "off" })?;
        for (bit, name) in &Mode::KNOWN[1..] {
            if self.0 & bit != 0 {
                write!(f, ", {name}")?;
            }
        }
        if self.unknown_bits() != 0 {
            write!(f, ", unknown bits {:#04x}", self.unknown_bits())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observed_values() {
        // AA 90 43 7D: on, heat, QUIET on
        let m = Mode::from_bits(0x43);
        assert!(m.is_on() && m.heat() && m.quiet() && !m.cool() && !m.tank());
        // AA 90 42 7C: off, heat, QUIET on
        assert_eq!(m.with_on(false).bits(), 0x42);
        // AA 90 02 3C: off, heat, QUIET off
        assert_eq!(m.with_on(false).with_quiet(false).bits(), 0x02);
    }

    #[test]
    fn builder_keeps_other_bits() {
        let m = Mode::default()
            .with_heat(true)
            .with_tank(true)
            .with_on(true);
        assert_eq!(m.bits(), 0b0001_0011);
        assert_eq!(m.with_tank(false).bits(), 0b0000_0011);
    }
}

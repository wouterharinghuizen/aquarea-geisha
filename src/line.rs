//! The physical line: 960 baud, 8E1, LSB first, **inverted** (the idle line is low).
//!
//! A character is 11 bits on the wire:
//!
//! ```text
//! logical:  start  d0 d1 d2 d3 d4 d5 d6 d7  parity  stop
//!             0    ---- data, LSB first ---  even     1
//! line:      high  ----- inverted data -----  !par    low
//! ```
//!
//! Because the line is inverted, a character starts with a **rising** edge.
//! [`LineDecoder`] works on oversampled levels (e.g. from an ADC or a GPIO sampled
//! by a timer). On the ESP32 the internal pull-up is weak, so threshold the ADC low
//! (8-12 % of full scale) before feeding levels in.

use core::fmt;

/// Baud rate of the wall controller bus.
pub const BAUD: u32 = 960;
/// Bits per character: start, 8 data, parity, stop.
pub const BITS_PER_CHAR: usize = 11;
/// Duration of one bit in microseconds (about 1041.7 µs).
pub const BIT_TIME_US: f32 = 1_000_000.0 / BAUD as f32;
/// Duration of a 4-byte frame sent back to back, in milliseconds (about 45.8 ms).
pub const FRAME_TIME_MS: f32 =
    BIT_TIME_US * (BITS_PER_CHAR * crate::frame::FRAME_LEN) as f32 / 1000.0;

/// A line level. `true` is high.
pub type Level = bool;

/// Why 11 sampled bits are not a valid character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineError {
    /// The start bit was not high on the line.
    StartBit,
    /// The stop bit was not low on the line (framing error).
    StopBit,
    /// Even parity check failed.
    Parity,
}

impl fmt::Display for LineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            LineError::StartBit => "bad start bit",
            LineError::StopBit => "framing error (bad stop bit)",
            LineError::Parity => "parity error",
        })
    }
}

impl core::error::Error for LineError {}

/// Even parity bit for a byte: 1 if the byte has an odd number of ones.
pub const fn even_parity(byte: u8) -> bool {
    byte.count_ones() % 2 == 1
}

/// The 11 line levels for one byte, in transmission order.
///
/// ```
/// use aquarea_geisha::line::encode_char;
/// // 0x00: start high, eight inverted zeros (high), parity 0 (high), stop low.
/// let lv = encode_char(0x00);
/// assert!(lv[..10].iter().all(|&l| l));
/// assert!(!lv[10]);
/// ```
pub const fn encode_char(byte: u8) -> [Level; BITS_PER_CHAR] {
    let mut logical = [false; BITS_PER_CHAR];
    // start bit is logical 0
    let mut i = 0;
    while i < 8 {
        logical[1 + i] = (byte >> i) & 1 == 1;
        i += 1;
    }
    logical[9] = even_parity(byte);
    logical[10] = true; // stop bit
    let mut levels = [false; BITS_PER_CHAR];
    let mut j = 0;
    while j < BITS_PER_CHAR {
        levels[j] = !logical[j];
        j += 1;
    }
    levels
}

/// Decode the 11 line levels of one character.
pub fn decode_char(levels: &[Level; BITS_PER_CHAR]) -> Result<u8, LineError> {
    let logical = levels.map(|l| !l);
    if logical[0] {
        return Err(LineError::StartBit);
    }
    if !logical[10] {
        return Err(LineError::StopBit);
    }
    let byte = (0..8).fold(0u8, |acc, i| acc | (u8::from(logical[1 + i]) << i));
    if even_parity(byte) != logical[9] {
        return Err(LineError::Parity);
    }
    Ok(byte)
}

/// Generate oversampled line levels for `bytes`.
///
/// `samples_per_bit` samples are produced per bit, and `gap_bits` idle (low) bits are
/// inserted before every character. Levels are passed to `out` so no buffer is needed.
pub fn modulate(bytes: &[u8], samples_per_bit: usize, gap_bits: usize, mut out: impl FnMut(Level)) {
    for &b in bytes {
        for _ in 0..gap_bits * samples_per_bit {
            out(false);
        }
        for level in encode_char(b) {
            for _ in 0..samples_per_bit {
                out(level);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Waiting for the line to be low, so a rising edge can be seen.
    WaitIdle,
    /// Line is low, waiting for a start edge.
    Idle,
    /// Inside a character; counting samples since the start edge.
    Receiving { since_edge: usize, bit: usize },
}

/// Decodes oversampled line levels into bytes.
///
/// Each bit is sampled in its middle, measured from the rising edge of the start bit.
/// A new decoder first waits for the line to be low (idle), so it never starts in the
/// middle of a character.
///
/// ```
/// use aquarea_geisha::line::{modulate, LineDecoder};
///
/// let mut dec = LineDecoder::new(16);
/// let mut out = Vec::new();
/// modulate(&[0xAA, 0x03, 0xA5, 0x52], 16, 2, |lv| {
///     if let Some(Ok(b)) = dec.push(lv) { out.push(b) }
/// });
/// assert_eq!(out, [0xAA, 0x03, 0xA5, 0x52]);
/// ```
#[derive(Debug, Clone)]
pub struct LineDecoder {
    samples_per_bit: usize,
    state: State,
    levels: [Level; BITS_PER_CHAR],
}

impl LineDecoder {
    /// A decoder for `samples_per_bit` samples per bit (at least 3).
    ///
    /// # Panics
    /// If `samples_per_bit < 3`: the middle of a bit cannot be found reliably.
    pub fn new(samples_per_bit: usize) -> Self {
        assert!(samples_per_bit >= 3, "need at least 3 samples per bit");
        LineDecoder {
            samples_per_bit,
            state: State::WaitIdle,
            levels: [false; BITS_PER_CHAR],
        }
    }

    /// Samples per bit this decoder was built for.
    pub const fn samples_per_bit(&self) -> usize {
        self.samples_per_bit
    }

    /// Feed one sample. Returns a result when a whole character has been sampled.
    pub fn push(&mut self, level: Level) -> Option<Result<u8, LineError>> {
        match self.state {
            State::WaitIdle => {
                if !level {
                    self.state = State::Idle;
                }
                None
            }
            State::Idle => {
                if level {
                    self.state = State::Receiving {
                        since_edge: 0,
                        bit: 0,
                    };
                    self.sample(level)
                } else {
                    None
                }
            }
            State::Receiving { .. } => self.sample(level),
        }
    }

    fn sample(&mut self, level: Level) -> Option<Result<u8, LineError>> {
        let State::Receiving { since_edge, bit } = self.state else {
            return None;
        };
        let middle = bit * self.samples_per_bit + self.samples_per_bit / 2;
        let mut bit = bit;
        if since_edge == middle {
            self.levels[bit] = level;
            bit += 1;
            if bit == BITS_PER_CHAR {
                // After the stop bit the line should already be low; if not, wait for it.
                self.state = if level { State::WaitIdle } else { State::Idle };
                return Some(decode_char(&self.levels));
            }
        }
        self.state = State::Receiving {
            since_edge: since_edge + 1,
            bit,
        };
        None
    }

    /// Drop any partially received character.
    pub fn reset(&mut self) {
        self.state = State::WaitIdle;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timing_constants() {
        assert!((BIT_TIME_US - 1041.666).abs() < 0.01);
        assert!((FRAME_TIME_MS - 45.83).abs() < 0.01);
    }

    #[test]
    fn every_byte_round_trips() {
        for b in 0..=u8::MAX {
            assert_eq!(decode_char(&encode_char(b)), Ok(b));
        }
    }

    #[test]
    fn detects_errors() {
        let mut lv = encode_char(0xA5);
        lv[3] = !lv[3];
        assert_eq!(decode_char(&lv), Err(LineError::Parity));
        let mut lv = encode_char(0xA5);
        lv[10] = true;
        assert_eq!(decode_char(&lv), Err(LineError::StopBit));
        let mut lv = encode_char(0xA5);
        lv[0] = false;
        assert_eq!(decode_char(&lv), Err(LineError::StartBit));
    }

    #[test]
    fn oversampled_stream_round_trips_all_bytes() {
        for spb in [3, 4, 8, 13, 16] {
            for gap in [0, 1, 3] {
                let mut dec = LineDecoder::new(spb);
                // The decoder needs to see an idle (low) line once before the first start bit.
                assert!(dec.push(false).is_none());
                let mut got = [0u8; 256];
                let mut n = 0;
                let all: [u8; 256] = core::array::from_fn(|i| i as u8);
                modulate(&all, spb, gap, |lv| {
                    if let Some(r) = dec.push(lv) {
                        got[n] = r.unwrap();
                        n += 1;
                    }
                });
                assert_eq!(n, 256, "spb={spb} gap={gap}");
                assert_eq!(got, all);
            }
        }
    }

    #[test]
    fn ignores_line_that_starts_high() {
        // Decoder starts mid-character with the line high: it must wait for idle first.
        let mut dec = LineDecoder::new(8);
        let mut out = 0;
        for _ in 0..20 {
            assert!(dec.push(true).is_none());
        }
        modulate(&[0x55], 8, 1, |lv| {
            if let Some(Ok(b)) = dec.push(lv) {
                out = b;
            }
        });
        assert_eq!(out, 0x55);
    }
}

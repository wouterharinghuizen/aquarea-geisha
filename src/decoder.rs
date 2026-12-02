//! A re-synchronising stream decoder.
//!
//! Bytes from a serial port rarely start at a frame boundary. [`StreamDecoder`] keeps a
//! 4-byte window, emits a [`Frame`] whenever the window holds a valid frame and
//! otherwise slides forward one byte at a time.

use crate::frame::{Direction, Frame, FRAME_LEN};

/// Turns a byte stream into frames.
///
/// ```
/// use aquarea_geisha::StreamDecoder;
///
/// let mut dec = StreamDecoder::new();
/// // Two junk bytes, then the greeting and the pump's reply.
/// let bytes = [0x00, 0x13, 0xAA, 0x03, 0xA5, 0x52, 0x55, 0x03, 0xA5, 0xFD];
/// let frames: Vec<_> = bytes.iter().filter_map(|&b| dec.push(b)).collect();
/// assert_eq!(frames.len(), 2);
/// assert_eq!(dec.stats().skipped_bytes, 2);
/// ```
#[derive(Debug, Clone, Default)]
pub struct StreamDecoder {
    buf: [u8; FRAME_LEN],
    len: usize,
    stats: Stats,
}

/// Counters kept by a [`StreamDecoder`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    /// Valid frames emitted.
    pub frames: u64,
    /// Bytes thrown away while searching for a frame boundary.
    pub skipped_bytes: u64,
}

impl StreamDecoder {
    /// A decoder with an empty window.
    pub const fn new() -> Self {
        StreamDecoder {
            buf: [0; FRAME_LEN],
            len: 0,
            stats: Stats {
                frames: 0,
                skipped_bytes: 0,
            },
        }
    }

    /// Feed one byte. Returns a frame when one is complete and valid.
    pub fn push(&mut self, byte: u8) -> Option<Frame> {
        if self.len == 0 && Direction::from_header(byte).is_none() {
            self.stats.skipped_bytes += 1;
            return None;
        }
        self.buf[self.len] = byte;
        self.len += 1;
        if self.len < FRAME_LEN {
            return None;
        }
        if let Ok(frame) = Frame::parse(&self.buf) {
            self.len = 0;
            self.stats.frames += 1;
            return Some(frame);
        }
        // Not a frame: drop bytes until the window starts with a header again.
        self.drop_front();
        while self.len > 0 && Direction::from_header(self.buf[0]).is_none() {
            self.drop_front();
        }
        None
    }

    /// Feed a slice and call `on_frame` for every frame found.
    pub fn extend(&mut self, bytes: &[u8], mut on_frame: impl FnMut(Frame)) {
        for &b in bytes {
            if let Some(f) = self.push(b) {
                on_frame(f);
            }
        }
    }

    /// Bytes waiting in the window.
    pub fn pending(&self) -> &[u8] {
        &self.buf[..self.len]
    }

    /// Counters since the decoder was created.
    pub const fn stats(&self) -> Stats {
        self.stats
    }

    /// Forget any partial frame.
    pub fn reset(&mut self) {
        self.len = 0;
    }

    fn drop_front(&mut self) {
        self.buf.copy_within(1..self.len, 0);
        self.len -= 1;
        self.stats.skipped_bytes += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_all(bytes: &[u8]) -> ([Option<Frame>; 8], usize, Stats) {
        let mut dec = StreamDecoder::new();
        let mut out = [None; 8];
        let mut n = 0;
        dec.extend(bytes, |f| {
            out[n] = Some(f);
            n += 1;
        });
        (out, n, dec.stats())
    }

    #[test]
    fn back_to_back_frames() {
        let (out, n, stats) = decode_all(&[
            0xAA, 0x03, 0xA5, 0x52, 0x55, 0x03, 0xA5, 0xFD, 0xAA, 0xB1, 0x01, 0x5C,
        ]);
        assert_eq!(n, 3);
        assert_eq!(stats.skipped_bytes, 0);
        assert_eq!(out[2].unwrap().address(), 0xB1);
    }

    #[test]
    fn resyncs_after_header_lookalike() {
        // `55` inside junk looks like a header but the checksum fails; the real frame follows.
        let (out, n, stats) = decode_all(&[0x55, 0x01, 0x02, 0xAA, 0x8A, 0xFB, 0x2F]);
        assert_eq!(n, 1);
        assert_eq!(out[0].unwrap().to_bytes(), [0xAA, 0x8A, 0xFB, 0x2F]);
        assert_eq!(stats.skipped_bytes, 3);
    }

    #[test]
    fn corrupted_checksum_is_skipped() {
        let (_, n, _) = decode_all(&[0xAA, 0x8A, 0xFB, 0x30, 0xAA, 0x8A, 0x00, 0x34]);
        assert_eq!(n, 1);
    }
}

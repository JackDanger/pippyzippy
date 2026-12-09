use std::io::{Read, Write};

use super::K_TOP_VALUE;
use crate::ppmd7::{Error, PPMD7_MAX_ORDER};

/// The most input bytes one decoded symbol can spend, at the largest order.
/// Per context-chain step the 7z coder spends at most one `normalize_1` (≤ 1 B)
/// or one `normalize_remote` (≤ 2 B), and at most `PPMD7_MAX_ORDER + 2` steps
/// walk the suffix chain inside one symbol — the same worst case ppmd-turbo
/// names `MAX_INPUT_PER_SYMBOL` (264 at order 64).
const MAX_INPUT_PER_SYMBOL: usize = 4 * (PPMD7_MAX_ORDER as usize + 2);

/// Pad behind the staged input so every in-symbol byte read is a plain slice
/// index with no `Result` on the hot path. Reads past the payload tail land in
/// the pad only at the true end of the stream; the owning symbol's
/// [`RangeDecoder::end_symbol`] turns that overrun into the same
/// `UnexpectedEof` the old one-byte `read_exact` path raised at that byte.
const GUARD: usize = MAX_INPUT_PER_SYMBOL;

/// Decode-side staging window. `fill()` keeps at least [`GUARD`] bytes staged
/// ahead of the cursor between symbols; the window is compacted and refilled
/// from the underlying reader at symbol boundaries only.
const WINDOW: usize = 64 * 1024;

pub(crate) struct RangeDecoder<R: Read> {
    pub(crate) range: u32,
    pub(crate) code: u32,
    pub(crate) reader: R,
    /// Staged input, `buf.len() == WINDOW + GUARD`: `buf[..staged]` holds real
    /// input bytes, `buf[staged..]` is kept zeroed as the pad.
    buf: Vec<u8>,
    /// Bytes consumed from the staged window so far.
    pos: usize,
    /// Real input bytes currently staged.
    staged: usize,
    /// The reader spilled its last byte (never refilled again).
    eof: bool,
}

impl<R: Read> RangeDecoder<R> {
    pub(crate) fn new(reader: R) -> crate::ppmd7::Result<Self> {
        let mut decoder = Self {
            range: 0xFFFFFFFF,
            code: 0,
            reader,
            buf: vec![0u8; WINDOW + GUARD],
            pos: 0,
            staged: 0,
            eof: false,
        };

        if decoder.next_byte().map_err(Error::IoError)? != 0 {
            return Err(Error::RangeDecoderInitialization);
        }

        for _ in 0..4 {
            decoder.code = decoder.code << 8 | decoder.next_byte().map_err(Error::IoError)?;
        }

        if decoder.code == 0xFFFFFFFF {
            return Err(Error::RangeDecoderInitialization);
        }

        Ok(decoder)
    }

    /// Checked byte read: the 5 header bytes in [`new`](Self::new). The
    /// symbol core answers truncation at the symbol boundary instead.
    fn next_byte(&mut self) -> Result<u32, std::io::Error> {
        self.fill_slow()?;
        if self.pos < self.staged {
            Ok(self.read_byte() as u32)
        } else {
            // same shape the old `read_exact(&mut [u8; 1])` path produced
            Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "failed to fill whole buffer",
            ))
        }
    }

    /// Compacts the window and pulls more input behind the cursor so the next
    /// symbol's full input budget is either already staged or the reader is
    /// exhausted (a read of `Ok(0)` marks it). Runs once per window boundary;
    /// the per-symbol check lives in [`begin_symbol`](Self::begin_symbol).
    #[cold]
    #[inline(never)]
    fn fill_slow(&mut self) -> Result<(), std::io::Error> {
        if self.staged - self.pos >= GUARD || self.eof {
            return Ok(());
        }

        let live = self.staged - self.pos;
        self.buf.copy_within(self.pos..self.staged, 0);
        self.pos = 0;
        self.staged = live;

        while self.staged < GUARD {
            let n = self.reader.read(&mut self.buf[self.staged..WINDOW])?;
            if n == 0 {
                self.eof = true;
                break;
            }
            self.staged += n;
        }

        // reset the pad so nothing stale behind the payload ever reads as data
        self.buf[self.staged..].fill(0);
        Ok(())
    }

    /// Whether the staged window holds one symbol's whole input budget
    /// ([`GUARD`]); with it held, the symbol core's unchecked slice reads
    /// cannot overrun the stage.
    #[inline(always)]
    pub(crate) fn has_guard(&self) -> bool {
        self.staged - self.pos >= GUARD
    }

    /// Symbol entry: stage the next symbol's full input budget (or the last
    /// window of input).
    #[inline(always)]
    pub(crate) fn begin_symbol(&mut self) -> Result<(), std::io::Error> {
        if !self.has_guard() && !self.eof {
            // one fill per window boundary, not per symbol: the refill is a
            // cold, frame-heavy helper so the symbol-hot path pays only this
            // two-load bounds test
            self.fill_slow()?;
        }
        Ok(())
    }

    /// Symbol exit: answers the truncation overrun the pad absorbed — the same
    /// `UnexpectedEof` the old per-byte `read_exact` path raised at the first
    /// byte past the payload. Only reachable on the slow (edge) path; a symbol
    /// entered with the guard held cannot by construction overrun.
    #[inline]
    pub(crate) fn end_symbol(&mut self) -> Result<(), std::io::Error> {
        if self.pos > self.staged {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "failed to fill whole buffer",
            ));
        }
        Ok(())
    }

    /// The hot per-normalize read: one indexing bounds-check that doubles as a
    /// member of the pad invariant (`pos < buf.len()` always holds in a
    /// well-formed symbol; see [`GUARD`]), one bump.
    #[inline(always)]
    fn read_byte(&mut self) -> u8 {
        let byte = self.buf[self.pos];
        self.pos += 1;
        byte
    }

    #[inline(always)]
    pub(crate) fn get_threshold(&mut self, total: u32) -> u32 {
        self.range /= total;
        self.code / self.range
    }

    #[inline(always)]
    pub(crate) fn decode_bit_0(&mut self, size: u32) {
        self.range = size;
        self.normalize_1();
    }

    #[inline(always)]
    pub(crate) fn decode_bit_1(&mut self, size: u32) {
        self.code -= size;
        self.range -= size;
    }

    #[inline(always)]
    pub(crate) fn decode(&mut self, start: u32, size: u32) {
        self.code -= start * self.range;
        self.range *= size;
    }

    #[inline(always)]
    pub(crate) fn decode_final(&mut self, start: u32, freq: u32) {
        self.decode(start, freq);
        self.normalize_remote();
    }

    #[inline(always)]
    pub(crate) fn normalize_remote(&mut self) {
        if self.range < 1 << 24 {
            self.code = self.code << 8 | self.read_byte() as u32;
            self.range <<= 8;
            if self.range < 1 << 24 {
                self.code = self.code << 8 | self.read_byte() as u32;
                self.range <<= 8;
            }
        }
    }

    #[inline(always)]
    pub(crate) fn normalize_1(&mut self) {
        if self.range < 1 << 24 {
            self.code = self.code << 8 | self.read_byte() as u32;
            self.range <<= 8;
        }
    }
}

pub(crate) struct RangeEncoder<W: Write> {
    pub(crate) range: u32,
    pub(crate) cache: u8,
    pub(crate) low: u64,
    pub(crate) cache_size: u64,
    pub(crate) writer: W,
    /// CByteOutBufWrap-style staging buffer (the 7z CPP encoder drives its
    /// ShiftLow through a buffered wrapper with a 1 MiB window; the vendored
    /// Rust used a one-byte `io::Write` per emitted byte instead — the encode
    /// walk lagged the C anchor worst on high-symbol-rate members). The
    /// emitted byte sequence is unchanged; only the sink batching differs.
    pub(crate) out_buf: Vec<u8>,
}

/// Staging window for the range encoder's emitted bytes.
const OUT_BUF_CAP: usize = 64 * 1024;

impl<W: Write> RangeEncoder<W> {
    pub(crate) fn new(writer: W) -> Self {
        Self {
            range: 0xFFFFFFFF,
            cache: 0,
            low: 0,
            cache_size: 1,
            writer,
            out_buf: Vec::with_capacity(OUT_BUF_CAP),
        }
    }

    fn stage(&mut self, byte: u8) -> Result<(), std::io::Error> {
        if self.out_buf.len() >= OUT_BUF_CAP {
            let buf = std::mem::take(&mut self.out_buf);
            self.writer.write_all(&buf)?;
            self.out_buf = buf;
            self.out_buf.clear();
        }
        self.out_buf.push(byte);
        Ok(())
    }

    /// Drains the staging buffer to the underlying writer (without calling
    /// `flush()` on it).
    pub(crate) fn drain_buf(&mut self) -> Result<(), std::io::Error> {
        if !self.out_buf.is_empty() {
            let buf = std::mem::take(&mut self.out_buf);
            self.writer.write_all(&buf)?;
            self.out_buf = buf;
            self.out_buf.clear();
        }
        Ok(())
    }

    pub(crate) fn shift_low(&mut self) -> Result<(), std::io::Error> {
        if (self.low) < 0xFF000000 || (self.low >> 32) != 0 {
            let mut temp: u8 = self.cache;
            loop {
                let byte = (temp as u16 + (self.low >> 32) as u8 as u16) as u8;
                self.stage(byte)?;
                temp = 0xFF;
                self.cache_size -= 1;
                if self.cache_size == 0 {
                    break;
                }
            }
            self.cache = (self.low as u32 >> 24) as u8;
        }
        self.cache_size += 1;
        self.low = ((self.low as u32) << 8) as u64;
        Ok(())
    }

    #[inline(always)]
    pub(crate) fn encode_bit_0(&mut self, bound: u32) -> Result<(), std::io::Error> {
        self.range = bound;
        self.normalize_1()?;
        Ok(())
    }

    #[inline(always)]
    pub(crate) fn encode_bit_1(&mut self, bound: u32) -> Result<(), std::io::Error> {
        self.low += bound as u64;
        self.range -= bound;
        Ok(())
    }

    #[inline(always)]
    pub(crate) fn encode(&mut self, start: u32, size: u32) {
        self.low += (start * self.range) as u64;
        self.range *= size;
    }

    #[inline(always)]
    pub(crate) fn encode_final(&mut self, start: u32, freq: u32) -> Result<(), std::io::Error> {
        self.encode(start, freq);
        self.normalize_remote()?;
        Ok(())
    }

    #[inline(always)]
    pub(crate) fn normalize_remote(&mut self) -> Result<(), std::io::Error> {
        if self.range < K_TOP_VALUE {
            self.range <<= 8;
            self.shift_low()?;
            if self.range < K_TOP_VALUE {
                self.range <<= 8;
                self.shift_low()?;
            }
        }
        Ok(())
    }

    #[inline(always)]
    pub(crate) fn normalize_1(&mut self) -> Result<(), std::io::Error> {
        if self.range < 1 << 24 {
            self.range <<= 8;
            self.shift_low()?;
        }
        Ok(())
    }

    pub(crate) fn flush(&mut self) -> Result<(), std::io::Error> {
        self.drain_buf()?;
        for _ in 0..5 {
            self.shift_low()?;
        }
        self.drain_buf()?;
        self.writer.flush()?;
        Ok(())
    }
}

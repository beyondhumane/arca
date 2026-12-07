use arca_core::Level;
use flate2::write::DeflateEncoder;
use flate2::{Compress, Compression, FlushCompress, Status};
use std::io::{self, Write};

const CHUNK: usize = 4 * STORED_MAX;
const STORED_MAX: usize = 0xffff;

pub struct Deflater<W: Write> {
    engine: Engine<W>,
}

enum Engine<W: Write> {
    Zlib(DeflateEncoder<W>),
    Guarded(Guarded<W>),
}

pub fn deflater<W: Write>(out: W, level: Level) -> Deflater<W> {
    let n = level.to_flate2();
    let engine = if n == 1 {
        Engine::Guarded(Guarded {
            out,
            compress: Compress::new(Compression::new(n), false),
            pending: Vec::with_capacity(CHUNK),
            packed: Vec::new(),
        })
    } else {
        Engine::Zlib(DeflateEncoder::new(out, Compression::new(n)))
    };
    Deflater { engine }
}

impl<W: Write> Deflater<W> {
    pub fn finish(self) -> io::Result<W> {
        match self.engine {
            Engine::Zlib(e) => e.finish(),
            Engine::Guarded(mut g) => {
                let pending = std::mem::take(&mut g.pending);
                g.chunk(&pending, true)?;
                g.out.flush()?;
                Ok(g.out)
            }
        }
    }
}

impl<W: Write> Write for Deflater<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match &mut self.engine {
            Engine::Zlib(e) => e.write(buf),
            Engine::Guarded(g) => g.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match &mut self.engine {
            Engine::Zlib(e) => e.flush(),
            Engine::Guarded(g) => g.out.flush(),
        }
    }
}

// zlib-rs at level 1 codes every block with the fixed Huffman tables and never
// falls back to stored blocks, so data that does not compress grows by about
// 5.5%. Each chunk is compressed up to a sync flush, which leaves the output
// byte-aligned with every bit of the chunk written, and that output is thrown
// away for stored blocks whenever they are smaller. The swap is sound because
// back-references point into the uncompressed history, which the decoder
// rebuilds the same whichever way a block was coded, and the compressor's
// window is that same history.
struct Guarded<W: Write> {
    out: W,
    compress: Compress,
    pending: Vec<u8>,
    packed: Vec<u8>,
}

impl<W: Write> Guarded<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut rest = buf;
        if !self.pending.is_empty() || rest.len() < CHUNK {
            let take = rest.len().min(CHUNK - self.pending.len());
            self.pending.extend_from_slice(&rest[..take]);
            rest = &rest[take..];
            if self.pending.len() < CHUNK {
                return Ok(buf.len());
            }
            let pending = std::mem::take(&mut self.pending);
            let result = self.chunk(&pending, false);
            self.pending = pending;
            self.pending.clear();
            result?;
        }
        while rest.len() >= CHUNK {
            self.chunk(&rest[..CHUNK], false)?;
            rest = &rest[CHUNK..];
        }
        self.pending.extend_from_slice(rest);
        Ok(buf.len())
    }

    fn chunk(&mut self, data: &[u8], last: bool) -> io::Result<()> {
        let flush = if last {
            FlushCompress::Finish
        } else {
            FlushCompress::Sync
        };
        self.packed.clear();
        self.packed.reserve(data.len() + data.len() / 8 + 64);
        let start = self.compress.total_in();
        loop {
            let used = (self.compress.total_in() - start) as usize;
            let status = self
                .compress
                .compress_vec(&data[used..], &mut self.packed, flush)
                .map_err(io::Error::other)?;
            let used = (self.compress.total_in() - start) as usize;
            let drained = self.packed.len() < self.packed.capacity() || status == Status::BufError;
            if used == data.len() && (status == Status::StreamEnd || !last && drained) {
                break;
            }
            self.packed.reserve(self.packed.capacity().max(4096));
        }
        let pieces = data.len().div_ceil(STORED_MAX).max(1);
        if data.is_empty() || self.packed.len() <= data.len() + 5 * pieces {
            return self.out.write_all(&self.packed);
        }
        let mut header = [0u8; 5];
        for (i, piece) in data.chunks(STORED_MAX).enumerate() {
            let len = piece.len() as u16;
            header[0] = u8::from(last && i + 1 == pieces);
            header[1..3].copy_from_slice(&len.to_le_bytes());
            header[3..5].copy_from_slice(&(!len).to_le_bytes());
            self.out.write_all(&header)?;
            self.out.write_all(piece)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn noise(len: usize, mut x: u64) -> Vec<u8> {
        let mut out = Vec::with_capacity(len);
        while out.len() < len {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            out.extend_from_slice(&x.to_le_bytes());
        }
        out.truncate(len);
        out
    }

    fn pack(data: &[u8], level: Level, piece: usize) -> Vec<u8> {
        let mut d = deflater(Vec::new(), level);
        for part in data.chunks(piece.max(1)) {
            d.write_all(part).unwrap();
        }
        d.finish().unwrap()
    }

    fn unpack(packed: &[u8]) -> Vec<u8> {
        let mut got = Vec::new();
        flate2::read::DeflateDecoder::new(packed)
            .read_to_end(&mut got)
            .unwrap();
        got
    }

    #[test]
    fn data_that_will_not_compress_stays_the_size_it_was_stored() {
        let data = noise(3 * CHUNK + 12_345, 0x9e37_79b9_7f4a_7c15);
        let stored = pack(&data, Level::STORE, 1 << 20);
        for piece in [1000, CHUNK, 1 << 20] {
            let fast = pack(&data, Level::FAST, piece);
            assert!(
                fast.len() <= stored.len() + 64,
                "{} bytes at level 1 against {} stored",
                fast.len(),
                stored.len()
            );
            assert_eq!(unpack(&fast), data);
        }
    }

    #[test]
    fn a_stored_chunk_can_still_be_referred_back_to() {
        let text = b"the same line of text, over and over again\n".repeat(7_000);
        let random = noise(CHUNK + 777, 42);
        let mut data = Vec::new();
        data.extend_from_slice(&text[..CHUNK - 3]);
        data.extend_from_slice(&random);
        data.extend_from_slice(&random[random.len() - 20_000..]);
        data.extend_from_slice(&text[..50_000]);
        data.extend_from_slice(&random);
        let fast = pack(&data, Level::FAST, 4096);
        assert_eq!(unpack(&fast), data);
        assert!(fast.len() < data.len());
    }

    #[test]
    fn empty_and_tiny_inputs_round_trip() {
        for data in [&b""[..], b"a", b"ab", &noise(CHUNK, 7)] {
            for level in [Level::STORE, Level::FAST, Level::NORMAL, Level::BEST] {
                assert_eq!(unpack(&pack(data, level, 3)), data, "level {level}");
            }
        }
    }

    #[test]
    fn compressible_data_is_packed_as_tightly_as_before() {
        let data: Vec<u8> = (0..4 * CHUNK as u32)
            .flat_map(|i| format!("{} {}\n", i % 977, i / 13).into_bytes())
            .take(4 * CHUNK)
            .collect();
        let mut plain = DeflateEncoder::new(Vec::new(), Compression::new(1));
        plain.write_all(&data).unwrap();
        let plain = plain.finish().unwrap();
        let fast = pack(&data, Level::FAST, 1 << 16);
        assert_eq!(unpack(&fast), data);
        assert!(
            fast.len() as f64 <= plain.len() as f64 * 1.005,
            "{} bytes against {} from zlib alone",
            fast.len(),
            plain.len()
        );
    }
}

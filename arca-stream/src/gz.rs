use crate::BUF;
use arca_core::{Error, Level, Result};
use arca_zip::deflate::{deflater, Deflater};
use flate2::bufread::MultiGzDecoder;
use flate2::Crc;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

const MAGIC: [u8; 3] = [0x1f, 0x8b, 0x08];
const RESERVED_FLAGS: u8 = 0xe0;
const HEADER: usize = 10;

/// The ten bytes every member starts with: the magic number, Deflate as the
/// method, and flags with none of the reserved bits set.
pub(crate) fn is_magic(bytes: &[u8]) -> bool {
    bytes.len() >= HEADER && bytes.starts_with(&MAGIC) && bytes[3] & RESERVED_FLAGS == 0
}

pub(crate) fn check_header<R: Read>(source: &mut R) -> Result<()> {
    let mut magic = [0u8; HEADER];
    let mut got = 0;
    while got < magic.len() {
        match source.read(&mut magic[got..]) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e.into()),
        }
    }
    if is_magic(&magic[..got]) {
        Ok(())
    } else if got > 0 && got < magic.len() && MAGIC.starts_with(&magic[..got.min(MAGIC.len())]) {
        Err(Error::Format("gzip: the stream is truncated".into()))
    } else {
        Err(Error::Format(
            "gzip: the stream header is missing or damaged".into(),
        ))
    }
}

fn describe(e: io::Error) -> io::Error {
    match e.kind() {
        io::ErrorKind::UnexpectedEof => {
            io::Error::new(io::ErrorKind::UnexpectedEof, "the gzip stream is truncated")
        }
        io::ErrorKind::Interrupted => e,
        kind => io::Error::new(kind, format!("corrupt gzip data: {e}")),
    }
}

/// Decodes every member, as `gzip`, `pigz` and `cat a.gz b.gz` write them,
/// checking each member's CRC-32 and length against its trailer. Anything
/// after the last member that is not another one is an error. Memory stays
/// small whatever the input: Deflate looks back at most 32 KiB, and flate2
/// refuses a header name or comment longer than 64 KiB.
pub(crate) struct Decoder<R: BufRead>(MultiGzDecoder<R>);

pub(crate) fn decoder<R: BufRead>(source: R) -> Decoder<R> {
    Decoder(MultiGzDecoder::new(source))
}

impl<R: BufRead> Read for Decoder<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf).map_err(describe)
    }
}

pub(crate) fn open(path: &Path) -> Result<Box<dyn Read + Send>> {
    let mut file = arca_core::volumes::open(path)?;
    check_header(&mut file)?;
    file.seek(SeekFrom::Start(0))?;
    Ok(Box::new(decoder(BufReader::with_capacity(BUF, file))))
}

/// Compresses into one gzip member. Nothing is complete until
/// [`GzEncoder::finish`] has written the trailer.
pub struct GzEncoder<W: Write> {
    deflate: Deflater<W>,
    crc: Crc,
}

pub(crate) fn encoder<W: Write>(mut out: W, level: Level) -> io::Result<GzEncoder<W>> {
    let n = level.to_flate2();
    let xfl = match n {
        9.. => 2,
        0 | 1 => 4,
        _ => 0,
    };
    out.write_all(&[MAGIC[0], MAGIC[1], MAGIC[2], 0, 0, 0, 0, 0, xfl, 255])?;
    Ok(GzEncoder {
        deflate: deflater(out, level),
        crc: Crc::new(),
    })
}

impl<W: Write> GzEncoder<W> {
    pub fn finish(self) -> io::Result<W> {
        let mut out = self.deflate.finish()?;
        out.write_all(&self.crc.sum().to_le_bytes())?;
        out.write_all(&self.crc.amount().to_le_bytes())?;
        Ok(out)
    }
}

impl<W: Write> Write for GzEncoder<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.deflate.write(buf)?;
        self.crc.update(&buf[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.deflate.flush()
    }
}

#![forbid(unsafe_code)]

pub mod aes;
pub mod deflate;
pub mod pages;
mod reader;
mod repair;
pub mod zipcrypto;

#[cfg(test)]
mod bzip2_tests;

pub use reader::ExtractionReader;
pub use repair::{repair, repair_with, Recovered, Repaired, Skipped};

use arca_core::{limits, Codec, Cursor, Entry, Error, Level, Method, Result};
use std::io::{self, Read, Seek, SeekFrom, Write};

const SIG_EOCD: u32 = 0x0605_4b50;
const SIG_EOCD64: u32 = 0x0606_4b50;
const SIG_LOC64: u32 = 0x0706_4b50;
const SIG_CD: u32 = 0x0201_4b50;
const SIG_LFH: u32 = 0x0403_4b50;
const SIG_DESCRIPTOR: u32 = 0x0807_4b50;

const EOCD_MIN: usize = 22;
const CD_FIXED: usize = 46;
const LFH_FIXED: usize = 30;
const EXTRA_Z64: usize = 20;
const MAX_COMMENT: usize = 65_535;
const STREAM_BUF: usize = 256 * 1024;

struct CrcWriter<W: Write> {
    inner: W,
    hasher: crc32fast::Hasher,
    written: u64,
}

impl<W: Write> CrcWriter<W> {
    fn new(inner: W) -> Self {
        CrcWriter {
            inner,
            hasher: crc32fast::Hasher::new(),
            written: 0,
        }
    }
    fn finalize(self) -> (W, u32, u64) {
        (self.inner, self.hasher.finalize(), self.written)
    }
}

impl<W: Write> Write for CrcWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hasher.update(&buf[..n]);
        self.written += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

pub struct ZipArchive<R: Read + Seek> {
    source: R,
    entries_list: Vec<Entry>,
    kept: Vec<Kept>,
    comment: Vec<u8>,
}

fn read_tail<R: Read + Seek>(source: &mut R) -> Result<(Vec<u8>, usize, u64)> {
    let total = source.seek(SeekFrom::End(0))?;
    if total < EOCD_MIN as u64 {
        return Err(Error::Format("too short to be a ZIP".into()));
    }

    let tail_len = (EOCD_MIN + MAX_COMMENT).min(total as usize);
    let tail_start = total - tail_len as u64;
    source.seek(SeekFrom::Start(tail_start))?;
    let mut tail = vec![0u8; tail_len];
    source.read_exact(&mut tail)?;

    let last = find_backwards(&tail, SIG_EOCD).ok_or_else(|| {
        Error::Format("end of central directory not found (is this a ZIP?)".into())
    })?;
    let pos_eocd = best_end_record(source, &tail, tail_start, total).unwrap_or(last);
    Ok((tail, pos_eocd, total))
}

// The archive comment is free text and may hold bytes that look like an end
// record, so the last signature in the file is not necessarily the real one:
// taking a fake one would open the archive empty and the next rewrite would
// drop every entry. Each candidate is ranked by how well the directory it
// describes fits the file, and only when none fits does the last one win.
fn best_end_record<R: Read + Seek>(
    source: &mut R,
    tail: &[u8],
    tail_start: u64,
    total: u64,
) -> Option<usize> {
    let mut best: Option<(u8, usize)> = None;
    let mut end = tail.len();
    while let Some(pos) = find_backwards(&tail[..end], SIG_EOCD) {
        end = pos + 3;
        let rank = rank_end_record(source, tail, pos, tail_start, total).unwrap_or(0);
        if rank > best.map_or(0, |(r, _)| r) {
            best = Some((rank, pos));
        }
        if rank == RANK_ADJACENT {
            break;
        }
    }
    best.map(|(_, pos)| pos)
}

// A directory that holds entries outranks an empty one: picking an empty
// record over the real one is what loses entries on the next rewrite.
const RANK_EMPTY: u8 = 1;
const RANK_GAP: u8 = 2;
const RANK_ADJACENT: u8 = 3;

// The Zip64 locator only counts when it sits right before the candidate: one
// found further back would lend a fake record in the comment the real
// archive's directory.
fn rank_end_record<R: Read + Seek>(
    source: &mut R,
    tail: &[u8],
    pos: usize,
    tail_start: u64,
    total: u64,
) -> Result<u8> {
    let at = tail_start + pos as u64;
    let locator = pos
        .checked_sub(20)
        .filter(|&p| tail.get(p..p + 4) == Some(&SIG_LOC64.to_le_bytes()[..]));
    let d = directory(source, tail, pos, locator, total, at)?;
    let Some(cd_end) = d.offset.checked_add(d.size) else {
        return Ok(0);
    };
    if d.end_at > at || cd_end > d.end_at {
        return Ok(0);
    }
    if d.size == 0 {
        return Ok(if d.entries == 0 && d.offset == d.end_at {
            RANK_EMPTY
        } else {
            0
        });
    }
    let mut sig = [0u8; 4];
    if d.size < sig.len() as u64 {
        return Ok(0);
    }
    source.seek(SeekFrom::Start(d.offset))?;
    source.read_exact(&mut sig)?;
    if u32::from_le_bytes(sig) != SIG_CD {
        return Ok(0);
    }
    Ok(if cd_end == d.end_at {
        RANK_ADJACENT
    } else {
        RANK_GAP
    })
}

struct Directory {
    entries: u64,
    size: u64,
    offset: u64,
    end_at: u64,
}

fn directory<R: Read + Seek>(
    source: &mut R,
    tail: &[u8],
    pos_eocd: usize,
    locator: Option<usize>,
    total: u64,
    at: u64,
) -> Result<Directory> {
    let mut c = Cursor::at(tail, pos_eocd)?;
    c.skip(4, "EOCD signature")?;
    c.skip(4, "disk numbers")?;
    let _ent_disco = c.u16le("entries on this disk")?;
    let mut d = Directory {
        entries: c.u16le("total entries")? as u64,
        size: c.u32le("central directory size")? as u64,
        offset: c.u32le("central directory offset")? as u64,
        end_at: at,
    };

    if d.entries == 0xFFFF || d.size == 0xFFFF_FFFF || d.offset == 0xFFFF_FFFF {
        if let Some(p) = locator {
            let mut l = Cursor::at(tail, p)?;
            l.skip(4, "Zip64 locator signature")?;
            l.skip(4, "EOCD64 disk")?;
            let off64 = l.u64le("EOCD64 offset")?;
            if off64 >= total {
                return Err(Error::Format(
                    "the Zip64 locator points past the end of the archive".into(),
                ));
            }
            source.seek(SeekFrom::Start(off64))?;
            let mut r64 = [0u8; 56];
            source.read_exact(&mut r64)?;
            let mut z = Cursor::new(&r64);
            if z.u32le("EOCD64 signature")? != SIG_EOCD64 {
                return Err(Error::Format("invalid Zip64 signature".into()));
            }
            z.skip(20, "EOCD64 header")?;
            z.skip(8, "entries on this disk")?;
            d.entries = z.u64le("total entries (Zip64)")?;
            d.size = z.u64le("central directory size (Zip64)")?;
            d.offset = z.u64le("central directory offset (Zip64)")?;
            d.end_at = off64;
        }
    }
    Ok(d)
}

// A comment whose length runs past the end of the file keeps what is there:
// the archive opened before anything looked at that field, and a cut-off
// comment is no reason for it to stop opening now.
fn eocd_comment(tail: &[u8], pos_eocd: usize) -> &[u8] {
    let start = pos_eocd + EOCD_MIN;
    let Some(len) = tail.get(start - 2..start) else {
        return &[];
    };
    let len = u16::from_le_bytes([len[0], len[1]]) as usize;
    let end = start.saturating_add(len).min(tail.len());
    tail.get(start..end).unwrap_or(&[])
}

pub fn read_comment<R: Read + Seek>(mut source: R) -> Result<String> {
    let (tail, pos_eocd, _) = read_tail(&mut source)?;
    Ok(decode_comment(eocd_comment(&tail, pos_eocd), false))
}

// Comments carry no code page of their own beyond the entry's UTF-8 flag, and
// plenty of tools write UTF-8 without setting it, so text that is valid UTF-8
// is taken as such and anything else as code page 437, like names.
fn decode_comment(bytes: &[u8], utf8: bool) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) if utf8 => String::from_utf8_lossy(bytes).into_owned(),
        Err(_) => from_cp437(bytes),
    }
}

/// What the central directory says about an entry beyond what `Entry` holds,
/// carried through a rewrite so an entry nobody touched comes out the way it
/// went in: its attributes, its flags, and every extra field except the Zip64
/// one, whose offset stops being true the moment anything moves.
#[derive(Clone, Debug, Default)]
struct Kept {
    made_by: u16,
    needed: u16,
    flags: u16,
    method: u16,
    time: u16,
    date: u16,
    internal: u16,
    external: u32,
    extra: Vec<u8>,
    comment: Vec<u8>,
}

const EXTRA_ZIP64: u16 = 0x0001;
const EXTRA_UNICODE_PATH: u16 = 0x7075;

/// The extra fields of `extra` without the ones `drop` names. A field whose
/// declared length runs past the end is where the parse stops, and it is not
/// kept: no reader could have made sense of it either.
fn strip_extra(extra: &[u8], drop: &[u16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(extra.len());
    let mut at = 0usize;
    while extra.len() - at >= 4 {
        let id = u16::from_le_bytes([extra[at], extra[at + 1]]);
        let len = u16::from_le_bytes([extra[at + 2], extra[at + 3]]) as usize;
        let end = at + 4 + len;
        if end > extra.len() {
            break;
        }
        if !drop.contains(&id) {
            out.extend_from_slice(&extra[at..end]);
        }
        at = end;
    }
    out
}

fn has_extra(extra: &[u8], id: u16) -> bool {
    strip_extra(extra, &[id]).len() != strip_extra(extra, &[]).len()
}

impl<R: Read + Seek> ZipArchive<R> {
    pub fn open(mut source: R) -> Result<Self> {
        let (tail, pos_eocd, total) = read_tail(&mut source)?;
        let comment = eocd_comment(&tail, pos_eocd).to_vec();

        let locator = tail
            .get(..pos_eocd)
            .and_then(|before| find_backwards(before, SIG_LOC64));
        let at = total - tail.len() as u64 + pos_eocd as u64;
        let Directory {
            entries: n_entries,
            size: cd_size,
            offset: cd_offset,
            ..
        } = directory(&mut source, &tail, pos_eocd, locator, total, at)?;

        if n_entries > limits::MAX_ENTRIES {
            return Err(Error::Limit(format!("{n_entries} entries declared")));
        }
        if cd_offset > total || cd_size > total || cd_offset + cd_size > total {
            return Err(Error::Format(
                "the central directory falls outside the archive".into(),
            ));
        }

        source.seek(SeekFrom::Start(cd_offset))?;
        let mut cd = vec![0u8; cd_size as usize];
        source.read_exact(&mut cd)?;

        let mut entries_list = Vec::with_capacity(n_entries.min(4096) as usize);
        let mut kept = Vec::with_capacity(entries_list.capacity());
        let mut c = Cursor::new(&cd);
        // Every header the directory holds, not only as many as the end record
        // counts: a writer that stores more than 65,535 entries without Zip64
        // records the count modulo 65,536, and an archive listed short would
        // lose the rest the first time it is rewritten.
        while c.remaining() >= CD_FIXED {
            let i = entries_list.len();
            if i as u64 >= limits::MAX_ENTRIES {
                return Err(Error::Limit(format!("more than {i} entries")));
            }
            match read_central(&mut c) {
                Ok((e, k)) => {
                    entries_list.push(e);
                    kept.push(k);
                }
                Err(e) => {
                    return Err(Error::Format(format!(
                        "entry {i} of the central directory: {e}"
                    )))
                }
            }
        }
        let found = entries_list.len() as u64;
        if found != n_entries && found % 0x1_0000 != n_entries % 0x1_0000 {
            return Err(Error::Format(format!(
                "the central directory holds {found} entries where its end record says {n_entries}"
            )));
        }
        reject_overlaps(&entries_list)?;

        Ok(ZipArchive {
            source,
            entries_list,
            kept,
            comment,
        })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries_list
    }

    pub fn comment(&self) -> String {
        decode_comment(&self.comment, false)
    }

    pub fn entry_comment(&self, idx: usize) -> Option<String> {
        let k = self.kept.get(idx).filter(|k| !k.comment.is_empty())?;
        Some(decode_comment(&k.comment, k.flags & 0x800 != 0))
    }

    pub fn len(&self) -> usize {
        self.entries_list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries_list.is_empty()
    }

    pub fn extract_to<W: Write>(&mut self, idx: usize, dest: W) -> Result<u64> {
        self.extract_to_with(idx, dest, None)
    }

    pub fn extract_to_with<W: Write>(
        &mut self,
        idx: usize,
        dest: W,
        password: Option<&str>,
    ) -> Result<u64> {
        let e = self
            .entries_list
            .get(idx)
            .ok_or_else(|| Error::Format(format!("no such entry: {idx}")))?
            .clone();
        extract_entry_with(&mut self.source, &e, dest, password)
    }

    pub fn has_encrypted(&self) -> bool {
        self.entries_list.iter().any(|e| e.encrypted)
    }
}

// Takes its own reader instead of borrowing the archive, so several threads
// can each open the file and pull a different entry at the same time. A ZIP is
// random access through its central directory, which is what makes that
// possible at all.
pub fn extract_entry<R: Read + Seek, W: Write>(source: &mut R, e: &Entry, dest: W) -> Result<u64> {
    extract_entry_with(source, e, dest, None)
}

pub fn extract_entry_with<R: Read + Seek, W: Write>(
    source: &mut R,
    e: &Entry,
    dest: W,
    password: Option<&str>,
) -> Result<u64> {
    let (crc_val, written) = extract_inner(source, e, dest, password)?;

    // AE-2 stores a zero CRC on purpose, and the HMAC has already spoken for
    // the contents. AE-1 keeps the real one, so a non-zero value still gets
    // checked either way.
    if !(e.encrypted && e.crc32 == Some(0)) && Some(crc_val) != e.crc32 {
        return Err(Error::Integrity {
            name: e.name.clone(),
            expected: e.crc32.unwrap_or(0),
            found: crc_val,
        });
    }
    if written != e.size {
        return Err(Error::Format(format!(
            "'{}': expected {} bytes but produced {written}",
            e.name, e.size
        )));
    }
    Ok(written)
}

// An AE-2 entry carries no CRC of its own, so rewriting it as a plain entry
// means working the checksum out first, and the only way to do that is to
// decompress the whole thing. Nothing is kept: it goes straight to a sink.
pub fn checksum_entry<R: Read + Seek>(
    source: &mut R,
    e: &Entry,
    password: Option<&str>,
) -> Result<u32> {
    Ok(extract_inner(source, e, io::sink(), password)?.0)
}

// Says whether a password can open the archive, reading only the few bytes at
// the front of the first encrypted entry. It is a check and not a proof: AES
// stores two verifier bytes and ZipCrypto one, so a wrong password gets through
// once in 65536 or once in 256. What it buys is telling somebody the password
// is wrong when they type it, rather than when they extract.
pub fn check_password<R: Read + Seek>(
    source: &mut R,
    entries: &[Entry],
    password: &str,
) -> Result<()> {
    let Some(e) = entries.iter().find(|e| e.encrypted && !e.is_dir) else {
        return Ok(());
    };
    let (mut bounded, crypt) = open_data(source, e)?;
    match crypt {
        Crypt::Aes { strength } => {
            unlock(&mut bounded, e, strength, Some(password))?;
        }
        Crypt::Zip { check } => {
            zipcrypto::open(&mut bounded, password, check, &e.name)?;
        }
        Crypt::None => {}
    }
    Ok(())
}

// Decrypts without decompressing, which is what changing a password comes down
// to. WinZip AES encrypts the already compressed bytes, so taking the
// encryption off gives back the exact deflate stream that was there before:
// there is nothing to compress again.
pub fn copy_compressed<R: Read + Seek, W: Write + ?Sized>(
    source: &mut R,
    e: &Entry,
    dest: &mut W,
    password: Option<&str>,
) -> Result<u64> {
    let (mut bounded, crypt) = open_data(source, e)?;
    let strength = match crypt {
        Crypt::None => return Ok(io::copy(&mut bounded, dest)?),
        Crypt::Zip { check } => {
            let pw = need_password(e, password)?;
            let mut reader = zipcrypto::open(&mut bounded, pw, check, &e.name)?;
            return Ok(io::copy(&mut reader, dest)?);
        }
        Crypt::Aes { strength } => strength,
    };
    let (keys, cipher_len) = unlock(&mut bounded, e, strength, password)?;
    let mut reader = aes::AesReader::new(&mut bounded, &keys, cipher_len)?;
    let n = io::copy(&mut reader, dest)?;
    let computed = reader.finish()?;
    let mut auth = [0u8; aes::AUTH_CODE];
    bounded.read_exact(&mut auth)?;
    if !aes::auth_matches(&computed, &auth) {
        return Err(Error::Tampered {
            name: e.name.clone(),
        });
    }
    Ok(n)
}

/// The DOS date and time in an entry's local header, as `(date, time)`, for
/// `ZipWriter::copy_entry`.
pub fn dos_stamp<R: Read + Seek>(source: &mut R, e: &Entry) -> Result<(u16, u16)> {
    source.seek(SeekFrom::Start(e.offset))?;
    let mut lfh = [0u8; LFH_FIXED];
    source.read_exact(&mut lfh)?;
    let mut c = Cursor::new(&lfh);
    if c.u32le("local header signature")? != SIG_LFH {
        return Err(Error::Format(format!(
            "'{}': no local header at offset {}",
            e.name, e.offset
        )));
    }
    c.skip(6, "version, flags and method")?;
    let time_val = c.u16le("time")?;
    let date_val = c.u16le("date")?;
    Ok((date_val, time_val))
}

// Reads the local header, checks it agrees with the central directory, and
// hands back a reader stopped at the end of this entry's data.
fn open_data<'a, R: Read + Seek>(
    source: &'a mut R,
    e: &Entry,
) -> Result<(io::Take<&'a mut R>, Crypt)> {
    source.seek(SeekFrom::Start(e.offset))?;
    let mut lfh = [0u8; LFH_FIXED];
    source.read_exact(&mut lfh)?;
    let mut c = Cursor::new(&lfh);
    if c.u32le("local header signature")? != SIG_LFH {
        return Err(Error::Format(format!(
            "'{}': no local header at offset {}",
            e.name, e.offset
        )));
    }
    c.skip(2, "version")?;
    let flags = c.u16le("flags")?;
    let method_code = c.u16le("method")?;
    let time_val = c.u16le("time")?;
    c.skip(2, "date")?;
    let crc_val = c.u32le("crc32")?;
    c.skip(8, "sizes")?;
    let n_len = c.u16le("name length")? as u64;
    let x_len = c.u16le("extra field length")? as u64;

    // A streamed entry has no CRC yet when its header is written, so the byte
    // that checks the password is taken from the modification time instead.
    let mut crypt = if flags & 1 == 0 {
        Crypt::None
    } else if method_code == aes::METHOD_AE {
        Crypt::Aes {
            strength: aes::STRENGTH_256,
        }
    } else {
        Crypt::Zip {
            check: if flags & 8 != 0 {
                (time_val >> 8) as u8
            } else {
                (crc_val >> 24) as u8
            },
        }
    };
    if e.encrypted != !matches!(crypt, Crypt::None) {
        return Err(Error::Format(format!(
            "'{}': the local header and the central directory disagree on encryption",
            e.name
        )));
    }

    // The key size decides how long the salt is, so it is read from the 0x9901
    // field in this header, the one that travels with the data, then from the
    // central directory. Only without either is AES-256, the common case,
    // assumed; a wrong guess fails the verifier and the authentication code.
    if let Crypt::Aes { strength } = &mut crypt {
        source.seek(SeekFrom::Current(n_len as i64))?;
        let mut extra = vec![0u8; x_len as usize];
        source.read_exact(&mut extra)?;
        *strength = aes::parse_extra(&extra)
            .map(|info| info.strength)
            .or(e.aes_strength)
            .unwrap_or(aes::STRENGTH_256);
    }

    let data_start = e.offset + LFH_FIXED as u64 + n_len + x_len;
    source.seek(SeekFrom::Start(data_start))?;
    Ok((source.take(e.compressed_size), crypt))
}

// Which password scheme an entry uses, taken from its local header: AES hides
// the real compression method behind method 99, everything else with the
// encryption flag set is the old PKWARE cipher.
enum Crypt {
    None,
    Aes { strength: u8 },
    Zip { check: u8 },
}

fn need_password<'a>(e: &Entry, password: Option<&'a str>) -> Result<&'a str> {
    password.ok_or_else(|| {
        Error::Unsupported(format!("'{}' is encrypted and needs a password", e.name))
    })
}

// Eats the salt and the verifier off the front of the entry and returns the
// keys, plus how many bytes of ciphertext follow before the authentication
// code. A wrong password stops here, before anything is decrypted.
fn unlock<R: Read>(
    bounded: &mut R,
    e: &Entry,
    strength: u8,
    password: Option<&str>,
) -> Result<(aes::Keys, u64)> {
    let pw = need_password(e, password)?;
    let (salt_len, _) = aes::sizes(strength)
        .ok_or_else(|| Error::Unsupported(format!("'{}': AES strength {strength}", e.name)))?;
    let cipher_len = e
        .compressed_size
        .checked_sub((salt_len + aes::VERIFIER + aes::AUTH_CODE) as u64)
        .ok_or_else(|| {
            Error::Format(format!(
                "'{}': {} bytes, shorter than its own AES header",
                e.name, e.compressed_size
            ))
        })?;
    let mut salt = [0u8; aes::SALT_256];
    let salt = &mut salt[..salt_len];
    bounded.read_exact(salt)?;
    let mut given = [0u8; aes::VERIFIER];
    bounded.read_exact(&mut given)?;

    let keys = aes::derive_with(pw, salt, strength)?;
    if !aes::verifier_matches(&keys, &given) {
        return Err(Error::Format(format!("'{}': wrong password", e.name)));
    }
    Ok((keys, cipher_len))
}

fn extract_inner<R: Read + Seek, W: Write>(
    source: &mut R,
    e: &Entry,
    dest: W,
    password: Option<&str>,
) -> Result<(u32, u64)> {
    let (mut bounded, crypt) = open_data(source, e)?;
    let mut cw = CrcWriter::new(dest);

    if let Crypt::Zip { check } = crypt {
        let pw = need_password(e, password)?;
        let reader = zipcrypto::open(&mut bounded, pw, check, &e.name)?;
        decompress_into(reader, e.method, &mut cw, e.size)?;
    } else if let Crypt::Aes { strength } = crypt {
        let (keys, cipher_len) = unlock(&mut bounded, e, strength, password)?;
        let reader = aes::AesReader::new(&mut bounded, &keys, cipher_len)?;
        let reader = decompress_into(reader, e.method, &mut cw, e.size)?;
        let computed = reader.finish()?;

        // The authentication code sits after the ciphertext, so it can only be
        // checked once everything has already been written out. Whoever called
        // this must throw away what it wrote if this fails: the bytes came from
        // a key that verified, but nothing so far proves they were not altered.
        let mut auth = [0u8; aes::AUTH_CODE];
        bounded.read_exact(&mut auth)?;
        if !aes::auth_matches(&computed, &auth) {
            return Err(Error::Tampered {
                name: e.name.clone(),
            });
        }
    } else {
        decompress_into(bounded, e.method, &mut cw, e.size)?;
    }

    let (_, crc_val, written) = cw.finalize();
    Ok((crc_val, written))
}

/// Refuses entries whose data share bytes. No writer produces them; they are
/// how a few kilobytes are made to extract to terabytes, every entry naming
/// the same compressed data. Each entry spans at least its fixed local header
/// and its compressed size from where it starts.
fn reject_overlaps(entries: &[Entry]) -> Result<()> {
    let mut spans: Vec<(u64, u64)> = entries
        .iter()
        .map(|e| {
            let end = e
                .offset
                .saturating_add(LFH_FIXED as u64)
                .saturating_add(e.compressed_size);
            (e.offset, end)
        })
        .collect();
    spans.sort_unstable();
    for pair in spans.windows(2) {
        if pair[1].0 < pair[0].1 {
            return Err(Error::Format(format!(
                "two entries share the data at offset {}",
                pair[1].0
            )));
        }
    }
    Ok(())
}

// Hands the reader back afterwards, which is what lets the encrypted path get
// its AES reader out to ask it for the authentication code. A decompressor may
// stop before the end of its input, so the reader is not necessarily drained.
// Nothing past one byte more than the entry declares is decompressed: that
// byte is enough to tell the entry lied, and a bomb stops there instead of
// when the disk is full.
fn decompress_into<Rd: Read, W: Write>(
    src: Rd,
    method_code: Method,
    cw: &mut CrcWriter<W>,
    declared: u64,
) -> Result<Rd> {
    let limit = declared.saturating_add(1);
    match method_code {
        Method::Lzma
        | Method::Lzma2
        | Method::Ppmd
        | Method::Other7z
        | Method::Lzx
        | Method::Quantum
        | Method::Lzh => Err(Error::Unsupported(format!("{} in ZIP", method_code.name()))),
        Method::Rar => Err(Error::Unsupported(
            "RAR is not a ZIP compression method".into(),
        )),
        Method::Store => {
            let mut a = src;
            io::copy(&mut (&mut a).take(limit), cw)?;
            Ok(a)
        }
        Method::Deflate => {
            let mut dec = flate2::read::DeflateDecoder::new(src);
            io::copy(&mut (&mut dec).take(limit), cw)?;
            Ok(dec.into_inner())
        }
        Method::Bzip2 => {
            let mut dec = bzip2::read::BzDecoder::new(src);
            io::copy(&mut (&mut dec).take(limit), cw)?;
            Ok(dec.into_inner())
        }
        Method::Zstd => {
            #[cfg(feature = "codecs-native")]
            {
                let mut dec = zstd::stream::read::Decoder::new(src).map_err(Error::Io)?;
                io::copy(&mut (&mut dec).take(limit), cw)?;
                Ok(dec.finish().into_inner())
            }
            #[cfg(not(feature = "codecs-native"))]
            {
                let _ = src;
                Err(Error::Unsupported(
                    "the entry uses Zstandard and this binary was built without it".into(),
                ))
            }
        }
    }
}

fn find_backwards(buf: &[u8], signature: u32) -> Option<usize> {
    let f = signature.to_le_bytes();
    if buf.len() < 4 {
        return None;
    }
    (0..=buf.len() - 4).rev().find(|&i| buf[i..i + 4] == f)
}

#[rustfmt::skip]
const CP437_HIGH: [char; 128] = [
    '\u{00C7}', '\u{00FC}', '\u{00E9}', '\u{00E2}', '\u{00E4}', '\u{00E0}', '\u{00E5}', '\u{00E7}',
    '\u{00EA}', '\u{00EB}', '\u{00E8}', '\u{00EF}', '\u{00EE}', '\u{00EC}', '\u{00C4}', '\u{00C5}',
    '\u{00C9}', '\u{00E6}', '\u{00C6}', '\u{00F4}', '\u{00F6}', '\u{00F2}', '\u{00FB}', '\u{00F9}',
    '\u{00FF}', '\u{00D6}', '\u{00DC}', '\u{00A2}', '\u{00A3}', '\u{00A5}', '\u{20A7}', '\u{0192}',
    '\u{00E1}', '\u{00ED}', '\u{00F3}', '\u{00FA}', '\u{00F1}', '\u{00D1}', '\u{00AA}', '\u{00BA}',
    '\u{00BF}', '\u{2310}', '\u{00AC}', '\u{00BD}', '\u{00BC}', '\u{00A1}', '\u{00AB}', '\u{00BB}',
    '\u{2591}', '\u{2592}', '\u{2593}', '\u{2502}', '\u{2524}', '\u{2561}', '\u{2562}', '\u{2556}',
    '\u{2555}', '\u{2563}', '\u{2551}', '\u{2557}', '\u{255D}', '\u{255C}', '\u{255B}', '\u{2510}',
    '\u{2514}', '\u{2534}', '\u{252C}', '\u{251C}', '\u{2500}', '\u{253C}', '\u{255E}', '\u{255F}',
    '\u{255A}', '\u{2554}', '\u{2569}', '\u{2566}', '\u{2560}', '\u{2550}', '\u{256C}', '\u{2567}',
    '\u{2568}', '\u{2564}', '\u{2565}', '\u{2559}', '\u{2558}', '\u{2552}', '\u{2553}', '\u{256B}',
    '\u{256A}', '\u{2518}', '\u{250C}', '\u{2588}', '\u{2584}', '\u{258C}', '\u{2590}', '\u{2580}',
    '\u{03B1}', '\u{00DF}', '\u{0393}', '\u{03C0}', '\u{03A3}', '\u{03C3}', '\u{00B5}', '\u{03C4}',
    '\u{03A6}', '\u{0398}', '\u{03A9}', '\u{03B4}', '\u{221E}', '\u{03C6}', '\u{03B5}', '\u{2229}',
    '\u{2261}', '\u{00B1}', '\u{2265}', '\u{2264}', '\u{2320}', '\u{2321}', '\u{00F7}', '\u{2248}',
    '\u{00B0}', '\u{2219}', '\u{00B7}', '\u{221A}', '\u{207F}', '\u{00B2}', '\u{25A0}', '\u{00A0}',
];

fn from_cp437(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| {
            if b.is_ascii() {
                b as char
            } else {
                CP437_HIGH[usize::from(b) - 0x80]
            }
        })
        .collect()
}

/// The times a zip keeps outside its header: the creation and access times it
/// has no room for, and the modification time again, exact and in UTC rather
/// than as two-second wall-clock time in an unknown zone.
#[derive(Default, PartialEq, Eq, Debug)]
struct Times {
    modified: Option<i64>,
    created: Option<i64>,
    accessed: Option<i64>,
}

/// A Windows FILETIME as seconds since 1970.
///
/// It counts hundreds of nanoseconds from the first day of 1601, which is a
/// unit and an epoch nothing else uses. Zero means "not recorded" rather than
/// the year 1601, which is what every tool that writes one of these means by
/// leaving it empty.
fn filetime_to_unix(ticks: u64) -> Option<i64> {
    if ticks == 0 {
        return None;
    }
    Some((ticks / 10_000_000) as i64 - 11_644_473_600)
}

/// Reads the modification, creation and access times out of an entry's extra fields.
///
/// Two spellings, because the two halves of the world that write zips do not
/// agree. Windows writes 0x000A, a block of three Windows FILETIMEs; the unix
/// tools write 0x5455, a flag byte saying which of the three are there followed
/// by that many 32-bit unix times. Neither is required and most archives carry
/// neither, so the answer is usually nothing at all.
///
/// Anything malformed is skipped rather than refused. These fields are a
/// courtesy from whoever wrote the archive and a wrong one is not a reason to
/// stop reading it.
fn read_times(extra: &[u8]) -> Times {
    let mut out = Times::default();
    let mut x = Cursor::new(extra);
    while x.remaining() >= 4 {
        let Ok(id) = x.u16le("extra field id") else {
            break;
        };
        let Ok(size_val) = x.u16le("extra field size") else {
            break;
        };
        let size_val = size_val as usize;
        if size_val > x.remaining() {
            break;
        }
        let Ok(body) = x.bytes(size_val, "extra field body") else {
            break;
        };
        match id {
            // NTFS: four reserved bytes, then tagged blocks. Tag 1 holds the
            // three times in the order the file system keeps them.
            0x000A => {
                let mut n = Cursor::new(body);
                if n.skip(4, "reserved").is_err() {
                    continue;
                }
                while n.remaining() >= 4 {
                    let (Ok(tag), Ok(len)) = (n.u16le("tag"), n.u16le("tag size")) else {
                        break;
                    };
                    let len = len as usize;
                    if len > n.remaining() {
                        break;
                    }
                    if tag == 0x0001 && len >= 24 {
                        let Ok(block) = n.bytes(len, "times") else {
                            break;
                        };
                        let mut t = Cursor::new(block);
                        if let Ok(v) = t.u64le("mtime") {
                            out.modified = filetime_to_unix(v);
                        }
                        if let Ok(v) = t.u64le("atime") {
                            out.accessed = filetime_to_unix(v);
                        }
                        if let Ok(v) = t.u64le("ctime") {
                            out.created = filetime_to_unix(v);
                        }
                        break;
                    }
                    if n.skip(len, "tag body").is_err() {
                        break;
                    }
                }
            }
            // Extended timestamp: one flag byte, then the times that are
            // present, always in the order modified, accessed, created.
            0x5455 => {
                let mut e = Cursor::new(body);
                let Ok(first) = e.bytes(1, "flags") else {
                    continue;
                };
                let flags = first[0];
                if flags & 1 != 0 && e.remaining() >= 4 {
                    if let Ok(v) = e.u32le("mtime") {
                        out.modified = Some(v as i32 as i64);
                    }
                }
                if flags & 2 != 0 && e.remaining() >= 4 {
                    if let Ok(v) = e.u32le("atime") {
                        out.accessed = Some(v as i32 as i64);
                    }
                }
                if flags & 4 != 0 && e.remaining() >= 4 {
                    if let Ok(v) = e.u32le("ctime") {
                        out.created = Some(v as i32 as i64);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
fn read_central_header(c: &mut Cursor<'_>) -> Result<Entry> {
    read_central(c).map(|(e, _)| e)
}

fn read_central(c: &mut Cursor<'_>) -> Result<(Entry, Kept)> {
    if c.u32le("central directory signature")? != SIG_CD {
        return Err(Error::Format("invalid entry signature".into()));
    }
    let made_by = c.u16le("version made by")?;
    let needed = c.u16le("version needed")?;
    let flags = c.u16le("flags")?;
    let method_code = c.u16le("method")?;
    let time_val = c.u16le("time")?;
    let date_val = c.u16le("date")?;
    let crc_val = c.u32le("crc32")?;
    let mut comp_size = c.u32le("compressed size")? as u64;
    let mut uncompressed = c.u32le("uncompressed size")? as u64;
    let n_len = c.u16le("name length")? as usize;
    let x_len = c.u16le("extra field length")? as usize;
    let k_len = c.u16le("comment length")? as usize;
    c.skip(2, "disk number")?;
    let internal = c.u16le("internal attributes")?;
    let ext_attr = c.u32le("external attributes")?;
    let mut offset = c.u32le("local offset")? as u64;

    if n_len > limits::MAX_NAME {
        return Err(Error::Limit(format!("name of {n_len} bytes")));
    }
    if x_len > limits::MAX_EXTRA {
        return Err(Error::Limit(format!("extra field of {x_len} bytes")));
    }

    let name_bytes = c.bytes(n_len, "name")?;
    let extra = c.bytes(x_len, "extra field")?;
    let comment = c.bytes(k_len, "comment")?;

    if uncompressed == 0xFFFF_FFFF || comp_size == 0xFFFF_FFFF || offset == 0xFFFF_FFFF {
        let mut x = Cursor::new(extra);
        while x.remaining() >= 4 {
            let id = x.u16le("extra field id")?;
            let size_val = x.u16le("extra field size")? as usize;
            if size_val > x.remaining() {
                break;
            }
            if id == 0x0001 {
                let mut z = Cursor::new(x.bytes(size_val, "Zip64 data")?);
                if uncompressed == 0xFFFF_FFFF && z.remaining() >= 8 {
                    uncompressed = z.u64le("uncompressed size (Zip64)")?;
                }
                if comp_size == 0xFFFF_FFFF && z.remaining() >= 8 {
                    comp_size = z.u64le("compressed size (Zip64)")?;
                }
                if offset == 0xFFFF_FFFF && z.remaining() >= 8 {
                    offset = z.u64le("offset (Zip64)")?;
                }
                break;
            }
            x.skip(size_val, "extra field")?;
        }
    }

    // Method 99 means WinZip AES, and the field no longer says how the entry
    // was compressed: the real method lives in the 0x9901 extra field.
    let aes_entry = method_code == aes::METHOD_AE;
    let encrypted = aes_entry || flags & 1 != 0;
    let zipcrypto = encrypted && !aes_entry;
    let (real_code, aes_strength) = if aes_entry {
        let info = aes::parse_extra(extra).ok_or_else(|| {
            Error::Format("entry says AES but carries no 0x9901 extra field".into())
        })?;
        if aes::sizes(info.strength).is_none() {
            return Err(Error::Unsupported(format!(
                "AES strength {} (AES-128, AES-192 and AES-256 are supported)",
                info.strength
            )));
        }
        (info.real_method, Some(info.strength))
    } else {
        (method_code, None)
    };

    let method = match real_code {
        0 => Method::Store,
        8 => Method::Deflate,
        12 => Method::Bzip2,
        93 => Method::Zstd,
        other => {
            return Err(Error::Unsupported(format!(
                "compression method {other} (store, deflate, bzip2 and zstd are supported)"
            )))
        }
    };

    let utf8 = flags & 0x800 != 0;
    let name = if utf8 {
        String::from_utf8_lossy(name_bytes).into_owned()
    } else {
        from_cp437(name_bytes)
    };
    let is_dir = name.ends_with('/') || name.ends_with('\\');
    let times = read_times(extra);

    let entry = Entry {
        name,
        raw_name: name_bytes.to_vec(),
        utf8,
        size: uncompressed,
        compressed_size: comp_size,
        method,
        crc32: Some(crc_val),
        is_dir,
        mtime: times
            .modified
            .filter(|t| *t > 0)
            .or_else(|| arca_core::dos_to_unix(date_val, time_val)),
        created: times.created,
        accessed: times.accessed,
        // The low byte of the external attributes is the DOS byte, whatever
        // system made the archive claims to be.
        attributes: (ext_attr & 0xFF) as u8,
        offset,
        encrypted,
        zipcrypto,
        aes_strength,
    };
    let kept = Kept {
        made_by,
        needed,
        flags,
        method: method_code,
        time: time_val,
        date: date_val,
        internal,
        external: ext_attr,
        extra: strip_extra(extra, &[EXTRA_ZIP64]),
        comment: comment.to_vec(),
    };
    Ok((entry, kept))
}

struct Record {
    name_str: Vec<u8>,
    crc_val: u32,
    comp_size: u64,
    uncompressed: u64,
    offset: u64,
    method_code: u16,
    date_val: u16,
    time_val: u16,
    is_directory: bool,
    encrypted: bool,
    real_method: u16,
    // Set when the entry came out of another archive, and then it wins over
    // everything above that the central directory would otherwise make up.
    kept: Option<Kept>,
}

pub struct ZipWriter<W: Write + Seek> {
    out: W,
    registros: Vec<Record>,
    pos: u64,
    stream_threads: usize,
    comment: Vec<u8>,
}

impl<W: Write + Seek> ZipWriter<W> {
    pub fn new(out: W) -> Self {
        ZipWriter {
            out,
            registros: Vec::new(),
            pos: 0,
            stream_threads: 0,
            comment: Vec::new(),
        }
    }

    /// A writer for an archive that begins where `out` stands now, after
    /// whatever was written before it, with every offset counted from the
    /// start of `out`, as `zip -A` leaves a self-extractor: standard tools
    /// then read the whole file as the archive.
    pub fn after(mut out: W) -> Result<Self> {
        let pos = out.stream_position()?;
        Ok(ZipWriter {
            pos,
            ..ZipWriter::new(out)
        })
    }

    // Plenty of readers take the last end record signature in the file as the
    // real one, so a new comment that holds one would make the archive end
    // somewhere else for them.
    pub fn set_comment(&mut self, comment: &[u8]) -> Result<()> {
        if comment.len() > MAX_COMMENT {
            return Err(Error::Limit(format!(
                "archive comment of {} bytes",
                comment.len()
            )));
        }
        if find_backwards(comment, SIG_EOCD).is_some() {
            return Err(Error::Format(
                "the archive comment holds an end of central directory signature".into(),
            ));
        }
        self.comment = comment.to_vec();
        Ok(())
    }

    pub fn add<R: Read>(
        &mut self,
        name_str: &str,
        data: R,
        codec: Codec,
        level: Level,
        mtime: Option<i64>,
    ) -> Result<()> {
        self.add_with_password(name_str, data, codec, level, mtime, None)
    }

    // With a password the entry is compressed first and encrypted after, which
    // is the order WinZip AES specifies: encrypting first would leave the
    // compressor nothing to find. The method field then says 99 and the real
    // compressor moves into the 0x9901 extra field.
    pub fn add_with_password<R: Read>(
        &mut self,
        name_str: &str,
        mut data: R,
        codec: Codec,
        level: Level,
        mtime: Option<i64>,
        password: Option<&str>,
    ) -> Result<()> {
        let (date_val, time_val) = arca_core::unix_to_dos(mtime.unwrap_or(0));
        let name_bytes = check_name(name_str)?;
        let method_code = method_of(codec);
        let offset = self.pos;
        let zip_code = method_code.code()?;
        let aes_extra = password.map(|_| aes::extra_field(zip_code));
        let stored_code = if aes_extra.is_some() {
            aes::METHOD_AE
        } else {
            zip_code
        };
        self.write_lfh(
            &name_bytes,
            stored_code,
            date_val,
            time_val,
            aes_extra.as_deref(),
            None,
        )?;
        let extra_offset = offset + LFH_FIXED as u64 + name_bytes.len() as u64;
        let extra_len = EXTRA_Z64 + aes_extra.as_ref().map_or(0, |x| x.len());

        let mut hasher = crc32fast::Hasher::new();

        let (comp_size, uncompressed, crc_val) = match password {
            None => {
                let (_, comp, un) = compress_stream(
                    &mut data,
                    &mut self.out,
                    method_code,
                    level,
                    &mut hasher,
                    self.stream_threads,
                )?;
                (comp, un, hasher.finalize())
            }
            Some(pw) => {
                let salt = aes::random_salt()?;
                let keys = aes::derive(pw, &salt);
                self.out.write_all(&salt)?;
                self.out.write_all(&aes::verifier_of(&keys))?;
                let sink = aes::AesWriter::new(&mut self.out, &keys)?;
                let (sink, cipher_len, un) = compress_stream(
                    &mut data,
                    sink,
                    method_code,
                    level,
                    &mut hasher,
                    self.stream_threads,
                )?;
                let (_, auth, _) = sink.finish();
                self.out.write_all(&auth)?;
                // AE-2 leaves the CRC field at zero on purpose: it would leak a
                // checksum of the plaintext, and the HMAC already does the job.
                (aes::OVERHEAD as u64 + cipher_len, un, 0)
            }
        };

        self.close_entry(
            name_bytes,
            offset,
            extra_offset,
            extra_len,
            crc_val,
            comp_size,
            uncompressed,
            method_code,
            date_val,
            time_val,
            name_str.ends_with('/'),
            aes_extra.is_some(),
        )
    }

    pub fn add_compressed(
        &mut self,
        name_str: &str,
        compressed: &[u8],
        crc_val: u32,
        uncompressed: u64,
        method_code: Method,
        mtime: Option<i64>,
    ) -> Result<()> {
        self.put_block(
            name_str,
            compressed,
            crc_val,
            uncompressed,
            method_code,
            mtime,
            false,
        )
    }

    // Takes a block already through `seal_block`, so the key derivation, which
    // is a thousand rounds of PBKDF2 per entry, happens wherever the caller
    // compressed it. Doing it here would put every one of them on one thread.
    pub fn add_sealed(
        &mut self,
        name_str: &str,
        sealed: &[u8],
        uncompressed: u64,
        method_code: Method,
        mtime: Option<i64>,
    ) -> Result<()> {
        self.put_block(name_str, sealed, 0, uncompressed, method_code, mtime, true)
    }

    // Writes an entry whose compressed bytes come from somewhere else, straight
    // through, with whatever encryption is asked for now rather than whatever it
    // had before. `body` is handed the sink and streams into it; nothing is held
    // in memory, so a password can be taken off a large archive without it.
    // `stamp` is the DOS date and time the entry had, from `dos_stamp`, kept
    // as written: rebuilding them from the entry's time would move every
    // entry whose exact time came from an extra field by the writer's zone.
    #[allow(clippy::too_many_arguments)]
    pub fn copy_entry<F>(
        &mut self,
        name_str: &str,
        crc_val: u32,
        uncompressed: u64,
        method_code: Method,
        stamp: (u16, u16),
        password: Option<&str>,
        body: F,
    ) -> Result<()>
    where
        F: FnOnce(&mut dyn Write) -> Result<u64>,
    {
        let (date_val, time_val) = stamp;
        let name_bytes = check_name(name_str)?;
        let offset = self.pos;
        let zip_code = method_code.code()?;
        let aes_extra = password.map(|_| aes::extra_field(zip_code));
        let stored_code = if aes_extra.is_some() {
            aes::METHOD_AE
        } else {
            zip_code
        };
        self.write_lfh(
            &name_bytes,
            stored_code,
            date_val,
            time_val,
            aes_extra.as_deref(),
            None,
        )?;
        let extra_offset = offset + LFH_FIXED as u64 + name_bytes.len() as u64;
        let extra_len = EXTRA_Z64 + aes_extra.as_ref().map_or(0, |x| x.len());

        let (comp_size, stored_crc) = match password {
            None => (body(&mut self.out)?, crc_val),
            Some(pw) => {
                let salt = aes::random_salt()?;
                let keys = aes::derive(pw, &salt);
                self.out.write_all(&salt)?;
                self.out.write_all(&aes::verifier_of(&keys))?;
                let mut sink = aes::AesWriter::new(&mut self.out, &keys)?;
                body(&mut sink)?;
                let (_, auth, written) = sink.finish();
                self.out.write_all(&auth)?;
                (aes::OVERHEAD as u64 + written, 0)
            }
        };

        self.close_entry(
            name_bytes,
            offset,
            extra_offset,
            extra_len,
            stored_crc,
            comp_size,
            uncompressed,
            method_code,
            date_val,
            time_val,
            name_str.ends_with('/'),
            password.is_some(),
        )
    }

    // Copies an entry of another archive across as it stands: its local header,
    // its compressed and possibly encrypted bytes, and what the central
    // directory said about it. Nothing is decrypted, so no password is needed
    // and an entry under the old PKWARE cipher stays under it. With `rename`
    // the name is the one thing that changes.
    //
    // An entry streamed with a data descriptor keeps flag bit 3: when it is set
    // the old cipher checks a password against the time instead of the CRC.
    // The descriptor is written afresh from the central directory's values
    // rather than parsed out of the source.
    fn copy_raw<R: Read + Seek>(
        &mut self,
        source: &mut R,
        e: &Entry,
        kept: &Kept,
        rename: Option<&str>,
    ) -> Result<()> {
        source.seek(SeekFrom::Start(e.offset))?;
        let mut lfh = [0u8; LFH_FIXED];
        source.read_exact(&mut lfh)?;
        let mut c = Cursor::new(&lfh);
        if c.u32le("local header signature")? != SIG_LFH {
            return Err(Error::Format(format!(
                "'{}': no local header at offset {}",
                e.name, e.offset
            )));
        }
        c.skip(2, "version")?;
        let local_flags = c.u16le("flags")?;
        c.skip(18, "method, time, checksum and sizes")?;
        let n_len = c.u16le("name length")? as usize;
        let x_len = c.u16le("extra field length")? as usize;
        let mut tail = vec![0u8; n_len + x_len];
        source.read_exact(&mut tail)?;
        let local_extra = &tail[n_len..];

        let (header, name_bytes, flags, cd_extra) = match rename {
            None => {
                let mut h = lfh.to_vec();
                h.extend_from_slice(&tail);
                (h, e.raw_name.clone(), kept.flags, kept.extra.clone())
            }
            Some(n) => {
                let name_bytes = check_name(n)?;
                let x = strip_extra(local_extra, &[EXTRA_UNICODE_PATH]);
                let mut h = lfh[..26].to_vec();
                h[6..8].copy_from_slice(&(local_flags | 0x800).to_le_bytes());
                h.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
                h.extend_from_slice(&(x.len() as u16).to_le_bytes());
                h.extend_from_slice(&name_bytes);
                h.extend_from_slice(&x);
                let cd_extra = strip_extra(&kept.extra, &[EXTRA_UNICODE_PATH]);
                (h, name_bytes, kept.flags | 0x800, cd_extra)
            }
        };

        let offset = self.pos;
        self.out.write_all(&header)?;
        let copied = io::copy(&mut source.take(e.compressed_size), &mut self.out)?;
        if copied != e.compressed_size {
            return Err(Error::Format(format!(
                "'{}': the archive ends inside this entry",
                e.name
            )));
        }
        let crc_val = e.crc32.unwrap_or(0);
        let mut written = header.len() as u64 + copied;
        if local_flags & 8 != 0 {
            let mut d = Vec::with_capacity(24);
            d.extend_from_slice(&SIG_DESCRIPTOR.to_le_bytes());
            d.extend_from_slice(&crc_val.to_le_bytes());
            if has_extra(local_extra, EXTRA_ZIP64) {
                d.extend_from_slice(&e.compressed_size.to_le_bytes());
                d.extend_from_slice(&e.size.to_le_bytes());
            } else {
                d.extend_from_slice(&(e.compressed_size as u32).to_le_bytes());
                d.extend_from_slice(&(e.size as u32).to_le_bytes());
            }
            self.out.write_all(&d)?;
            written += d.len() as u64;
        }
        self.pos = offset + written;
        self.registros.push(Record {
            name_str: name_bytes,
            crc_val,
            comp_size: e.compressed_size,
            uncompressed: e.size,
            offset,
            method_code: kept.method,
            date_val: kept.date,
            time_val: kept.time,
            is_directory: e.is_dir,
            encrypted: false,
            real_method: kept.method,
            kept: Some(Kept {
                flags,
                extra: cd_extra,
                ..kept.clone()
            }),
        });
        Ok(())
    }

    // Gives the entry just written the attributes, extra fields and comment
    // `kept` carried in another archive, for an entry that had to be copied
    // through `copy_entry` because its encryption changed. Its flags and its
    // AES field are the new ones.
    fn keep_metadata(&mut self, kept: &Kept) {
        if let Some(r) = self.registros.last_mut() {
            r.kept = Some(Kept {
                needed: 45,
                flags: if r.encrypted { 0x0801 } else { 0x0800 },
                method: r.method_code,
                extra: strip_extra(&kept.extra, &[EXTRA_ZIP64, aes::EXTRA_AE]),
                ..kept.clone()
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn put_block(
        &mut self,
        name_str: &str,
        body: &[u8],
        crc_val: u32,
        uncompressed: u64,
        method_code: Method,
        mtime: Option<i64>,
        encrypted: bool,
    ) -> Result<()> {
        let (date_val, time_val) = arca_core::unix_to_dos(mtime.unwrap_or(0));
        let name_bytes = check_name(name_str)?;
        let offset = self.pos;
        let zip_code = method_code.code()?;
        let aes_extra = encrypted.then(|| aes::extra_field(zip_code));
        let stored_code = if encrypted { aes::METHOD_AE } else { zip_code };
        let comp_size = body.len() as u64;
        let header = self.write_lfh(
            &name_bytes,
            stored_code,
            date_val,
            time_val,
            aes_extra.as_deref(),
            Some((crc_val, comp_size, uncompressed)),
        )?;
        self.out.write_all(body)?;
        self.pos = offset + header + comp_size;
        self.record(
            name_bytes,
            offset,
            crc_val,
            comp_size,
            uncompressed,
            method_code,
            date_val,
            time_val,
            name_str.ends_with('/'),
            encrypted,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn close_entry(
        &mut self,
        name_bytes: Vec<u8>,
        offset: u64,
        extra_offset: u64,
        extra_len: usize,
        crc_val: u32,
        comp_size: u64,
        uncompressed: u64,
        method_code: Method,
        date_val: u16,
        time_val: u16,
        is_directory: bool,
        encrypted: bool,
    ) -> Result<()> {
        let fin = extra_offset + extra_len as u64 + comp_size;
        let sat_u = uncompressed >= 0xFFFF_FFFF;
        let sat_c = comp_size >= 0xFFFF_FFFF;
        self.out.seek(SeekFrom::Start(offset + 14))?;
        self.out.write_all(&crc_val.to_le_bytes())?;
        self.out.write_all(
            &(if sat_c {
                0xFFFF_FFFFu32
            } else {
                comp_size as u32
            })
            .to_le_bytes(),
        )?;
        self.out.write_all(
            &(if sat_u {
                0xFFFF_FFFFu32
            } else {
                uncompressed as u32
            })
            .to_le_bytes(),
        )?;
        self.out.seek(SeekFrom::Start(extra_offset + 4))?;
        self.out.write_all(&uncompressed.to_le_bytes())?;
        self.out.write_all(&comp_size.to_le_bytes())?;
        self.out.seek(SeekFrom::Start(fin))?;
        self.pos = fin;
        self.record(
            name_bytes,
            offset,
            crc_val,
            comp_size,
            uncompressed,
            method_code,
            date_val,
            time_val,
            is_directory,
            encrypted,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn record(
        &mut self,
        name_bytes: Vec<u8>,
        offset: u64,
        crc_val: u32,
        comp_size: u64,
        uncompressed: u64,
        method_code: Method,
        date_val: u16,
        time_val: u16,
        is_directory: bool,
        encrypted: bool,
    ) -> Result<()> {
        self.registros.push(Record {
            name_str: name_bytes,
            crc_val,
            comp_size,
            uncompressed,
            offset,
            method_code: if encrypted {
                aes::METHOD_AE
            } else {
                method_code.code()?
            },
            date_val,
            time_val,
            is_directory,
            encrypted,
            real_method: method_code.code()?,
            kept: None,
        });
        Ok(())
    }

    // The Zip64 field goes first and keeps its fixed size, because close_entry
    // seeks straight back to it to patch the sizes once they are known. The AES
    // field, when there is one, goes after it so that offset stays put. With
    // `known` the checksum and sizes go in at once and nothing is patched
    // later. An entry whose sizes are known to fit in 32 bits then needs
    // no Zip64 field at all. Answers with the length of the header.
    fn write_lfh(
        &mut self,
        name_str: &[u8],
        method_code: u16,
        date_val: u16,
        time_val: u16,
        aes_extra: Option<&[u8]>,
        known: Option<(u32, u64, u64)>,
    ) -> Result<u64> {
        let (crc_val, comp_size, uncompressed) = known.unwrap_or((0, 0, 0));
        let short = |n: u64| n.min(0xFFFF_FFFF) as u32;
        let zip64 = known.is_none_or(|(_, c, u)| c >= 0xFFFF_FFFF || u >= 0xFFFF_FFFF);
        let extra_len = if zip64 { EXTRA_Z64 } else { 0 } + aes_extra.map_or(0, |x| x.len());
        let flags: u16 = if aes_extra.is_some() { 0x0801 } else { 0x0800 };
        let mut h = Vec::with_capacity(LFH_FIXED + name_str.len() + extra_len);
        h.extend_from_slice(&SIG_LFH.to_le_bytes());
        h.extend_from_slice(&45u16.to_le_bytes());
        h.extend_from_slice(&flags.to_le_bytes());
        h.extend_from_slice(&method_code.to_le_bytes());
        h.extend_from_slice(&time_val.to_le_bytes());
        h.extend_from_slice(&date_val.to_le_bytes());
        h.extend_from_slice(&crc_val.to_le_bytes());
        h.extend_from_slice(&short(comp_size).to_le_bytes());
        h.extend_from_slice(&short(uncompressed).to_le_bytes());
        h.extend_from_slice(&(name_str.len() as u16).to_le_bytes());
        h.extend_from_slice(&(extra_len as u16).to_le_bytes());
        h.extend_from_slice(name_str);
        if zip64 {
            h.extend_from_slice(&0x0001u16.to_le_bytes());
            h.extend_from_slice(&16u16.to_le_bytes());
            h.extend_from_slice(&uncompressed.to_le_bytes());
            h.extend_from_slice(&comp_size.to_le_bytes());
        }
        if let Some(x) = aes_extra {
            h.extend_from_slice(x);
        }
        self.out.write_all(&h)?;
        Ok(h.len() as u64)
    }

    pub fn finish(mut self) -> Result<W> {
        let cd_offset = self.pos;
        let mut cd_size = 0u64;

        for r in &self.registros {
            let sat_u = r.uncompressed >= 0xFFFF_FFFF;
            let sat_c = r.comp_size >= 0xFFFF_FFFF;
            let sat_o = r.offset >= 0xFFFF_FFFF;
            let extra: Vec<u8> = if sat_u || sat_c || sat_o {
                let cuerpo = 8 * (sat_u as usize + sat_c as usize + sat_o as usize);
                let mut e = Vec::with_capacity(4 + cuerpo);
                e.extend_from_slice(&0x0001u16.to_le_bytes());
                e.extend_from_slice(&(cuerpo as u16).to_le_bytes());
                if sat_u {
                    e.extend_from_slice(&r.uncompressed.to_le_bytes());
                }
                if sat_c {
                    e.extend_from_slice(&r.comp_size.to_le_bytes());
                }
                if sat_o {
                    e.extend_from_slice(&r.offset.to_le_bytes());
                }
                e
            } else {
                Vec::new()
            };
            // The reader looks the AES field up in the central directory, so it
            // has to be here too and not only in the local header.
            let mut extra = extra;
            let zip64 = !extra.is_empty();
            if r.encrypted {
                extra.extend_from_slice(&aes::extra_field(r.real_method));
            }
            let (made_by, needed, flags, internal, external, comment) = match &r.kept {
                Some(k) => {
                    extra.extend_from_slice(&k.extra);
                    let needed = if zip64 { k.needed.max(45) } else { k.needed };
                    (
                        k.made_by,
                        needed,
                        k.flags,
                        k.internal,
                        k.external,
                        &k.comment[..],
                    )
                }
                None => {
                    let mode: u32 = if r.is_directory { 0o040755 } else { 0o100644 };
                    let external = (mode << 16) | if r.is_directory { 0x10 } else { 0 };
                    let flags: u16 = if r.encrypted { 0x0801 } else { 0x0800 };
                    (0x031E, 45, flags, 0, external, &[][..])
                }
            };
            if extra.len() > u16::MAX as usize {
                return Err(Error::Limit(format!(
                    "extra field of {} bytes",
                    extra.len()
                )));
            }
            if comment.len() > u16::MAX as usize {
                return Err(Error::Limit(format!(
                    "entry comment of {} bytes",
                    comment.len()
                )));
            }

            let mut h = Vec::with_capacity(CD_FIXED + r.name_str.len() + extra.len());
            h.extend_from_slice(&SIG_CD.to_le_bytes());
            h.extend_from_slice(&made_by.to_le_bytes());
            h.extend_from_slice(&needed.to_le_bytes());
            h.extend_from_slice(&flags.to_le_bytes());
            h.extend_from_slice(&r.method_code.to_le_bytes());
            h.extend_from_slice(&r.time_val.to_le_bytes());
            h.extend_from_slice(&r.date_val.to_le_bytes());
            h.extend_from_slice(&r.crc_val.to_le_bytes());
            h.extend_from_slice(&(r.comp_size.min(0xFFFF_FFFF) as u32).to_le_bytes());
            h.extend_from_slice(&(r.uncompressed.min(0xFFFF_FFFF) as u32).to_le_bytes());
            h.extend_from_slice(&(r.name_str.len() as u16).to_le_bytes());
            h.extend_from_slice(&(extra.len() as u16).to_le_bytes());
            h.extend_from_slice(&(comment.len() as u16).to_le_bytes());
            h.extend_from_slice(&0u16.to_le_bytes());
            h.extend_from_slice(&internal.to_le_bytes());
            h.extend_from_slice(&external.to_le_bytes());
            h.extend_from_slice(&(r.offset.min(0xFFFF_FFFF) as u32).to_le_bytes());
            h.extend_from_slice(&r.name_str);
            h.extend_from_slice(&extra);
            h.extend_from_slice(comment);

            self.out.write_all(&h)?;
            cd_size += h.len() as u64;
        }

        let n = self.registros.len() as u64;
        let necesita_z64 =
            n >= u16::MAX as u64 || cd_offset >= 0xFFFF_FFFF || cd_size >= 0xFFFF_FFFF;

        if necesita_z64 {
            let z_off = cd_offset + cd_size;
            let mut z = Vec::with_capacity(76);
            z.extend_from_slice(&SIG_EOCD64.to_le_bytes());
            z.extend_from_slice(&44u64.to_le_bytes());
            z.extend_from_slice(&(0x031Eu16).to_le_bytes());
            z.extend_from_slice(&45u16.to_le_bytes());
            z.extend_from_slice(&0u32.to_le_bytes());
            z.extend_from_slice(&0u32.to_le_bytes());
            z.extend_from_slice(&n.to_le_bytes());
            z.extend_from_slice(&n.to_le_bytes());
            z.extend_from_slice(&cd_size.to_le_bytes());
            z.extend_from_slice(&cd_offset.to_le_bytes());
            z.extend_from_slice(&SIG_LOC64.to_le_bytes());
            z.extend_from_slice(&0u32.to_le_bytes());
            z.extend_from_slice(&z_off.to_le_bytes());
            z.extend_from_slice(&1u32.to_le_bytes());
            self.out.write_all(&z)?;
        }

        let mut e = Vec::with_capacity(EOCD_MIN);
        e.extend_from_slice(&SIG_EOCD.to_le_bytes());
        e.extend_from_slice(&0u16.to_le_bytes());
        e.extend_from_slice(&0u16.to_le_bytes());
        e.extend_from_slice(&(n.min(0xFFFF) as u16).to_le_bytes());
        e.extend_from_slice(&(n.min(0xFFFF) as u16).to_le_bytes());
        e.extend_from_slice(&(cd_size.min(0xFFFF_FFFF) as u32).to_le_bytes());
        e.extend_from_slice(&(cd_offset.min(0xFFFF_FFFF) as u32).to_le_bytes());
        e.extend_from_slice(&(self.comment.len() as u16).to_le_bytes());
        e.extend_from_slice(&self.comment);
        self.out.write_all(&e)?;
        self.out.flush()?;
        Ok(self.out)
    }
}

struct Counter<W: Write> {
    inner: W,
    written: u64,
}

impl<W: Write> Counter<W> {
    fn new(inner: W) -> Self {
        Counter { inner, written: 0 }
    }
}

impl<W: Write> Write for Counter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.written += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

// Pulls everything out of `data`, compresses it into `sink` and returns the
// sink back along with how many bytes came out and how many went in. It is
// generic over the sink so the same three arms serve a plain entry, where the
// sink is the file, and an encrypted one, where it is the AES writer.
fn compress_stream<R: Read, S: Write>(
    data: &mut R,
    sink: S,
    method_code: Method,
    level: Level,
    hasher: &mut crc32fast::Hasher,
    threads: usize,
) -> Result<(S, u64, u64)> {
    let mut counter = Counter::new(sink);
    let mut uncompressed = 0u64;
    let mut buf = vec![0u8; STREAM_BUF];

    match method_code {
        Method::Lzma
        | Method::Lzma2
        | Method::Bzip2
        | Method::Ppmd
        | Method::Other7z
        | Method::Lzx
        | Method::Quantum
        | Method::Lzh => {
            return Err(Error::Unsupported(format!("{} in ZIP", method_code.name())));
        }
        Method::Rar => {
            return Err(Error::Unsupported(
                "RAR is not a ZIP compression method".into(),
            ))
        }
        Method::Store => loop {
            let n = data.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            counter.write_all(&buf[..n])?;
            uncompressed += n as u64;
        },
        Method::Deflate => {
            let mut enc = deflate::deflater(counter, level);
            loop {
                let n = data.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
                enc.write_all(&buf[..n])?;
                uncompressed += n as u64;
            }
            counter = enc.finish()?;
        }
        Method::Zstd => {
            #[cfg(feature = "codecs-native")]
            {
                let mut enc = zstd::stream::write::Encoder::new(counter, level.to_zstd())
                    .map_err(Error::Io)?;
                enc.multithread(zstd_workers(threads)).map_err(Error::Io)?;
                loop {
                    let n = data.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    hasher.update(&buf[..n]);
                    enc.write_all(&buf[..n])?;
                    uncompressed += n as u64;
                }
                counter = enc.finish().map_err(Error::Io)?;
            }
            #[cfg(not(feature = "codecs-native"))]
            {
                let _ = (counter, threads);
                return Err(Error::Unsupported(
                    "this binary was built without Zstandard".into(),
                ));
            }
        }
    }

    let comp_size = counter.written;
    Ok((counter.inner, comp_size, uncompressed))
}

fn check_name(name_str: &str) -> Result<Vec<u8>> {
    let b = name_str.as_bytes().to_vec();
    if b.len() > limits::MAX_NAME {
        return Err(Error::Limit(format!("name of {} bytes", b.len())));
    }
    Ok(b)
}

fn method_of(c: Codec) -> Method {
    match c {
        Codec::Store => Method::Store,
        Codec::Deflate => Method::Deflate,
        Codec::Zstd => Method::Zstd,
    }
}

fn resolve_threads(requested: usize) -> usize {
    if requested > 0 {
        requested
    } else {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
    }
}

#[cfg(feature = "codecs-native")]
fn zstd_workers(threads: usize) -> u32 {
    // Reserve the caller's thread; zero workers compresses on the caller.
    (resolve_threads(threads) - 1).min(u32::MAX as usize) as u32
}

// Writes a copy of `archive` at `out` carrying a different password, or none.
//
// Nothing is compressed again. WinZip AES encrypts the already compressed
// bytes, so the deflate stream comes back out of the decryption exactly as it
// went in and is written straight through. What that costs instead is the
// checksum: an AE-2 entry stores a zero CRC, so the entry has to be decompressed
// once to work out the real one before it can be written as a plain entry.
//
// The copy is read back in full before this returns. Replacing an archive in
// place destroys the only copy of the data, and the caller can only make that
// safe if it knows the new file is sound first.
pub fn rewrite_password(
    archive: &std::path::Path,
    out: &std::path::Path,
    current: Option<&str>,
    new: Option<&str>,
    // Told how far along this is, and answers whether to carry on: false is
    // somebody pressing stop, and the rewrite gives up where it stands rather
    // than finishing a copy nobody is waiting for.
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
) -> Result<u64> {
    rewrite(
        archive,
        out,
        current,
        new,
        &|_| true,
        &keep_name,
        &[],
        &Comments::default(),
        notify,
    )
}

/// A file on disk waiting to go into an archive: where to read it from, the
/// name it takes inside, and how it should be compressed. The codec travels
/// with the file rather than sitting in the call so a paste can use whatever
/// the window is set to without the rewrite having to know about it.
pub struct Addition {
    // The file to read the bytes from, or nothing at all: a folder in a zip is
    // an entry with no contents and a slash on the end of its name, and there
    // is no file on disk behind one that somebody has just asked for.
    pub source: Option<std::path::PathBuf>,
    pub name: String,
    pub codec: Codec,
    pub level: Level,
}

/// Writes a copy of `archive` at `out` with `extra` added to it.
///
/// Built again rather than appended to for the same reason as
/// [`remove_entries`]: the central directory sits at the end and records where
/// every entry starts, so growing an archive in place still means writing that
/// directory out afresh. What is already in there is copied through without
/// going near a compressor; only the new files are compressed. A new file whose
/// name is already taken replaces the entry that had it, which is what dropping
/// something into a folder that already holds it means everywhere else.
pub fn add_entries(
    archive: &std::path::Path,
    out: &std::path::Path,
    password: Option<&str>,
    extra: &[Addition],
    // Told how far along this is, and answers whether to carry on: false is
    // somebody pressing stop, and the rewrite gives up where it stands rather
    // than finishing a copy nobody is waiting for.
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
) -> Result<u64> {
    // Compared with the separator the format actually specifies. Windows tools
    // write backslashes into zips, and an existing `a\b.txt` measured against a
    // new `a/b.txt` looks like a different file: the archive would come out
    // holding both, under one name, and which one anybody got back would be
    // whichever their unzipper happened to find first.
    let taken: std::collections::HashSet<String> = extra.iter().map(|a| slashed(&a.name)).collect();
    rewrite(
        archive,
        out,
        password,
        password,
        &|e| !taken.contains(&slashed(&e.name)),
        &keep_name,
        extra,
        &Comments::default(),
        notify,
    )
}

/// A name with the separator a zip is supposed to use. See [`add_entries`].
fn slashed(name: &str) -> String {
    name.replace('\\', "/")
}

/// Writes a copy of `archive` at `out` without the entries `keep` turns down.
///
/// A zip cannot have entries taken out of it in place: the central directory
/// records where every one of them starts, so removing bytes from the middle
/// moves everything after it. The archive is built again instead, and since
/// nothing is compressed a second time this costs a copy of the bytes that
/// survive and nothing else.
pub fn remove_entries(
    archive: &std::path::Path,
    out: &std::path::Path,
    password: Option<&str>,
    keep: &dyn Fn(&Entry) -> bool,
    // Told how far along this is, and answers whether to carry on: false is
    // somebody pressing stop, and the rewrite gives up where it stands rather
    // than finishing a copy nobody is waiting for.
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
) -> Result<u64> {
    rewrite(
        archive,
        out,
        password,
        password,
        keep,
        &keep_name,
        &[],
        &Comments::default(),
        notify,
    )
}

/// The name an entry keeps when nothing is being renamed.
fn keep_name(e: &Entry) -> String {
    e.name.clone()
}

/// Writes a copy of `archive` at `out` with every entry under whatever name
/// `name` gives it.
///
/// The same rebuild as [`remove_entries`], and for the same reason: an entry's
/// name is written twice, once beside the data and once in the central
/// directory at the end, and the second copy records how far into the file the
/// first one sits. Change the length of a name in place and every offset after
/// it is a lie. Nothing is compressed again; the bytes are copied through.
///
/// Renaming a folder is renaming everything under it, which is the caller's
/// business: `name` is asked about every entry, so a caller that wants a whole
/// branch moved answers for the branch.
pub fn rename_entries(
    archive: &std::path::Path,
    out: &std::path::Path,
    password: Option<&str>,
    name: &dyn Fn(&Entry) -> String,
    // Told how far along this is, and answers whether to carry on: false is
    // somebody pressing stop, and the rewrite gives up where it stands rather
    // than finishing a copy nobody is waiting for.
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
) -> Result<u64> {
    rewrite(
        archive,
        out,
        password,
        password,
        &|_| true,
        name,
        &[],
        &Comments::default(),
        notify,
    )
}

/// The comments a rewrite writes in place of the ones the archive had: its
/// own, and one entry's, found by name. An empty one clears it.
#[derive(Default)]
pub struct Comments<'a> {
    pub archive: Option<&'a [u8]>,
    pub entry: Option<(&'a str, &'a [u8])>,
}

/// Writes a copy of `archive` at `out` with the comments `comments` sets.
/// Every entry is copied through as it stands, encrypted or not, so no
/// password is needed. A folder answers to its name with or without the
/// slash, and a name that matches no entry is an error.
pub fn set_comments(
    archive: &std::path::Path,
    out: &std::path::Path,
    comments: &Comments<'_>,
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
) -> Result<u64> {
    rewrite(
        archive,
        out,
        None,
        None,
        &|_| true,
        &keep_name,
        &[],
        comments,
        notify,
    )
}

#[allow(clippy::too_many_arguments)]
fn rewrite(
    archive: &std::path::Path,
    out: &std::path::Path,
    current: Option<&str>,
    new: Option<&str>,
    keep: &dyn Fn(&Entry) -> bool,
    name: &dyn Fn(&Entry) -> String,
    extra: &[Addition],
    comments: &Comments<'_>,
    // Told how far along this is, and answers whether to carry on: false is
    // somebody pressing stop, and the rewrite gives up where it stands rather
    // than finishing a copy nobody is waiting for.
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
) -> Result<u64> {
    use rayon::prelude::*;
    use std::fs::File;
    use std::io::{BufReader, BufWriter};

    let source = ZipArchive::open(File::open(archive)?)?;
    // When the password stays what it was, every entry that survives is copied
    // as it stands, encrypted or not: a plain entry in an archive with a
    // password stays plain, an old PKWARE one is not turned into AES, and
    // nothing has to be decrypted to move it. The password, if there is one,
    // is only for the files being added, so it has to be the right one.
    let raw = current == new;
    if let (true, Some(pw)) = (raw, current) {
        check_password(&mut File::open(archive)?, &source.entries_list, pw)?;
    }
    let mut entries: Vec<(Entry, Kept)> = source
        .entries_list
        .into_iter()
        .zip(source.kept)
        .filter(|(e, _)| keep(e))
        .collect();
    if let Some((target, text)) = comments.entry {
        if text.len() > MAX_COMMENT {
            return Err(Error::Limit(format!(
                "entry comment of {} bytes",
                text.len()
            )));
        }
        let target = slashed(target);
        let target = target.trim_end_matches('/');
        let mut found = false;
        for (e, k) in entries.iter_mut() {
            if slashed(&e.name).trim_end_matches('/') == target {
                k.comment = text.to_vec();
                found = true;
            }
        }
        if !found {
            return Err(Error::Format(format!("no entry named '{target}'")));
        }
    }
    let total = entries.len() + extra.len();
    let mut w = ZipWriter::new(BufWriter::with_capacity(STREAM_BUF, File::create(out)?));
    // The archive's own comment goes through even when it holds an end record
    // signature: the reader already told the real record from it, and the
    // rewrite leaves other readers no worse off than the original did.
    match comments.archive {
        Some(text) => w.set_comment(text)?,
        None => w.comment = source.comment,
    }
    let mut bytes = 0u64;
    let mut src = BufReader::with_capacity(STREAM_BUF, File::open(archive)?);

    for (i, (e, k)) in entries.iter().enumerate() {
        if !notify(i, total, &e.name) {
            return Err(Error::Cancelled);
        }
        if raw {
            let renamed = name(e);
            let rename = (renamed != e.name).then_some(renamed.as_str());
            w.copy_raw(&mut src, e, k, rename)?;
            bytes += e.size;
            continue;
        }
        // Directories hold nothing, and no other tool encrypts them either.
        let pw = if e.is_dir { None } else { new };
        let crc = if e.encrypted && e.crc32 == Some(0) {
            let mut src = BufReader::with_capacity(STREAM_BUF, File::open(archive)?);
            checksum_entry(&mut src, e, current)?
        } else {
            e.crc32
                .ok_or_else(|| Error::Format("missing ZIP checksum".into()))?
        };
        let stamp = dos_stamp(&mut src, e)?;
        w.copy_entry(&name(e), crc, e.size, e.method, stamp, pw, |sink| {
            copy_compressed(&mut src, e, sink, current)
        })?;
        w.keep_metadata(k);
        bytes += e.size;
    }

    // The new ones last, so copying what was already there stays one straight
    // pass over the source file instead of one interleaved with compression.
    // The folders go first among them: they hold nothing, so there is nothing
    // to compress and nothing to wait for.
    let mut fresh: Vec<Source> = Vec::with_capacity(extra.len());
    for a in extra {
        let Some(from) = &a.source else {
            // A folder: nothing to read, nothing to compress, and the slash on
            // the end of the name is what makes it one.
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .map(|d| d.as_secs() as i64);
            w.add_with_password(&a.name, io::empty(), Codec::Store, Level::STORE, now, None)?;
            continue;
        };
        let meta = std::fs::metadata(from)?;
        fresh.push(Source {
            path: from.clone(),
            name: a.name.clone(),
            size: meta.len(),
            mtime: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0),
            codec: a.codec,
            level: a.level,
        });
    }
    // Dropping into an open archive compresses on every core, the same as
    // making one from nothing: it is the same work. What is already in the
    // archive is only copied through, so it costs no compression at all -- and
    // the count carries on from where that copying left it.
    let done = std::sync::atomic::AtomicUsize::new(total - fresh.len());
    bytes += write_in_parallel(&mut w, &fresh, 0, new, &done, total, notify)?;
    w.finish()?.flush()?;

    // Read back before anybody is told it worked. Rewriting somebody's archive
    // is the one place where a quiet mistake costs the original, so every entry
    // comes out again and its checksum is checked against what the archive
    // claims. Nothing is kept: it goes straight to a sink.
    //
    // On every core, like the rest of this: the entries do not depend on each
    // other, so each worker opens the finished file for itself and reads its
    // own. Not cancellable, unlike the writing -- by here the archive is whole,
    // and giving up would throw away a good one over the wait.
    let written: Vec<Entry> = ZipArchive::open(File::open(out)?)?
        .entries()
        .iter()
        .filter(|e| !e.is_dir)
        .cloned()
        .collect();
    // An encrypted entry copied across without a password cannot be opened to
    // check; what can be checked is that its header is where the directory
    // says and that all of its bytes are there.
    written.par_iter().try_for_each(|e| -> Result<()> {
        let mut source = BufReader::with_capacity(STREAM_BUF, File::open(out)?);
        if e.encrypted && new.is_none() {
            let (mut bounded, _) = open_data(&mut source, e)?;
            if io::copy(&mut bounded, &mut io::sink())? != e.compressed_size {
                return Err(Error::Format(format!("'{}' came out short", e.name)));
            }
            return Ok(());
        }
        extract_entry_with(&mut source, e, io::sink(), new)?;
        Ok(())
    })?;
    let _ = notify(total, total, "");
    Ok(bytes)
}

// Wraps an already compressed block the way an encrypted entry sits on disk:
// salt, password verifier, ciphertext and authentication code. Kept apart from
// the writer so it can run on whatever thread compressed the block.
pub fn seal_block(compressed: &[u8], password: &str) -> Result<Vec<u8>> {
    let mut body = compressed.to_vec();
    let (salt, verifier, auth) = aes::encrypt(password, &mut body)?;
    let mut out = Vec::with_capacity(body.len() + aes::OVERHEAD);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&verifier);
    out.extend_from_slice(&body);
    out.extend_from_slice(&auth);
    Ok(out)
}

#[cfg(feature = "codecs-native")]
const SCRATCH_MAX: usize = 1 << 20;

#[cfg(feature = "codecs-native")]
type Deflater = Option<(i32, libdeflater::Compressor, Vec<u8>)>;

#[cfg(feature = "codecs-native")]
type ZstdBulk = Option<(i32, zstd::bulk::Compressor<'static>)>;

#[cfg(feature = "codecs-native")]
thread_local! {
    static DEFLATER: std::cell::RefCell<Deflater> = const { std::cell::RefCell::new(None) };
    static ZSTD: std::cell::RefCell<ZstdBulk> = const { std::cell::RefCell::new(None) };
}

/// Deflates a block that is already in memory.
///
/// The same deflate everything reads -- what changes is who does the work.
/// libdeflate finds longer matches and spends the bits better than zlib, so at
/// the same nominal level it comes out both quicker and smaller; measured over
/// 327 MB of real data it was 3.90 s and 266.8 MB against 6.78 s and 269.3 MB.
/// The archive it produces is no different in kind: a plain deflate stream that
/// Windows, a phone and a twenty year old unzip all open.
///
/// It cannot work in a stream -- it wants the whole block -- which is why this
/// is the only place it is used. Anything too big to hold in memory is written
/// by the streaming path instead, and that one still goes through zlib.
///
/// Without the native codecs there is no libdeflate, and this is zlib doing the
/// same job a little slower. Nothing else changes.
fn deflate_block(data: &[u8], level: Level) -> Result<Vec<u8>> {
    #[cfg(feature = "codecs-native")]
    {
        // An empty entry is a real thing in an archive -- a file of nothing --
        // and it is the one input that leaves libdeflate no room to write even
        // the block header, so it comes back saying it does not fit. zlib takes
        // that one, and for nothing at all it costs nothing at all. A level
        // libdeflate does not know goes the same way: nothing fails here, it is
        // done by the other road.
        if !data.is_empty() {
            let n = level.to_libdeflate();
            if let Ok(lvl) = libdeflater::CompressionLvl::new(n) {
                // Data that will not compress comes out larger than it went in,
                // and the bound is there to cover that. If it somehow did not,
                // zlib finishes the job rather than the archive failing.
                let done = DEFLATER.with(|slot| {
                    let mut slot = slot.borrow_mut();
                    let (_, c, scratch) = match &mut *slot {
                        Some(kept) if kept.0 == n => kept,
                        other => other.insert((n, libdeflater::Compressor::new(lvl), Vec::new())),
                    };
                    let bound = c.deflate_compress_bound(data.len());
                    if bound > SCRATCH_MAX {
                        let mut out = vec![0u8; bound];
                        let n = c.deflate_compress(data, &mut out).ok()?;
                        out.truncate(n);
                        return Some(out);
                    }
                    scratch.resize(bound.max(scratch.len()), 0);
                    let n = c.deflate_compress(data, &mut scratch[..bound]).ok()?;
                    Some(scratch[..n].to_vec())
                });
                if let Some(out) = done {
                    return Ok(out);
                }
            }
        }
    }
    let mut e = deflate::deflater(Vec::new(), level);
    e.write_all(data)?;
    Ok(e.finish()?)
}

pub fn compress_block(data: &[u8], codec: Codec, level: Level) -> Result<(Vec<u8>, Method, u32)> {
    let crc_val = arca_core::crc32(data);
    match codec {
        Codec::Store => Ok((data.to_vec(), Method::Store, crc_val)),
        Codec::Deflate => Ok((deflate_block(data, level)?, Method::Deflate, crc_val)),
        Codec::Zstd => {
            #[cfg(feature = "codecs-native")]
            {
                let n = level.to_zstd();
                let c = ZSTD
                    .with(|slot| {
                        let mut slot = slot.borrow_mut();
                        let (_, c) = match &mut *slot {
                            Some(kept) if kept.0 == n => kept,
                            other => other.insert((n, zstd::bulk::Compressor::new(n)?)),
                        };
                        let mut out = c.compress(data)?;
                        out.shrink_to_fit();
                        Ok::<_, io::Error>(out)
                    })
                    .map_err(Error::Io)?;
                Ok((c, Method::Zstd, crc_val))
            }
            #[cfg(not(feature = "codecs-native"))]
            {
                Err(Error::Unsupported(
                    "this binary was built without Zstandard".into(),
                ))
            }
        }
    }
}

/// A file on its way into a new archive: where to read it from, the name it
/// takes inside, and what its own metadata said.
///
/// The size is here because the scheduling has to know it before anything is
/// read, and the time because an archive that forgets when a file was written
/// has lost something the file had.
///
/// A name ending in `/` is a folder, stored as an entry of its own so that an
/// empty one is not lost; nothing is read from its path.
pub struct Source {
    pub path: std::path::PathBuf,
    pub name: String,
    pub size: u64,
    pub mtime: i64,
    // The codec travels with the file rather than sitting in the call, so a
    // paste into an open archive can use whatever the window is set to without
    // the rewrite having to know about it. See [`Addition`].
    pub codec: Codec,
    pub level: Level,
}

/// How much of the uncompressed data one thread is allowed to be holding.
///
/// Compressing in parallel means several files are in memory at once, and
/// without a ceiling a folder of big files would ask for all of them at the
/// same time. This is the ceiling per thread; files are only taken up while
/// what is in flight stays under it.
const IN_FLIGHT_PER_THREAD: u64 = 32 * 1024 * 1024;

struct Flow<T> {
    next: usize,
    held: u64,
    ready: Vec<Option<T>>,
    stop: bool,
    lost: bool,
}

struct Lost<'a, T>(&'a std::sync::Mutex<Flow<T>>, &'a std::sync::Condvar);

impl<T> Drop for Lost<'_, T> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let mut flow = self.0.lock().unwrap_or_else(|e| e.into_inner());
            flow.stop = true;
            flow.lost = true;
            self.1.notify_all();
        }
    }
}

/// Runs `work` for every index on `threads` threads and hands each result to
/// `take`, on the calling thread, in index order.
///
/// Indices are taken up in order, and one is only taken while the `weights`
/// of those taken and not yet handed over stay within `budget`, or when
/// nothing is held at all, so a single item larger than the budget still
/// gets through on its own. That keeps memory bounded however far `take`
/// falls behind. The first error `take` returns stops everything: no index
/// is taken up after it, and it is what this answers with.
fn in_order<T: Send>(
    weights: &[u64],
    budget: u64,
    threads: usize,
    work: impl Fn(usize) -> T + Sync,
    mut take: impl FnMut(usize, T) -> Result<()>,
) -> Result<()> {
    use std::sync::{Condvar, Mutex};
    let n = weights.len();
    let flow = Mutex::new(Flow {
        next: 0,
        held: 0,
        ready: (0..n).map(|_| None).collect(),
        stop: false,
        lost: false,
    });
    let (room, arrived) = (Condvar::new(), Condvar::new());
    let lock = || flow.lock().unwrap_or_else(|e| e.into_inner());
    std::thread::scope(|scope| {
        for _ in 0..threads.clamp(1, n.max(1)) {
            scope.spawn(|| {
                let _lost = Lost(&flow, &arrived);
                loop {
                    let i = {
                        let mut f = lock();
                        loop {
                            if f.stop || f.next >= n {
                                return;
                            }
                            let w = weights[f.next];
                            if f.held == 0 || f.held.saturating_add(w) <= budget {
                                break;
                            }
                            f = room.wait(f).unwrap_or_else(|e| e.into_inner());
                        }
                        let i = f.next;
                        f.next += 1;
                        f.held = f.held.saturating_add(weights[i]);
                        i
                    };
                    let out = work(i);
                    lock().ready[i] = Some(out);
                    arrived.notify_all();
                }
            });
        }
        let result = (0..n).try_for_each(|i| {
            let out = {
                let mut f = lock();
                loop {
                    if let Some(out) = f.ready[i].take() {
                        break out;
                    }
                    if f.lost {
                        return Err(Error::Format("a compression thread stopped".into()));
                    }
                    f = arrived.wait(f).unwrap_or_else(|e| e.into_inner());
                }
            };
            let taken = take(i, out);
            lock().held -= weights[i];
            room.notify_all();
            taken
        });
        lock().stop = true;
        room.notify_all();
        result
    })
}

enum Ready {
    Block(Vec<u8>, Method, u32, u64),
    Stream,
}

/// Writes a new archive at `out` holding `files`, compressing on every core.
///
/// This is what makes a zip worth having over the formats that pack everything
/// into one stream: each entry is compressed on its own, so a hundred files can
/// go through a hundred compressions at once and only the writing is left to a
/// single thread. Nothing about the file that comes out says it was made this
/// way -- it is an ordinary zip.
///
/// Files are read ahead of the writer only while what is in flight stays
/// within a budget, so the memory held at once stays bounded, and one too big
/// for the whole budget is streamed straight through instead.
/// Streaming deflate uses a single core; zstd shares the requested thread budget
/// with the streaming caller.
///
/// Sealing happens inside the worker on purpose: deriving the key is a thousand
/// rounds of PBKDF2 per entry, and doing it back in the writer would put all of
/// them on one thread.
///
/// `notify` is told how many files are finished and answers whether to carry
/// on; a no gives up with [`Error::Cancelled`]. `threads` at zero means every
/// core.
///
/// Nothing is left behind when it does not finish. Half an archive is not a
/// small archive, it is a file that opens to an error, and leaving one sitting
/// where a good one was asked for is worse than leaving nothing: it looks like
/// it worked.
pub fn create_zip(
    out: &std::path::Path,
    files: &[Source],
    threads: usize,
    password: Option<&str>,
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
) -> Result<()> {
    let outcome = write_zip(out, files, threads, password, notify);
    if outcome.is_err() {
        // After `write_zip` has returned, so the handle it was writing through
        // is closed: Windows will not remove a file anybody still has open.
        let _ = std::fs::remove_file(out);
    }
    outcome
}

fn write_zip(
    out: &std::path::Path,
    files: &[Source],
    threads: usize,
    password: Option<&str>,
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
) -> Result<()> {
    let f = std::fs::File::create(out)?;
    let w = io::BufWriter::with_capacity(STREAM_BUF, f);
    create_zip_into(w, files, threads, password, notify)?.flush()?;
    Ok(())
}

/// [`create_zip`] into any seekable writer, which it hands back once the
/// archive is complete. The archive begins where the writer stands, see
/// [`ZipWriter::after`]. Cleaning up after a failure is left to the caller.
pub fn create_zip_into<W: Write + Seek>(
    out: W,
    files: &[Source],
    threads: usize,
    password: Option<&str>,
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
) -> Result<W> {
    let mut w = ZipWriter::after(out)?;
    let total = files.len();
    let done = std::sync::atomic::AtomicUsize::new(0);
    write_in_parallel(&mut w, files, threads, password, &done, total, notify)?;
    let out = w.finish()?;
    let _ = notify(total, total, "");
    Ok(out)
}

/// Compresses `files` on every core and writes them into `w` in order.
///
/// This is what makes a zip worth having over the formats that pack everything
/// into one stream: each entry is compressed on its own, so a hundred files can
/// go through a hundred compressions at once and only the writing is left to a
/// single thread. Nothing about the file that comes out says it was made this
/// way -- it is an ordinary zip.
///
/// Files are read ahead of the writer only while what is in flight stays
/// within a budget, so the memory held at once stays bounded, and one too big
/// for the whole budget is streamed straight through instead.
/// Streaming deflate uses a single core; zstd shares the requested thread budget
/// with the streaming caller.
///
/// Sealing happens inside the worker on purpose: deriving the key is a thousand
/// rounds of PBKDF2 per entry, and doing it back in the writer would put all of
/// them on one thread.
///
/// `done` and `total` are how far along the whole job is, not just this call:
/// adding to an archive copies what was already in it first, and the count has
/// to carry on from there. Answers with the uncompressed bytes written.
fn write_in_parallel<W: Write + Seek>(
    w: &mut ZipWriter<W>,
    files: &[Source],
    threads: usize,
    password: Option<&str>,
    done: &std::sync::atomic::AtomicUsize,
    total: usize,
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
) -> Result<u64> {
    use std::sync::atomic::Ordering;

    let threads = resolve_threads(threads);
    let cap = IN_FLIGHT_PER_THREAD * threads as u64;
    w.stream_threads = threads;
    let folder = |s: &Source| s.name.ends_with('/');
    let weights: Vec<u64> = files
        .iter()
        .map(|s| if folder(s) { 0 } else { s.size.min(cap) })
        .collect();
    let mut bytes = 0u64;

    let compress = |i: usize| -> Result<Ready> {
        let s = &files[i];
        let (c, m, crc, size) = if folder(s) {
            (Vec::new(), Method::Store, 0, 0)
        } else {
            if s.size > cap {
                return Ok(Ready::Stream);
            }
            let data = std::fs::read(&s.path)?;
            let (c, m, crc) = compress_block(&data, s.codec, s.level)?;
            let size = data.len() as u64;
            drop(data);
            let c = match password {
                Some(pw) => seal_block(&c, pw)?,
                None => c,
            };
            (c, m, crc, size)
        };
        if !notify(done.fetch_add(1, Ordering::Relaxed) + 1, total, &s.name) {
            return Err(Error::Cancelled);
        }
        Ok(Ready::Block(c, m, crc, size))
    };
    in_order(&weights, cap, threads, compress, |i, ready| {
        let s = &files[i];
        match ready? {
            Ready::Stream => {
                if !notify(done.load(Ordering::Relaxed), total, &s.name) {
                    return Err(Error::Cancelled);
                }
                let source =
                    io::BufReader::with_capacity(STREAM_BUF, std::fs::File::open(&s.path)?);
                w.add_with_password(&s.name, source, s.codec, s.level, Some(s.mtime), password)?;
                done.fetch_add(1, Ordering::Relaxed);
                bytes += s.size;
            }
            Ready::Block(c, m, crc, size) => {
                match password {
                    Some(_) if !folder(s) => w.add_sealed(&s.name, &c, size, m, Some(s.mtime))?,
                    _ => w.add_compressed(&s.name, &c, crc, size, m, Some(s.mtime))?,
                }
                bytes += size;
            }
        }
        Ok(())
    })?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor as IoCursor;

    fn round_trip(codec: Codec, level: Level) {
        let content = b"Arca. ".repeat(5000);
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        w.add(
            "dir/file.txt",
            &content[..],
            codec,
            level,
            Some(1_700_000_000),
        )
        .unwrap();
        let buf = w.finish().unwrap().into_inner();

        let mut a = ZipArchive::open(IoCursor::new(buf)).unwrap();
        assert_eq!(a.len(), 1);
        assert_eq!(a.entries()[0].name, "dir/file.txt");
        assert_eq!(a.entries()[0].size, content.len() as u64);
        let mut out = Vec::new();
        a.extract_to(0, &mut out).unwrap();
        assert_eq!(out, content);
    }

    #[test]
    fn round_trip_deflate() {
        round_trip(Codec::Deflate, Level::NORMAL);
    }

    struct Seeks {
        inner: IoCursor<Vec<u8>>,
        seeks: usize,
    }

    impl Write for Seeks {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.inner.write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Seek for Seeks {
        fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
            self.seeks += 1;
            self.inner.seek(pos)
        }
    }

    #[test]
    fn blocks_already_compressed_are_written_without_seeking_back() {
        let bodies: Vec<Vec<u8>> = (0..20)
            .map(|i| format!("{i} ").repeat(i * 9).into_bytes())
            .collect();
        let mut w = ZipWriter::new(Seeks {
            inner: IoCursor::new(Vec::new()),
            seeks: 0,
        });
        for (i, body) in bodies.iter().enumerate() {
            let (c, m, crc) = compress_block(body, Codec::Deflate, Level::NORMAL).unwrap();
            w.add_compressed(&format!("f{i}"), &c, crc, body.len() as u64, m, None)
                .unwrap();
        }
        let sealed = seal_block(b"sealed", "pw").unwrap();
        w.add_sealed("sealed", &sealed, 6, Method::Store, None)
            .unwrap();
        let out = w.finish().unwrap();
        assert_eq!(out.seeks, 0);

        let buf = out.inner.into_inner();
        let mut a = ZipArchive::open(IoCursor::new(buf.clone())).unwrap();
        for (i, body) in bodies.iter().enumerate() {
            let at = a.entries()[i].offset as usize;
            let extra_len = u16::from_le_bytes([buf[at + 28], buf[at + 29]]);
            assert_eq!(extra_len, 0, "{}", a.entries()[i].name);
            let mut got = Vec::new();
            a.extract_to(i, &mut got).unwrap();
            assert_eq!(&got, body);
        }
        let mut got = Vec::new();
        a.extract_to_with(bodies.len(), &mut got, Some("pw"))
            .unwrap();
        assert_eq!(got, b"sealed");
    }

    #[test]
    fn a_local_header_keeps_its_zip64_field_when_a_size_needs_it() {
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        let big = 0x1_0000_0000u64;
        w.add_compressed("big", b"x", 0, big, Method::Store, None)
            .unwrap();
        let buf = w.finish().unwrap().into_inner();
        assert_eq!(&buf[18..26], &[1, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF]);
        assert_eq!(u16::from_le_bytes([buf[28], buf[29]]), EXTRA_Z64 as u16);
        let field = &buf[LFH_FIXED + 3..LFH_FIXED + 3 + EXTRA_Z64];
        assert_eq!(&field[..4], &[0x01, 0x00, 0x10, 0x00]);
        assert_eq!(field[4..12], big.to_le_bytes());
        assert_eq!(field[12..20], 1u64.to_le_bytes());
    }

    #[cfg(feature = "codecs-native")]
    #[test]
    fn round_trip_zstd() {
        round_trip(Codec::Zstd, Level::NORMAL);
    }

    #[test]
    fn round_trip_store() {
        round_trip(Codec::Store, Level::STORE);
    }

    /// Whoever deflated the block, zlib has to be able to read it back.
    ///
    /// That is the whole point of the change: the compressor is ours to choose,
    /// the format is not. So the test does not ask which one ran -- it inflates
    /// with flate2, which is a different implementation from the one that
    /// compressed, and checks the bytes came back. Empty input is in the list
    /// because it is the one case libdeflate refuses, and the block that will
    /// not compress is there because that is where the output grows.
    #[test]
    fn every_level_deflates_into_something_zlib_can_read() {
        use std::io::Read;
        let plain = b"Arca. ".repeat(5000);
        let mut noise = Vec::with_capacity(64 * 1024);
        let mut x: u32 = 0x1234_5678;
        while noise.len() < 64 * 1024 {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
            noise.extend_from_slice(&x.to_le_bytes());
        }
        let inputs: [&[u8]; 4] = [b"", b"a", &plain, &noise];
        for level in [Level::STORE, Level::FAST, Level::NORMAL, Level::BEST] {
            for want in inputs {
                let packed = deflate_block(want, level).unwrap();
                let mut got = Vec::new();
                flate2::read::DeflateDecoder::new(&packed[..])
                    .read_to_end(&mut got)
                    .unwrap();
                assert_eq!(got, want, "level {level:?}, {} bytes", want.len());
            }
        }
    }

    #[cfg(feature = "codecs-native")]
    #[test]
    fn a_kept_compressor_gives_the_bytes_a_fresh_one_would() {
        let text = b"a kept compressor and its scratch buffer ".repeat(60_000);
        let inputs: [&[u8]; 3] = [&text[..5_000], &text, &text[..70]];
        for level in [Level::NORMAL, Level::FAST, Level::BEST, Level::NORMAL] {
            for data in inputs {
                let n = level.to_libdeflate();
                let mut fresh =
                    libdeflater::Compressor::new(libdeflater::CompressionLvl::new(n).unwrap());
                let mut want = vec![0u8; fresh.deflate_compress_bound(data.len())];
                let len = fresh.deflate_compress(data, &mut want).unwrap();
                want.truncate(len);
                assert_eq!(deflate_block(data, level).unwrap(), want);

                let (zstd_got, ..) = compress_block(data, Codec::Zstd, level).unwrap();
                assert_eq!(
                    zstd_got,
                    zstd::bulk::compress(data, level.to_zstd()).unwrap()
                );
            }
        }
    }

    #[test]
    fn corrupt_crc_is_detected() {
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        w.add(
            "a.txt",
            &b"content original"[..],
            Codec::Store,
            Level::STORE,
            None,
        )
        .unwrap();
        let mut buf = w.finish().unwrap().into_inner();
        let p = LFH_FIXED + "a.txt".len() + EXTRA_Z64 + 3;
        buf[p] ^= 0xFF;
        let mut a = ZipArchive::open(IoCursor::new(buf)).unwrap();
        let r = a.extract_to(0, &mut Vec::new());
        assert!(matches!(r, Err(Error::Integrity { .. })), "{r:?}");
    }

    // extract_entry takes the entry and the reader separately so several
    // threads can pull from the same archive at once. That also means it can be
    // handed an entry that does not describe what is at that offset.
    #[test]
    fn extract_entry_with_an_entry_that_lies_does_not_panic() {
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        w.add("a.txt", &b"content"[..], Codec::Store, Level::STORE, None)
            .unwrap();
        let buf = w.finish().unwrap().into_inner();
        let real = ZipArchive::open(IoCursor::new(buf.clone()))
            .unwrap()
            .entries()[0]
            .clone();

        for seed in 0u64..500 {
            let mut e = real.clone();
            e.offset = seed.wrapping_mul(2_654_435_761) % (buf.len() as u64 + 64);
            e.compressed_size = seed.wrapping_mul(97) % 4096;
            e.size = seed.wrapping_mul(31) % 4096;
            e.crc32 = Some(seed as u32);
            let mut source = IoCursor::new(buf.clone());
            let r = extract_entry(&mut source, &e, &mut Vec::new());
            assert!(r.is_err() || e.offset == real.offset, "{r:?}");
        }
    }

    #[test]
    fn extract_entry_pulls_the_same_bytes_as_the_archive() {
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        for i in 0..8 {
            let body = format!("entry number {i} ").repeat(40);
            w.add(
                &format!("f{i}.txt"),
                body.as_bytes(),
                Codec::Deflate,
                Level::NORMAL,
                None,
            )
            .unwrap();
        }
        let buf = w.finish().unwrap().into_inner();
        let mut a = ZipArchive::open(IoCursor::new(buf.clone())).unwrap();
        let entries = a.entries().to_vec();
        for (i, e) in entries.iter().enumerate() {
            let mut through_archive = Vec::new();
            a.extract_to(i, &mut through_archive).unwrap();
            let mut alone = Vec::new();
            let mut source = IoCursor::new(buf.clone());
            extract_entry(&mut source, e, &mut alone).unwrap();
            assert_eq!(through_archive, alone, "entry {i}");
        }
    }

    fn encrypted_archive(password: &str, codec: Codec, body: &[u8]) -> Vec<u8> {
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        w.add_with_password(
            "secret.txt",
            body,
            codec,
            Level::NORMAL,
            None,
            Some(password),
        )
        .unwrap();
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn encrypted_round_trip_for_every_codec() {
        let body = b"the quick brown fox ".repeat(500);
        let mut codecs = vec![Codec::Store, Codec::Deflate];
        if cfg!(feature = "codecs-native") {
            codecs.push(Codec::Zstd);
        }
        for codec in codecs {
            let buf = encrypted_archive("hunter2", codec, &body);
            let mut a = ZipArchive::open(IoCursor::new(buf)).unwrap();
            assert!(a.has_encrypted());
            assert_eq!(a.entries()[0].size, body.len() as u64);
            let mut out = Vec::new();
            a.extract_to_with(0, &mut out, Some("hunter2")).unwrap();
            assert_eq!(out, body, "{codec:?}");
        }
    }

    // The password goes into PBKDF2 as UTF-8, which is what every other tool
    // does. interop.sh cannot check this because Git Bash mangles a non-ASCII
    // argument before it reaches a native .exe.
    #[test]
    fn a_password_that_is_not_ascii_round_trips() {
        let body = b"contenido".repeat(20);
        for pw in [
            "contraseña",
            "пароль",
            "密码",
            "clave con espacios y ñ",
            "🔑",
        ] {
            let buf = encrypted_archive(pw, Codec::Deflate, &body);
            let mut a = ZipArchive::open(IoCursor::new(buf)).unwrap();
            let mut out = Vec::new();
            a.extract_to_with(0, &mut out, Some(pw)).unwrap();
            assert_eq!(out, body, "{pw}");
        }
    }

    // The same three steps the CLI's `password` command takes, in memory: work
    // out the checksum, stream the compressed bytes through, write them back
    // under whatever encryption is wanted now.
    fn rewrite(buf: &[u8], current: Option<&str>, new: Option<&str>) -> Vec<u8> {
        let entries = ZipArchive::open(IoCursor::new(buf.to_vec()))
            .unwrap()
            .entries()
            .to_vec();
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        for e in &entries {
            let crc = if e.encrypted && e.crc32 == Some(0) {
                let mut src = IoCursor::new(buf.to_vec());
                checksum_entry(&mut src, e, current).unwrap()
            } else {
                e.crc32.unwrap()
            };
            let mut src = IoCursor::new(buf.to_vec());
            let stamp = dos_stamp(&mut src, e).unwrap();
            w.copy_entry(&e.name, crc, e.size, e.method, stamp, new, |sink| {
                copy_compressed(&mut src, e, sink, current)
            })
            .unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    fn only_entry(buf: &[u8], password: Option<&str>) -> (Vec<u8>, bool, u64) {
        let mut a = ZipArchive::open(IoCursor::new(buf.to_vec())).unwrap();
        let encrypted = a.entries()[0].encrypted;
        let packed = a.entries()[0].compressed_size;
        let mut out = Vec::new();
        a.extract_to_with(0, &mut out, password).unwrap();
        (out, encrypted, packed)
    }

    // What remove_entries does, without going through a file: filter, then let
    // the survivors through untouched.
    fn keeping(buf: &[u8], keep: &dyn Fn(&Entry) -> bool) -> Vec<u8> {
        let entries: Vec<Entry> = ZipArchive::open(IoCursor::new(buf.to_vec()))
            .unwrap()
            .entries()
            .iter()
            .filter(|e| keep(e))
            .cloned()
            .collect();
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        for e in &entries {
            let mut src = IoCursor::new(buf.to_vec());
            let stamp = dos_stamp(&mut src, e).unwrap();
            w.copy_entry(
                &e.name,
                e.crc32.unwrap(),
                e.size,
                e.method,
                stamp,
                None,
                |sink| copy_compressed(&mut src, e, sink, None),
            )
            .unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn an_entry_that_inflates_past_its_size_stops_one_byte_later() {
        let body = vec![0u8; 1 << 20];
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        w.add("big.bin", &body[..], Codec::Deflate, Level::NORMAL, None)
            .unwrap();
        let buf = w.finish().unwrap().into_inner();
        let a = ZipArchive::open(IoCursor::new(buf.clone())).unwrap();
        let mut e = a.entries()[0].clone();
        e.size = 1000;
        let mut out = Vec::new();
        let r = extract_entry(&mut IoCursor::new(buf), &e, &mut out);
        assert!(r.is_err(), "{r:?}");
        assert_eq!(out.len(), 1001);
    }

    #[test]
    fn folders_are_written_as_entries_of_their_own() {
        let room = std::env::temp_dir().join(format!("arca-folders-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&room);
        std::fs::create_dir_all(room.join("d/empty")).unwrap();
        std::fs::write(room.join("d/a.txt"), b"inside").unwrap();
        let source = |name: &str, path: &str, size: u64| Source {
            path: room.join(path),
            name: name.into(),
            size,
            mtime: 1_700_000_000,
            codec: Codec::Deflate,
            level: Level::NORMAL,
        };
        let files = [
            source("d/", "d", 4096),
            source("d/a.txt", "d/a.txt", 6),
            source("d/empty/", "d/empty", 0),
        ];
        for password in [None, Some("folder password")] {
            let out = room.join("out.zip");
            create_zip(&out, &files, 2, password, &|_, _, _| true).unwrap();
            let mut archive = ZipArchive::open(std::fs::File::open(&out).unwrap()).unwrap();
            let names: Vec<_> = archive.entries().iter().map(|e| e.name.clone()).collect();
            assert_eq!(names, ["d/", "d/a.txt", "d/empty/"]);
            for i in [0, 2] {
                let e = &archive.entries()[i];
                assert!(e.is_dir && !e.encrypted && e.size == 0 && e.compressed_size == 0);
            }
            assert_eq!(archive.entries()[1].encrypted, password.is_some());
            let mut body = Vec::new();
            archive.extract_to_with(1, &mut body, password).unwrap();
            assert_eq!(body, b"inside");
        }
        std::fs::remove_dir_all(&room).unwrap();
    }

    #[test]
    fn a_fast_entry_that_will_not_compress_is_no_bigger_than_stored() {
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let body: Vec<u8> = (0..(2 << 20) / 8)
            .flat_map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                x.to_le_bytes()
            })
            .collect();
        let limit = body.len() + 5 * body.len().div_ceil(0xffff) + 64;
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        w.add("noise.bin", &body[..], Codec::Deflate, Level::FAST, None)
            .unwrap();
        let buf = w.finish().unwrap().into_inner();
        let a = ZipArchive::open(IoCursor::new(buf.clone())).unwrap();
        let e = a.entries()[0].clone();
        assert!(e.compressed_size as usize <= limit, "{}", e.compressed_size);
        let mut out = Vec::new();
        extract_entry(&mut IoCursor::new(buf), &e, &mut out).unwrap();
        assert_eq!(out, body);

        let (block, ..) = compress_block(&body, Codec::Deflate, Level::FAST).unwrap();
        assert!(block.len() <= limit, "{}", block.len());
    }

    fn eocd_field(buf: &[u8], at: usize) -> usize {
        let p = buf.len() - EOCD_MIN + at;
        u32::from_le_bytes(buf[p..p + 4].try_into().unwrap()) as usize
    }

    #[test]
    fn entries_sharing_their_data_are_rejected() {
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        w.add("a.txt", &b"payload"[..], Codec::Store, Level::STORE, None)
            .unwrap();
        let buf = w.finish().unwrap().into_inner();
        let cd_size = eocd_field(&buf, 12);
        let cd_offset = eocd_field(&buf, 16);
        let header = &buf[cd_offset..cd_offset + cd_size];

        let mut bomb = buf[..cd_offset].to_vec();
        bomb.extend_from_slice(header);
        bomb.extend_from_slice(header);
        let mut eocd = buf[buf.len() - EOCD_MIN..].to_vec();
        eocd[8..10].copy_from_slice(&2u16.to_le_bytes());
        eocd[10..12].copy_from_slice(&2u16.to_le_bytes());
        eocd[12..16].copy_from_slice(&(2 * cd_size as u32).to_le_bytes());
        bomb.extend_from_slice(&eocd);

        let r = ZipArchive::open(IoCursor::new(bomb));
        assert!(matches!(r, Err(Error::Format(_))), "{:?}", r.err());
    }

    #[test]
    fn a_count_that_disagrees_with_the_directory_is_rejected() {
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        for name in ["a.txt", "b.txt"] {
            w.add(name, &b"x"[..], Codec::Store, Level::STORE, None)
                .unwrap();
        }
        let buf = w.finish().unwrap().into_inner();
        let end = buf.len() - EOCD_MIN;
        for claimed in [1u16, 3] {
            let mut bad = buf.clone();
            bad[end + 8..end + 10].copy_from_slice(&claimed.to_le_bytes());
            bad[end + 10..end + 12].copy_from_slice(&claimed.to_le_bytes());
            let r = ZipArchive::open(IoCursor::new(bad));
            assert!(
                matches!(r, Err(Error::Format(_))),
                "{claimed}: {:?}",
                r.err()
            );
        }
    }

    #[test]
    fn names_the_reader_would_refuse_are_not_written() {
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        let long = "a".repeat(limits::MAX_NAME + 1);
        let r = w.add(&long, &b"x"[..], Codec::Store, Level::STORE, None);
        assert!(matches!(r, Err(Error::Limit(_))), "{r:?}");
    }

    fn through_files(
        tag: &str,
        buf: &[u8],
        run: impl FnOnce(&std::path::Path, &std::path::Path) -> Result<u64>,
    ) -> Vec<u8> {
        let room = std::env::temp_dir().join(format!("arca-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&room).unwrap();
        let (from, to) = (room.join("a.zip"), room.join("b.zip"));
        std::fs::write(&from, buf).unwrap();
        run(&from, &to).unwrap();
        let out = std::fs::read(&to).unwrap();
        std::fs::remove_dir_all(&room).unwrap();
        out
    }

    const EXEC: u32 = 0o100755 << 16;

    // An archive made somewhere else: a Unix host byte, an executable mode, a
    // name in code page 437 without the UTF-8 flag, a time extra field, a
    // Unicode path field, and a comment on the entry.
    fn foreign_archive() -> Vec<u8> {
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        let mut extra = vec![0x55, 0x54, 5, 0, 1];
        extra.extend_from_slice(&1_600_000_000u32.to_le_bytes());
        extra.extend_from_slice(&[0x75, 0x70, 3, 0, 1, 0, 0]);
        for name in ["run.sh", "gone.txt"] {
            w.add(
                name,
                &b"#!/bin/sh\n"[..],
                Codec::Deflate,
                Level::NORMAL,
                None,
            )
            .unwrap();
            let r = w.registros.last_mut().unwrap();
            if name == "run.sh" {
                r.name_str = b"caf\x82.sh".to_vec();
            }
            r.kept = Some(Kept {
                made_by: 0x0314,
                needed: 20,
                flags: 0,
                method: r.method_code,
                time: r.time_val,
                date: r.date_val,
                internal: 1,
                external: EXEC,
                extra: extra.clone(),
                comment: b"keep me".to_vec(),
            });
        }
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn removing_and_renaming_keep_what_the_survivors_carried() {
        let buf = foreign_archive();
        let removed = through_files("keep-remove", &buf, |a, b| {
            remove_entries(a, b, None, &|e| e.name != "gone.txt", &|_, _, _| true)
        });
        let mut a = ZipArchive::open(IoCursor::new(removed)).unwrap();
        assert_eq!(a.len(), 1);
        let (e, k) = (a.entries_list[0].clone(), a.kept[0].clone());
        assert_eq!(e.raw_name, b"caf\x82.sh");
        assert!(!e.utf8);
        assert_eq!((k.made_by, k.internal, k.external), (0x0314, 1, EXEC));
        assert_eq!(k.comment, b"keep me");
        assert!(has_extra(&k.extra, 0x5455));
        assert!(has_extra(&k.extra, EXTRA_UNICODE_PATH));
        let mut out = Vec::new();
        a.extract_to(0, &mut out).unwrap();
        assert_eq!(out, b"#!/bin/sh\n");

        let renamed = through_files("keep-rename", &buf, |a, b| {
            rename_entries(a, b, None, &|e| format!("bin/{}", e.name), &|_, _, _| true)
        });
        let a = ZipArchive::open(IoCursor::new(renamed)).unwrap();
        let (e, k) = (&a.entries_list[0], &a.kept[0]);
        assert_eq!(e.name, "bin/caf\u{e9}.sh");
        assert!(e.utf8);
        assert_eq!(k.external, EXEC);
        assert!(has_extra(&k.extra, 0x5455));
        assert!(!has_extra(&k.extra, EXTRA_UNICODE_PATH));
    }

    #[test]
    fn a_streamed_zipcrypto_entry_survives_a_rename_without_its_password() {
        let plain = b"old tools wrote this to a pipe".repeat(10);
        let buf = zipcrypto_archive_with("old.txt", &plain, "secret", true);
        assert_eq!(only_entry(&buf, Some("secret")).0, plain);

        let renamed = through_files("zipcrypto-rename", &buf, |a, b| {
            rename_entries(a, b, None, &|_| "new.txt".into(), &|_, _, _| true)
        });
        let a = ZipArchive::open(IoCursor::new(renamed.clone())).unwrap();
        assert!(a.entries()[0].zipcrypto);
        assert_eq!(a.entries()[0].name, "new.txt");
        assert_eq!(only_entry(&renamed, Some("secret")).0, plain);
    }

    #[test]
    fn removing_from_a_mixed_archive_leaves_plain_entries_plain() {
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        w.add(
            "plain.txt",
            &b"open"[..],
            Codec::Deflate,
            Level::NORMAL,
            None,
        )
        .unwrap();
        for name in ["secret.txt", "gone.txt"] {
            w.add_with_password(
                name,
                &b"closed"[..],
                Codec::Deflate,
                Level::NORMAL,
                None,
                Some("pw"),
            )
            .unwrap();
        }
        let buf = w.finish().unwrap().into_inner();
        for password in [Some("pw"), None] {
            let out = through_files("mixed", &buf, |a, b| {
                remove_entries(a, b, password, &|e| e.name != "gone.txt", &|_, _, _| true)
            });
            let mut a = ZipArchive::open(IoCursor::new(out)).unwrap();
            let flags: Vec<(&str, bool)> = a
                .entries()
                .iter()
                .map(|e| (e.name.as_str(), e.encrypted))
                .collect();
            assert_eq!(flags, [("plain.txt", false), ("secret.txt", true)]);
            let mut got = Vec::new();
            a.extract_to_with(1, &mut got, Some("pw")).unwrap();
            assert_eq!(got, b"closed");
        }
        let wrong = std::env::temp_dir().join(format!("arca-wrong-{}", std::process::id()));
        std::fs::create_dir_all(&wrong).unwrap();
        std::fs::write(wrong.join("a.zip"), &buf).unwrap();
        let r = remove_entries(
            &wrong.join("a.zip"),
            &wrong.join("b.zip"),
            Some("nope"),
            &|_| true,
            &|_, _, _| true,
        );
        std::fs::remove_dir_all(&wrong).unwrap();
        assert!(r.is_err(), "a wrong password must not add files under it");
    }

    #[test]
    fn extra_fields_that_run_off_the_end_are_dropped_without_a_panic() {
        let whole = [0x55, 0x54, 1, 0, 9];
        assert_eq!(strip_extra(&whole, &[]), whole);
        assert!(strip_extra(&whole, &[0x5455]).is_empty());
        let mut cut = whole.to_vec();
        cut.extend_from_slice(&[0x01, 0x00, 0xFF, 0xFF, 1, 2]);
        assert_eq!(strip_extra(&cut, &[]), whole);
        for n in 0..cut.len() {
            let _ = strip_extra(&cut[..n], &[EXTRA_ZIP64]);
            let _ = has_extra(&cut[..n], EXTRA_ZIP64);
        }
    }

    // Taking entries out is the one operation with no undo, so whatever
    // survives has to survive byte for byte.
    #[test]
    fn removing_entries_leaves_the_rest_untouched() {
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        let bodies: Vec<Vec<u8>> = (0..6)
            .map(|i| format!("contents of number {i} ").repeat(30).into_bytes())
            .collect();
        for (i, body) in bodies.iter().enumerate() {
            w.add(
                &format!("f{i}.txt"),
                &body[..],
                Codec::Deflate,
                Level::NORMAL,
                None,
            )
            .unwrap();
        }
        let buf = w.finish().unwrap().into_inner();

        let doomed = ["f1.txt", "f4.txt"];
        let kept = keeping(&buf, &|e| !doomed.contains(&e.name.as_str()));

        let mut a = ZipArchive::open(IoCursor::new(kept)).unwrap();
        let names: Vec<String> = a.entries().iter().map(|e| e.name.clone()).collect();
        assert_eq!(names, ["f0.txt", "f2.txt", "f3.txt", "f5.txt"]);
        for (i, name) in names.iter().enumerate() {
            let mut out = Vec::new();
            a.extract_to(i, &mut out).unwrap();
            let which: usize = name[1..2].parse().unwrap();
            assert_eq!(out, bodies[which], "{name}");
        }
    }

    // An entry whose exact time came from an extra field keeps the DOS date
    // and time it was written with when the archive is rewritten around it,
    // whatever its time says; the DOS fields are wall-clock time in the zone
    // of whoever wrote them, which the reader does not know.
    #[test]
    fn a_rewrite_keeps_the_dos_time_of_every_entry_it_copies() {
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        w.add("a.txt", &b"aaaa"[..], Codec::Store, Level::NORMAL, None)
            .unwrap();
        let buf = w.finish().unwrap().into_inner();
        let mut entries = ZipArchive::open(IoCursor::new(buf.clone()))
            .unwrap()
            .entries()
            .to_vec();
        let before = dos_stamp(&mut IoCursor::new(buf.clone()), &entries[0]).unwrap();
        entries[0].mtime = entries[0].mtime.map(|t| t + 7200);

        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        let e = &entries[0];
        let mut src = IoCursor::new(buf.clone());
        let stamp = dos_stamp(&mut src, e).unwrap();
        w.copy_entry(
            &e.name,
            e.crc32.unwrap(),
            e.size,
            e.method,
            stamp,
            None,
            |sink| copy_compressed(&mut src, e, sink, None),
        )
        .unwrap();
        let out = w.finish().unwrap().into_inner();
        let copied = ZipArchive::open(IoCursor::new(out.clone()))
            .unwrap()
            .entries()[0]
            .clone();
        assert_eq!(dos_stamp(&mut IoCursor::new(out), &copied).unwrap(), before);
    }

    #[test]
    fn a_dos_stamp_past_the_end_of_the_archive_is_an_error() {
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        w.add("a.txt", &b"aaaa"[..], Codec::Store, Level::NORMAL, None)
            .unwrap();
        let buf = w.finish().unwrap().into_inner();
        let mut e = ZipArchive::open(IoCursor::new(buf.clone()))
            .unwrap()
            .entries()[0]
            .clone();
        assert!(dos_stamp(&mut IoCursor::new(buf[..20].to_vec()), &e).is_err());
        e.offset = 5;
        assert!(dos_stamp(&mut IoCursor::new(buf.clone()), &e).is_err());
        e.offset = u64::MAX - 4;
        assert!(dos_stamp(&mut IoCursor::new(buf), &e).is_err());
    }

    #[test]
    fn removing_nothing_and_removing_everything_both_work() {
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        w.add(
            "only.txt",
            &b"payload"[..],
            Codec::Deflate,
            Level::NORMAL,
            None,
        )
        .unwrap();
        let buf = w.finish().unwrap().into_inner();

        let same = keeping(&buf, &|_| true);
        let mut a = ZipArchive::open(IoCursor::new(same)).unwrap();
        assert_eq!(a.len(), 1);
        let mut out = Vec::new();
        a.extract_to(0, &mut out).unwrap();
        assert_eq!(out, b"payload");

        // An archive with nothing left in it is still a readable archive.
        let empty = keeping(&buf, &|_| false);
        let a = ZipArchive::open(IoCursor::new(empty)).unwrap();
        assert!(a.is_empty());
    }

    #[test]
    fn taking_the_password_off_keeps_the_contents() {
        let body = b"something worth keeping ".repeat(400);
        let encrypted = encrypted_archive("hunter2", Codec::Deflate, &body);
        let plain = rewrite(&encrypted, Some("hunter2"), None);

        let (out, still_encrypted, packed) = only_entry(&plain, None);
        assert_eq!(out, body);
        assert!(!still_encrypted, "it should not be encrypted any more");
        // The compressed stream came through untouched: only the AES wrapper
        // went away, and that is exactly its own overhead.
        let before = ZipArchive::open(IoCursor::new(encrypted))
            .unwrap()
            .entries()[0]
            .compressed_size;
        assert_eq!(packed, before - aes::OVERHEAD as u64);
    }

    #[test]
    fn putting_a_password_on_a_plain_archive() {
        let body = b"plain to begin with ".repeat(300);
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        w.add("secret.txt", &body[..], Codec::Deflate, Level::NORMAL, None)
            .unwrap();
        let plain = w.finish().unwrap().into_inner();

        let encrypted = rewrite(&plain, None, Some("nueva"));
        let (out, is_encrypted, _) = only_entry(&encrypted, Some("nueva"));
        assert_eq!(out, body);
        assert!(is_encrypted);

        let mut a = ZipArchive::open(IoCursor::new(encrypted)).unwrap();
        assert!(
            a.extract_to(0, &mut Vec::new()).is_err(),
            "it must not open without the password"
        );
    }

    #[test]
    fn changing_the_password_locks_out_the_old_one() {
        let body = b"contents".repeat(100);
        let first = encrypted_archive("old", Codec::Deflate, &body);
        let second = rewrite(&first, Some("old"), Some("new"));

        let (out, _, _) = only_entry(&second, Some("new"));
        assert_eq!(out, body);
        let mut a = ZipArchive::open(IoCursor::new(second)).unwrap();
        assert!(a.extract_to_with(0, &mut Vec::new(), Some("old")).is_err());
    }

    #[test]
    fn a_wrong_password_stops_the_rewrite_before_it_writes() {
        let buf = encrypted_archive("right", Codec::Deflate, b"payload");
        let entries = ZipArchive::open(IoCursor::new(buf.clone()))
            .unwrap()
            .entries()
            .to_vec();
        let mut src = IoCursor::new(buf);
        let mut sink = Vec::new();
        let r = copy_compressed(&mut src, &entries[0], &mut sink, Some("wrong"));
        assert!(r.is_err(), "{r:?}");
        assert!(sink.is_empty(), "nothing may come out for a wrong password");
    }

    #[test]
    fn the_bytes_on_disk_are_not_the_plaintext() {
        let body = b"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".to_vec();
        let buf = encrypted_archive("k", Codec::Store, &body);
        assert!(
            !buf.windows(body.len()).any(|w| w == &body[..]),
            "the plaintext is still sitting in the archive"
        );
    }

    #[test]
    fn a_wrong_password_is_refused_before_anything_is_written() {
        let buf = encrypted_archive("right", Codec::Deflate, b"payload");
        let mut a = ZipArchive::open(IoCursor::new(buf)).unwrap();
        let mut out = Vec::new();
        let r = a.extract_to_with(0, &mut out, Some("wrong"));
        assert!(r.is_err(), "{r:?}");
        assert!(
            out.is_empty(),
            "nothing may be written for a wrong password"
        );
    }

    #[test]
    fn an_encrypted_entry_without_a_password_says_so() {
        let buf = encrypted_archive("k", Codec::Deflate, b"payload");
        let mut a = ZipArchive::open(IoCursor::new(buf)).unwrap();
        let r = a.extract_to(0, &mut Vec::new());
        assert!(matches!(r, Err(Error::Unsupported(_))), "{r:?}");
    }

    // Every byte of the ciphertext, flipped one at a time, has to be caught by
    // the authentication code. The password is right in all of these, so the
    // verifier waves them through and only the HMAC stands in the way.
    #[test]
    fn a_flipped_bit_anywhere_in_the_ciphertext_is_caught() {
        let buf = encrypted_archive("k", Codec::Store, b"0123456789abcdefghij");
        let first = LFH_FIXED + "secret.txt".len() + EXTRA_Z64 + 11;
        for i in 0..20usize {
            let mut bad = buf.clone();
            bad[first + aes::SALT_256 + aes::VERIFIER + i] ^= 0x01;
            let mut a = ZipArchive::open(IoCursor::new(bad)).unwrap();
            let r = a.extract_to_with(0, &mut Vec::new(), Some("k"));
            assert!(
                matches!(r, Err(Error::Tampered { .. })),
                "byte {i} went through unnoticed: {r:?}"
            );
        }
    }

    #[test]
    fn two_entries_with_the_same_password_do_not_share_a_keystream() {
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        for n in ["a.txt", "b.txt"] {
            w.add_with_password(
                n,
                &b"identical contents"[..],
                Codec::Store,
                Level::STORE,
                None,
                Some("k"),
            )
            .unwrap();
        }
        let buf = w.finish().unwrap().into_inner();
        let a = ZipArchive::open(IoCursor::new(buf.clone())).unwrap();
        let one = &buf[a.entries()[0].offset as usize..][..80];
        let two = &buf[a.entries()[1].offset as usize..][..80];
        assert_ne!(one, two, "a repeated salt would leak that the two match");
    }

    #[test]
    fn garbage_in_an_encrypted_entry_does_not_panic() {
        let buf = encrypted_archive("k", Codec::Deflate, &b"content".repeat(100));
        for seed in 0u64..300 {
            let mut bad = buf.clone();
            let i = (seed.wrapping_mul(2_654_435_761) as usize) % bad.len();
            bad[i] ^= ((seed % 255) + 1) as u8;
            if let Ok(mut a) = ZipArchive::open(IoCursor::new(bad)) {
                let _ = a.extract_to_with(0, &mut Vec::new(), Some("k"));
                let _ = a.extract_to_with(0, &mut Vec::new(), None);
            }
        }
    }

    #[test]
    fn garbage_does_not_panic() {
        for seed in 0u32..2000 {
            let n = (seed as usize % 300) + 1;
            let data: Vec<u8> = (0..n)
                .map(|i| ((seed.wrapping_mul(2_654_435_761) >> (i % 24)) & 0xFF) as u8)
                .collect();
            let _ = ZipArchive::open(IoCursor::new(data));
        }
    }

    #[test]
    fn eocd_claiming_giant_directory() {
        let mut b = Vec::new();
        b.extend_from_slice(&SIG_EOCD.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        let r = ZipArchive::open(IoCursor::new(b));
        assert!(
            r.is_err(),
            "an impossible central directory must be rejected"
        );
    }

    #[test]
    fn many_entries() {
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        for i in 0..500 {
            w.add(
                &format!("f{i:04}.txt"),
                &b"x"[..],
                Codec::Deflate,
                Level::NORMAL,
                None,
            )
            .unwrap();
        }
        let buf = w.finish().unwrap().into_inner();
        let a = ZipArchive::open(IoCursor::new(buf)).unwrap();
        assert_eq!(a.len(), 500);
        assert_eq!(a.entries()[499].name, "f0499.txt");
    }

    fn central_header(flags: u16, name_str: &[u8]) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&SIG_CD.to_le_bytes());
        b.extend_from_slice(&0x031Eu16.to_le_bytes());
        b.extend_from_slice(&45u16.to_le_bytes());
        b.extend_from_slice(&flags.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&(name_str.len() as u16).to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(name_str);
        b
    }

    #[test]
    fn name_without_utf8_bit_reads_as_cp437() {
        let crudo = b"caf\x82.txt";

        let b = central_header(0, crudo);
        let e = read_central_header(&mut Cursor::new(&b)).unwrap();
        assert_eq!(e.name, "caf\u{00E9}.txt");

        let b = central_header(0x800, crudo);
        let e = read_central_header(&mut Cursor::new(&b)).unwrap();
        assert_eq!(e.name, "caf\u{FFFD}.txt");
    }

    // What is held in memory at once is the whole point of the budget, so
    // this checks what can go wrong: items taken up past it while the writer
    // lags, an item larger than the whole budget never getting through, the
    // order changing, and an error that does not stop the rest.
    #[test]
    fn in_order_hands_over_in_order_and_never_holds_more_than_the_budget() {
        use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
        let weights: Vec<u64> = (0..400).map(|i| [3, 4, 3, 20, 1, 9, 1, 0][i % 8]).collect();
        let held = AtomicU64::new(0);
        let most = AtomicU64::new(0);
        let mut seen = Vec::new();
        in_order(
            &weights,
            10,
            6,
            |i| {
                let now = held.fetch_add(weights[i], Ordering::SeqCst) + weights[i];
                most.fetch_max(now, Ordering::SeqCst);
                std::thread::sleep(std::time::Duration::from_micros((i % 7) as u64 * 50));
                i * 2
            },
            |i, out| {
                assert_eq!(out, i * 2);
                held.fetch_sub(weights[i], Ordering::SeqCst);
                seen.push(i);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(seen, (0..weights.len()).collect::<Vec<_>>());
        assert!(most.load(Ordering::SeqCst) <= 20, "held {most:?}");

        let started = AtomicUsize::new(0);
        let mut taken = 0;
        let stopped = in_order(
            &[1; 1000],
            4,
            4,
            |_| started.fetch_add(1, Ordering::SeqCst),
            |i, _| {
                taken += 1;
                if i == 10 {
                    return Err(Error::Cancelled);
                }
                Ok(())
            },
        );
        assert!(matches!(stopped, Err(Error::Cancelled)));
        assert_eq!(taken, 11);
        assert!(started.load(Ordering::SeqCst) <= 15);
        in_order(&[], 4, 4, |_| (), |_, _| Ok(())).unwrap();
    }

    // A file too big for the budget is streamed by the writer on the threads
    // it was given, so nothing else may be compressing while it is written.
    #[test]
    fn a_streamed_entry_has_the_budget_to_itself() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let files: Vec<Source> = [5u64, 50, 5, 5]
            .iter()
            .enumerate()
            .map(|(i, &size)| Source {
                path: std::path::PathBuf::from(format!("{i}")),
                name: format!("{i}"),
                size,
                mtime: 0,
                codec: Codec::Store,
                level: Level::STORE,
            })
            .collect();
        let cap = 10;
        let weights: Vec<u64> = files.iter().map(|s| s.size.min(cap)).collect();
        let streaming = AtomicBool::new(false);
        let overlapped = AtomicBool::new(false);
        in_order(
            &weights,
            cap,
            4,
            |i| {
                std::thread::sleep(std::time::Duration::from_millis(10));
                if streaming.load(Ordering::SeqCst) {
                    overlapped.store(true, Ordering::SeqCst);
                }
                i
            },
            |i, _| {
                if files[i].size > cap {
                    streaming.store(true, Ordering::SeqCst);
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    streaming.store(false, Ordering::SeqCst);
                }
                Ok(())
            },
        )
        .unwrap();
        assert!(!overlapped.load(Ordering::SeqCst));
    }

    // One call builds the archive both the window and the command line ask for,
    // so this stands for both of them. What matters is that going wide changes
    // nothing about what comes out: the same names in the same order, the same
    // bytes, and the times the files had.
    #[test]
    fn create_zip_writes_every_file_with_its_name_time_and_bytes() {
        let room = std::env::temp_dir().join(format!("arca-create-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&room);
        std::fs::create_dir_all(room.join("sub")).unwrap();

        let bodies: Vec<Vec<u8>> = (0..30)
            .map(|i| format!("body of number {i} ").repeat(200).into_bytes())
            .collect();
        let mut files = Vec::new();
        for (i, body) in bodies.iter().enumerate() {
            let path = room.join("sub").join(format!("f{i}.txt"));
            std::fs::write(&path, body).unwrap();
            files.push(Source {
                path,
                name: format!("sub/f{i}.txt"),
                size: body.len() as u64,
                mtime: 1_700_000_000 + i as i64 * 120,
                codec: Codec::Deflate,
                level: Level::NORMAL,
            });
        }

        let out = room.join("out.zip");
        create_zip(&out, &files, 4, None, &|_, _, _| true).unwrap();

        let mut source = std::fs::File::open(&out).unwrap();
        let a = ZipArchive::open(&mut source).unwrap();
        let entries: Vec<Entry> = a.entries().to_vec();
        drop(a);
        assert_eq!(entries.len(), files.len());
        for (e, want) in entries.iter().zip(&files) {
            assert_eq!(e.name, want.name);
            assert_eq!(e.size, want.size);
            // A zip keeps the time as a DOS date, which counts in twos.
            let got = e.mtime.expect("the time has to be there");
            assert!(
                (got - want.mtime).abs() <= 2,
                "{}: {got} is not {}",
                e.name,
                want.mtime
            );
            let mut out_bytes = Vec::new();
            extract_entry_with(&mut source, e, &mut out_bytes, None).unwrap();
            let i: usize = e.name["sub/f".len()..e.name.len() - ".txt".len()]
                .parse()
                .unwrap();
            assert_eq!(out_bytes, bodies[i]);
        }
        let _ = std::fs::remove_dir_all(&room);
    }

    // The size a file had when the folder was walked is only an estimate by
    // the time it is read: the entry has to record what was read, or a file
    // that grew or shrank in between comes out as an archive that lies.
    #[test]
    fn a_file_that_changed_size_since_the_walk_is_recorded_as_read() {
        let room = std::env::temp_dir().join(format!("arca-resized-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&room);
        std::fs::create_dir_all(&room).unwrap();
        let bodies = [b"grew after the walk".repeat(50), b"shrank".to_vec()];
        let files: Vec<Source> = bodies
            .iter()
            .enumerate()
            .map(|(i, body)| {
                let path = room.join(format!("f{i}"));
                std::fs::write(&path, body).unwrap();
                Source {
                    path,
                    name: format!("f{i}"),
                    size: [3, 4_000][i],
                    mtime: 0,
                    codec: Codec::Deflate,
                    level: Level::NORMAL,
                }
            })
            .collect();
        let out = room.join("out.zip");
        create_zip(&out, &files, 2, None, &|_, _, _| true).unwrap();
        let mut source = std::fs::File::open(&out).unwrap();
        let entries = ZipArchive::open(&mut source).unwrap().entries().to_vec();
        for (e, body) in entries.iter().zip(&bodies) {
            assert_eq!(e.size, body.len() as u64);
            let mut got = Vec::new();
            extract_entry_with(&mut source, e, &mut got, None).unwrap();
            assert_eq!(&got, body);
        }
        let _ = std::fs::remove_dir_all(&room);
    }

    #[cfg(feature = "codecs-native")]
    #[test]
    fn zstd_worker_count_includes_caller_in_thread_budget() {
        assert_eq!(resolve_threads(1), 1);
        assert_eq!(resolve_threads(2), 2);
        assert_eq!(zstd_workers(1), 0);
        assert_eq!(zstd_workers(2), 1);
        assert_eq!(zstd_workers(8), 7);
        let available = std::thread::available_parallelism().unwrap().get();
        assert_eq!(resolve_threads(0), available);
        assert_eq!(zstd_workers(0) as usize + 1, available);
        assert_eq!(ZipWriter::new(IoCursor::new(Vec::new())).stream_threads, 0);
    }

    #[cfg(feature = "codecs-native")]
    #[test]
    fn oversized_zstd_entries_match_the_requested_thread_mode() {
        let room = std::env::temp_dir().join(format!("arca-zstd-threads-{}", std::process::id()));
        std::fs::create_dir_all(&room).unwrap();
        let body: Vec<u8> = (0..2 * IN_FLIGHT_PER_THREAD as usize + 1)
            .map(|i| (i / 4096 % 251) as u8)
            .collect();
        let path = room.join("large.bin");
        std::fs::write(&path, &body).unwrap();
        let files = [Source {
            path,
            name: "large.bin".into(),
            size: body.len() as u64,
            mtime: 1_700_000_000,
            codec: Codec::Zstd,
            level: Level::NORMAL,
        }];

        for (threads, workers) in [(1, 0), (2, 1)] {
            assert!(files[0].size > IN_FLIGHT_PER_THREAD * threads as u64);
            let mut reference =
                zstd::stream::write::Encoder::new(Vec::new(), Level::NORMAL.to_zstd()).unwrap();
            reference.multithread(workers).unwrap();
            for chunk in body.chunks(STREAM_BUF) {
                reference.write_all(chunk).unwrap();
            }
            let expected = reference.finish().unwrap();

            for password in [None, Some("streaming password")] {
                let out = room.join("out.zip");
                create_zip(&out, &files, threads, password, &|_, _, _| true).unwrap();
                let mut archive = ZipArchive::open(std::fs::File::open(&out).unwrap()).unwrap();
                assert_eq!(archive.len(), 1);
                let entry = &archive.entries()[0];
                assert_eq!(entry.size, body.len() as u64);
                assert_eq!(entry.method, Method::Zstd);
                assert_eq!(entry.encrypted, password.is_some());

                let mut compressed = Vec::new();
                copy_compressed(
                    &mut std::fs::File::open(&out).unwrap(),
                    entry,
                    &mut compressed,
                    password,
                )
                .unwrap();
                assert!(
                    compressed == expected,
                    "streaming zstd did not use the requested mode: threads={threads}, encrypted={}",
                    password.is_some()
                );

                let mut extracted = Vec::new();
                archive
                    .extract_to_with(0, &mut extracted, password)
                    .unwrap();
                assert!(extracted == body);
            }
        }
        std::fs::remove_dir_all(&room).unwrap();
    }

    // Saying no to "carry on?" has to stop it, and say so.
    #[test]
    fn create_zip_gives_up_when_it_is_told_to() {
        let room = std::env::temp_dir().join(format!("arca-cancel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&room);
        std::fs::create_dir_all(&room).unwrap();
        let mut files = Vec::new();
        for i in 0..8 {
            let path = room.join(format!("f{i}.txt"));
            std::fs::write(&path, b"whatever").unwrap();
            files.push(Source {
                path,
                name: format!("f{i}.txt"),
                size: 8,
                mtime: 0,
                codec: Codec::Deflate,
                level: Level::NORMAL,
            });
        }
        let e = create_zip(&room.join("out.zip"), &files, 2, None, &|_, _, _| false).unwrap_err();
        assert!(matches!(e, Error::Cancelled), "{e:?}");
        assert!(
            !room.join("out.zip").exists(),
            "half an archive has to be cleared away, not left looking like one"
        );
        let _ = std::fs::remove_dir_all(&room);
    }

    #[test]
    fn cp437_covers_all_256_bytes() {
        let todos: Vec<u8> = (0..=255u8).collect();
        let s = from_cp437(&todos);
        assert_eq!(
            s.chars().count(),
            256,
            "every byte must map to one character"
        );
        assert!(
            !s.contains('\u{FFFD}'),
            "CP437 has no gaps: no replacement character should appear"
        );
    }

    // A renamed entry has to come out the other side byte for byte. The name is
    // written twice in a zip and the second copy says how far into the file the
    // first one is, so a rename that only changed one of them would leave an
    // archive that still opens and gives back rubbish.
    #[test]
    fn renaming_an_entry_leaves_its_bytes_alone_and_carries_a_whole_folder() {
        let room = std::env::temp_dir().join(format!("arca-rename-{}", std::process::id()));
        std::fs::create_dir_all(&room).unwrap();

        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        for name in ["notes.txt", "old/one.bin", "old/deep/two.bin"] {
            let body = format!("body of {name} ").repeat(40).into_bytes();
            w.add(name, &body[..], Codec::Deflate, Level::NORMAL, None)
                .unwrap();
        }
        let archive = room.join("a.zip");
        std::fs::write(&archive, w.finish().unwrap().into_inner()).unwrap();

        let out = room.join("b.zip");
        rename_entries(
            &archive,
            &out,
            None,
            &|e| {
                if e.name == "notes.txt" {
                    // A name that is longer than the one it replaces, which is
                    // what moves every offset after it.
                    "a much longer name.txt".to_string()
                } else if let Some(rest) = e.name.strip_prefix("old/") {
                    format!("new/{rest}")
                } else {
                    e.name.clone()
                }
            },
            &|_, _, _| true,
        )
        .unwrap();

        let mut a = ZipArchive::open(std::fs::File::open(&out).unwrap()).unwrap();
        let names: Vec<String> = a.entries().iter().map(|e| e.name.clone()).collect();
        assert_eq!(
            names,
            ["a much longer name.txt", "new/one.bin", "new/deep/two.bin"]
        );
        for (i, was) in ["notes.txt", "old/one.bin", "old/deep/two.bin"]
            .iter()
            .enumerate()
        {
            let mut got = Vec::new();
            a.extract_to(i, &mut got).unwrap();
            assert_eq!(got, format!("body of {was} ").repeat(40).into_bytes());
        }

        let _ = std::fs::remove_dir_all(&room);
    }

    // The two extra fields that carry a creation and an access time, in the two
    // spellings that exist. Both are optional and most archives have neither,
    // so the thing worth checking is that a field that is there is read right
    // and a field that is broken is stepped over rather than believed.
    #[test]
    fn the_times_a_zip_hides_in_its_extra_fields_come_back_out() {
        // NTFS: id 0x000A, four reserved bytes, tag 1 of 24 bytes holding
        // modified, accessed and created as Windows FILETIMEs.
        let mut ntfs = Vec::new();
        ntfs.extend_from_slice(&0x000Au16.to_le_bytes());
        ntfs.extend_from_slice(&32u16.to_le_bytes());
        ntfs.extend_from_slice(&0u32.to_le_bytes());
        ntfs.extend_from_slice(&1u16.to_le_bytes());
        ntfs.extend_from_slice(&24u16.to_le_bytes());
        // 2026-09-08 00:00:00 UTC, and two round hours either side of it.
        let base = 1_788_912_000i64;
        for t in [base, base + 3600, base - 3600] {
            let ticks = (t + 11_644_473_600) as u64 * 10_000_000;
            ntfs.extend_from_slice(&ticks.to_le_bytes());
        }
        let got = read_times(&ntfs);
        assert_eq!(got.modified, Some(base));
        assert_eq!(got.accessed, Some(base + 3600));
        assert_eq!(got.created, Some(base - 3600));

        // Extended timestamp: id 0x5455, a flag byte saying which of the three
        // follow, then that many 32-bit unix times in a fixed order.
        let mut ext = Vec::new();
        ext.extend_from_slice(&0x5455u16.to_le_bytes());
        // One flag byte and three four byte times.
        ext.extend_from_slice(&13u16.to_le_bytes());
        ext.push(0b0000_0111);
        for t in [base, base + 60, base - 60] {
            ext.extend_from_slice(&(t as i32).to_le_bytes());
        }
        let got = read_times(&ext);
        assert_eq!(got.modified, Some(base));
        assert_eq!(got.accessed, Some(base + 60));
        assert_eq!(got.created, Some(base - 60));

        // A zero FILETIME is how a tool says it did not record one, not the
        // year 1601.
        let mut empty = ntfs.clone();
        for b in empty.iter_mut().skip(12).take(24) {
            *b = 0;
        }
        assert_eq!(read_times(&empty), Times::default());

        // Nothing at all, and rubbish, both come back with nothing rather than
        // with a wrong answer or a panic.
        assert_eq!(read_times(&[]), Times::default());
        assert_eq!(
            read_times(&[0x0A, 0x00, 0xFF, 0xFF, 1, 2, 3]),
            Times::default()
        );
        // A flag that promises a time the field is too short to hold is
        // stepped over too.
        let mut short = ext[..8].to_vec();
        short[2] = 4;
        assert_eq!(read_times(&short), Times::default());
    }

    // A name written with backslashes is the same name. Windows tools put them
    // in zips, and taking them for a different file leaves an archive holding
    // two entries under one name, where what anybody gets back depends on which
    // one their unzipper reaches first.
    #[test]
    fn adding_over_a_windows_spelled_name_replaces_it_instead_of_doubling_it() {
        let room = std::env::temp_dir().join(format!("arca-slash-{}", std::process::id()));
        std::fs::create_dir_all(&room).unwrap();

        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        w.add(
            "dir\\a.txt",
            &b"viejo"[..],
            Codec::Store,
            Level::STORE,
            None,
        )
        .unwrap();
        w.add("dir\\b.txt", &b"otro"[..], Codec::Store, Level::STORE, None)
            .unwrap();
        let archive = room.join("a.zip");
        std::fs::write(&archive, w.finish().unwrap().into_inner()).unwrap();

        let fresh = room.join("fresh.bin");
        std::fs::write(&fresh, b"nuevo").unwrap();
        let extra = [Addition {
            source: Some(fresh),
            name: "dir/a.txt".into(),
            codec: Codec::Store,
            level: Level::STORE,
        }];
        let out = room.join("b.zip");
        add_entries(&archive, &out, None, &extra, &|_, _, _| true).unwrap();

        let mut a = ZipArchive::open(std::fs::File::open(&out).unwrap()).unwrap();
        assert_eq!(a.len(), 2, "two entries in, two out");
        let names: Vec<String> = a.entries().iter().map(|e| e.name.clone()).collect();
        assert!(names.contains(&"dir/a.txt".to_string()));
        let at = names.iter().position(|n| n == "dir/a.txt").unwrap();
        let mut got = Vec::new();
        a.extract_to(at, &mut got).unwrap();
        assert_eq!(got, b"nuevo", "and the one that stayed is the new one");

        let _ = std::fs::remove_dir_all(&room);
    }

    // A folder is an entry with nothing in it and a slash on the end, which is
    // the only way a zip has of recording one. Worth its own test because there
    // is no file on disk behind it: everything else in the writer starts by
    // opening something.
    #[test]
    fn a_folder_goes_in_as_an_empty_entry_with_a_slash() {
        let room = std::env::temp_dir().join(format!("arca-mkdir-{}", std::process::id()));
        std::fs::create_dir_all(&room).unwrap();

        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        w.add(
            "keep.txt",
            &b"hola"[..],
            Codec::Deflate,
            Level::NORMAL,
            None,
        )
        .unwrap();
        let archive = room.join("a.zip");
        std::fs::write(&archive, w.finish().unwrap().into_inner()).unwrap();

        let out = room.join("b.zip");
        let extra = [Addition {
            source: None,
            name: "nueva carpeta/".into(),
            codec: Codec::Store,
            level: Level::STORE,
        }];
        add_entries(&archive, &out, None, &extra, &|_, _, _| true).unwrap();

        let a = ZipArchive::open(std::fs::File::open(&out).unwrap()).unwrap();
        let made = a
            .entries()
            .iter()
            .find(|e| e.name == "nueva carpeta/")
            .expect("the folder is in the archive");
        assert!(made.is_dir, "and the archive knows it is one");
        assert_eq!(made.size, 0);

        let _ = std::fs::remove_dir_all(&room);
    }

    // Stopping halfway has to leave the archive exactly as it was. Every one of
    // these builds a new file beside the old one and swaps at the end, so what
    // this really checks is that the giving up happens before the swap and that
    // it says so instead of returning a half written archive as a success.
    #[test]
    fn giving_up_halfway_leaves_the_original_where_it_was() {
        let room = std::env::temp_dir().join(format!("arca-stop-{}", std::process::id()));
        std::fs::create_dir_all(&room).unwrap();

        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        for i in 0..6 {
            let body = format!("entry {i} ").repeat(40).into_bytes();
            w.add(
                &format!("f{i}.txt"),
                &body[..],
                Codec::Deflate,
                Level::NORMAL,
                None,
            )
            .unwrap();
        }
        let archive = room.join("a.zip");
        let before = w.finish().unwrap().into_inner();
        std::fs::write(&archive, &before).unwrap();

        let out = room.join("b.zip");
        let stopped = rename_entries(
            &archive,
            &out,
            None,
            &|e| format!("new-{}", e.name),
            // Three through, then stop.
            &|i, _, _| i < 3,
        );
        assert!(
            matches!(stopped, Err(Error::Cancelled)),
            "stopping is its own answer, not a success and not a failure"
        );
        assert_eq!(
            std::fs::read(&archive).unwrap(),
            before,
            "the archive being rewritten is never the one being written to"
        );

        let _ = std::fs::remove_dir_all(&room);
    }

    // Pasting into an archive rewrites it, so what was already inside has to
    // come back out unharmed, and a name that was already taken has to end up
    // pointing at the new bytes rather than appearing twice.
    #[test]
    fn adding_entries_keeps_the_old_ones_and_replaces_by_name() {
        let room = std::env::temp_dir().join(format!("arca-add-{}", std::process::id()));
        std::fs::create_dir_all(&room).unwrap();

        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        for name in ["keep.txt", "replace.txt"] {
            let body = format!("original {name} ").repeat(40).into_bytes();
            w.add(name, &body[..], Codec::Deflate, Level::NORMAL, None)
                .unwrap();
        }
        let archive = room.join("a.zip");
        std::fs::write(&archive, w.finish().unwrap().into_inner()).unwrap();

        let fresh = room.join("fresh.bin");
        std::fs::write(&fresh, b"brand new bytes".repeat(50)).unwrap();
        let extra = [
            Addition {
                source: Some(fresh.clone()),
                name: "replace.txt".into(),
                codec: Codec::Deflate,
                level: Level::NORMAL,
            },
            Addition {
                source: Some(fresh.clone()),
                name: "sub/added.bin".into(),
                codec: Codec::Store,
                level: Level::STORE,
            },
        ];
        let out = room.join("b.zip");
        add_entries(&archive, &out, None, &extra, &|_, _, _| true).unwrap();

        let mut a = ZipArchive::open(std::fs::File::open(&out).unwrap()).unwrap();
        let names: Vec<String> = a.entries().iter().map(|e| e.name.clone()).collect();
        assert_eq!(names, ["keep.txt", "replace.txt", "sub/added.bin"]);

        let mut got = Vec::new();
        a.extract_to(0, &mut got).unwrap();
        assert_eq!(got, "original keep.txt ".repeat(40).into_bytes());
        for i in [1, 2] {
            let mut got = Vec::new();
            a.extract_to(i, &mut got).unwrap();
            assert_eq!(got, b"brand new bytes".repeat(50), "entry {i}");
        }

        std::fs::remove_dir_all(&room).unwrap();
    }

    // Dropping a folder full of files into an archive that has a password now
    // compresses and seals on every core, which moves the key derivation off
    // the writing thread. Enough files to make sure more than one of them is in
    // the air at a time, and a folder among them, which has no file behind it.
    #[test]
    fn adding_a_pile_of_files_to_an_encrypted_archive_comes_back_whole() {
        let room = std::env::temp_dir().join(format!("arca-addmany-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&room);
        std::fs::create_dir_all(&room).unwrap();

        let archive = room.join("a.zip");
        std::fs::write(
            &archive,
            encrypted_archive("secret", Codec::Deflate, b"first"),
        )
        .unwrap();

        let mut extra = vec![Addition {
            source: None,
            name: "sub/".into(),
            codec: Codec::Store,
            level: Level::STORE,
        }];
        let bodies: Vec<Vec<u8>> = (0..25)
            .map(|i| format!("number {i} ").repeat(300).into_bytes())
            .collect();
        for (i, body) in bodies.iter().enumerate() {
            let path = room.join(format!("f{i}.txt"));
            std::fs::write(&path, body).unwrap();
            extra.push(Addition {
                source: Some(path),
                name: format!("sub/f{i}.txt"),
                codec: Codec::Deflate,
                level: Level::NORMAL,
            });
        }
        let out = room.join("b.zip");
        add_entries(&archive, &out, Some("secret"), &extra, &|_, _, _| true).unwrap();

        let mut a = ZipArchive::open(std::fs::File::open(&out).unwrap()).unwrap();
        assert_eq!(a.len(), 1 + extra.len());
        for i in 0..a.len() {
            let e = a.entries()[i].clone();
            if e.is_dir {
                continue;
            }
            let mut got = Vec::new();
            a.extract_to_with(i, &mut got, Some("secret")).unwrap();
            match e
                .name
                .strip_prefix("sub/f")
                .and_then(|r| r.strip_suffix(".txt").and_then(|n| n.parse::<usize>().ok()))
            {
                Some(n) => assert_eq!(got, bodies[n], "{}", e.name),
                None => assert_eq!(got, b"first", "{}", e.name),
            }
        }
        // The password has to be the one that was asked for, not none. Checked
        // on a file that was added, not on the one already in there: the point
        // is that sealing on a worker thread still seals.
        let mut a = ZipArchive::open(std::fs::File::open(&out).unwrap()).unwrap();
        let added = a
            .entries()
            .iter()
            .position(|e| e.name == "sub/f0.txt")
            .expect("the added file");
        assert!(a.extract_to(added, io::sink()).is_err());

        std::fs::remove_dir_all(&room).unwrap();
    }

    // Arca never writes ZipCrypto, so the only way to test reading it is to lay
    // the bytes out by hand the way the old tools do: a stored entry whose data
    // is the 12 byte header and the plaintext, encrypted as one run.
    fn zipcrypto_archive(name: &str, plain: &[u8], password: &str) -> Vec<u8> {
        zipcrypto_archive_with(name, plain, password, false)
    }

    // `streamed` lays the entry out the way a tool writing to a pipe does: flag
    // bit 3, zeros in the local header, a data descriptor after the data, and
    // the password check byte taken from the time instead of the CRC.
    fn zipcrypto_archive_with(name: &str, plain: &[u8], password: &str, streamed: bool) -> Vec<u8> {
        let crc = crc32fast::hash(plain);
        let time: u16 = if streamed { 0x6B21 } else { 0 };
        let mut body = vec![0u8; zipcrypto::HEADER];
        body[zipcrypto::HEADER - 1] = if streamed {
            (time >> 8) as u8
        } else {
            (crc >> 24) as u8
        };
        body.extend_from_slice(plain);
        zipcrypto::Keys::new(password.as_bytes()).encrypt(&mut body);

        let flags: u16 = if streamed { 0x0809 } else { 0x0801 };
        let (lfh_crc, lfh_comp, lfh_size) = if streamed {
            (0, 0, 0)
        } else {
            (crc, body.len() as u32, plain.len() as u32)
        };
        let mut out = Vec::new();
        out.extend_from_slice(&SIG_LFH.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&time.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&lfh_crc.to_le_bytes());
        out.extend_from_slice(&lfh_comp.to_le_bytes());
        out.extend_from_slice(&lfh_size.to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&body);
        if streamed {
            out.extend_from_slice(&SIG_DESCRIPTOR.to_le_bytes());
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(&(plain.len() as u32).to_le_bytes());
        }

        let cd_at = out.len();
        out.extend_from_slice(&SIG_CD.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&time.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&(plain.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        let cd_size = out.len() - cd_at;

        out.extend_from_slice(&SIG_EOCD.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&(cd_size as u32).to_le_bytes());
        out.extend_from_slice(&(cd_at as u32).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn zipcrypto_entry_comes_back_whole() {
        let plain = b"Un archivo del siglo pasado. ".repeat(70);
        let buf = zipcrypto_archive("viejo.txt", &plain, "secreto");

        let mut a = ZipArchive::open(IoCursor::new(buf.clone())).unwrap();
        assert!(a.has_encrypted());
        let mut got = Vec::new();
        a.extract_to_with(0, &mut got, Some("secreto")).unwrap();
        assert_eq!(got, plain);

        let mut a = ZipArchive::open(IoCursor::new(buf.clone())).unwrap();
        assert!(
            a.extract_to_with(0, io::sink(), Some("otra")).is_err(),
            "a wrong password must not produce a file"
        );
        let mut a = ZipArchive::open(IoCursor::new(buf.clone())).unwrap();
        assert!(
            a.extract_to_with(0, io::sink(), None).is_err(),
            "no password must not produce a file"
        );
    }

    #[test]
    fn the_password_check_answers_before_anything_is_extracted() {
        let zc = zipcrypto_archive("viejo.txt", &b"contenido".repeat(30), "secreto");
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        w.add_with_password(
            "nuevo.txt",
            &b"contenido".repeat(30)[..],
            Codec::Deflate,
            Level::NORMAL,
            None,
            Some("secreto"),
        )
        .unwrap();
        let aes = w.finish().unwrap().into_inner();

        for buf in [zc, aes] {
            let entries = ZipArchive::open(IoCursor::new(buf.clone()))
                .unwrap()
                .entries()
                .to_vec();
            let mut src = IoCursor::new(buf);
            assert!(check_password(&mut src, &entries, "secreto").is_ok());
            assert!(
                check_password(&mut src, &entries, "otra").is_err(),
                "a wrong password has to be caught here, not at extraction"
            );
        }
    }

    #[test]
    fn truncated_zipcrypto_entry_does_not_panic() {
        let buf = zipcrypto_archive("viejo.txt", &b"contenido".repeat(20), "secreto");
        for cut_at in 0..buf.len() {
            if let Ok(mut a) = ZipArchive::open(IoCursor::new(buf[..cut_at].to_vec())) {
                let _ = a.extract_to_with(0, io::sink(), Some("secreto"));
            }
        }
    }

    #[test]
    fn central_header_with_garbage_name_does_not_panic() {
        for seed in 0u32..200 {
            let n = (seed as usize % 40) + 1;
            let name_str: Vec<u8> = (0..n)
                .map(|i| ((seed.wrapping_mul(2_654_435_761) >> (i % 24)) & 0xFF) as u8)
                .collect();
            for flags in [0u16, 0x800] {
                let b = central_header(flags, &name_str);
                let _ = read_central_header(&mut Cursor::new(&b));
                for cut_at in 0..b.len() {
                    let _ = read_central_header(&mut Cursor::new(&b[..cut_at]));
                }
            }
        }
    }

    // Arca writes AES-256 only, so AES-128 and AES-192 entries are laid out by
    // hand: method 99, the 0x9901 field in both headers, and salt, verifier,
    // ciphertext and authentication code as the data. `crc` is zero for AE-2
    // and the real checksum for AE-1.
    fn aes_archive(strength: u8, plain: &[u8], password: &str, deflate: bool, crc: u32) -> Vec<u8> {
        let name = b"cifrado.txt";
        let known = aes::sizes(strength).is_some();
        let (salt_len, _) = aes::sizes(strength).unwrap_or((8, 16));
        let mut body = if deflate {
            deflate_block(plain, Level::NORMAL).unwrap()
        } else {
            plain.to_vec()
        };
        let salt: Vec<u8> = (0..salt_len as u8)
            .map(|i| i.wrapping_mul(29) ^ 0x5A)
            .collect();
        let sealed_as = if known { strength } else { aes::STRENGTH_128 };
        let (verifier, auth) = aes::seal(password, &salt, sealed_as, &mut body).unwrap();
        let mut data = salt;
        data.extend_from_slice(&verifier);
        data.extend_from_slice(&body);
        data.extend_from_slice(&auth);

        let mut extra = Vec::new();
        extra.extend_from_slice(&aes::EXTRA_AE.to_le_bytes());
        extra.extend_from_slice(&7u16.to_le_bytes());
        extra.extend_from_slice(&(if crc == 0 { 2u16 } else { 1u16 }).to_le_bytes());
        extra.extend_from_slice(&aes::VENDOR_AE.to_le_bytes());
        extra.push(strength);
        extra.extend_from_slice(&(if deflate { 8u16 } else { 0u16 }).to_le_bytes());

        let fixed = |out: &mut Vec<u8>| {
            out.extend_from_slice(&0x0001u16.to_le_bytes());
            out.extend_from_slice(&aes::METHOD_AE.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(plain.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&(extra.len() as u16).to_le_bytes());
        };
        let mut out = Vec::new();
        out.extend_from_slice(&SIG_LFH.to_le_bytes());
        out.extend_from_slice(&51u16.to_le_bytes());
        fixed(&mut out);
        out.extend_from_slice(name);
        out.extend_from_slice(&extra);
        out.extend_from_slice(&data);

        let cd_at = out.len();
        out.extend_from_slice(&SIG_CD.to_le_bytes());
        out.extend_from_slice(&51u16.to_le_bytes());
        out.extend_from_slice(&51u16.to_le_bytes());
        fixed(&mut out);
        out.extend_from_slice(&[0u8; 14]);
        out.extend_from_slice(name);
        out.extend_from_slice(&extra);
        let cd_size = out.len() - cd_at;

        out.extend_from_slice(&SIG_EOCD.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&(cd_size as u32).to_le_bytes());
        out.extend_from_slice(&(cd_at as u32).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    fn aes_ciphertext_at(strength: u8) -> usize {
        let (salt_len, _) = aes::sizes(strength).unwrap();
        LFH_FIXED + "cifrado.txt".len() + 11 + salt_len + aes::VERIFIER
    }

    #[test]
    fn aes_128_and_192_entries_come_back_whole() {
        let plain = b"Una clave mas corta sigue siendo una clave. ".repeat(40);
        for strength in [aes::STRENGTH_128, aes::STRENGTH_192, aes::STRENGTH_256] {
            for deflate in [false, true] {
                for crc in [0, crc32fast::hash(&plain)] {
                    let buf = aes_archive(strength, &plain, "secreto", deflate, crc);
                    let mut a = ZipArchive::open(IoCursor::new(buf.clone())).unwrap();
                    assert!(a.has_encrypted());
                    let mut got = Vec::new();
                    a.extract_to_with(0, &mut got, Some("secreto")).unwrap();
                    assert_eq!(got, plain, "strength {strength}, deflate {deflate}");

                    assert!(a.extract_to_with(0, io::sink(), Some("otra")).is_err());
                    assert!(a.extract_to_with(0, io::sink(), None).is_err());
                    let entries = a.entries().to_vec();
                    let mut src = IoCursor::new(buf);
                    assert!(check_password(&mut src, &entries, "secreto").is_ok());
                    assert!(check_password(&mut src, &entries, "otra").is_err());
                }
            }
        }
    }

    #[test]
    fn an_aes_entry_without_its_local_field_takes_the_directory_strength() {
        let plain = b"la clave corta".repeat(10);
        let without_local_field = |strength: u8| {
            let mut buf = aes_archive(strength, &plain, "k", true, 0);
            let field = LFH_FIXED + "cifrado.txt".len();
            buf.drain(field..field + 11);
            buf[28..30].copy_from_slice(&0u16.to_le_bytes());
            let eocd = buf.len() - EOCD_MIN;
            let cd_at = u32::from_le_bytes(buf[eocd + 16..eocd + 20].try_into().unwrap()) - 11;
            buf[eocd + 16..eocd + 20].copy_from_slice(&cd_at.to_le_bytes());
            buf
        };
        let buf = without_local_field(aes::STRENGTH_128);
        let mut a = ZipArchive::open(IoCursor::new(buf)).unwrap();
        let mut got = Vec::new();
        a.extract_to_with(0, &mut got, Some("k")).unwrap();
        assert_eq!(got, plain);

        for strength in [aes::STRENGTH_128, aes::STRENGTH_192, aes::STRENGTH_256] {
            let buf = without_local_field(strength);
            let e = ZipArchive::open(IoCursor::new(buf.clone()))
                .unwrap()
                .entries()[0]
                .clone();
            let mut got = Vec::new();
            extract_entry_with(&mut IoCursor::new(buf.clone()), &e, &mut got, Some("k"))
                .unwrap_or_else(|err| panic!("strength {strength}: {err}"));
            assert_eq!(got, plain);
            check_password(&mut IoCursor::new(buf), std::slice::from_ref(&e), "k")
                .unwrap_or_else(|err| panic!("strength {strength}: {err}"));
        }

        let buf = without_local_field(aes::STRENGTH_128);
        let real = ZipArchive::open(IoCursor::new(buf.clone()))
            .unwrap()
            .entries()[0]
            .clone();
        for bad in [0u8, 4, 0xFF] {
            let mut e = real.clone();
            e.aes_strength = Some(bad);
            let r = extract_entry_with(&mut IoCursor::new(buf.clone()), &e, Vec::new(), Some("k"));
            assert!(
                matches!(r, Err(Error::Unsupported(ref m)) if m.contains("AES strength")),
                "strength {bad}: {r:?}"
            );
            let r = check_password(&mut IoCursor::new(buf.clone()), &[e], "k");
            assert!(r.is_err(), "strength {bad}");
        }
        let data_end = LFH_FIXED + "cifrado.txt".len() + real.compressed_size as usize;
        for cut in [0, LFH_FIXED, LFH_FIXED + 16, data_end - 3] {
            let r = extract_entry_with(
                &mut IoCursor::new(buf[..cut].to_vec()),
                &real,
                Vec::new(),
                Some("k"),
            );
            assert!(r.is_err(), "cut at {cut}");
        }
    }

    #[test]
    fn a_flipped_bit_in_an_aes_128_or_192_entry_is_caught() {
        let plain = b"0123456789abcdefghij";
        for strength in [aes::STRENGTH_128, aes::STRENGTH_192] {
            let buf = aes_archive(strength, plain, "k", false, 0);
            let first = aes_ciphertext_at(strength);
            for i in 0..plain.len() {
                let mut bad = buf.clone();
                bad[first + i] ^= 0x01;
                let mut a = ZipArchive::open(IoCursor::new(bad)).unwrap();
                let r = a.extract_to_with(0, &mut Vec::new(), Some("k"));
                assert!(
                    matches!(r, Err(Error::Tampered { .. })),
                    "strength {strength}, byte {i} went through unnoticed: {r:?}"
                );
            }
        }
    }

    #[test]
    fn an_aes_strength_nobody_writes_is_refused() {
        for strength in [0u8, 4, 0xFF] {
            let buf = aes_archive(strength, b"datos", "k", false, 0);
            let r = ZipArchive::open(IoCursor::new(buf));
            assert!(
                matches!(r, Err(Error::Format(ref m)) if m.contains("AES strength")),
                "strength {strength}: {:?}",
                r.err()
            );
        }
    }

    #[test]
    fn truncated_or_garbled_aes_128_and_192_entries_do_not_panic() {
        for strength in [aes::STRENGTH_128, aes::STRENGTH_192] {
            let buf = aes_archive(strength, &b"contenido".repeat(20), "k", true, 0);
            for cut_at in 0..buf.len() {
                if let Ok(mut a) = ZipArchive::open(IoCursor::new(buf[..cut_at].to_vec())) {
                    let _ = a.extract_to_with(0, io::sink(), Some("k"));
                }
            }
            for at in 0..buf.len() {
                let mut bad = buf.clone();
                bad[at] = bad[at].wrapping_add(0x41);
                if let Ok(mut a) = ZipArchive::open(IoCursor::new(bad)) {
                    let _ = a.extract_to_with(0, io::sink(), Some("k"));
                }
            }
        }
    }

    #[test]
    fn rewriting_an_aes_128_archive_keeps_it_or_moves_it_to_256() {
        let plain = b"lo que habia dentro".repeat(30);
        let buf = aes_archive(aes::STRENGTH_128, &plain, "k", true, 0);
        let strength_of = |buf: &[u8]| {
            let a = ZipArchive::open(IoCursor::new(buf.to_vec())).unwrap();
            aes::parse_extra(&a.kept[0].extra).map(|i| i.strength)
        };

        let renamed = through_files("aes128-rename", &buf, |from, to| {
            rename_entries(from, to, Some("k"), &|_| "otro.txt".into(), &|_, _, _| true)
        });
        assert_eq!(strength_of(&renamed), Some(aes::STRENGTH_128));
        let mut a = ZipArchive::open(IoCursor::new(renamed)).unwrap();
        let mut got = Vec::new();
        a.extract_to_with(0, &mut got, Some("k")).unwrap();
        assert_eq!(got, plain);

        let moved = through_files("aes128-password", &buf, |from, to| {
            rewrite_password(from, to, Some("k"), Some("nueva"), &|_, _, _| true)
        });
        assert_eq!(strength_of(&moved), Some(aes::STRENGTH_256));
        let mut a = ZipArchive::open(IoCursor::new(moved)).unwrap();
        let mut got = Vec::new();
        a.extract_to_with(0, &mut got, Some("nueva")).unwrap();
        assert_eq!(got, plain);
    }

    fn commented_archive(comment: &[u8]) -> Vec<u8> {
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        w.add("a.txt", &b"uno"[..], Codec::Store, Level::STORE, None)
            .unwrap();
        w.add("b.txt", &b"dos"[..], Codec::Store, Level::STORE, None)
            .unwrap();
        w.registros[0].kept = Some(Kept {
            made_by: 0x031E,
            needed: 20,
            flags: 0x0800,
            method: 0,
            time: w.registros[0].time_val,
            date: w.registros[0].date_val,
            comment: "nota de la entrada".as_bytes().to_vec(),
            ..Kept::default()
        });
        w.set_comment(comment).unwrap();
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn comments_are_read_and_survive_every_rewrite() {
        let text = "Archivo de prueba\ncon dos l\u{ed}neas";
        let buf = commented_archive(text.as_bytes());
        let a = ZipArchive::open(IoCursor::new(buf.clone())).unwrap();
        assert_eq!(a.comment(), text);
        assert_eq!(read_comment(IoCursor::new(buf.clone())).unwrap(), text);
        assert_eq!(a.entry_comment(0).as_deref(), Some("nota de la entrada"));
        assert_eq!(a.entry_comment(1), None);
        assert_eq!(a.entry_comment(99), None);

        let room = std::env::temp_dir().join(format!("arca-comment-source-{}", std::process::id()));
        std::fs::create_dir_all(&room).unwrap();
        let file = room.join("c.txt");
        std::fs::write(&file, b"tres").unwrap();
        let addition = [Addition {
            source: Some(file.clone()),
            name: "c.txt".into(),
            codec: Codec::Deflate,
            level: Level::NORMAL,
        }];
        let outputs = [
            through_files("comment-remove", &buf, |f, t| {
                remove_entries(f, t, None, &|e| e.name != "b.txt", &|_, _, _| true)
            }),
            through_files("comment-rename", &buf, |f, t| {
                rename_entries(f, t, None, &|e| format!("x/{}", e.name), &|_, _, _| true)
            }),
            through_files("comment-add", &buf, |f, t| {
                add_entries(f, t, None, &addition, &|_, _, _| true)
            }),
            through_files("comment-password", &buf, |f, t| {
                rewrite_password(f, t, None, Some("k"), &|_, _, _| true)
            }),
        ];
        std::fs::remove_dir_all(&room).unwrap();
        for out in outputs {
            let a = ZipArchive::open(IoCursor::new(out)).unwrap();
            assert_eq!(a.comment(), text);
            assert_eq!(a.entry_comment(0).as_deref(), Some("nota de la entrada"));
        }
    }

    #[test]
    fn a_comment_that_is_not_utf8_reads_as_code_page_437() {
        let buf = commented_archive(b"caf\x82");
        let a = ZipArchive::open(IoCursor::new(buf)).unwrap();
        assert_eq!(a.comment(), "caf\u{e9}");
    }

    #[test]
    fn an_archive_written_after_a_prefix_counts_offsets_from_the_file_start() {
        let mut out = IoCursor::new(Vec::new());
        out.write_all(b"a program in front").unwrap();
        let mut w = ZipWriter::after(out).unwrap();
        w.add("a.txt", &b"uno"[..], Codec::Deflate, Level::NORMAL, None)
            .unwrap();
        let buf = w.finish().unwrap().into_inner();
        let mut a = ZipArchive::open(IoCursor::new(buf)).unwrap();
        assert_eq!(a.entries()[0].offset, 18);
        let mut got = Vec::new();
        a.extract_to(0, &mut got).unwrap();
        assert_eq!(got, b"uno");
    }

    #[test]
    fn comments_the_writer_cannot_keep_are_refused() {
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        assert!(w.set_comment(&vec![b'a'; MAX_COMMENT]).is_ok());
        assert!(matches!(
            w.set_comment(&vec![b'a'; MAX_COMMENT + 1]),
            Err(Error::Limit(_))
        ));
        let mut fake = b"before ".to_vec();
        fake.extend_from_slice(&SIG_EOCD.to_le_bytes());
        assert!(w.set_comment(&fake).is_err());
    }

    #[test]
    fn comments_are_set_and_cleared_without_touching_the_rest() {
        let mut buf = commented_archive(b"caf\x82");
        let set = |buf: &[u8], tag: &str, c: Comments<'_>| {
            through_files(tag, buf, |f, t| set_comments(f, t, &c, &|_, _, _| true))
        };
        let out = set(
            &buf,
            "comment-entry",
            Comments {
                archive: None,
                entry: Some(("b.txt", "segunda l\u{ed}nea\notra".as_bytes())),
            },
        );
        let a = ZipArchive::open(IoCursor::new(out.clone())).unwrap();
        assert_eq!(a.comment(), "caf\u{e9}");
        assert_eq!(a.entry_comment(0).as_deref(), Some("nota de la entrada"));
        assert_eq!(
            a.entry_comment(1).as_deref(),
            Some("segunda l\u{ed}nea\notra")
        );
        let out = set(
            &out,
            "comment-archive",
            Comments {
                archive: Some(b"nuevo"),
                entry: Some(("a.txt", b"")),
            },
        );
        let mut a = ZipArchive::open(IoCursor::new(out)).unwrap();
        assert_eq!(a.comment(), "nuevo");
        assert_eq!(a.entry_comment(0), None);
        let mut got = Vec::new();
        a.extract_to(1, &mut got).unwrap();
        assert_eq!(got, b"dos");

        buf = commented_archive(b"");
        let room = std::env::temp_dir().join(format!("arca-comment-bad-{}", std::process::id()));
        std::fs::create_dir_all(&room).unwrap();
        let (from, to) = (room.join("a.zip"), room.join("b.zip"));
        std::fs::write(&from, &buf).unwrap();
        let missing = Comments {
            archive: None,
            entry: Some(("nope.txt", b"x")),
        };
        assert!(matches!(
            set_comments(&from, &to, &missing, &|_, _, _| true),
            Err(Error::Format(_))
        ));
        let long = vec![b'a'; MAX_COMMENT + 1];
        let too_long = Comments {
            archive: None,
            entry: Some(("a.txt", &long)),
        };
        assert!(matches!(
            set_comments(&from, &to, &too_long, &|_, _, _| true),
            Err(Error::Limit(_))
        ));
        let fake = [b"x".as_slice(), &SIG_EOCD.to_le_bytes()].concat();
        let hostile = Comments {
            archive: Some(&fake),
            entry: None,
        };
        assert!(set_comments(&from, &to, &hostile, &|_, _, _| true).is_err());
        std::fs::remove_dir_all(&room).unwrap();
    }

    #[test]
    fn a_folder_comment_answers_with_or_without_the_slash_and_encryption_stays() {
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        w.add_with_password("dir/", io::empty(), Codec::Store, Level::STORE, None, None)
            .unwrap();
        w.add_with_password(
            "dir/s.txt",
            &b"secreto"[..],
            Codec::Deflate,
            Level::NORMAL,
            None,
            Some("pw"),
        )
        .unwrap();
        let buf = w.finish().unwrap().into_inner();
        let out = through_files("comment-folder", &buf, |f, t| {
            set_comments(
                f,
                t,
                &Comments {
                    archive: None,
                    entry: Some(("dir", b"carpeta")),
                },
                &|_, _, _| true,
            )
        });
        let out = through_files("comment-secret", &out, |f, t| {
            set_comments(
                f,
                t,
                &Comments {
                    archive: None,
                    entry: Some(("dir\\s.txt", b"cifrado")),
                },
                &|_, _, _| true,
            )
        });
        let mut a = ZipArchive::open(IoCursor::new(out)).unwrap();
        assert_eq!(a.entry_comment(0).as_deref(), Some("carpeta"));
        assert_eq!(a.entry_comment(1).as_deref(), Some("cifrado"));
        assert!(a.entries()[1].encrypted);
        let mut got = Vec::new();
        a.extract_to_with(1, &mut got, Some("pw")).unwrap();
        assert_eq!(got, b"secreto");
    }

    #[test]
    fn a_comment_cut_short_or_overlong_does_not_panic_or_stop_the_archive() {
        let buf = commented_archive(b"a comment that will be cut");
        let eocd = buf.len() - EOCD_MIN - 26;
        for cut in 0..=26 {
            let short = buf[..buf.len() - cut].to_vec();
            let a = ZipArchive::open(IoCursor::new(short)).unwrap();
            assert_eq!(a.comment().len(), 26 - cut);
            assert_eq!(a.len(), 2);
        }
        for len in [0u16, 1, 27, 1000, u16::MAX] {
            let mut bad = buf.clone();
            bad[eocd + 20..eocd + 22].copy_from_slice(&len.to_le_bytes());
            let a = ZipArchive::open(IoCursor::new(bad.clone())).unwrap();
            assert_eq!(a.comment().len(), (len as usize).min(26));
            let _ = read_comment(IoCursor::new(bad));
        }
        for cut in 0..buf.len() {
            let _ = read_comment(IoCursor::new(buf[..cut].to_vec()));
            let _ = ZipArchive::open(IoCursor::new(buf[..cut].to_vec()));
        }
    }

    fn with_raw_comment(comment: &[u8]) -> Vec<u8> {
        let mut w = ZipWriter::new(IoCursor::new(Vec::new()));
        w.add("a.txt", &b"uno"[..], Codec::Store, Level::STORE, None)
            .unwrap();
        w.add("b.txt", &b"dos"[..], Codec::Deflate, Level::NORMAL, None)
            .unwrap();
        w.comment = comment.to_vec();
        w.finish().unwrap().into_inner()
    }

    fn empty_end_record() -> Vec<u8> {
        let mut r = SIG_EOCD.to_le_bytes().to_vec();
        r.extend_from_slice(&[0; EOCD_MIN - 4]);
        r
    }

    fn assert_whole(buf: &[u8], comment: &[u8]) {
        let mut a = ZipArchive::open(IoCursor::new(buf.to_vec())).unwrap();
        assert_eq!(a.len(), 2);
        assert_eq!(a.comment, comment);
        assert_eq!(
            read_comment(IoCursor::new(buf.to_vec())).unwrap(),
            decode_comment(comment, false)
        );
        let mut got = Vec::new();
        a.extract_to(1, &mut got).unwrap();
        assert_eq!(got, b"dos");
    }

    #[test]
    fn an_end_record_inside_the_comment_does_not_hide_the_entries() {
        let mut comment = b"see below ".to_vec();
        comment.extend_from_slice(&empty_end_record());
        assert_whole(&with_raw_comment(&comment), &comment);
    }

    #[test]
    fn a_rewrite_keeps_every_entry_behind_an_end_record_in_the_comment() {
        let mut comment = b"see below ".to_vec();
        comment.extend_from_slice(&empty_end_record());
        let buf = with_raw_comment(&comment);
        let outputs = [
            through_files("eocd-remove", &buf, |f, t| {
                remove_entries(f, t, None, &|_| true, &|_, _, _| true)
            }),
            through_files("eocd-rename", &buf, |f, t| {
                rename_entries(f, t, None, &keep_name, &|_, _, _| true)
            }),
            through_files("eocd-add", &buf, |f, t| {
                add_entries(f, t, None, &[], &|_, _, _| true)
            }),
            through_files("eocd-password", &buf, |f, t| {
                rewrite_password(f, t, None, Some("k"), &|_, _, _| true)
            }),
            through_files("eocd-entry-comment", &buf, |f, t| {
                let c = Comments {
                    archive: None,
                    entry: Some(("a.txt", b"nota")),
                };
                set_comments(f, t, &c, &|_, _, _| true)
            }),
        ];
        for (i, out) in outputs.iter().enumerate() {
            let a = ZipArchive::open(IoCursor::new(out.clone())).unwrap();
            assert_eq!(a.len(), 2, "{i}");
            assert_eq!(a.comment, comment, "{i}");
        }
        let mut a = ZipArchive::open(IoCursor::new(outputs[3].clone())).unwrap();
        let mut got = Vec::new();
        a.extract_to_with(1, &mut got, Some("k")).unwrap();
        assert_eq!(got, b"dos");
        assert_whole(&outputs[0], &comment);
    }

    #[test]
    fn a_damaged_tail_behind_an_end_record_in_the_comment_never_panics() {
        let mut comment = b"x".to_vec();
        comment.extend_from_slice(&empty_end_record());
        let buf = with_raw_comment(&comment);
        let real = buf.len() - EOCD_MIN - comment.len();
        for cut in 0..=buf.len() {
            let short = buf[..cut].to_vec();
            let _ = read_comment(IoCursor::new(short.clone()));
            let opened = ZipArchive::open(IoCursor::new(short));
            if cut < real + EOCD_MIN - 2 {
                assert!(opened.is_err(), "{cut}");
            } else {
                assert_eq!(opened.unwrap().len(), 2, "{cut}");
            }
        }
        for at in real.saturating_sub(64)..buf.len() {
            for value in [0x00, 0x01, 0x50, 0xff] {
                let mut bad = buf.clone();
                bad[at] = value;
                let _ = read_comment(IoCursor::new(bad.clone()));
                let _ = ZipArchive::open(IoCursor::new(bad));
            }
        }
    }

    #[test]
    fn a_full_end_record_inside_the_comment_is_not_taken_for_the_real_one() {
        let plain = with_raw_comment(b"");
        let mut comment = b"copy: ".to_vec();
        comment.extend_from_slice(&plain[plain.len() - EOCD_MIN..]);
        assert_whole(&with_raw_comment(&comment), &comment);

        let mut comment = b"empty, here: ".to_vec();
        comment.extend_from_slice(&empty_end_record());
        let mut buf = with_raw_comment(&comment);
        let fake = buf.len() - EOCD_MIN;
        buf[fake + 16..fake + 20].copy_from_slice(&(fake as u32).to_le_bytes());
        let comment = buf[buf.len() - comment.len()..].to_vec();
        assert_whole(&buf, &comment);

        let real = buf.len() - EOCD_MIN - comment.len();
        let mut gap = buf[..real].to_vec();
        gap.extend_from_slice(b"gap!");
        gap.extend_from_slice(&buf[real..]);
        let fake = gap.len() - EOCD_MIN;
        gap[fake + 16..fake + 20].copy_from_slice(&(fake as u32).to_le_bytes());
        let comment = gap[gap.len() - comment.len()..].to_vec();
        assert_whole(&gap, &comment);
    }

    fn as_zip64(plain: &[u8], comment: &[u8]) -> Vec<u8> {
        let eocd = plain.len() - EOCD_MIN;
        let mut c = Cursor::at(plain, eocd + 10).unwrap();
        let n = c.u16le("n").unwrap() as u64;
        let size = c.u32le("size").unwrap() as u64;
        let offset = c.u32le("offset").unwrap() as u64;
        let mut out = plain[..eocd].to_vec();
        let z_off = out.len() as u64;
        out.extend_from_slice(&SIG_EOCD64.to_le_bytes());
        out.extend_from_slice(&44u64.to_le_bytes());
        out.extend_from_slice(&[0x1E, 0x03, 45, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        for v in [n, n, size, offset] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&SIG_LOC64.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&z_off.to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&SIG_EOCD.to_le_bytes());
        out.extend_from_slice(&[0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF]);
        out.extend_from_slice(&[0xFF; 8]);
        out.extend_from_slice(&(comment.len() as u16).to_le_bytes());
        out.extend_from_slice(comment);
        out
    }

    #[test]
    fn a_zip64_end_record_copied_into_the_comment_does_not_borrow_its_locator() {
        let plain = with_raw_comment(b"");
        let real = as_zip64(&plain, b"");
        assert_whole(&real, b"");
        let mut comment = b"copy: ".to_vec();
        comment.extend_from_slice(&real[real.len() - EOCD_MIN..]);
        assert_whole(&as_zip64(&plain, &comment), &comment);
    }
}

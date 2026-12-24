//! Compressed streams, checksums and little-endian numbers.

use crate::Error;
use miniz_oxide::inflate::stream::{InflateState, inflate};
use miniz_oxide::{DataFormat, MZError, MZFlush, MZStatus};

/// How much one document may unpack to. A report of 157 pages takes half a megabyte.
pub const MAX_UNPACKED: usize = 64 << 20;

/// How many records or XML nodes one section may have. The same report has 15,000.
pub const MAX_NODES: u32 = 2_000_000;

/// How many parts of one table may have a fill of their own. Each cell looks through them.
pub const MAX_ZONES: usize = 1000;

/// Inflate a raw deflate stream of at most `limit` bytes and return what follows it.
pub fn inflated(data: &[u8], limit: usize) -> Result<(Vec<u8>, &[u8]), Error> {
    let mut state = InflateState::new_boxed(DataFormat::Raw);
    let (mut out, mut part, mut rest) = (Vec::new(), vec![0; 1 << 16], data);
    loop {
        let step = inflate(&mut state, rest, &mut part, MZFlush::None);
        out.extend_from_slice(&part[..step.bytes_written]);
        rest = &rest[step.bytes_consumed..];
        if out.len() > limit {
            return Err(Error::TooLarge);
        }
        match step.status {
            Ok(MZStatus::StreamEnd) => return Ok((out, rest)),
            Ok(MZStatus::Ok) if step.bytes_written + step.bytes_consumed > 0 => {}
            Err(MZError::Buf) if step.bytes_written > 0 => {}
            _ => return Err(Error::Damaged("압축")),
        }
    }
}

/// The checksum that both ZIP and Hangul use.
pub fn crc32(data: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut i = 0;
        while i < 256 {
            let (mut value, mut bit) = (i as u32, 0);
            while bit < 8 {
                value = if value & 1 == 1 { value >> 1 ^ 0xEDB8_8320 } else { value >> 1 };
                bit += 1;
            }
            table[i] = value;
            i += 1;
        }
        table
    };
    !data.iter().fold(!0, |crc, byte| crc >> 8 ^ TABLE[(crc as u8 ^ byte) as usize])
}

pub fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

pub fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// UTF-16 text stored after its length, and the position behind it.
pub fn text_at(data: &[u8], at: usize) -> Option<(String, usize)> {
    let start = at + 2;
    let end = start + 2 * usize::from(u16_at(data, at)?);
    Some((utf16(data.get(start..end)?)?, end))
}

pub fn utf16(data: &[u8]) -> Option<String> {
    let units = data.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit));
    char::decode_utf16(units).collect::<Result<_, _>>().ok()
}

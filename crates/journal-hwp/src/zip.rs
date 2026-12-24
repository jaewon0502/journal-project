//! Reads the files of a ZIP archive, as strictly as its checksums allow.

use crate::Error;
use crate::bytes::{crc32, inflated, u16_at, u32_at};
use std::collections::BTreeMap;

const BROKEN: Error = Error::Damaged("파일 묶음");

struct Entry<'a> {
    method: u16,
    crc: u32,
    size: usize,
    packed: &'a [u8],
}

pub struct Archive<'a> {
    entries: BTreeMap<String, Entry<'a>>,
    /// How many more bytes may be unpacked.
    limit: usize,
}

impl<'a> Archive<'a> {
    pub fn open(data: &'a [u8], limit: usize) -> Result<Self, Error> {
        let mut entries = BTreeMap::new();
        for entry in directory(data).ok_or(BROKEN)? {
            let (name, entry) = entry?;
            if entries.insert(name, entry).is_some() {
                return Err(BROKEN);
            }
        }
        Ok(Self { entries, limit })
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    pub fn text(&mut self, name: &str) -> Result<String, Error> {
        let entry = self.entries.get(name).ok_or(BROKEN)?;
        if entry.size > self.limit {
            return Err(Error::TooLarge);
        }
        let data = match entry.method {
            0 => entry.packed.to_vec(),
            8 => {
                let (data, rest) = inflated(entry.packed, entry.size)?;
                if !rest.is_empty() {
                    return Err(BROKEN);
                }
                data
            }
            _ => return Err(Error::Unsupported("압축 방식")),
        };
        if data.len() != entry.size || crc32(&data) != entry.crc {
            return Err(Error::Damaged("점검값"));
        }
        self.limit -= data.len();
        String::from_utf8(data).map_err(|_| BROKEN)
    }
}

type Listed<'a> = Result<(String, Entry<'a>), Error>;

/// The entries listed at the end of the archive.
fn directory(data: &[u8]) -> Option<Vec<Listed<'_>>> {
    let earliest = data.len().saturating_sub(22 + usize::from(u16::MAX));
    // The end record is followed only by a comment of the stated length.
    let end = (earliest..=data.len().checked_sub(22)?).rev().find(|at| {
        data[*at..].starts_with(b"PK\x05\x06")
            && u16_at(data, at + 20).is_some_and(|comment| at + 22 + usize::from(comment) == data.len())
    })?;
    let (disk, count) = (u32_at(data, end + 4)?, u16_at(data, end + 10)?);
    let (size, start) = (u32_at(data, end + 12)? as usize, u32_at(data, end + 16)? as usize);
    if disk != 0 || u16_at(data, end + 8)? != count || start.checked_add(size)? != end {
        return None;
    }
    let (mut at, mut found) = (start, Vec::new());
    for _ in 0..count {
        let head = data[at..end].starts_with(b"PK\x01\x02").then(|| &data[at..end])?;
        let length = |place| u16_at(head, place).map(usize::from);
        let name_end = 46 + length(28)?;
        let name = std::str::from_utf8(head.get(46..name_end)?).ok()?;
        found.push(entry(data, head, name).unwrap_or(Err(BROKEN)));
        at += name_end + length(30)? + length(32)?;
        if at > end {
            return None;
        }
    }
    (at == end).then_some(found)
}

fn entry<'a>(data: &'a [u8], head: &[u8], name: &str) -> Option<Listed<'a>> {
    if u16_at(head, 8)? & 1 == 1 {
        return Some(Err(Error::Encrypted));
    }
    let (packed_size, size) = (u32_at(head, 20)? as usize, u32_at(head, 24)? as usize);
    let local = data.get(u32_at(head, 42)? as usize..)?;
    let name_end = 30 + usize::from(u16_at(local, 26)?);
    if !local.starts_with(b"PK\x03\x04") || local.get(30..name_end)? != name.as_bytes() {
        return None;
    }
    let start = name_end + usize::from(u16_at(local, 28)?);
    let packed = local.get(start..start.checked_add(packed_size)?)?;
    let entry = Entry { method: u16_at(head, 10)?, crc: u32_at(head, 16)?, size, packed };
    Some(Ok((name.to_owned(), entry)))
}

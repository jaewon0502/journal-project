//! Prepare an offline Journal source from a Hancom HWP or HWPX file.
//!
//! An editor compares article claims with this text, so a file is refused
//! whenever a part of it may be missing or wrong. What is left out on purpose
//! is named in the notes of the source file.

mod bytes;
mod hwp;
mod hwpx;
mod layout;
mod model;
mod number;
mod style;
mod zip;

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::{self, Read, Write};
use std::path::Path;
use std::{fmt, fs};

#[derive(Debug)]
pub enum Error {
    NotHwp,
    OldVersion,
    Encrypted,
    Distribution,
    /// Insertions and deletions that nobody has accepted or rejected yet.
    Changes,
    /// The part of the file that is broken.
    Damaged(&'static str),
    /// The part of the file that this reader does not know.
    Unsupported(&'static str),
    TooLarge,
    TooDeep,
    NoText,
    OutputExists(String),
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::NotHwp => f.write_str("HWP나 HWPX 파일이 아닙니다. 원본 파일을 확인하세요."),
            Self::OldVersion => {
                f.write_str("오래된 HWP 형식입니다. 한글에서 HWPX로 다시 저장한 뒤 그 파일을 사용하세요.")
            }
            Self::Encrypted => f.write_str(
                "암호나 문서 보안이 걸려 있어 읽을 수 없습니다. 보안을 푼 파일이나 PDF를 사용하세요.",
            ),
            Self::Distribution => {
                f.write_str("배포용 문서라 읽을 수 없습니다. 편집할 수 있는 원본이나 PDF를 사용하세요.")
            }
            Self::Changes => f.write_str(
                "확정하지 않은 변경 내용이 남아 있습니다. 한글에서 변경 내용을 적용하거나 취소한 뒤 다시 저장하세요.",
            ),
            Self::Damaged(part) => {
                write!(f, "파일이 손상되었거나 구조가 달라 저장하지 않았습니다. 읽지 못한 곳은 {part}입니다.")
            }
            Self::Unsupported(part) => {
                write!(f, "읽을 수 없는 내용이 있어 저장하지 않았습니다. 해당 내용은 {part}입니다.")
            }
            Self::TooLarge => f.write_str("문서가 너무 커서 읽지 않았습니다. PDF를 사용하세요."),
            Self::TooDeep => f.write_str("표나 글상자가 너무 여러 겹이라 읽지 않았습니다. PDF를 사용하세요."),
            Self::NoText => f.write_str("읽을 수 있는 글자가 없습니다. 그림만 있는 문서인지 확인하세요."),
            Self::OutputExists(path) => {
                write!(f, "출력 파일이 이미 있습니다. 다른 경로를 지정하세요. {path}")
            }
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// The name and version of this reader.
pub const EXTRACTOR: &str = concat!("journal-hwp ", env!("CARGO_PKG_VERSION"));

/// Pictures make a file large, not its text.
const LARGEST_FILE: u64 = 512 << 20;

/// The text of a document and what the editor must know about it.
#[derive(Debug)]
pub struct Text {
    pub kind: &'static str,
    pub text: String,
    pub notes: Vec<String>,
}

/// The `journal-document-text-v1` file that the page opens.
#[derive(Serialize)]
struct Source<'a> {
    format: &'static str,
    kind: &'static str,
    name: &'a str,
    sha256: String,
    extractor: &'static str,
    source: Origin,
    notes: &'a [String],
    text: &'a str,
}

/// Always empty here. The title and the dates that Hangul stores often belong
/// to an older document from which the file was copied.
#[derive(Default, Serialize)]
struct Origin {
    title: &'static str,
    url: &'static str,
    published: &'static str,
    modified: &'static str,
    version: &'static str,
}

/// Read the visible text of an HWP or HWPX file.
pub fn read_text(data: &[u8]) -> Result<Text, Error> {
    let mut pen = style::Pen::default();
    let (kind, sections) = if data.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        ("hwp", hwp::read(data, &mut pen)?)
    } else if data.starts_with(b"PK\x03\x04") {
        ("hwpx", hwpx::read(data, &mut pen)?)
    } else if data.starts_with(b"HWP Document File") {
        return Err(Error::OldVersion);
    } else {
        return Err(Error::NotHwp);
    };
    let text = layout::write(&sections, &mut pen.cautions)?;
    if text.trim().is_empty() {
        return Err(Error::NoText);
    }
    Ok(Text { kind, text, notes: pen.cautions.notes() })
}

/// Write the text of `input` to `output` and return it. An existing `output` is never replaced.
pub fn prepare(input: &Path, output: &Path) -> Result<Text, Error> {
    let mut data = Vec::new();
    fs::File::open(input)?.take(LARGEST_FILE + 1).read_to_end(&mut data)?;
    if data.len() as u64 > LARGEST_FILE {
        return Err(Error::TooLarge);
    }
    let read = read_text(&data)?;
    let source = Source {
        format: "journal-document-text-v1",
        kind: read.kind,
        name: &input.file_name().unwrap_or_default().to_string_lossy(),
        sha256: Sha256::digest(&data).iter().map(|byte| format!("{byte:02x}")).collect(),
        extractor: EXTRACTOR,
        source: Origin::default(),
        notes: &read.notes,
        text: &read.text,
    };
    let mut json = serde_json::to_vec(&source).map_err(io::Error::from)?;
    json.push(b'\n');
    let folder = output.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(&json)?;
    // The finished file appears only if the output name is still free.
    file.persist_noclobber(output).map_err(|failed| match failed.error.kind() {
        io::ErrorKind::AlreadyExists => Error::OutputExists(output.display().to_string()),
        _ => Error::Io(failed.error),
    })?;
    Ok(read)
}

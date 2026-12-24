//! Prepare an offline, page-aligned Journal source from a PDF.
//!
//! Port of `tools/prepare_pdf_source.py`. The screen matches the file back to
//! its PDF by SHA-256, so text and hash must come from the same bytes.

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::{fmt, fs, thread};

#[derive(Debug)]
pub enum Error {
    NotPdf,
    NoPoppler,
    Unreadable,
    NoText,
    OutputExists(String),
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::NotPdf => f.write_str("PDF의 시작 또는 끝이 잘못되었습니다. 원본 PDF를 확인하세요."),
            Self::NoPoppler => f.write_str("Poppler의 pdftotext를 설치한 뒤 다시 실행하세요."),
            Self::Unreadable => {
                f.write_str("PDF를 읽지 못했습니다. 암호 설정이나 파일 손상 여부를 확인하세요.")
            }
            Self::NoText => {
                f.write_str("추출할 텍스트가 없습니다. 스캔본은 텍스트가 포함된 PDF가 필요합니다.")
            }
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

/// The `journal-pdf-text-v1` file read by `docs/reader/document-file.js`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Source<'a> {
    format: &'static str,
    pdf_name: &'a str,
    pdf_sha256: String,
    pages: Vec<&'a str>,
}

/// Write the page texts of `pdf` to `output` and return the page count.
///
/// `extract` receives the PDF bytes and returns its text with a form feed after
/// each page. An existing `output` is never replaced.
pub fn prepare(
    pdf: &Path,
    output: &Path,
    extract: impl FnOnce(&[u8]) -> Result<String, Error>,
) -> Result<usize, Error> {
    let data = fs::read(pdf)?;
    if !is_complete_pdf(&data) {
        return Err(Error::NotPdf);
    }
    let text = extract(&data)?;
    let pages: Vec<_> = text.strip_suffix('\u{c}').unwrap_or(&text).split('\u{c}').collect();
    if pages.iter().all(|page| page.trim().is_empty()) {
        return Err(Error::NoText);
    }
    let count = pages.len();
    let source = Source {
        format: "journal-pdf-text-v1",
        pdf_name: &pdf.file_name().unwrap_or_default().to_string_lossy(),
        pdf_sha256: Sha256::digest(&data).iter().map(|byte| format!("{byte:02x}")).collect(),
        pages,
    };
    let folder = output.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    serde_json::to_writer(&mut file, &source).map_err(io::Error::from)?;
    file.write_all(b"\n")?;
    // The finished file appears only if the output name is still free.
    file.persist_noclobber(output).map_err(|failed| match failed.error.kind() {
        io::ErrorKind::AlreadyExists => Error::OutputExists(output.display().to_string()),
        _ => Error::Io(failed.error),
    })?;
    Ok(count)
}

fn is_complete_pdf(data: &[u8]) -> bool {
    let end = data.iter().rposition(|byte| !b"\0\t\n\x0c\r ".contains(byte)).map_or(0, |i| i + 1);
    data.starts_with(b"%PDF-") && data[..end].ends_with(b"%%EOF")
}

/// Extract text with Poppler, keeping table columns aligned.
pub fn pdftotext(data: &[u8]) -> Result<String, Error> {
    let mut child = Command::new("pdftotext")
        .args(["-layout", "-enc", "UTF-8", "-eol", "unix", "-", "-"])
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => Error::NoPoppler,
            _ => Error::Io(error),
        })?;
    let input = child.stdin.take();
    // Write from another thread: a large PDF fills both pipes at once.
    let extraction = thread::scope(|scope| {
        scope.spawn(move || input.map(|mut pipe| pipe.write_all(data)));
        child.wait_with_output()
    })?;
    let complained = extraction.stderr.windows(12).any(|part| part == b"Syntax Error");
    if !extraction.status.success() || complained {
        return Err(Error::Unreadable);
    }
    String::from_utf8(extraction.stdout).map_err(|_| Error::Unreadable)
}

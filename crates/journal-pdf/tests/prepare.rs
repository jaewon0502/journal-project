use journal_pdf::{Error, prepare};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{fs, str};

/// A real PDF with page objects, content streams and a cross-reference table.
fn make_pdf(pages: &[Option<&str>]) -> Vec<u8> {
    let kids: String = (0..pages.len()).map(|i| format!("{} 0 R ", 4 + i * 2)).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.trim(), pages.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    for (i, text) in pages.iter().enumerate() {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            5 + i * 2
        ));
        let content =
            text.map_or("0 0 60 60 re f".to_owned(), |t| format!("BT /F1 12 Tf 40 720 Td ({t}) Tj ET"));
        objects.push(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()));
    }
    let (mut data, mut offsets) = (String::from("%PDF-1.4\n"), Vec::new());
    for (i, object) in objects.iter().enumerate() {
        offsets.push(data.len());
        data += &format!("{} 0 obj\n{object}\nendobj\n", i + 1);
    }
    let (xref, size) = (data.len(), objects.len() + 1);
    data += &format!("xref\n0 {size}\n0000000000 65535 f \n");
    data.extend(offsets.iter().map(|offset| format!("{offset:010} 00000 n \n")));
    data += &format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n");
    data.into_bytes()
}

fn run(args: &[&Path]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_journal-pdf")).args(args).output().unwrap()
}

fn poppler() -> bool {
    let found = Command::new("pdftotext").arg("-v").output().is_ok();
    if !found {
        eprintln!("Poppler pdftotext가 없어 PDF 통합 검사를 건너뜁니다.");
    }
    found
}

fn files(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<_> = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect();
    found.sort();
    found
}

#[test]
fn writes_physical_pages_and_never_replaces_a_file() {
    if !poppler() {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let pdf = folder.path().join("원본 자료.pdf");
    fs::write(&pdf, make_pdf(&[Some("First page"), None, Some("Third page"), None])).unwrap();
    let result = run(&[&pdf]);
    assert!(result.status.success(), "{}", str::from_utf8(&result.stderr).unwrap());
    let output = folder.path().join("원본 자료.journal-source.json");
    let source: Value = serde_json::from_slice(&fs::read(&output).unwrap()).unwrap();
    assert_eq!(source["format"], "journal-pdf-text-v1");
    assert_eq!(source["pdfName"], "원본 자료.pdf");
    assert!(source["extractor"].as_str().unwrap().starts_with("Poppler pdftotext "), "{source}");
    assert_eq!(source["pages"], json!(["First page\n", "", "Third page\n", ""]));

    let existing = folder.path().join("existing.json");
    fs::write(&existing, "keep me").unwrap();
    assert!(!run(&[&pdf, Path::new("--output"), &existing]).status.success());
    assert_eq!(fs::read(&existing).unwrap(), b"keep me");
    let mut expected = vec![pdf, output, existing];
    expected.sort();
    assert_eq!(files(folder.path()), expected);
}

#[test]
fn unusable_pdfs_leave_nothing_behind() {
    if !poppler() {
        return;
    }
    let mut truncated = make_pdf(&[Some("Recoverable text")]);
    truncated.truncate(truncated.len() - "%%EOF\n".len());
    for data in [
        make_pdf(&[None, None]),
        vec![],
        b"not PDF".to_vec(),
        b"%PDF-1.4\nbroken\n%%EOF\n".to_vec(),
        truncated,
    ] {
        let folder = tempfile::tempdir().unwrap();
        let pdf = folder.path().join("source.pdf");
        fs::write(&pdf, data).unwrap();
        assert!(!run(&[&pdf, Path::new("-o"), &folder.path().join("requested.json")]).status.success());
        assert_eq!(files(folder.path()), [pdf]);
    }
}

#[test]
fn text_and_hash_come_from_one_snapshot() {
    let folder = tempfile::tempdir().unwrap();
    let (pdf, output) = (folder.path().join("source.pdf"), folder.path().join("explicit destination.json"));
    let data = make_pdf(&[Some("Original file")]);
    fs::write(&pdf, &data).unwrap();
    let count = prepare(&pdf, &output, "test", |input| {
        assert_eq!(input, data);
        fs::write(&pdf, make_pdf(&[Some("Changed file")])).unwrap();
        Ok("  Original file  \n\n\u{c}".to_owned())
    });
    assert_eq!(count.unwrap(), 1);
    let source: Value = serde_json::from_slice(&fs::read(&output).unwrap()).unwrap();
    assert_eq!(source["pages"], json!(["  Original file  \n\n"]));
    fs::write(&pdf, &data).unwrap();
    assert!(matches!(prepare(&pdf, &output, "test", |_| Ok("x".into())), Err(Error::OutputExists(_))));
}

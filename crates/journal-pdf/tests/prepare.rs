use journal_pdf::{Error, prepare};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{fs, str};

/// A real PDF with page objects, content streams and a cross-reference table. A page
/// is one line of text or, starting with BT, its content. /F2 shows A and D as 명 and 만.
fn make_pdf(pages: &[Option<&str>]) -> Vec<u8> {
    let kids: String = (0..pages.len()).map(|i| format!("{} 0 R ", 4 + i * 2)).collect();
    let last = 4 + pages.len() * 2;
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.trim(), pages.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    for (i, text) in pages.iter().enumerate() {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Resources << /Font << /F1 3 0 R /F2 {last} 0 R >> >> /Contents {} 0 R >>",
            5 + i * 2
        ));
        let content = match text {
            None => "0 0 60 60 re f".to_owned(),
            Some(content) if content.starts_with("BT") => content.to_string(),
            Some(text) => format!("BT /F1 12 Tf 40 720 Td ({text}) Tj ET"),
        };
        objects.push(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()));
    }
    objects
        .push(format!("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /ToUnicode {} 0 R >>", last + 1));
    let map = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /Test def /CMapType 2 def \
               1 begincodespacerange <00> <FF> endcodespacerange 2 beginbfchar <41> <BA85> <44> <B9CC> endbfchar \
               endcmap end end";
    objects.push(format!("<< /Length {} >>\nstream\n{map}\nendstream", map.len()));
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
    // CI sets it, so that a missing Poppler fails there and is no quiet skip.
    assert!(found || std::env::var("REQUIRE_POPPLER").as_deref() != Ok("1"), "Poppler pdftotext is missing");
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
    assert!(source.get("notes").is_none(), "{source}");

    let existing = folder.path().join("existing.json");
    fs::write(&existing, "keep me").unwrap();
    assert!(!run(&[&pdf, Path::new("--output"), &existing]).status.success());
    assert_eq!(fs::read(&existing).unwrap(), b"keep me");
    let mut expected = vec![pdf, output, existing];
    expected.sort();
    assert_eq!(files(folder.path()), expected);
}

/// A line with a smaller, raised mark between a figure and a unit.
fn figure(y: u32, before: &str, mark: &str, after: &str) -> String {
    noted(40, y, before, mark, after)
}

fn noted(x: u32, y: u32, before: &str, mark: &str, after: &str) -> String {
    format!(
        "BT /F1 14 Tf {x} {y} Td ({before}) Tj /F1 8 Tf 5 Ts ({mark}) Tj /F1 14 Tf 0 Ts ({after}) Tj ET\n"
    )
}

fn cell(x: u32, y: u32, text: &str, size: u32) -> String {
    format!("BT /F1 {size} Tf {x} {y} Td ({text}) Tj ET\n")
}

#[test]
fn raised_digits_stay_apart_from_their_figure() {
    if !poppler() {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let read = |name: &str, pages: &[Option<&str>]| {
        let pdf = folder.path().join(name);
        fs::write(&pdf, make_pdf(pages)).unwrap();
        assert!(run(&[&pdf]).status.success());
        let output = fs::read(pdf.with_extension("journal-source.json")).unwrap();
        let source: Value = serde_json::from_slice(&output).unwrap();
        let words = |page: &Value| page.as_str().unwrap().split_whitespace().collect::<Vec<_>>().join(" ");
        let pages: Vec<_> = source["pages"].as_array().unwrap().iter().map(words).collect();
        (pages, source["notes"].clone())
    };
    let marks =
        figure(700, "310", "1\\)", "p") + &figure(660, "7", "3", "cars") + &figure(620, "61.4", "2", "%");
    let plain = "BT /F1 14 Tf 40 700 Td (73cars) Tj ET\n";
    // The page before keeps its number, and another page with a true 73 is left alone.
    let expected = ["", "310¹⁾p 7³cars 61.4²%", "73cars"].map(str::to_owned).to_vec();
    assert_eq!(read("noted.pdf", &[None, Some(&marks), Some(plain)]), (expected, Value::Null));
    // A true 73 on the same page is told apart by the words around the figure.
    let known = plain.to_owned() + &figure(660, "Now 7", "3", "cars");
    assert_eq!(read("known.pdf", &[Some(&known)]), (vec!["73cars Now 7³cars".to_owned()], Value::Null));
    // Two equal lines cannot be told apart, so the editor has to look.
    let equal = plain.to_owned() + &figure(660, "7", "3", "cars");
    let note = "1쪽 ‘73cars’에는 각주 번호가 섞였을 수 있습니다. 원본 PDF와 대조하세요.";
    assert_eq!(read("equal.pdf", &[Some(&equal)]), (vec!["73cars 73cars".to_owned()], json!([note])));

    let one = |name: &str, page: String| {
        let (mut pages, notes) = read(name, &[Some(&page)]);
        (pages.remove(0), notes)
    };
    let note = |figure: &str| {
        json!([format!("1쪽 ‘{figure}’에는 각주 번호가 섞였을 수 있습니다. 원본 PDF와 대조하세요.")])
    };
    // An amount word belongs to its figure.
    let amount =
        "BT /F1 14 Tf 40 700 Td (5) Tj /F2 14 Tf (D) Tj /F1 8 Tf 5 Ts (3) Tj /F2 14 Tf 0 Ts (A) Tj ET\n";
    assert_eq!(one("amount.pdf", amount.to_owned()), ("5만³명".to_owned(), Value::Null));
    // Cells with a gap between them are not the figure, and a noted cell is told apart from a sentence.
    let cells = cell(200, 670, "7", 14) + &cell(320, 670, "2", 14);
    let page =
        noted(200, 700, "7", "2", "") + &cell(320, 700, "14", 14) + &cells + &figure(640, "7", "2", "cars");
    assert_eq!(one("cells.pdf", page), ("7² 14 7 2 7²cars".to_owned(), Value::Null));
    let page =
        noted(200, 700, "310", "1\\)", "") + &cell(320, 700, "14", 14) + &figure(670, "310", "1\\)", "p");
    assert_eq!(one("cell.pdf", page), ("310¹⁾ 14 310¹⁾p".to_owned(), Value::Null));
    // The true 52 before a noted one is not taken for it.
    let page = cell(40, 700, "52", 14) + &noted(110, 700, "5", "2", "") + &cell(134, 700, "52", 14);
    assert_eq!(one("row.pdf", page), ("52 52 52".to_owned(), note("52")));
    // Beside the cell above, Poppler lists 36 and its note as two lines. Another version may not.
    let page = cell(205, 676, "15,113", 10) + &cell(130, 660, "36", 10);
    let parted = one("parted.pdf", page + "BT /F1 5.5 Tf 141.12 663 Td (2\\)) Tj ET\n");
    let marked = ("15,113 36²⁾".to_owned(), Value::Null);
    assert!(parted == marked || parted == ("15,113 362)".to_owned(), note("362)")), "{parted:?}");
    // Beside 125 in text that runs up the page, 12 looks raised. 12512 is only a part of another figure.
    let upward = [(200, 300, "125"), (213, 305, "12")]
        .map(|(x, y, text)| format!("BT /F1 14 Tf 0 1 -1 0 {x} {y} Tm ({text}) Tj ET\n"));
    assert_eq!(one("upward.pdf", cell(40, 700, "125125", 14) + &upward.concat()).1, Value::Null);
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
        Ok(("  Original file  \n\n\u{c}".to_owned(), Vec::new()))
    });
    assert_eq!(count.unwrap(), 1);
    let source: Value = serde_json::from_slice(&fs::read(&output).unwrap()).unwrap();
    assert_eq!(source["pages"], json!(["  Original file  \n\n"]));
    fs::write(&pdf, &data).unwrap();
    assert!(matches!(
        prepare(&pdf, &output, "test", |_| Ok(("x".into(), Vec::new()))),
        Err(Error::OutputExists(_))
    ));
}

use journal_pdf::{BUILTIN, Error, PageProblem, layout_text};
use miniz_oxide::deflate::compress_to_vec_zlib;
use serde_json::{Value, json};
use std::process::{Command, Output};
use std::{fs, str};

/// Maps the codes A, B and C to 가, 나 and 다. D has no Unicode value, and E and F
/// are visible symbols recorded as a space and as a character of no width.
const HANGUL: &str = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap
/CMapName /Test def /CMapType 2 def
1 begincodespacerange <00> <FF> endcodespacerange
5 beginbfchar <41> <AC00> <42> <B098> <43> <B2E4> <45> <00A0> <46> <200B> endbfchar
endcmap end end";

/// What a test adds to the PDF of `make_pdf`. The first of `objects` has the
/// number 6 plus twice the number of pages.
#[derive(Default)]
struct Extra<'a> {
    catalog: &'a str,
    fonts: &'a str,
    forms: &'a str,
    objects: Vec<Vec<u8>>,
}

/// A PDF whose /F1 is Helvetica and whose /F2 is a drawn font with the `HANGUL` map.
/// Each page is given as extra page attributes and its content, which is compressed.
fn make_pdf(pages: &[(&str, &str)]) -> Vec<u8> {
    make_pdf_with(pages, Extra::default())
}

fn make_pdf_with(pages: &[(&str, &str)], extra: Extra) -> Vec<u8> {
    let Extra { catalog, fonts, forms, objects: added } = extra;
    let kids: String = (0..pages.len()).map(|i| format!("{} 0 R ", 6 + i * 2)).collect();
    let mut objects = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>").into(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {} /MediaBox [0 0 600 800] >>", pages.len()).into(),
        b"<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] /FontMatrix [0.001 0 0 0.001 0 0]
            /CharProcs << /box 4 0 R >> /Encoding << /Differences [65 /box /box /box /box /box /box] >>
            /FirstChar 65 /LastChar 70 /Widths [1000 1000 1000 1000 1000 1000] /ToUnicode 5 0 R >>"
            .to_vec(),
        stream("", b"1000 0 0 0 900 900 d1 100 0 800 800 re f"),
        stream("", HANGUL.as_bytes()),
    ];
    for (i, (attributes, content)) in pages.iter().enumerate() {
        let page = format!(
            "<< /Type /Page /Parent 2 0 R {attributes} /Contents {} 0 R /Resources << /XObject << {forms} >>
                /Font << {fonts} /F2 3 0 R /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>",
            7 + i * 2
        );
        objects.push(page.into());
        objects.push(stream("/Filter /FlateDecode", &compress_to_vec_zlib(content.as_bytes(), 6)));
    }
    objects.extend(added);
    let (mut data, mut table) = (b"%PDF-1.4\n".to_vec(), String::new());
    for (i, object) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", data.len());
        data.extend([format!("{} 0 obj\n", i + 1).as_bytes(), object, b"\nendobj\n"].concat());
    }
    let (xref, size) = (data.len(), objects.len() + 1);
    data.extend(format!("xref\n0 {size}\n0000000000 65535 f \n{table}").bytes());
    data.extend(format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").bytes());
    data
}

fn stream(attributes: &str, content: &[u8]) -> Vec<u8> {
    let start = format!("<< /Length {} {attributes} >>\nstream\n", content.len());
    [start.as_bytes(), content, b"\nendstream"].concat()
}

/// A font that draws a box for every code and has no character names.
fn true_type() -> Vec<u8> {
    let words = |values: &[i32]| values.iter().flat_map(|value| (*value as u16).to_be_bytes()).collect();
    let mut head = vec![0; 27];
    (head[0], head[6], head[7], head[9], head[20], head[21]) = (1, 0x5F0F, 0x3CF5, 1000, 1000, 1000);
    let mut hhea = vec![0; 18];
    (hhea[0], hhea[2], hhea[3], hhea[5], hhea[17]) = (1, 800, -200, 1000, 1);
    let mut maxp = vec![0; 16];
    (maxp[0], maxp[2], maxp[3], maxp[4], maxp[7]) = (1, 2, 4, 1, 2);
    let outline = [1, 100, 0, 800, 800, 3, 0, 0x0101, 0x0101, 100, 700, 0, -700, 0, 0, 800, 0];
    let mut cmap: Vec<u8> = words(&[0, 1, 1, 0, 0, 12, 0, 262, 0]);
    cmap.extend([1; 256]);
    let tables: [(&[u8], Vec<u8>); 7] = [
        (b"cmap", cmap),
        (b"glyf", words(&outline)),
        (b"head", words(&head)),
        (b"hhea", words(&hhea)),
        (b"hmtx", words(&[1000, 0, 0])),
        (b"loca", words(&[0, 0, 17])),
        (b"maxp", words(&maxp)),
    ];
    let mut font: Vec<u8> = words(&[1, 0, tables.len() as i32, 64, 2, 48]);
    let mut offset = (font.len() + 16 * tables.len()) as u32;
    for (tag, table) in &tables {
        font.extend([*tag, &[0; 4], &offset.to_be_bytes(), &(table.len() as u32).to_be_bytes()].concat());
        offset += table.len() as u32;
    }
    font.extend(tables.into_iter().flat_map(|(_, table)| table));
    font
}

/// Content that shows `text` with its first baseline starting at `x`, `y`.
fn show(font: &str, x: f64, y: f64, text: &str) -> String {
    format!("BT /{font} 10 Tf {x} {y} Td ({text}) Tj ET\n")
}

fn read(content: &str) -> Result<String, Error> {
    layout_text(&make_pdf(&[("", content)]))
}

fn is_incomplete(pdf: &[u8]) -> bool {
    matches!(layout_text(pdf), Err(Error::Page(1, PageProblem::Incomplete)))
}

/// The page number and problem for which `content` on a second page is refused.
fn refusal(content: &str) -> (usize, PageProblem) {
    match layout_text(&make_pdf(&[("", &show("F1", 40.0, 700.0, "Fine")), ("", content)])) {
        Err(Error::Page(number, problem)) => (number, problem),
        other => panic!("{other:?}"),
    }
}

#[test]
fn keeps_table_columns_aligned() {
    let mut content = String::new();
    // Drawn out of reading order, with a triangle-like sign right before its number.
    for (y, cells) in [(680.0, ["B", "-1.5", "20"]), (700.0, ["A", "3,869", "4,079"])] {
        for (x, cell) in [(300.0, cells[2]), (40.0, cells[0]), (200.0, cells[1])] {
            content += &show("F1", x, y, cell);
        }
    }
    let text = read(&content).unwrap();
    let lines: Vec<_> = text.trim_end_matches('\u{c}').lines().collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].split_whitespace().collect::<Vec<_>>(), ["A", "3,869", "4,079"]);
    assert_eq!(lines[1].split_whitespace().collect::<Vec<_>>(), ["B", "-1.5", "20"]);
    assert_eq!(lines[0].find("3,869"), lines[1].find("-1.5"));
    assert_eq!(lines[0].find("4,079"), lines[1].find("20"));
}

#[test]
fn reads_a_bold_effect_once() {
    let twice = show("F1", 40.0, 700.0, "11 won") + &show("F1", 40.3, 700.0, "11 won");
    assert_eq!(read(&twice).unwrap(), "11 won\n\u{c}");
    // Korean word processors draw a bold word twice and go on from the second copy.
    let word = "BT /F2 10 Tf -3 Tc 40 700 Td (AB) Tj 0.3 0 Td (ABC) Tj ET";
    assert_eq!(read(word).unwrap(), "가나다\n\u{c}");
}

#[test]
fn labels_printed_over_each_other_do_not_mix() {
    let level = show("F1", 40.0, 700.0, "358584") + &show("F1", 52.0, 700.0, "358159");
    let text = read(&level).unwrap();
    assert_eq!(text.split_whitespace().collect::<Vec<_>>(), ["358584", "358159"]);
    let alike = show("F1", 40.0, 700.0, "358584") + &show("F1", 40.3, 700.0, "35159");
    assert_eq!(read(&alike).unwrap().split_whitespace().collect::<Vec<_>>(), ["358584", "35159"]);
    let raised =
        show("F1", 40.0, 700.0, "10") + &show("F1", 51.5, 703.0, "2") + &show("F1", 80.0, 700.0, "m");
    assert_eq!(read(&raised).unwrap().split_whitespace().collect::<Vec<_>>(), ["10", "2", "m"]);
}

#[test]
fn footnote_marks_stay_apart_from_their_number() {
    // A mark is smaller and higher than the value. A number in one size stays whole.
    let small = "BT /F1 10 Tf 40 700 Td (25.3) Tj /F1 6 Tf 3 Ts (1) Tj 0 Ts /F1 10 Tf ( %) Tj ET";
    assert_eq!(read(small).unwrap(), "25.3 1 %\n\u{c}");
    let whole = "BT /F1 10 Tf 40 700 Td (25.) Tj (31) Tj ET";
    assert_eq!(read(whole).unwrap(), "25.31\n\u{c}");
}

#[test]
fn separate_tables_have_a_blank_line_between_them() {
    let mut content = String::new();
    // Rows are 18 points apart. The second table has no header of its own.
    for (y, cells) in [
        (700.0, ["", "2022", "2023"]),
        (682.0, ["Seoul", "20", "30"]),
        (664.0, ["Busan", "21", "31"]),
        (620.0, ["Daejeon", "60", "50"]),
        (602.0, ["Gwangju", "61", "51"]),
    ] {
        for (x, cell) in [40.0, 200.0, 300.0].into_iter().zip(cells) {
            content += &show("F1", x, y, cell);
        }
    }
    let text = read(&content).unwrap();
    let starts = text.lines().map(|line| line.split_whitespace().next().unwrap_or_default());
    assert_eq!(starts.collect::<Vec<_>>(), ["2022", "Seoul", "Busan", "", "Daejeon", "Gwangju", ""]);
}

#[test]
fn joins_a_number_broken_inside_its_cell() {
    // The rest of the row runs between the two parts of 12,036.
    let row = show("F1", 40.0, 694.0, "Balance") + &show("F1", 140.0, 694.0, "3,950");
    let row = row + &show("F1", 260.0, 694.0, "725") + &show("F1", 200.0, 700.0, "-12,03");
    let text = read(&(row.clone() + &show("F1", 200.0, 688.0, "6"))).unwrap();
    assert_eq!(text.split_whitespace().collect::<Vec<_>>(), ["Balance", "3,950", "-12,036", "725"]);
    // A digit under another column is no part of the number.
    let apart = read(&(row + &show("F1", 400.0, 688.0, "6"))).unwrap();
    assert!(!apart.contains("12,036"), "{apart}");
}

#[test]
fn reads_mapped_glyphs_and_refuses_unmapped_ones() {
    assert_eq!(read(&show("F2", 40.0, 700.0, "ABC")).unwrap(), "가나다\n\u{c}");
    assert_eq!(refusal(&show("F2", 40.0, 700.0, "ABD")), (2, PageProblem::Unmapped));
    assert_eq!(read(&show("F2", 40.0, 700.0, "AEB")).unwrap(), "가\u{fffd}나\n\u{c}");
    assert_eq!(read(&show("F2", 40.0, 700.0, "AFB")).unwrap(), "가\u{fffd}나\n\u{c}");
}

#[test]
fn refuses_characters_the_library_would_guess() {
    let pdf = |text: &str| {
        let font = "/F3 << /Type /Font /Subtype /TrueType /BaseFont /ABCDEF+Test /FirstChar 65 /LastChar 68
            /Widths [1000 1000 1000 1000] /FontDescriptor << /Type /FontDescriptor /Flags 4
            /FontName /ABCDEF+Test /FontFile2 8 0 R >> /ToUnicode 5 0 R >>";
        let objects = vec![stream("", &true_type())];
        let extra = Extra { fonts: font, objects, ..Default::default() };
        make_pdf_with(&[("", &show("F3", 40.0, 700.0, text))], extra)
    };
    assert_eq!(layout_text(&pdf("ABC")).unwrap(), "가나다\n\u{c}");
    // The map has no D. The library would take the code for the letter.
    assert!(is_incomplete(&pdf("ABCD")));
}

#[test]
fn refuses_text_drawn_as_shapes_or_outside_the_page() {
    let shape = "0 0 m 0 5 5 5 5 0 c 5 -5 0 -5 0 0 c f";
    let outlines: String = (0..120).map(|i| format!("q 1 0 0 1 {} 600 cm {shape} Q\n", 40 + i * 4)).collect();
    assert_eq!(refusal(&(show("F1", 40.0, 700.0, "Title") + &outlines)), (2, PageProblem::Drawn));
    let text = show("F1", 40.0, 700.0, &"Many characters. ".repeat(6));
    assert!(read(&(text.clone() + &text.replace("700", "680") + &outlines)).is_ok());
    let beside = show("F1", 40.0, 700.0, "Text") + &show("F1", 700.0, 700.0, "9");
    assert_eq!(refusal(&beside), (2, PageProblem::Outside));
}

#[test]
fn replacement_text_covers_its_glyphs_once() {
    let content = format!("/Span << /ActualText (1/2) >> BDC {} EMC", show("F2", 40.0, 700.0, "DD"));
    assert_eq!(read(&content).unwrap(), "1/2\n\u{c}");
}

#[test]
fn follows_turned_pages_and_refuses_mixed_directions() {
    let upright = show("F1", 40.0, 700.0, "First") + &show("F1", 40.0, 680.0, "Second");
    let sideways = "BT /F1 10 Tf 0 1 -1 0 100 40 Tm (First) Tj 0 -20 Td (Second) Tj ET";
    for (attributes, content) in
        [("/Rotate 90", &*upright), ("/Rotate 180", &upright), ("/Rotate 90", sideways), ("", sideways)]
    {
        let text = layout_text(&make_pdf(&[(attributes, content)])).unwrap();
        assert_eq!(text, "First\nSecond\n\u{c}", "{attributes} {content}");
    }
    assert_eq!(refusal(&(upright.clone() + sideways)), (2, PageProblem::Direction));
    // A scan may slope while its page number does not. Long rows would then fall apart.
    let sloped = "BT /F1 10 Tf 1 0.005 -0.005 1 40 600 Tm (Sloped) Tj ET";
    assert_eq!(read(sloped).unwrap(), "Sloped\n\u{c}");
    assert_eq!(refusal(&(upright + sloped)), (2, PageProblem::Direction));
}

#[test]
fn refuses_text_that_the_library_would_skip() {
    let text = show("F1", 40.0, 700.0, "Text");
    for content in [
        show("F9", 40.0, 700.0, "Missing font"),
        format!("{text} /Missing Do"),
        format!("{text} 1 2 brokenoperator"),
        "BT 40 700 Td (\u{ac00} without a font) Tj ET".to_owned(),
        // Everything after these would be lost.
        format!("{text} BT /F1 10 Tf 40 600 Td (Open Tj ET {text}"),
        format!("{text} BT /F1 10 Tf 40 600 Td [(Open) Tj ET {text}"),
        format!("{text} BT /F1 10 Tf 40 600 Td <41 Tj ET {text}"),
        format!("{text} /Span << /Open 1 BDC {text}"),
        format!("{text} /Span << /ActualText (x) >> BDC {text}"),
    ] {
        assert_eq!(refusal(&content), (2, PageProblem::Incomplete), "{content}");
    }
}

#[test]
fn refuses_fields_whose_text_is_missing_or_outdated() {
    let pdf = |catalog: &str, field: &str, drawing: &str| {
        let page = format!("/Annots [<< /Type /Annot /Subtype /Widget /Rect [40 600 200 620] {field} >>]");
        let form = "/Type /XObject /Subtype /Form /BBox [0 0 160 20]
            /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >>";
        let objects = vec![stream(form, drawing.as_bytes()), b"<< /FT /Tx /T (Total) /V (100) >>".to_vec()];
        let extra = Extra { catalog, objects, ..Default::default() };
        make_pdf_with(&[(&page, &show("F1", 40.0, 700.0, "Text"))], extra)
    };
    let (drawn, value) = (show("F1", 2.0, 5.0, "100"), "/V (100) /AP << /N 8 0 R >>");
    assert_eq!(layout_text(&pdf("", value, &drawn)).unwrap(), "Text\n\n100\n\u{c}");
    assert!(layout_text(&pdf("", "/V /Off", "")).is_ok(), "a button without text");
    assert!(is_incomplete(&pdf("", "/V (100)", "")), "not drawn");
    assert!(is_incomplete(&pdf("", "/Parent 9 0 R", "")), "a value of the field above");
    assert!(is_incomplete(&pdf("", value, "")), "an empty drawing");
    let outdated = "/AcroForm << /Fields [] /NeedAppearances true >>";
    assert!(is_incomplete(&pdf(outdated, value, &drawn)), "a drawing to be replaced");
}

#[test]
fn limits_the_work_a_small_file_can_cause() {
    // 64 MB of blanks take 64 KB in the file.
    let content = show("F1", 40.0, 700.0, "Text") + &" ".repeat(64 << 20);
    assert!(matches!(read(&content), Err(Error::Unreadable)));
    // Each of ten forms draws the next one ten times.
    let form = |i: usize| {
        let next = format!(
            "/Type /XObject /Subtype /Form /BBox [0 0 9 9] /Resources << /XObject << /X {i} 0 R >> >>"
        );
        stream(&next, "/X Do ".repeat(10).as_bytes())
    };
    let mut objects: Vec<_> = (9..18).map(form).collect();
    objects.push(stream("/Type /XObject /Subtype /Form /BBox [0 0 9 9]", b"0 0 9 9 re f"));
    let extra = Extra { forms: "/X 8 0 R", objects, ..Default::default() };
    assert!(is_incomplete(&make_pdf_with(&[("", "/X Do")], extra)));
}

#[test]
fn blank_pages_keep_their_place() {
    let text = show("F1", 40.0, 700.0, "Text");
    let pages = make_pdf(&[("", ""), ("", &text), ("", "0 0 60 60 re f")]);
    assert_eq!(layout_text(&pages).unwrap(), "\u{c}Text\n\u{c}\u{c}");
}

#[test]
fn refuses_damaged_files() {
    let intact = make_pdf(&[("", &show("F2", 40.0, 700.0, "ABC"))]);
    assert_eq!(layout_text(&intact).unwrap(), "가나다\n\u{c}");
    let find = |part: &str| intact.windows(part.len()).rposition(|found| found == part.as_bytes()).unwrap();
    let second = format!("{:010}", find("2 0 obj"));
    for (from, to) in [
        // The library would search the file for objects instead.
        ("startxref\n", "startxref\n1"),
        ("/Type /Catalog", "/Type  /  Catalog"),
        ("0000000009", &second),
        // The library would look for the end of the data or skip the page.
        ("/Length 40", "/Length 90"),
        ("/Count 1", "/Count 2"),
        ("/Kids [6 0 R ]", "/Kids [9 0 R ]"),
        // The library would guess the characters, or read compressed bytes as content.
        ("/ToUnicode 5 0 R", "/ToUnicode 9 0 R"),
        ("/FlateDecode", "/FlateDecodd"),
    ] {
        let at = find(from);
        let damaged = [&intact[..at], to.as_bytes(), &intact[at + from.len()..]].concat();
        assert!(matches!(layout_text(&damaged), Err(Error::Unreadable)), "{from}");
    }
    for (from, to) in [
        // The library would show a blank page, guess the widths or drop the map.
        ("/Contents", "/Contentz"),
        ("/Contents", "oContents"),
        ("/Widths", "/Widthz"),
        ("1000] /To", "x000] /To"),
        ("endbfchar", "endbfchaz"),
        ("<B098>", "<B0G8>"),
    ] {
        let at = find(from);
        let damaged = [&intact[..at], to.as_bytes(), &intact[at + from.len()..]].concat();
        let result = layout_text(&damaged);
        assert!(result.is_err(), "{from} {result:?}");
    }
    // The library ignores the checksum that ends the compressed content.
    let mut damaged = intact.clone();
    damaged[find("\nendstream") - 1] ^= 1;
    assert!(matches!(layout_text(&damaged), Err(Error::Unreadable)));
}

fn run(args: &[&std::path::Path]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_journal-pdf")).env("PATH", "").args(args).output().unwrap()
}

#[test]
fn the_builtin_reader_is_chosen_with_a_flag_and_needs_no_poppler() {
    let folder = tempfile::tempdir().unwrap();
    let (pdf, output) = (folder.path().join("source.pdf"), folder.path().join("source.journal-source.json"));
    fs::write(&pdf, make_pdf(&[("", &show("F2", 40.0, 700.0, "AD"))])).unwrap();
    let refused = run(&[&pdf, "--builtin".as_ref()]);
    assert!(!refused.status.success() && !output.exists());
    assert!(
        str::from_utf8(&refused.stderr).unwrap().starts_with("1쪽에 문자로 바꿀 수 없는 글자가 있습니다.")
    );

    fs::write(&pdf, make_pdf(&[("", &show("F2", 40.0, 700.0, "AB")), ("", "")])).unwrap();
    let default = run(&[&pdf]);
    assert!(str::from_utf8(&default.stderr).unwrap().contains("--builtin"));
    assert!(run(&["--builtin".as_ref(), &pdf]).status.success());
    let source: Value = serde_json::from_slice(&fs::read(&output).unwrap()).unwrap();
    assert_eq!(source["pages"], json!(["가나\n", ""]));
    assert_eq!(source["extractor"], BUILTIN);
}

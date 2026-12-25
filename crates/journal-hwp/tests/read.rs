//! What the reader takes from a document, checked in both file formats.

mod build;

use build::*;
use journal_hwp::{Error, read_text};

/// The text and the notes, which must not depend on the file format.
fn read(content: &[Para]) -> (String, Vec<String>) {
    let hwp = read_text(&hwp::file(content)).unwrap();
    let hwpx = read_text(&hwpx::file(content)).unwrap();
    assert_eq!((hwp.kind, hwpx.kind), ("hwp", "hwpx"));
    assert_eq!(hwp.text, hwpx.text);
    assert_eq!(hwp.notes, hwpx.notes);
    (hwp.text, hwp.notes)
}

fn part(part: Part) -> Para {
    Para(0, vec![part])
}

#[test]
fn keeps_paragraphs_tabs_and_line_breaks() {
    let (text, notes) = read(&[
        line("첫 문단 <A&B> 𝄞"),
        line(""),
        line(""),
        Para(0, vec![text("항목"), Part::Tab, text("12쪽"), Part::Break, text("다음 줄")]),
    ]);
    assert_eq!(text, "첫 문단 <A&B> 𝄞\n\n항목\t12쪽\n다음 줄");
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn writes_one_table_row_on_one_line() {
    let table = plain_table(&[&["구분", "2023년", "2024년"], &["출생아 수(명)", "230,028", ""]]);
    let (text, notes) = read(&[line("앞 문장"), part(table), line("뒤 문장")]);
    assert_eq!(text, "앞 문장\n구분\t2023년\t2024년\n출생아 수(명)\t230,028\t\n\n뒤 문장");
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn merged_cells_keep_numbers_under_their_heading() {
    let cell = |row, column, row_span, column_span, content: &str| {
        (row, column, row_span, column_span, CLEAR, vec![line(content)])
    };
    // 2023 and 2024 stand above two columns each, and one number covers both sexes.
    let cells = vec![
        cell(0, 0, 2, 1, "구분"),
        cell(0, 1, 1, 2, "2023년"),
        cell(0, 3, 1, 2, "2024년"),
        cell(1, 1, 1, 1, "남"),
        cell(1, 2, 1, 1, "여"),
        cell(1, 3, 1, 1, "남"),
        cell(1, 4, 1, 1, "여"),
        cell(2, 0, 2, 1, "서울"),
        cell(2, 1, 1, 1, "10"),
        cell(2, 2, 1, 1, "20"),
        cell(2, 3, 1, 1, "30"),
        cell(2, 4, 1, 1, "40"),
        cell(3, 1, 1, 2, "1,500명"),
        cell(3, 3, 1, 1, "50"),
        cell(3, 4, 1, 1, "60"),
    ];
    let (text, notes) = read(&[part(Part::Table(4, 5, cells))]);
    assert_eq!(
        text,
        "구분\t2023년\t2023년\t2024년\t2024년\n\t남\t여\t남\t여\n\
         서울\t10\t20\t30\t40\n서울\t1,500명 [합친 칸]\t\t50\t60"
    );
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("[합친 칸]") && notes[0].contains("1곳"), "{notes:?}");
}

#[test]
fn a_number_as_wide_as_its_heading_is_not_marked() {
    let cell =
        |row, column, column_span, content: &str| (row, column, 1, column_span, CLEAR, vec![line(content)]);
    // The line above the table splits a column that is whole everywhere else.
    let cells = vec![
        cell(0, 0, 2, ""),
        cell(0, 2, 2, "(단위: 원)"),
        cell(1, 0, 1, "구분"),
        cell(1, 1, 2, "2024년"),
        cell(1, 3, 1, "2025년"),
        cell(2, 0, 1, "예산"),
        cell(2, 1, 2, "100"),
        cell(2, 3, 1, "200"),
        cell(3, 0, 4, "주: 추가 예산을 뺀 금액이다."),
    ];
    let (text, notes) = read(&[part(Part::Table(4, 4, cells))]);
    assert_eq!(
        text,
        "\t\t(단위: 원)\t\n구분\t2024년\t\t2025년\n예산\t100\t\t200\n주: 추가 예산을 뺀 금액이다."
    );
    assert!(notes.is_empty(), "{notes:?}");
}

/// A table of cells as (row, column, row span, column span, text).
fn merged(rows: u16, columns: u16, cells: &[(u16, u16, u16, u16, &str)]) -> Para {
    let cells = cells.iter().map(|(row, column, rows, columns, content)| {
        (*row, *column, *rows, *columns, CLEAR, vec![line(content)])
    });
    part(Part::Table(rows, columns, cells.collect()))
}

/// Without the mark, the first of these regions or groups would seem to have the whole number.
#[test]
fn a_number_shared_by_several_labels_is_marked() {
    for (table, expected) in [
        (
            merged(
                3,
                3,
                &[
                    (0, 0, 1, 1, "지역"),
                    (0, 1, 1, 1, "단위"),
                    (0, 2, 1, 1, "인구"),
                    (1, 0, 1, 1, "서울"),
                    (1, 1, 2, 1, "명"),
                    (1, 2, 2, 1, "1,500"),
                    (2, 0, 1, 1, "부산"),
                ],
            ),
            "지역\t단위\t인구\n서울\t명\t1,500 [합친 칸]\n부산\t명\t",
        ),
        (
            merged(
                3,
                3,
                &[
                    (0, 0, 1, 1, "구분"),
                    (0, 1, 1, 1, "남"),
                    (0, 2, 1, 1, "여"),
                    (1, 0, 1, 1, "서울"),
                    (1, 1, 1, 2, "비공개"),
                    (2, 0, 1, 1, "부산"),
                    (2, 1, 1, 2, "1,500"),
                ],
            ),
            "구분\t남\t여\n서울\t비공개\t\n부산\t1,500 [합친 칸]\t",
        ),
        (
            merged(
                2,
                3,
                &[
                    (0, 0, 1, 1, "구분"),
                    (0, 1, 1, 1, "10대"),
                    (0, 2, 1, 1, "20대"),
                    (1, 0, 1, 1, "서울"),
                    (1, 1, 1, 2, "1,500"),
                ],
            ),
            "구분\t10대\t20대\n서울\t1,500 [합친 칸]\t",
        ),
        // The boxes of an organization chart name themselves.
        (
            merged(
                2,
                3,
                &[
                    (0, 0, 1, 2, "기획부 (25)"),
                    (0, 2, 1, 1, "나"),
                    (1, 0, 1, 1, "가"),
                    (1, 1, 1, 1, "나"),
                    (1, 2, 1, 1, "다"),
                ],
            ),
            "기획부 (25)\t\t나\n가\t나\t다",
        ),
        (
            merged(2, 2, &[(0, 0, 2, 1, "기획부 (25)"), (0, 1, 1, 1, "가"), (1, 1, 1, 1, "나")]),
            "기획부 (25)\t가\n\t나",
        ),
    ] {
        let (text, notes) = read(&[table]);
        assert_eq!(text, expected);
        assert_eq!(notes.len(), usize::from(text.contains("[합친 칸]")), "{notes:?}");
    }
}

#[test]
fn labels_with_digits_are_repeated_but_amounts_are_not() {
    let read = |content: &str| {
        let cells = [
            (0, 0, 1, 1, "지역"),
            (0, 1, 1, 1, "내용"),
            (0, 2, 1, 1, "인원"),
            (1, 0, 1, 1, "서울"),
            (1, 1, 2, 1, content),
            (1, 2, 1, 1, "10"),
            (2, 0, 1, 1, "부산"),
            (2, 2, 1, 1, "20"),
        ];
        read(&[merged(3, 3, &cells)]).0
    };
    for amount in
        ["2024년 500억원", "2024년 2000명", "2024년 5.2%", "2024. 1,200명", "500호", "총1200", "약 100명"]
    {
        assert_eq!(read(amount), format!("지역\t내용\t인원\n서울\t{amount} [합친 칸]\t10\n부산\t\t20"));
    }
    for label in [
        "2024년",
        "2024. 1. 2.",
        "2024~2026",
        "’24.1월",
        "’24.3/4",
        "2024년 1~3월",
        "2024학년도",
        "65세 이상",
        "FY2024",
        "3호",
    ] {
        assert_eq!(read(label), format!("지역\t내용\t인원\n서울\t{label}\t10\n부산\t{label}\t20"));
    }
}

/// The rows and the notes of a table with one name over two rows of numbers.
fn under_a_long_label(label: &str) -> (Vec<String>, Vec<String>) {
    let cells = [
        (0, 0, 1, 1, "사업"),
        (0, 1, 1, 1, "구분"),
        (0, 2, 1, 1, "2024년"),
        (1, 0, 2, 1, label),
        (1, 1, 1, 1, "예산"),
        (1, 2, 1, 1, "378"),
        (2, 1, 1, 1, "집행"),
        (2, 2, 1, 1, "351"),
    ];
    let (text, notes) = read(&[merged(3, 3, &cells)]);
    (text.lines().skip(1).map(str::to_owned).collect(), notes)
}

#[test]
fn a_long_row_label_is_repeated_in_short() {
    // Words of four letters, so that 39 characters end with a word.
    let label = |length: usize| "가온지역 ".repeat(20).chars().take(length - 1).collect::<String>() + "업";
    for (length, repeated) in [
        (39, label(39)),
        (40, label(40)),
        (41, "가온지역 ".repeat(7) + "가온지역…"),
        (60, "가온지역 ".repeat(7) + "가온지역…"),
    ] {
        let (rows, notes) = under_a_long_label(&label(length));
        assert_eq!(rows, [format!("{}\t예산\t378", label(length)), format!("{repeated}\t집행\t351")]);
        assert!(notes.is_empty(), "{notes:?}");
    }
    // One long word is cut, and never inside a number.
    let (rows, _) = under_a_long_label(&("나".repeat(36) + "12345억원지원사업"));
    assert_eq!(rows[1], "나".repeat(36) + "…\t집행\t351");
}

#[test]
fn a_paragraph_beside_numbers_is_not_repeated_but_named() {
    let sentences =
        "이 사업은 마을 돌봄 공간을 넓히려고 시작했다. 올해는 세 곳을 더 열고 상담 인력을 늘린다.";
    let list = "마을 돌봄 공간 확대 및 상담 인력 충원 ".repeat(6);
    for text in [sentences, list.trim()] {
        let (rows, notes) = under_a_long_label(text);
        assert_eq!(rows[1], "\t집행\t351");
        assert!(notes.len() == 1 && notes[0].contains("행 1개"), "{notes:?}");
    }
    // Remarks behind the numbers name no row.
    let cells = [
        (0, 0, 1, 1, "구분"),
        (0, 1, 1, 1, "2024년"),
        (0, 2, 1, 1, "비고"),
        (1, 0, 1, 1, "예산"),
        (1, 1, 1, 1, "378"),
        (1, 2, 2, 1, sentences),
        (2, 0, 1, 1, "집행"),
        (2, 1, 1, 1, "351"),
    ];
    let (text, notes) = read(&[merged(3, 3, &cells)]);
    assert!(text.ends_with("집행\t351\t") && notes.is_empty(), "{text} {notes:?}");
}

/// The evidence search ends a table at an empty line.
#[test]
fn an_empty_row_does_not_end_the_table() {
    let cells = [
        (0, 0, 1, 1, "구분"),
        (0, 1, 1, 1, "2024년"),
        (1, 0, 1, 2, ""),
        (2, 0, 1, 1, "서울"),
        (2, 1, 1, 1, "10"),
    ];
    assert_eq!(read(&[merged(3, 2, &cells)]).0, "구분\t2024년\n서울\t10");
}

#[test]
fn a_nested_table_follows_its_row() {
    let inner = plain_table(&[&["가", "1"], &["나", "2"]]);
    let cells = vec![
        (0, 0, 1, 1, CLEAR, vec![line("바깥"), part(inner)]),
        (0, 1, 1, 1, CLEAR, vec![line("옆")]),
        (1, 0, 1, 1, CLEAR, vec![line("아래")]),
        (1, 1, 1, 1, CLEAR, vec![line("끝")]),
    ];
    let (text, notes) = read(&[part(Part::Table(2, 2, cells))]);
    assert_eq!(text, "바깥\t옆\n\n가\t1\n나\t2\n\n아래\t끝");
    assert!(notes[0].contains("표 1개"), "{notes:?}");
}

#[test]
fn reads_notes_boxes_headers_and_captions() {
    let note = |n, content: &str| {
        Part::Footnote(n, vec![Para(0, vec![Part::NoteNumber(n), text(&format!(" {content}"))])])
    };
    let table = Part::Table(
        1,
        2,
        vec![
            (0, 0, 1, 1, CLEAR, vec![Para(0, vec![text("수입"), note(2, "세금 포함")])]),
            (0, 1, 1, 1, CLEAR, vec![line("7")]),
        ],
    );
    let (text, notes) = read(&[
        Para(0, vec![Part::Header(vec![line("머리말")]), text("인구 5"), note(1, "추계"), text("만 명")]),
        Para(0, vec![Part::Header(vec![line("머리말")]), Part::Footer(vec![line("꼬리말")])]),
        part(table),
        Para(0, vec![text("상자 앞"), Part::Box(vec![line("상자 속")], vec![line("제목")]), text(" 문장")]),
        Para(0, vec![text("10"), Part::Text(SUPERSCRIPT, "3".into()), text("개")]),
    ]);
    assert_eq!(
        text,
        "머리말\n인구 5¹⁾만 명\n1) 추계\n수입²⁾\t7\n\n2) 세금 포함\n\
         상자 앞 문장\n제목\n상자 속\n10³개\n\n꼬리말"
    );
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn computes_paragraph_numbers_and_says_so() {
    let item = |style, content: &str| Para(style, vec![text(content)]);
    let (text, notes) = read(&[
        item(NUMBERED, "개요"),
        item(SUB_NUMBERED, "목적"),
        item(SUB_NUMBERED, "범위"),
        item(NUMBERED, "결과"),
        item(SUB_NUMBERED, "요약"),
        item(BULLET, "참고"),
    ]);
    assert_eq!(text, "1. 개요\n가) 목적\n나) 범위\n2. 결과\n가) 요약\n● 참고");
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("문단 번호 5개"), "{notes:?}");
}

#[test]
fn names_what_is_not_printed_or_not_read() {
    let dark = (0, 0, 1, 1, DARK, vec![Para(0, vec![Part::Text(WHITE, "흰 제목".into())])]);
    let light = (0, 1, 1, 1, CLEAR, vec![line("값")]);
    let (text, notes) = read(&[
        Para(0, vec![text("보임"), Part::Text(WHITE, "안 보임".into())]),
        part(Part::Table(1, 2, vec![dark, light])),
        Para(0, vec![Part::Memo("본문", "메모 내용"), Part::HiddenComment(vec![line("숨은 설명")])]),
        Para(0, vec![text("이름: "), Part::Field("이름을 쓰세요", "이름을 쓰세요")]),
        Para(0, vec![text("소속: "), Part::Field("소속을 쓰세요", "통계과")]),
        Para(0, vec![Part::Picture, Part::Equation("a over b"), Part::PageNumber]),
        part(Part::Ruby("漢字", "한자")),
    ]);
    assert_eq!(text, "보임\n흰 제목\t값\n\n본문\n이름:\n소속: 통계과\n[수식: a over b]\n漢字(한자)");
    for named in [
        "3자는 본문에서 뺐습니다",
        "“안 보임”",
        "그림 1개",
        "수식 1개",
        "쪽 번호 1곳",
        "메모가 1개",
        "숨은 설명이 1개",
        "누름틀 1개",
    ] {
        assert!(notes.iter().any(|note| note.contains(named)), "{named} {notes:?}");
    }
    assert_eq!(notes.len(), 7, "{notes:?}");
    assert!(!notes.concat().contains("메모 내용"), "{notes:?}");
}

/// Nobody knows what lies behind a transparent box, and a note stands on the paper even if
/// its mark is in a dark cell.
#[test]
fn white_text_is_judged_by_what_lies_behind_it() {
    let white = |content: &str| Para(0, vec![Part::Text(WHITE, content.into())]);
    let (text, notes) = read(&[line("앞"), part(Part::Box(vec![white("35만명")], vec![]))]);
    assert_eq!(text, "앞\n35만명");
    assert!(
        notes.len() == 1 && notes[0].contains("흰 글자 4자") && notes[0].contains("“35만명”"),
        "{notes:?}"
    );

    let title = Para(0, vec![Part::Text(WHITE, "수출".into()), Part::Footnote(1, vec![white("7억")])]);
    let cells = vec![(0, 0, 1, 1, DARK, vec![title]), (0, 1, 1, 1, CLEAR, vec![line("값")])];
    let (text, notes) = read(&[part(Part::Table(1, 2, cells))]);
    assert!(!text.contains("7억"), "{text}");
    assert!(
        notes.len() == 1 && notes[0].contains("본문에서 뺐습니다") && notes[0].contains("“7억”"),
        "{notes:?}"
    );
}

/// A box in a line has the paper behind it, but in a group it may stand on another shape.
#[test]
fn a_group_hides_what_lies_behind_its_text() {
    let boxed = Para(0, vec![Part::Box(vec![Para(0, vec![Part::Text(WHITE, "35만명".into())])], vec![])]);
    for is_group in [false, true] {
        let mut paragraph = hwp::paragraph(&boxed);
        let drawing = &mut paragraph.2[2];
        drawing.1[4] = 1;
        let shape = drawing.2.pop().unwrap();
        let mut content = hwpx::paragraph(&boxed).replace(r#"treatAsChar="0""#, r#"treatAsChar="1""#);
        if is_group {
            let inside = hwp::Record(76, shape.1[4..].to_vec(), shape.2);
            drawing.2.push(hwp::Record(76, shape.1, vec![inside]));
            let start = r#"<hp:container><hp:pos treatAsChar="1"/><hp:rect><hp:renderingInfo/>"#;
            content = content.replace("<hp:rect>", start).replace("</hp:rect>", "</hp:rect></hp:container>");
        } else {
            drawing.2.push(shape);
        }
        let body = vec![hwp::paragraph(&line("앞")), paragraph];
        let content = hwpx::section(&(hwpx::paragraph(&line("앞")) + &content));
        for data in [hwp::with_records(body, hwp::info(1)), hwpx::with_section(&content)] {
            let read = read_text(&data).unwrap();
            assert_eq!(read.text, if is_group { "앞\n35만명" } else { "앞" });
            assert!(read.notes.len() == 1 && read.notes[0].contains("“35만명”"), "{:?}", read.notes);
        }
    }
}

#[test]
fn quotes_enough_of_what_is_left_out() {
    let hidden = |count| Para(0, vec![text("보임"), Part::Text(WHITE, "가".repeat(count) + "35만명")]);
    assert!(read(&[hidden(100)]).1[0].ends_with("35만명”"));
    assert!(read(&[hidden(300)]).1[0].ends_with("가…”"));
}

/// Hangul sets the flag for struck text with the shape 15 or 3D on ordinary text, too.
#[test]
fn names_struck_text_in_both_formats() {
    let content = [Para(0, vec![text("예산 "), Part::Text(WHITE, "1,200억원".into()), text(" 1,350억원")])];
    for (shape, name, is_struck) in [(0, "SOLID", true), (15, "3D", false)] {
        let mut info = hwp::info(1);
        let style = info.iter_mut().filter(|record| record.0 == 21).nth(1).unwrap();
        style.1[46..50].copy_from_slice(&(1_u32 << 18 | shape << 26).to_le_bytes());
        style.1[52..56].fill(0);
        let style = r##"textColor="#FFFFFF" shadeColor="none" borderFillIDRef="1"><hh:strikeout shape="##;
        let struck = style.replace("FFFFFF", "000000");
        let head = hwpx::head().replace(&format!("{style}\"NONE\""), &format!("{struck}\"{name}\""));
        let section = hwpx::section(&hwpx::paragraph(&content[0]));
        for data in [
            hwp::with_records(vec![hwp::paragraph(&content[0])], info),
            hwpx::archive(&package(&head, &section)),
        ] {
            let read = read_text(&data).unwrap();
            assert_eq!(read.text, "예산 1,200억원 1,350억원");
            assert_eq!(read.notes.len(), usize::from(is_struck), "{:?}", read.notes);
            assert!(!is_struck || read.notes[0].contains("취소선") && read.notes[0].contains("“1,200억원”"));
        }
    }
}

#[test]
fn names_small_private_symbols() {
    let (text, notes) = read(&[Para(0, vec![text("값"), Part::Text(SUPERSCRIPT, "\u{e123}2".into())])]);
    assert_eq!(text, "값\u{e123}²");
    assert!(notes.len() == 1 && notes[0].contains("전용 기호 1자"), "{notes:?}");
}

/// The files of a small HWPX document.
fn package<'a>(head: &'a str, section: &'a str) -> [(&'a str, &'a str); 3] {
    [
        ("Contents/content.hpf", hwpx::PACKAGE),
        ("Contents/header.xml", head),
        ("Contents/section0.xml", section),
    ]
}

/// A body with one plain paragraph and then this record in the next one.
fn with_control(record: hwp::Record) -> Vec<u8> {
    let name: Vec<_> = record.1[..4].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let units = [11, name[0], name[1], 0, 0, 0, 0, 11, 13];
    let mut paragraph = hwp::paragraph(&line(""));
    paragraph.1[0] = units.len() as u8;
    paragraph.2[0].1 = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    paragraph.2.push(record);
    hwp::with_records(vec![hwp::paragraph(&line("앞")), paragraph], hwp::info(1))
}

fn error(data: &[u8]) -> Error {
    match read_text(data) {
        Ok(read) => panic!("{:?}", read.text),
        Err(error) => error,
    }
}

#[test]
fn refuses_hwp_files_that_it_cannot_read_in_full() {
    let body = hwp::packed(&hwp::stream(&[hwp::paragraph(&line("본문"))]));
    let info = |count| hwp::packed(&hwp::stream(&hwp::info(count)));
    let file = |header: Vec<u8>, info: Vec<u8>, body: Vec<u8>| {
        hwp::container(&[("/FileHeader", header), ("/DocInfo", info), ("/BodyText/Section0", body)])
    };
    let header = |flags| hwp::header(0x0500_0304, flags);
    assert_eq!(read_text(&file(header(1), info(1), body.clone())).unwrap().text, "본문");

    for flags in [1 | 1 << 1, 1 | 1 << 4, 1 | 1 << 8, 1 | 1 << 10] {
        assert!(matches!(error(&file(header(flags), info(1), body.clone())), Error::Encrypted));
    }
    assert!(matches!(error(&file(header(1 | 1 << 2), info(1), body.clone())), Error::Distribution));
    assert!(matches!(error(b"HWP Document File V3.00 \x1a\x01\x02\x03\x04\x05"), Error::OldVersion));
    let old = hwp::header(0x0300_0000, 1);
    assert!(matches!(error(&file(old, info(1), body.clone())), Error::OldVersion));
    assert!(matches!(error(b""), Error::NotHwp));
    assert!(matches!(error(b"%PDF-1.4"), Error::NotHwp));

    // Another number of sections than stored.
    assert!(matches!(error(&file(header(1), info(2), body.clone())), Error::Damaged(_)));
    // A checksum that does not belong to the text.
    let mut wrong = body.clone();
    let place = wrong.len() - 8;
    wrong[place] ^= 1;
    assert!(matches!(error(&file(header(1), info(1), wrong)), Error::Damaged("점검값")));

    let mut changed = hwp::info(1);
    changed.push(hwp::Record(96, vec![0; 20], vec![]));
    let body = vec![hwp::paragraph(&line("본문"))];
    assert!(matches!(error(&hwp::with_records(body, changed)), Error::Changes));

    let unknown = hwp::control(b"zzzz", vec![0; 40], vec![]);
    assert!(matches!(error(&with_control(unknown)), Error::Unsupported(_)));
    // A cell that covers its neighbour, and a table with a hole.
    let cell = |column, span| (0, column, 1, span, CLEAR, vec![line("값")]);
    for cells in [vec![cell(0, 2), cell(1, 1)], vec![cell(0, 1)], vec![cell(0, 3)]] {
        let table = [part(Part::Table(1, 2, cells))];
        assert!(matches!(error(&hwp::file(&table)), Error::Damaged("표")));
        assert!(matches!(error(&hwpx::file(&table)), Error::Damaged("표")));
    }
}

/// Eleven sections, because their names sort as 0, 1, 10, 2. A blank line stands between two.
#[test]
fn reads_sections_in_order() {
    let names: Vec<_> = (0..11).map(|n| (n, format!("{n}번째 구역"))).collect();
    let expected = names.iter().map(|(_, name)| &**name).collect::<Vec<_>>().join("\n\n");

    let paths: Vec<_> = names.iter().map(|(n, _)| format!("/BodyText/Section{n}")).collect();
    let mut streams = vec![
        ("/FileHeader", hwp::header(0x0500_0304, 1)),
        ("/DocInfo", hwp::packed(&hwp::stream(&hwp::info(11)))),
    ];
    for (path, (_, name)) in paths.iter().zip(&names) {
        streams.push((path, hwp::packed(&hwp::stream(&[hwp::paragraph(&line(name))]))));
    }
    assert_eq!(read_text(&hwp::container(&streams)).unwrap().text, expected);

    let (mut items, mut spine) = (String::new(), String::new());
    for (n, _) in &names {
        items += &format!(r#"<opf:item id="section{n}" href="Contents/section{n}.xml"/>"#);
        spine += &format!(r#"<opf:itemref idref="section{n}"/>"#);
    }
    let package = hwpx::PACKAGE
        .replace(r#"<opf:item id="section0" href="Contents/section0.xml"/>"#, &items)
        .replace(r#"<opf:itemref idref="section0"/>"#, &spine);
    let head = hwpx::head().replace(r#"secCnt="1""#, r#"secCnt="11""#);
    let sections: Vec<_> = names
        .iter()
        .map(|(n, name)| (format!("Contents/section{n}.xml"), hwpx::section(&hwpx::paragraph(&line(name)))))
        .collect();
    let mut files = vec![("Contents/content.hpf", &*package), ("Contents/header.xml", &*head)];
    files.extend(sections.iter().map(|(path, section)| (&**path, &**section)));
    assert_eq!(read_text(&hwpx::archive(&files)).unwrap().text, expected);
}

#[test]
fn accepts_files_of_other_programs_with_a_warning() {
    let (info, body) = (hwp::stream(&hwp::info(1)), hwp::stream(&[hwp::paragraph(&line("본문"))]));
    let compressed = |data: &[u8]| miniz_oxide::deflate::compress_to_vec(data, 6);
    for (flags, info, body) in [(1, compressed(&info), compressed(&body)), (0, info, body)] {
        let file = hwp::container(&[
            ("/FileHeader", hwp::header(0x0501_0000, flags)),
            ("/DocInfo", info),
            ("/BodyText/Section0", body),
        ]);
        let read = read_text(&file).unwrap();
        assert_eq!(read.text, "본문");
        assert!(read.notes[0].contains("점검값이 없습니다"), "{:?}", read.notes);
    }
}

#[test]
fn refuses_hwpx_files_that_it_cannot_read_in_full() {
    let paragraph = hwpx::paragraph(&line("본문"));
    let run = |inside: &str| {
        let more = format!(r#"<hp:p paraPrIDRef="0"><hp:run charPrIDRef="0">{inside}</hp:run></hp:p>"#);
        hwpx::with_section(&hwpx::section(&format!("{paragraph}{more}")))
    };
    assert_eq!(read_text(&run("<hp:t>둘째</hp:t>")).unwrap().text, "본문\n둘째");
    assert!(matches!(error(&run("<hp:t>가<hp:insertBegin Id=\"1\"/>나</hp:t>")), Error::Changes));
    assert!(matches!(error(&run("<hp:t>가<hp:unknown/>나</hp:t>")), Error::Unsupported(_)));
    assert!(matches!(error(&run("<hp:unknown/>")), Error::Unsupported(_)));
    assert!(matches!(error(&run("<hp:ctrl><hp:unknown/></hp:ctrl>")), Error::Unsupported(_)));
    let outside = hwpx::section(&paragraph).replace("<hs:sec", "<!DOCTYPE a [<!ENTITY b 'c'>]><hs:sec");
    assert!(matches!(error(&hwpx::with_section(&outside)), Error::Damaged("XML")));

    let (head, section) = (hwpx::head(), hwpx::section(&paragraph));
    let files = [
        ("Contents/content.hpf", hwpx::PACKAGE),
        ("Contents/header.xml", &*head),
        ("Contents/section0.xml", &*section),
    ];
    assert_eq!(read_text(&hwpx::archive(&files)).unwrap().text, "본문");
    // A section that the list of contents leaves out, a section twice, and a missing one.
    let more = [&files[..], &[("Contents/section1.xml", &*section)]].concat();
    assert!(matches!(error(&hwpx::archive(&more)), Error::Damaged(_)));
    assert!(matches!(error(&hwpx::archive(&[&files[..], &files[2..]].concat())), Error::Damaged(_)));
    assert!(matches!(error(&hwpx::archive(&files[..2])), Error::Damaged(_)));
    // A second section that the list of contents gives under another name.
    let other = hwpx::PACKAGE
        .replace("</opf:manifest>", r#"<opf:item id="more" href="Contents/Section1.xml"/></opf:manifest>"#)
        .replace("</opf:spine>", r#"<opf:itemref idref="more"/></opf:spine>"#);
    let more = [("Contents/content.hpf", &*other), files[1], files[2], ("Contents/Section1.xml", &*section)];
    assert!(matches!(error(&hwpx::archive(&more)), Error::Unsupported(_)));
    // Two versions of the same part, of which only one can be read.
    let versions = |new: &str, old: &str| {
        run(&format!(
            "<hp:switch><hp:case><hp:rect><hp:drawText><hp:subList>{new}</hp:subList></hp:drawText></hp:rect></hp:case><hp:default>{old}</hp:default></hp:switch>"
        ))
    };
    let old = format!("<hp:rect><hp:drawText><hp:subList>{paragraph}</hp:subList></hp:drawText></hp:rect>");
    assert_eq!(read_text(&versions(&paragraph, &old)).unwrap().text, "본문\n본문");
    assert!(matches!(error(&versions(&paragraph, "")), Error::Unsupported(_)));
    // Levels in another order than their numbers.
    let mixed = head.replace(r#"level="2" numFormat"#, r#"level="3" numFormat"#);
    assert!(matches!(error(&hwpx::archive(&package(&mixed, &section))), Error::Damaged("문서 설정")));
    let encrypted =
        r#"<m:manifest xmlns:m="a"><m:file-entry><m:encryption-data/></m:file-entry></m:manifest>"#;
    let more = [&files[..], &[("META-INF/manifest.xml", encrypted)]].concat();
    assert!(matches!(error(&hwpx::archive(&more)), Error::Encrypted));
    assert!(matches!(error(&hwpx::archive(&[("word/document.xml", "<a/>")])), Error::NotHwp));
}

#[test]
fn limits_nesting_and_size() {
    let mut nested = line("속");
    for _ in 0..30 {
        nested = part(Part::Box(vec![nested], vec![]));
    }
    assert_eq!(read(std::slice::from_ref(&nested)).0, "속");
    for _ in 0..30 {
        nested = part(Part::Box(vec![nested], vec![]));
    }
    assert!(matches!(error(&hwp::file(std::slice::from_ref(&nested))), Error::TooDeep));
    assert!(matches!(error(&hwpx::file(&[nested])), Error::TooDeep));
    let open = "<hp:container>".repeat(50_000);
    let shapes = format!(r#"{open}{}"#, "</hp:container>".repeat(50_000));
    let shapes = shapes.replace("<hp:container>", "<hp:container><hp:renderingInfo/>");
    let shapes = format!(r#"<hp:p paraPrIDRef="0"><hp:run charPrIDRef="0">{shapes}</hp:run></hp:p>"#);
    assert!(matches!(error(&hwpx::with_section(&hwpx::section(&shapes))), Error::TooDeep));

    // One word would be repeated in every place of this table.
    let huge = Part::Table(60_000, 60_000, vec![(0, 0, 60_000, 60_000, CLEAR, vec![line("값")])]);
    assert!(matches!(error(&hwpx::file(&[part(huge)])), Error::TooLarge));

    // 70 MB of zeros take 70 kB in the file.
    let zeros = vec![0; 70 << 20];
    let bomb = hwp::container(&[
        ("/FileHeader", hwp::header(0x0500_0304, 1)),
        ("/DocInfo", hwp::packed(&hwp::stream(&hwp::info(1)))),
        ("/BodyText/Section0", miniz_oxide::deflate::compress_to_vec(&zeros, 6)),
    ]);
    assert!(matches!(error(&bomb), Error::TooLarge));
    let spaces = " ".repeat(70 << 20);
    assert!(matches!(error(&hwpx::with_section(&spaces)), Error::TooLarge));
}

/// Small files that would take minutes, fill the memory or end the program.
#[test]
fn refuses_files_that_only_do_harm() {
    let paragraph =
        |inside: &str| format!(r#"<hp:p paraPrIDRef="0"><hp:run charPrIDRef="0">{inside}</hp:run></hp:p>"#);
    let section = |inside: &str| error(&hwpx::with_section(&hwpx::section(&paragraph(inside))));
    let cell = |row: &str, column: &str| {
        let text = paragraph("<hp:t>값</hp:t>");
        format!(
            r#"<hp:tc><hp:subList>{text}</hp:subList><hp:cellAddr colAddr="{column}" rowAddr="{row}"/><hp:cellSpan colSpan="1" rowSpan="1"/></hp:tc>"#
        )
    };
    let table = |inside: &str| format!(r#"<hp:tbl rowCnt="1" colCnt="1">{inside}</hp:tbl>"#);
    let last = usize::MAX.to_string();
    for outside in [cell(&last, "0"), cell("0", &last)] {
        let table = table(&format!("<hp:tr>{}{outside}</hp:tr>", cell("0", "0")));
        assert!(matches!(section(&table), Error::Damaged("표")));
    }
    let zones = format!("<hp:cellzoneList>{}</hp:cellzoneList>", "<hp:cellzone/>".repeat(1001));
    assert!(matches!(section(&table(&zones)), Error::TooLarge));
    let field = r#"<hp:fieldBegin type="CLICK_HERE"/>"#;
    assert!(matches!(section(&format!("<hp:ctrl>{}</hp:ctrl>", field.repeat(41))), Error::TooDeep));
    let attributes: String = (0..501).map(|n| format!(" a{n}=''")).collect();
    assert!(matches!(section(&format!("<hp:t{attributes}/>")), Error::TooLarge));

    // The same two in HWP: 1,001 parts with a fill, and 41 fields whose ends are tabs instead.
    let in_hwp = |paragraph| error(&hwp::with_records(vec![paragraph], hwp::info(1)));
    let mut zones = hwp::paragraph(&part(plain_table(&[&["값"]])));
    let table = &mut zones.2[2].2[0].1;
    let count = table.len() - 2;
    table[count..].copy_from_slice(&1001_u16.to_le_bytes());
    table.extend([0; 10 * 1001]);
    assert!(matches!(in_hwp(zones), Error::TooLarge));
    let fields = (0..41).map(|_| Part::Field("", "")).collect();
    let mut fields = hwp::paragraph(&Para(0, fields));
    fields.2[0].1.chunks_mut(2).filter(|unit| *unit == [4, 0]).for_each(|unit| unit[0] = 9);
    assert!(matches!(in_hwp(fields), Error::TooDeep));

    // 100 bullets of one megabyte.
    let head = hwpx::head().replace('●', &"●".repeat(350_000));
    let list = hwpx::section(&hwpx::paragraph(&Para(BULLET, vec![text("값")])).repeat(100));
    assert!(matches!(error(&hwpx::archive(&package(&head, &list))), Error::TooLarge));
    let levels = r#"<hh:paraHead start="1" numFormat="DIGIT">^n</hh:paraHead>"#.repeat(11);
    let head = hwpx::head().replace("</hh:numbering>", &format!("{levels}</hh:numbering>"));
    assert!(matches!(error(&hwpx::archive(&package(&head, &list))), Error::Damaged("문서 설정")));

    // One label of 120 bytes in 999 x 999 places.
    let long = "가".repeat(40);
    let mut cells = vec![(1, 0, 999, 999, CLEAR, vec![line(&long)])];
    cells.extend((0..1000).map(|column| (0, column, 1, 1, CLEAR, vec![line("7")])));
    cells.extend((1..1000).map(|row| (row, 999, 1, 1, CLEAR, vec![line("7")])));
    assert!(matches!(error(&hwp::file(&[part(Part::Table(1000, 1000, cells))])), Error::TooLarge));
}

/// Every damaged copy is refused or gives the same text.
#[test]
fn damage_never_changes_the_text() {
    let content =
        [line("인구는 5,175만 명이다."), part(plain_table(&[&["구분", "2024년"], &["출생", "238,300"]]))];
    for original in [hwp::file(&content), hwpx::file(&content)] {
        let text = read_text(&original).unwrap().text;
        let (mut refused, mut same) = (0, 0);
        for place in 0..original.len() {
            let bits = [1, 0x80, 0xFF][place % 3];
            let mut copy = original.clone();
            copy[place] ^= bits;
            match read_text(&copy) {
                Ok(read) => {
                    assert_eq!(read.text, text, "byte {place} xor {bits}");
                    same += 1;
                }
                Err(_) => refused += 1,
            }
        }
        for length in (0..original.len()).step_by(7) {
            if let Ok(read) = read_text(&original[..length]) {
                assert_eq!(read.text, text, "cut at {length}");
            }
        }
        assert!(refused > 200, "{refused} refused, {same} unchanged");
    }
}

//! Builds small HWP and HWPX files with the same content.
#![allow(dead_code, reason = "each test file uses a part of this")]

use std::io::{Cursor, Write};

/// One piece of a paragraph. The numbers are the ids of character styles.
#[derive(Clone)]
pub enum Part {
    Text(u32, String),
    Tab,
    Break,
    /// Rows, columns, and cells as (row, column, row span, column span, fill, content).
    Table(u16, u16, Vec<Cell>),
    /// The text box, and the caption above it.
    Box(Vec<Para>, Vec<Para>),
    Footnote(u16, Vec<Para>),
    /// The number at the start of a footnote.
    NoteNumber(u16),
    Header(Vec<Para>),
    Footer(Vec<Para>),
    PageNumber,
    Equation(&'static str),
    /// A form field with its hint and what it shows.
    Field(&'static str, &'static str),
    Memo(&'static str, &'static str),
    HiddenComment(Vec<Para>),
    Ruby(&'static str, &'static str),
    Picture,
}

pub type Cell = (u16, u16, u16, u16, u16, Vec<Para>);

/// The id of the paragraph style and the parts.
#[derive(Clone)]
pub struct Para(pub u16, pub Vec<Part>);

/// Styles that every built file has.
pub const PLAIN: u32 = 0;
pub const WHITE: u32 = 1;
pub const SUPERSCRIPT: u32 = 2;
pub const NUMBERED: u16 = 1;
pub const SUB_NUMBERED: u16 = 2;
pub const BULLET: u16 = 3;
/// Border fills are counted from 1.
pub const CLEAR: u16 = 1;
pub const DARK: u16 = 2;

pub fn text(text: &str) -> Part {
    Part::Text(PLAIN, text.into())
}

pub fn line(content: &str) -> Para {
    Para(0, vec![text(content)])
}

/// A table with one line of text in each cell and no merged cells.
pub fn plain_table(rows: &[&[&str]]) -> Part {
    let cells = rows.iter().enumerate().flat_map(|(row, cells)| {
        let cell = move |(column, content): (usize, &&str)| {
            (row as u16, column as u16, 1, 1, CLEAR, vec![line(content)])
        };
        cells.iter().enumerate().map(cell)
    });
    Part::Table(rows.len() as u16, rows[0].len() as u16, cells.collect())
}

pub mod hwp {
    use super::*;

    pub struct Record(pub u32, pub Vec<u8>, pub Vec<Record>);

    impl Record {
        fn write(&self, level: u32, out: &mut Vec<u8>) {
            let size = self.1.len() as u32;
            let head = self.0 | level << 10;
            if size < 0xFFF {
                out.extend((head | size << 20).to_le_bytes());
            } else {
                out.extend((head | 0xFFF << 20).to_le_bytes());
                out.extend(size.to_le_bytes());
            }
            out.extend(&self.1);
            self.2.iter().for_each(|child| child.write(level + 1, out));
        }
    }

    pub fn stream(records: &[Record]) -> Vec<u8> {
        let mut out = Vec::new();
        records.iter().for_each(|record| record.write(0, &mut out));
        out
    }

    fn u16s(values: &[u16]) -> Vec<u8> {
        values.iter().flat_map(|value| value.to_le_bytes()).collect()
    }

    fn u32s(values: &[u32]) -> Vec<u8> {
        values.iter().flat_map(|value| value.to_le_bytes()).collect()
    }

    fn string(text: &str) -> Vec<u8> {
        let units: Vec<_> = text.encode_utf16().collect();
        [u16s(&[units.len() as u16]), u16s(&units)].concat()
    }

    pub fn info(sections: u16) -> Vec<Record> {
        let fill = |color: Option<u32>| {
            let mut data = vec![0; 32];
            data.extend(match color {
                Some(color) => u32s(&[1, color, 0, u32::MAX, 0]),
                None => u32s(&[0, 0]),
            });
            Record(20, data, vec![])
        };
        let style = |flags: u32, color: u32| {
            let mut data = vec![0; 42];
            data.extend(u32s(&[1000, flags, 0]));
            data.truncate(50);
            data.extend(vec![0; 2]);
            data.extend(u32s(&[color, 0, 0xFFFF_FFFF, 0xC0_C0C0]));
            data.extend(u16s(&[CLEAR]));
            Record(21, data, vec![])
        };
        let paragraph = |flags: u32| {
            let mut data = u32s(&[flags, 0, 0, 0, 0, 0, 0]);
            data.extend(u16s(&[0, 1, CLEAR, 0, 0, 0, 0]));
            Record(25, data, vec![])
        };
        let mut numbering = Vec::new();
        for (shape, format) in [(0, "^1."), (8, "^2)"), (0, ""), (0, ""), (0, ""), (0, ""), (0, "")] {
            numbering.extend(u32s(&[shape << 5, 0, u32::MAX]));
            numbering.extend(string(format));
        }
        numbering.extend(u16s(&[1]));
        numbering.extend(u32s(&[1; 7]));
        let bullet = [u32s(&[0, 0, u32::MAX]), u16s(&[u16::try_from('●' as u32).unwrap()])].concat();
        vec![
            Record(16, [u16s(&[sections]), vec![0; 24]].concat(), vec![]),
            fill(None),
            fill(Some(0x40_2010)),
            style(0, 0),
            style(0, 0xFF_FFFF),
            style(1 << 15, 0),
            Record(23, numbering, vec![]),
            Record(24, bullet, vec![]),
            paragraph(0),
            paragraph(2 << 23),
            paragraph(2 << 23 | 1 << 25),
            paragraph(3 << 23),
        ]
    }

    fn id(name: &[u8; 4]) -> [u8; 4] {
        u32::from_be_bytes(*name).to_le_bytes()
    }

    pub fn control(name: &[u8; 4], data: Vec<u8>, children: Vec<Record>) -> Record {
        Record(71, [id(name).to_vec(), data].concat(), children)
    }

    /// A list header with extra data, followed by its paragraphs.
    fn list(extra: Vec<u8>, content: &[Para]) -> Vec<Record> {
        let header = [u16s(&[content.len() as u16, 0, 0, 0]), extra].concat();
        std::iter::once(Record(72, header, vec![])).chain(content.iter().map(paragraph)).collect()
    }

    pub fn paragraph(para: &Para) -> Record {
        let (mut units, mut runs, mut controls) = (Vec::new(), vec![0, 0], Vec::new());
        let mut anchor = |units: &mut Vec<u16>, code: u16, control: Record| {
            let name: Vec<_> = control.1[..4].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            units.extend([code, name[0], name[1], 0, 0, 0, 0, code]);
            controls.push(control);
        };
        let object = |rest: Vec<u8>| [u32s(&[0]), vec![0; 36], rest].concat();
        for part in &para.1 {
            match part {
                Part::Text(style, text) => {
                    runs.extend([units.len() as u32, *style]);
                    units.extend(text.encode_utf16());
                    runs.extend([units.len() as u32, 0]);
                }
                Part::Tab => units.extend([9, 0, 0, 0, 0, 0, 0, 9]),
                Part::Break => units.push(10),
                Part::Table(rows, columns, cells) => {
                    let mut data = [u32s(&[0]), u16s(&[*rows, *columns, 0, 0, 0, 0, 0])].concat();
                    data.extend(u16s(&vec![*columns; usize::from(*rows)]));
                    data.extend(u16s(&[CLEAR, 0]));
                    let mut children = vec![Record(77, data, vec![])];
                    for (row, column, row_span, column_span, fill, content) in cells {
                        let mut place = u16s(&[*column, *row, *column_span, *row_span]);
                        place.extend([0; 16]);
                        place.extend(u16s(&[*fill]));
                        children.extend(list(place, content));
                    }
                    anchor(&mut units, 11, control(b"tbl ", object(vec![]), children));
                }
                Part::Box(content, caption) => {
                    // Two matrices and an empty fill behind the position and the outline.
                    let shape = [id(b"$rec").to_vec(), id(b"$rec").to_vec(), vec![0; 42], u16s(&[1])];
                    let shape = [shape.concat(), vec![0; 48 + 96 + 13], u32s(&[0, 0])].concat();
                    let mut children =
                        if caption.is_empty() { vec![] } else { list(u32s(&[2, 0, 0]), caption) };
                    let mut inside = list(vec![], content);
                    inside.push(Record(79, vec![0; 33], vec![]));
                    children.push(Record(76, shape, inside));
                    anchor(&mut units, 11, control(b"gso ", object(vec![]), children));
                }
                Part::Picture => {
                    let picture = vec![Record(76, vec![0; 260], vec![Record(85, vec![0; 90], vec![])])];
                    anchor(&mut units, 11, control(b"gso ", object(vec![]), picture));
                }
                Part::Footnote(number, content) => {
                    let data = [u32s(&[(*number).into()]), u16s(&[0, 0x29]), u32s(&[0, 0])].concat();
                    anchor(&mut units, 17, control(b"fn  ", data, list(vec![], content)));
                }
                Part::NoteNumber(number) => {
                    let data = [u32s(&[1]), u16s(&[*number, 0, 0, 0x29])].concat();
                    anchor(&mut units, 18, control(b"atno", data, vec![]));
                }
                Part::PageNumber => {
                    anchor(&mut units, 18, control(b"atno", u16s(&[0, 0, 7, 0, 0, 0]), vec![]));
                }
                Part::Header(content) => {
                    anchor(&mut units, 16, control(b"head", u32s(&[0, 1]), list(vec![], content)));
                }
                Part::Footer(content) => {
                    anchor(&mut units, 16, control(b"foot", u32s(&[0, 1]), list(vec![], content)));
                }
                Part::Equation(script) => {
                    let equation = Record(88, [u32s(&[0]), string(script)].concat(), vec![]);
                    anchor(&mut units, 11, control(b"eqed", object(vec![]), vec![equation]));
                }
                Part::Field(hint, shown) => {
                    let count = hint.encode_utf16().count();
                    let command =
                        format!("Clickhere:set:9:Direction:wstring:{count}:{hint} HelpState:wstring:0: ");
                    let data = [u32s(&[0]), vec![0], string(&command), u32s(&[1])].concat();
                    anchor(&mut units, 3, control(b"%clk", data, vec![]));
                    units.extend(shown.encode_utf16());
                    units.extend([4, 0, 0, 0, 0, 0, 0, 4]);
                }
                Part::Memo(shown, _) => {
                    let data = [u32s(&[0]), vec![0], string("MEMO/1"), u32s(&[1])].concat();
                    anchor(&mut units, 3, control(b"%%me", data, vec![]));
                    units.extend(shown.encode_utf16());
                    units.extend([4, 0, 0, 0, 0, 0, 0, 4]);
                }
                Part::HiddenComment(content) => {
                    anchor(&mut units, 15, control(b"tcmt", vec![], list(vec![], content)));
                }
                Part::Ruby(word, reading) => {
                    let data = [string(word), string(reading), u32s(&[0, 0, 0])].concat();
                    anchor(&mut units, 23, control(b"tdut", data, vec![]));
                }
            }
        }
        units.push(13);
        let mut header = u32s(&[units.len() as u32, 0]);
        header.extend(u16s(&[para.0]));
        header.extend(vec![0; 12]);
        // Later runs win where two start at the same place.
        let mut children = vec![Record(67, u16s(&units), vec![]), Record(68, u32s(&runs), vec![])];
        children.extend(controls);
        // The text of memos comes behind everything else.
        for part in &para.1 {
            if let Part::Memo(_, memo) = part {
                children.push(Record(93, vec![0; 4], vec![]));
                children.extend(list(vec![], &[line(memo)]));
            }
        }
        Record(66, header, children)
    }

    /// The stream as Hangul stores it, with its checksum behind it.
    pub fn packed(data: &[u8]) -> Vec<u8> {
        let mut out = miniz_oxide::deflate::compress_to_vec(data, 6);
        out.extend(super::crc32(data).to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out
    }

    pub fn header(version: u32, flags: u32) -> Vec<u8> {
        let mut header = b"HWP Document File".to_vec();
        header.resize(32, 0);
        header.extend(version.to_le_bytes());
        header.extend(flags.to_le_bytes());
        header.resize(256, 0);
        header
    }

    /// A compound file of these streams.
    pub fn container(streams: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut file = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
        file.create_storage("/BodyText").unwrap();
        for (path, data) in streams {
            file.create_stream(path).unwrap().write_all(data).unwrap();
        }
        file.flush().unwrap();
        file.into_inner().into_inner()
    }

    pub fn file(content: &[Para]) -> Vec<u8> {
        with_records(content.iter().map(paragraph).collect(), info(1))
    }

    pub fn with_records(body: Vec<Record>, info: Vec<Record>) -> Vec<u8> {
        container(&[
            ("/FileHeader", header(0x0500_0304, 1)),
            ("/DocInfo", packed(&stream(&info))),
            ("/BodyText/Section0", packed(&stream(&body))),
        ])
    }
}

pub mod hwpx {
    use super::*;

    pub fn paragraph(Para(style, parts): &Para) -> String {
        let runs: String = parts.iter().map(run).collect();
        format!(r#"<hp:p id="0" paraPrIDRef="{style}" styleIDRef="0">{runs}<hp:linesegarray/></hp:p>"#)
    }

    fn list(content: &[Para]) -> String {
        format!(r#"<hp:subList id="">{}</hp:subList>"#, content.iter().map(paragraph).collect::<String>())
    }

    fn escaped(text: &str) -> String {
        text.replace('&', "&amp;").replace('<', "&lt;")
    }

    fn run(part: &Part) -> String {
        let place = r#"<hp:sz width="1" height="1"/><hp:pos treatAsChar="0"/>"#;
        let field = |kind: &str, inside: &str, shown: &str| {
            format!(
                r#"<hp:ctrl><hp:fieldBegin id="1" type="{kind}">{inside}</hp:fieldBegin></hp:ctrl><hp:t>{shown}</hp:t><hp:ctrl><hp:fieldEnd beginIDRef="1"/></hp:ctrl>"#
            )
        };
        let number = |kind: &str, number: u16, after: &str| {
            format!(
                r#"<hp:ctrl><hp:autoNum num="{number}" numType="{kind}"><hp:autoNumFormat type="DIGIT" userChar="" prefixChar="" suffixChar="{after}" supscript="0"/></hp:autoNum></hp:ctrl>"#
            )
        };
        let mut style = 0;
        let content = match part {
            Part::Text(own, text) => {
                style = *own;
                format!("<hp:t>{}</hp:t>", escaped(text))
            }
            Part::Tab => r#"<hp:t><hp:tab width="4000" leader="0" type="1"/></hp:t>"#.into(),
            Part::Break => "<hp:t><hp:lineBreak/></hp:t>".into(),
            Part::Table(rows, columns, cells) => {
                let mut content = String::new();
                for row in 0..*rows {
                    content += "<hp:tr>";
                    for (_, column, row_span, column_span, fill, text) in cells.iter().filter(|c| c.0 == row)
                    {
                        content += &format!(
                            r#"<hp:tc borderFillIDRef="{fill}">{}<hp:cellAddr colAddr="{column}" rowAddr="{row}"/><hp:cellSpan colSpan="{column_span}" rowSpan="{row_span}"/></hp:tc>"#,
                            list(text)
                        );
                    }
                    content += "</hp:tr>";
                }
                format!(
                    r#"<hp:tbl rowCnt="{rows}" colCnt="{columns}" borderFillIDRef="1">{place}{content}</hp:tbl>"#
                )
            }
            Part::Box(content, caption) => {
                let caption = if caption.is_empty() {
                    String::new()
                } else {
                    format!(r#"<hp:caption side="TOP">{}</hp:caption>"#, list(caption))
                };
                format!(r#"<hp:rect>{place}{caption}<hp:drawText>{}</hp:drawText></hp:rect>"#, list(content))
            }
            Part::Picture => format!("<hp:pic>{place}</hp:pic>"),
            Part::Footnote(number, content) => format!(
                r#"<hp:ctrl><hp:footNote number="{number}" suffixChar="41" instId="1">{}</hp:footNote></hp:ctrl>"#,
                list(content)
            ),
            Part::NoteNumber(value) => number("FOOTNOTE", *value, ")"),
            Part::PageNumber => number("PAGE", 7, ""),
            Part::Header(content) => {
                format!(r#"<hp:ctrl><hp:header id="1">{}</hp:header></hp:ctrl>"#, list(content))
            }
            Part::Footer(content) => {
                format!(r#"<hp:ctrl><hp:footer id="1">{}</hp:footer></hp:ctrl>"#, list(content))
            }
            Part::Equation(script) => {
                format!("<hp:equation>{place}<hp:script>{}</hp:script></hp:equation>", escaped(script))
            }
            Part::Field(hint, shown) => {
                let hint = format!(r#"<hp:stringParam name="Direction">{hint}</hp:stringParam>"#);
                field("CLICK_HERE", &format!(r#"<hp:parameters cnt="1">{hint}</hp:parameters>"#), shown)
            }
            Part::Memo(shown, memo) => field("MEMO", &list(&[line(memo)]), shown),
            Part::HiddenComment(content) => {
                format!("<hp:ctrl><hp:hiddenComment>{}</hp:hiddenComment></hp:ctrl>", list(content))
            }
            Part::Ruby(word, reading) => format!(
                "<hp:dutmal><hp:mainText>{word}</hp:mainText><hp:subText>{reading}</hp:subText></hp:dutmal>"
            ),
        };
        format!(r#"<hp:run charPrIDRef="{style}">{content}</hp:run>"#)
    }

    pub fn head() -> String {
        let style = |id: u32, color: &str, more: &str| {
            format!(
                r#"<hh:charPr id="{id}" height="1000" textColor="{color}" shadeColor="none" borderFillIDRef="1"><hh:strikeout shape="NONE"/>{more}</hh:charPr>"#
            )
        };
        let paragraph = |id: u16, heading: &str| {
            format!(
                r#"<hh:paraPr id="{id}"><hh:heading {heading}/><hh:border borderFillIDRef="1"/></hh:paraPr>"#
            )
        };
        let level = |level: u32, shape: &str, format: &str| {
            format!(r#"<hh:paraHead start="1" level="{level}" numFormat="{shape}">{format}</hh:paraHead>"#)
        };
        [
            r#"<hh:head xmlns:hh="http://www.hancom.co.kr/hwpml/2011/head" xmlns:hc="http://www.hancom.co.kr/hwpml/2011/core" secCnt="1">"#,
            r#"<hh:borderFill id="1"/>"#,
            r##"<hh:borderFill id="2"><hc:fillBrush><hc:winBrush faceColor="#102040" hatchColor="#000000" alpha="0"/></hc:fillBrush></hh:borderFill>"##,
            &style(0, "#000000", ""),
            &style(1, "#FFFFFF", ""),
            &style(2, "#000000", "<hh:supscript/>"),
            r#"<hh:numbering id="1" start="0">"#,
            &level(1, "DIGIT", "^1."),
            &level(2, "HANGUL_SYLLABLE", "^2)"),
            r#"</hh:numbering><hh:bullet id="1" char="●"/>"#,
            &paragraph(0, r#"type="NONE" idRef="0" level="0""#),
            &paragraph(1, r#"type="NUMBER" idRef="1" level="0""#),
            &paragraph(2, r#"type="NUMBER" idRef="1" level="1""#),
            &paragraph(3, r#"type="BULLET" idRef="1" level="0""#),
            "</hh:head>",
        ]
        .concat()
    }

    pub const PACKAGE: &str = r#"<opf:package xmlns:opf="http://www.idpf.org/2007/opf/"><opf:manifest><opf:item id="header" href="Contents/header.xml"/><opf:item id="section0" href="Contents/section0.xml"/></opf:manifest><opf:spine><opf:itemref idref="header"/><opf:itemref idref="section0"/></opf:spine></opf:package>"#;

    pub fn section(content: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><hs:sec xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph">{content}</hs:sec>"#
        )
    }

    pub fn file(content: &[Para]) -> Vec<u8> {
        with_section(&section(&content.iter().map(paragraph).collect::<String>()))
    }

    pub fn with_section(section: &str) -> Vec<u8> {
        archive(&[
            ("mimetype", "application/hwp+zip"),
            ("Contents/content.hpf", PACKAGE),
            ("Contents/header.xml", &head()),
            ("Contents/section0.xml", section),
        ])
    }

    /// A ZIP archive in which every second file is compressed.
    pub fn archive(files: &[(&str, &str)]) -> Vec<u8> {
        let (mut out, mut directory) = (Vec::new(), Vec::new());
        for (index, (name, content)) in files.iter().enumerate() {
            let method = index as u16 % 2 * 8;
            let packed = match method {
                0 => content.as_bytes().to_vec(),
                _ => miniz_oxide::deflate::compress_to_vec(content.as_bytes(), 6),
            };
            let start = out.len() as u32;
            let mut common = Vec::new();
            for value in [20, 0, method, 0, 0] {
                common.extend(u16::to_le_bytes(value));
            }
            for value in [super::crc32(content.as_bytes()), packed.len() as u32, content.len() as u32] {
                common.extend(value.to_le_bytes());
            }
            common.extend((name.len() as u16).to_le_bytes());
            common.extend([0, 0]);
            out.extend([b"PK\x03\x04".as_slice(), &common, name.as_bytes(), &packed].concat());
            directory.extend([b"PK\x01\x02\x14\x00".as_slice(), &common, &[0; 10]].concat());
            directory.extend(start.to_le_bytes());
            directory.extend(name.as_bytes());
        }
        let (start, count) = (out.len() as u32, files.len() as u16);
        out.extend(&directory);
        out.extend(b"PK\x05\x06\0\0\0\0");
        out.extend([count.to_le_bytes(), count.to_le_bytes()].concat());
        out.extend([(directory.len() as u32).to_le_bytes(), start.to_le_bytes()].concat());
        out.extend([0, 0]);
        out
    }
}

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = crc >> 1 ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

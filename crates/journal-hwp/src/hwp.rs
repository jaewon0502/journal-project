//! Reads HWP 5 files: a compound file whose streams hold a tree of records.
//!
//! Layout after Hancom's published "한글 문서 파일 형식 5.0". The checksum behind
//! each compressed stream is not described there but is present in every file
//! that Hangul saved.

use crate::Error;
use crate::bytes::{MAX_NODES, MAX_UNPACKED, MAX_ZONES, crc32, inflated, text_at, u16_at, u32_at, utf16};
use crate::model::{Caution, Cell, Line, Paragraph, Piece, Table};
use crate::number::{Level, List, Lists, Number, SYMBOL_CODE, Shape};
use crate::style::{CharStyle, Color, Fill, ParaStyle, Pen, Script};
use cfb::CompoundFile;
use std::io::{Cursor, Read};

/// Lists inside lists, such as a table in a text box in a table.
pub const DEEPEST_NESTING: usize = 40;

const DOCUMENT_PROPERTIES: u32 = 16;
const BORDER_FILL: u32 = 20;
const CHAR_SHAPE: u32 = 21;
const NUMBERING: u32 = 23;
const BULLET: u32 = 24;
const PARA_SHAPE: u32 = 25;
const TRACKED_CHANGE: u32 = 96;

const PARA_HEADER: u32 = 66;
const PARA_TEXT: u32 = 67;
const PARA_CHAR_SHAPE: u32 = 68;
const PARA_LINE_SEG: u32 = 69;
const PARA_RANGE_TAG: u32 = 70;
const CTRL_HEADER: u32 = 71;
const LIST_HEADER: u32 = 72;
const SHAPE_COMPONENT: u32 = 76;
const TABLE: u32 = 77;
const SHAPE_COMPONENT_OLE: u32 = 84;
const SHAPE_COMPONENT_PICTURE: u32 = 85;
const CTRL_DATA: u32 = 87;
const EQUATION: u32 = 88;
const TEXT_ART: u32 = 90;
const FORM_OBJECT: u32 = 91;
const MEMO_LIST: u32 = 93;
const CHART_DATA: u32 = 95;
const VIDEO_DATA: u32 = 98;
const SHAPE_COMPONENT_UNKNOWN: u32 = 115;

const BROKEN: Error = Error::Damaged("본문 기록");

pub fn read(data: &[u8], pen: &mut Pen) -> Result<Vec<Vec<Paragraph>>, Error> {
    let mut file = CompoundFile::open_strict(Cursor::new(data)).map_err(|_| Error::Damaged("파일 묶음"))?;
    let header = stream(&mut file, "/FileHeader")?;
    let compressed = check_header(&header)?;
    let mut limit = MAX_UNPACKED;
    let mut unpacked = |file: &mut _, path: &str| {
        let raw = stream(file, path)?;
        let data = if compressed { checked(&raw, limit, pen)? } else { raw };
        limit = limit.checked_sub(data.len()).ok_or(Error::TooLarge)?;
        Ok::<_, Error>(data)
    };
    let info = unpacked(&mut file, "/DocInfo")?;
    let (section_count, styles) = Styles::read(&info)?;
    let stored = file.read_storage("/BodyText").map_err(|_| Error::Damaged("본문"))?.count();
    if section_count == 0 || stored != section_count {
        return Err(Error::Damaged("본문"));
    }
    let sections: Vec<_> = (0..section_count)
        .map(|index| unpacked(&mut file, &format!("/BodyText/Section{index}")))
        .collect::<Result<_, _>>()?;
    if !compressed {
        pen.cautions.add(Caution::Unchecked, 1);
    }
    let mut reader = Reader { styles, pen, depth: 0 };
    sections.iter().map(|section| reader.paragraphs(&tree(section)?, Fill::PAPER)).collect()
}

fn stream(file: &mut CompoundFile<Cursor<&[u8]>>, path: &str) -> Result<Vec<u8>, Error> {
    let mut data = Vec::new();
    let mut stream = file.open_stream(path).map_err(|_| Error::Damaged("파일 묶음"))?;
    stream.read_to_end(&mut data).map_err(|_| Error::Damaged("파일 묶음"))?;
    Ok(data)
}

/// Refuse what cannot be read and tell whether the streams are compressed.
fn check_header(header: &[u8]) -> Result<bool, Error> {
    if !header.starts_with(b"HWP Document File\0") || header.len() != 256 {
        return Err(Error::NotHwp);
    }
    let (version, flags) = (u32_at(header, 32).unwrap_or(0), u32_at(header, 36).unwrap_or(0));
    let has = |bits: &[u32]| bits.iter().any(|bit| flags >> bit & 1 == 1);
    match version >> 24 {
        5 => {}
        0..5 => return Err(Error::OldVersion),
        _ => return Err(Error::Unsupported("새 문서 버전")),
    }
    if has(&[2]) {
        Err(Error::Distribution)
    } else if has(&[1, 4, 8, 10, 13]) {
        // Password, DRM, public-key encryption, certificate DRM, personal data protection.
        Err(Error::Encrypted)
    } else {
        Ok(has(&[0]))
    }
}

/// Inflate a stream and compare it with the checksum and size behind it.
fn checked(raw: &[u8], limit: usize, pen: &mut Pen) -> Result<Vec<u8>, Error> {
    let (data, rest) = inflated(raw, limit)?;
    match (rest.len(), u32_at(rest, 0), u32_at(rest, 4)) {
        // Other programs leave the checksum out.
        (0, ..) => pen.cautions.add(Caution::Unchecked, 1),
        (8, Some(crc), Some(size)) if crc == crc32(&data) && size as usize == data.len() => {}
        _ => return Err(Error::Damaged("점검값")),
    }
    Ok(data)
}

/// A record and the deeper records that follow it.
struct Node<'a> {
    tag: u32,
    data: &'a [u8],
    children: Vec<Node<'a>>,
}

/// The records with their tag and level. An error repeats forever, so stop at the first.
fn records(mut data: &[u8]) -> impl Iterator<Item = Result<(u32, usize, &[u8]), Error>> {
    std::iter::from_fn(move || {
        if data.is_empty() {
            return None;
        }
        let mut next = || {
            let head = u32_at(data, 0)?;
            let (size, start): (usize, usize) = match head >> 20 {
                0xFFF => (u32_at(data, 4)? as usize, 8),
                size => (size as usize, 4),
            };
            let end = start.checked_add(size)?;
            let content = data.get(start..end)?;
            data = &data[end..];
            Some((head & 0x3FF, (head >> 10 & 0x3FF) as usize, content))
        };
        Some(next().ok_or(BROKEN))
    })
}

fn tree(data: &[u8]) -> Result<Vec<Node<'_>>, Error> {
    // The open records, each with a list of what is inside it.
    let mut open = vec![Node { tag: 0, data: &[], children: vec![] }];
    for (count, record) in records(data).enumerate() {
        let (tag, level, data) = record?;
        if count >= MAX_NODES as usize {
            return Err(Error::TooLarge);
        }
        if level >= open.len() {
            return Err(BROKEN);
        }
        close(&mut open, level + 1);
        // One list takes up to four levels.
        if level > 4 * DEEPEST_NESTING {
            return Err(Error::TooDeep);
        }
        open.push(Node { tag, data, children: vec![] });
    }
    close(&mut open, 1);
    Ok(open.pop().map(|root| root.children).unwrap_or_default())
}

fn close(open: &mut Vec<Node<'_>>, keep: usize) {
    while open.len() > keep {
        let done = open.pop();
        if let (Some(parent), Some(done)) = (open.last_mut(), done) {
            parent.children.push(done);
        }
    }
}

/// The parts of DocInfo that change what the reader of the page sees.
struct Styles {
    chars: Vec<CharStyle>,
    paragraphs: Vec<ParaStyle>,
    fills: Vec<Fill>,
    lists: Lists,
}

impl Styles {
    /// The number of sections and the styles.
    fn read(data: &[u8]) -> Result<(usize, Self), Error> {
        const BROKEN: Error = Error::Damaged("문서 설정");
        let records: Vec<_> = records(data).collect::<Result<_, _>>().map_err(|_| BROKEN)?;
        let all = |wanted| records.iter().filter(move |(tag, ..)| *tag == wanted).map(|(.., data)| *data);
        if all(TRACKED_CHANGE).next().is_some() {
            return Err(Error::Changes);
        }
        let sections = all(DOCUMENT_PROPERTIES).next().and_then(|data| u16_at(data, 0)).ok_or(BROKEN)?;
        let fills: Vec<_> = all(BORDER_FILL).map(|data| fill_at(data, 32)).collect();
        let numberings: Vec<_> = all(NUMBERING).map(numbering).collect::<Option<_>>().ok_or(BROKEN)?;
        let bullet = |data| char::from_u32(u16_at(data, 12)?.into()).map(String::from);
        let bullets: Vec<_> = all(BULLET).map(bullet).collect::<Option<_>>().ok_or(BROKEN)?;
        let styles = Self {
            chars: all(CHAR_SHAPE)
                .map(|data| char_style(data, &fills))
                .collect::<Option<_>>()
                .ok_or(BROKEN)?,
            paragraphs: all(PARA_SHAPE)
                .map(|data| para_style(data, &fills))
                .collect::<Option<_>>()
                .ok_or(BROKEN)?,
            lists: Lists::new((1..).zip(numberings).collect(), (1..).zip(bullets).collect()),
            fills,
        };
        Ok((sections.into(), styles))
    }
}

/// Border fills are numbered from 1.
fn nth_fill(fills: &[Fill], id: Option<u16>) -> Fill {
    let index = id.and_then(|id| usize::from(id).checked_sub(1));
    index.and_then(|index| fills.get(index)).copied().unwrap_or_default()
}

/// A fill description, or an unknown fill if it is cut short.
fn fill_at(data: &[u8], at: usize) -> Fill {
    match u32_at(data, at) {
        Some(0) => Fill::None,
        // A pattern type of 0 or more draws lines over the color.
        Some(1) => match (u32_at(data, at + 4).map(Color::from_bgr), u32_at(data, at + 12)) {
            (Some(Some(color)), Some(pattern)) if pattern as i32 <= 0 => Fill::Solid(color),
            (Some(None), _) => Fill::None,
            _ => Fill::Other,
        },
        _ => Fill::Other,
    }
}

fn char_style(data: &[u8], fills: &[Fill]) -> Option<CharStyle> {
    let flags = u32_at(data, 46)?;
    let shade = Color::from_bgr(u32_at(data, 60)?).map_or(Fill::None, Fill::Solid);
    Some(CharStyle {
        color: Color::from_bgr(u32_at(data, 52)? & 0xFF_FFFF)?,
        fill: shade.over(nth_fill(fills, u16_at(data, 68))),
        size: u32_at(data, 42)? as i32,
        script: match (flags >> 15 & 1, flags >> 16 & 1) {
            (1, _) => Script::Super,
            (_, 1) => Script::Sub,
            _ => Script::Normal,
        },
        // Hangul also sets the flag, with the odd shape 15, on text that is not struck out.
        struck: flags >> 18 & 7 != 0 && flags >> 26 & 15 != 15,
    })
}

fn para_style(data: &[u8], fills: &[Fill]) -> Option<ParaStyle> {
    let flags = u32_at(data, 0)?;
    let (level, id) = ((flags >> 25 & 7) as usize, u32::from(u16_at(data, 30)?));
    let list = match flags >> 23 & 3 {
        0 => List::None,
        1 => List::Outline(level),
        2 => List::Number(id, level),
        _ => List::Bullet(id),
    };
    Some(ParaStyle { list, fill: nth_fill(fills, u16_at(data, 32)) })
}

fn numbering(data: &[u8]) -> Option<Vec<Level>> {
    let (mut levels, mut at) = (Vec::new(), 0);
    for _ in 0..7 {
        let shape = Shape::from_code(u32_at(data, at)? >> 5 & 31);
        let (format, end) = text_at(data, at + 12)?;
        levels.push(Level { format, shape, start: 1 });
        at = end;
    }
    // Older files have only one start number for the first level.
    levels[0].start = u32::from(u16_at(data, at)?).max(1);
    for (index, level) in levels.iter_mut().enumerate() {
        if let Some(start) = u32_at(data, at + 2 + 4 * index) {
            level.start = start;
        }
    }
    Some(levels)
}

struct Reader<'a> {
    styles: Styles,
    pen: &'a mut Pen,
    depth: usize,
}

impl Reader<'_> {
    fn paragraphs(&mut self, nodes: &[Node], behind: Fill) -> Result<Vec<Paragraph>, Error> {
        self.depth += 1;
        if self.depth > DEEPEST_NESTING {
            return Err(Error::TooDeep);
        }
        let list = nodes.iter().map(|node| self.paragraph(node, behind)).collect();
        self.depth -= 1;
        list
    }

    fn paragraph(&mut self, node: &Node, behind: Fill) -> Result<Paragraph, Error> {
        if node.tag != PARA_HEADER {
            return Err(BROKEN);
        }
        let count = (u32_at(node.data, 0).ok_or(BROKEN)? & 0x7FFF_FFFF) as usize;
        let style = usize::from(u16_at(node.data, 8).ok_or(BROKEN)?);
        let style = self.styles.paragraphs.get(style).ok_or(BROKEN)?;
        let (list, behind) = (style.list, style.fill.over(behind));
        let (mut text, mut runs) = (&[][..], &[][..]);
        let mut controls = Vec::new();
        for child in &node.children {
            match child.tag {
                PARA_TEXT if text.is_empty() => text = child.data,
                PARA_CHAR_SHAPE if runs.is_empty() => runs = child.data,
                PARA_LINE_SEG | PARA_RANGE_TAG => {}
                CTRL_HEADER => controls.push(child),
                // The text of memos, which are counted where they are attached.
                MEMO_LIST => break,
                _ => return Err(BROKEN),
            }
        }
        let units: Vec<_> =
            text.chunks(2).map(|unit| u16_at(unit, 0)).collect::<Option<_>>().ok_or(BROKEN)?;
        // An empty paragraph has no text record, only its end mark is counted.
        if units.len() != count && !(units.is_empty() && count <= 1) {
            return Err(BROKEN);
        }
        let runs: Vec<_> = runs
            .chunks(8)
            .map(|run| {
                let style = self.styles.chars.get(u32_at(run, 4)? as usize)?;
                Some((u32_at(run, 0)? as usize, *style))
            })
            .collect::<Option<_>>()
            .ok_or(BROKEN)?;
        if runs.first().is_none_or(|(start, _)| *start != 0) || !runs.is_sorted_by_key(|(start, _)| *start) {
            return Err(BROKEN);
        }
        let mut line = Line::default();
        if let Some(mark) = self.styles.lists.mark(list, &mut self.pen.cautions)? {
            self.pen.write(line.text(), &mark, &runs[0].1, behind);
            line.text().push(' ');
        }
        self.characters(&units, &runs, &controls, behind, &mut line)?;
        Ok(Paragraph { pieces: line.0 })
    }

    fn characters(
        &mut self,
        units: &[u16],
        runs: &[(usize, CharStyle)],
        controls: &[&Node],
        behind: Fill,
        line: &mut Line,
    ) -> Result<(), Error> {
        let mut controls = controls.iter();
        // Where each open field begins, with the hint shown while it is empty.
        let mut fields: Vec<(usize, Option<String>)> = Vec::new();
        let mut at = 0;
        while at < units.len() {
            let next_run = runs.partition_point(|(start, _)| *start <= at);
            let style = runs[next_run - 1].1;
            let until = runs.get(next_run).map_or(units.len(), |(start, _)| *start).min(units.len());
            let plain = units[at..until].iter().take_while(|unit| **unit >= 32).count();
            if plain > 0 {
                let bytes: Vec<_> =
                    units[at..at + plain].iter().flat_map(|unit| unit.to_le_bytes()).collect();
                let text = utf16(&bytes).ok_or(BROKEN)?;
                self.pen.write(line.text(), &text, &style, behind);
                at += plain;
                continue;
            }
            let code = units[at];
            match code {
                10 => line.text().push('\n'),
                13 if at + 1 == units.len() => {}
                24 => self.pen.cautions.add(Caution::SoftHyphen, 1),
                30 | 31 => line.text().push(' '),
                1..=9 | 11 | 12 | 14..=23 => {}
                _ => return Err(BROKEN),
            }
            if matches!(code, 10 | 13 | 24..) {
                at += 1;
                continue;
            }
            // Every other control takes eight units and repeats its code at the end.
            let control = units.get(at..at + 8).filter(|unit| unit[7] == code).ok_or(BROKEN)?;
            at += 8;
            match code {
                9 => line.text().push('\t'),
                4 => {
                    if let Some((start, Some(hint))) = fields.pop()
                        && line.drop_hint(start, &hint)
                    {
                        self.pen.cautions.add(Caution::Placeholder, 1);
                    }
                }
                5..=8 | 19 | 20 => {}
                _ => {
                    let node = controls.next().ok_or(BROKEN)?;
                    let id = u32_at(node.data, 0).ok_or(BROKEN)?;
                    if id != u32::from(control[1]) | u32::from(control[2]) << 16 {
                        return Err(BROKEN);
                    }
                    if code == 3 {
                        if id == u32::from_be_bytes(*b"%%me") {
                            self.pen.cautions.add(Caution::Memo, 1);
                        }
                        if fields.len() == DEEPEST_NESTING {
                            return Err(Error::TooDeep);
                        }
                        fields.push((line.open_field(), field_hint(node, id)?));
                    } else {
                        self.control(node, id, &style, behind, line)?;
                    }
                }
            }
        }
        if controls.next().is_some() { Err(BROKEN) } else { Ok(()) }
    }

    fn control(
        &mut self,
        node: &Node,
        id: u32,
        style: &CharStyle,
        behind: Fill,
        line: &mut Line,
    ) -> Result<(), Error> {
        let inline = || u32_at(node.data, 4).map(|flags| flags & 1 == 1).ok_or(BROKEN);
        match &id.to_be_bytes() {
            b"secd" => {
                self.styles.lists.outline = u16_at(node.data, 18).ok_or(BROKEN)?.into();
                // The lists of a section are its master pages.
                for (_, content) in lists(&node.children)? {
                    if has_text(content) {
                        self.pen.cautions.add(Caution::MasterPage, 1);
                    }
                }
            }
            // Columns, page numbers and marks that are not part of the text.
            b"cold" | b"pghd" | b"pgct" | b"pgnp" | b"nwno" | b"bokm" | b"idxm" => {}
            b"tbl " => self.table(node, inline()?, behind, line)?,
            b"gso " => {
                let inline = inline()?;
                let behind = if inline { behind } else { Fill::Unknown };
                let (above, below) = self.caption(node, SHAPE_COMPONENT, behind)?;
                let mut content = above;
                for part in node.children.iter().filter(|child| child.tag == SHAPE_COMPONENT) {
                    self.shape(part, true, behind, &mut content)?;
                }
                content.extend(below);
                line.frame(content, inline);
            }
            b"eqed" => {
                let (above, below) = self.caption(node, EQUATION, behind)?;
                let equation = node.children.iter().find(|child| child.tag == EQUATION).ok_or(BROKEN)?;
                let (script, _) = text_at(equation.data, 4).ok_or(BROKEN)?;
                self.pen.cautions.add(Caution::Equation, 1);
                let script = script.split_whitespace().collect::<Vec<_>>().join(" ");
                line.frame(above, false);
                *line.text() += &format!("[수식: {script}]");
                line.frame(below, false);
            }
            b"form" => self.pen.cautions.add(Caution::Form, 1),
            b"head" => line.0.push(Piece::Header(self.only_list(node)?)),
            b"foot" => line.0.push(Piece::Footer(self.only_list(node)?)),
            b"fn  " | b"en  " => {
                let value = u32_at(node.data, 4).ok_or(BROKEN)?;
                let (before, after) = (letter(node, 8)?, letter(node, 10)?);
                let number = match u32_at(node.data, 12).ok_or(BROKEN)? {
                    // The symbol takes the place of the letter behind the number.
                    SYMBOL_CODE => Number { shape: after.map(Shape::Symbol), value, before, after: None },
                    code => Number { shape: Shape::from_code(code), value, before, after },
                };
                let (number, mut mark) = (number.print(&mut self.pen.cautions), String::new());
                let raised = CharStyle { script: Script::Super, ..*style };
                self.pen.write(&mut mark, &number, &raised, behind);
                line.0.push(Piece::Note { mark, content: self.only_list(node)? });
            }
            b"tcmt" => self.pen.cautions.add(Caution::HiddenComment, 1),
            b"atno" => {
                let flags = u32_at(node.data, 4).ok_or(BROKEN)?;
                if flags & 15 == 0 {
                    // Pages exist only after Hangul has laid out the document.
                    self.pen.cautions.add(Caution::PageNumber, 1);
                    return Ok(());
                }
                let shape = match flags >> 4 & 255 {
                    SYMBOL_CODE => letter(node, 10)?.map(Shape::Symbol),
                    code => Shape::from_code(code),
                };
                let value = u16_at(node.data, 8).ok_or(BROKEN)?.into();
                let number = Number { shape, value, before: letter(node, 12)?, after: letter(node, 14)? };
                let number = number.print(&mut self.pen.cautions);
                let script = if flags >> 12 & 1 == 1 { Script::Super } else { style.script };
                self.pen.write(line.text(), &number, &CharStyle { script, ..*style }, behind);
            }
            // Characters printed on top of each other.
            b"tcps" => {
                let (text, _) = text_at(node.data, 4).ok_or(BROKEN)?;
                self.pen.write(line.text(), &text, style, behind);
            }
            // A word with a small reading beside it.
            b"tdut" => {
                let (word, end) = text_at(node.data, 4).ok_or(BROKEN)?;
                let (reading, _) = text_at(node.data, end).ok_or(BROKEN)?;
                self.pen.write(line.text(), &format!("{word}({reading})"), style, behind);
            }
            _ => return Err(Error::Unsupported("개체")),
        }
        Ok(())
    }

    /// A note, a header or a footer, which stands on the paper wherever it is anchored.
    fn only_list(&mut self, node: &Node) -> Result<Vec<Paragraph>, Error> {
        match lists(&node.children)?[..] {
            [(_, content)] => self.paragraphs(content, Fill::PAPER),
            _ => Err(BROKEN),
        }
    }

    /// The caption in front of the `before` record, as what to put above and below.
    fn caption(
        &mut self,
        node: &Node,
        before: u32,
        behind: Fill,
    ) -> Result<(Vec<Paragraph>, Vec<Paragraph>), Error> {
        let end = node.children.iter().position(|child| child.tag == before).ok_or(BROKEN)?;
        match lists(&node.children[..end])?[..] {
            [] => Ok(Default::default()),
            [(header, content)] => {
                let content = self.paragraphs(content, behind)?;
                // On the left, right, top or bottom.
                let side = u32_at(header.data, 8).ok_or(BROKEN)? & 3;
                Ok(if side % 2 == 0 { (content, vec![]) } else { (vec![], content) })
            }
            _ => Err(BROKEN),
        }
    }

    fn table(&mut self, node: &Node, inline: bool, behind: Fill, line: &mut Line) -> Result<(), Error> {
        const BROKEN: Error = Error::Damaged("표");
        let (above, below) = self.caption(node, TABLE, behind)?;
        let start = node.children.iter().position(|child| child.tag == TABLE).ok_or(BROKEN)?;
        let table = node.children[start].data;
        let number = |data, at| u16_at(data, at).map(usize::from).ok_or(BROKEN);
        let (rows, columns) = (number(table, 4)?, number(table, 6)?);
        // The number of cells in each row is followed by the fill and by fills of parts.
        let fills = 18 + 2 * rows;
        let behind = nth_fill(&self.styles.fills, u16_at(table, fills)).over(behind);
        let zones: Vec<_> = (0..u16_at(table, fills + 2).unwrap_or(0))
            .map_while(|index| {
                let zone = |part: usize| u16_at(table, fills + 4 + 10 * usize::from(index) + 2 * part);
                Some([zone(0)?, zone(1)?, zone(2)?, zone(3)?, zone(4)?])
            })
            .collect();
        if zones.len() > MAX_ZONES {
            return Err(Error::TooLarge);
        }
        let mut cells = Vec::new();
        for (header, content) in lists(&node.children[start + 1..])? {
            let data = header.data;
            let (column, row) = (number(data, 8)?, number(data, 10)?);
            let inside = |zone: &&[u16; 5]| {
                (zone[0]..=zone[2]).contains(&(column as u16)) && (zone[1]..=zone[3]).contains(&(row as u16))
            };
            let zone = zones.iter().rfind(inside).map(|zone| nth_fill(&self.styles.fills, Some(zone[4])));
            let own = nth_fill(&self.styles.fills, u16_at(data, 32));
            let behind = own.over(zone.unwrap_or_default()).over(behind);
            cells.push(Cell {
                row,
                column,
                column_span: number(data, 12)?,
                row_span: number(data, 14)?,
                content: self.paragraphs(content, behind)?,
            });
        }
        line.frame(above, inline);
        line.0.push(Piece::Table(Table { rows, columns, cells, inline }));
        line.frame(below, inline);
        Ok(())
    }

    /// Read the text boxes of a drawing and count what cannot be read.
    fn shape(
        &mut self,
        node: &Node,
        outermost: bool,
        behind: Fill,
        content: &mut Vec<Paragraph>,
    ) -> Result<(), Error> {
        let own = shape_fill(node.data, outermost);
        let behind = own.over(behind);
        for (_, list) in lists(&node.children)? {
            content.extend(self.paragraphs(list, behind)?);
        }
        for child in &node.children {
            let caution = match child.tag {
                SHAPE_COMPONENT => {
                    self.shape(child, false, own.over(Fill::Unknown), content)?;
                    continue;
                }
                SHAPE_COMPONENT_PICTURE => Caution::Picture,
                SHAPE_COMPONENT_OLE | VIDEO_DATA | SHAPE_COMPONENT_UNKNOWN => Caution::Object,
                TEXT_ART => Caution::WordArt,
                FORM_OBJECT => Caution::Form,
                // Lines and outlines, the data behind an object, and the lists read above.
                78..=83 | 86 | CTRL_DATA | CHART_DATA | LIST_HEADER | PARA_HEADER => continue,
                _ => return Err(Error::Unsupported("그리기 개체")),
            };
            self.pen.cautions.add(caution, 1);
        }
        Ok(())
    }
}

/// A character that may be unset.
fn letter(node: &Node, at: usize) -> Result<Option<char>, Error> {
    let unit = u16_at(node.data, at).ok_or(BROKEN)?;
    Ok(char::from_u32(unit.into()).filter(|c| *c != '\0'))
}

/// The hint of a form field, which its command holds.
fn field_hint(node: &Node, id: u32) -> Result<Option<String>, Error> {
    if id == u32::from_be_bytes(*b"%clk") {
        let (command, _) = text_at(node.data, 9).ok_or(BROKEN)?;
        // Clickhere:set:45:Direction:wstring:3:안건명 HelpState:…
        let hint = command.split_once("Direction:wstring:").and_then(|(_, rest)| {
            let (length, rest) = rest.split_once(':')?;
            Some(rest.chars().take(length.parse().ok()?).collect())
        });
        Ok(hint)
    } else if id >> 24 == u32::from(b'%') {
        Ok(None)
    } else {
        Err(Error::Unsupported("필드"))
    }
}

/// The fill of a drawing, which stands behind its position, its transformations and its outline.
fn shape_fill(data: &[u8], outermost: bool) -> Fill {
    let start = if outermost { 8 } else { 4 } + 42;
    let Some(steps) = u16_at(data, start) else { return Fill::Other };
    fill_at(data, start + 2 + 48 + 96 * usize::from(steps) + 13)
}

/// The lists among `nodes`: a header each, and the paragraphs that follow it.
fn lists<'n, 'a>(nodes: &'n [Node<'a>]) -> Result<Vec<(&'n Node<'a>, &'n [Node<'a>])>, Error> {
    let mut found = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        if node.tag == LIST_HEADER {
            let count = usize::from(u16_at(node.data, 0).ok_or(BROKEN)?);
            let content = &nodes[index + 1..];
            let end = content.iter().position(|node| node.tag != PARA_HEADER).unwrap_or(content.len());
            if count != end {
                return Err(BROKEN);
            }
            found.push((node, &content[..end]));
        }
    }
    let listed: usize = found.iter().map(|(_, content)| content.len()).sum();
    // A paragraph outside every list would be lost.
    if nodes.iter().filter(|node| node.tag == PARA_HEADER).count() == listed {
        Ok(found)
    } else {
        Err(BROKEN)
    }
}

fn has_text(nodes: &[Node]) -> bool {
    nodes.iter().any(|node| match node.tag {
        // Controls count as well, because they may print a number or a box.
        PARA_TEXT => node.data.chunks(2).any(|unit| u16_at(unit, 0).is_some_and(|unit| unit > 32)),
        _ => has_text(&node.children),
    })
}

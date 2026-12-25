//! Writes a document as lines that the page can search.
//!
//! One table row becomes one line with a tab between the columns of the grid,
//! so a value stays under its heading even when cells are merged.

use crate::Error;
use crate::bytes::MAX_UNPACKED;
use crate::model::{Caution, Cautions, Cell, Paragraph, Piece, Table};
use std::collections::HashSet;

/// Longer texts in merged cells are not headings or labels, except the name of a row of numbers.
const LONGEST_LABEL: usize = 40;

/// A longer name is a paragraph.
const LONGEST_NAME: usize = 100;

/// How many places all tables together may have. A report of 157 pages has 6,000.
const MOST_PLACES: usize = 1 << 22;

pub fn write(sections: &[Vec<Paragraph>], cautions: &mut Cautions) -> Result<String, Error> {
    let mut page = Page { lines: Vec::new(), margins: HashSet::new(), places: 0, repeated: 0, cautions };
    for section in sections {
        let mut footers = Vec::new();
        page.paragraphs(section, &mut footers)?;
        page.end_block();
        for footer in footers {
            page.margin(footer)?;
        }
        page.end_block();
    }
    while page.lines.last().is_some_and(String::is_empty) {
        page.lines.pop();
    }
    Ok(page.lines.join("\n"))
}

struct Page<'a> {
    lines: Vec<String>,
    /// The headers and footers written so far, each of which is needed only once.
    margins: HashSet<Vec<String>>,
    /// The places in the tables so far.
    places: usize,
    /// The bytes of repeated labels so far.
    repeated: usize,
    cautions: &'a mut Cautions,
}

impl Page<'_> {
    fn line(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            self.end_block();
        } else {
            self.lines.push(text.to_owned());
        }
    }

    /// Leave one empty line. The evidence search ends a table there.
    fn end_block(&mut self) {
        if self.lines.last().is_some_and(|line| !line.is_empty()) {
            self.lines.push(String::new());
        }
    }

    fn margin(&mut self, content: &[Paragraph]) -> Result<(), Error> {
        let before = std::mem::take(&mut self.lines);
        let read = self.paragraphs(content, &mut Vec::new());
        let written = std::mem::replace(&mut self.lines, before);
        read?;
        if !self.margins.contains(&written) {
            self.lines.extend(written.iter().cloned());
            self.margins.insert(written);
        }
        Ok(())
    }

    fn paragraphs<'d>(
        &mut self,
        list: &'d [Paragraph],
        footers: &mut Vec<&'d [Paragraph]>,
    ) -> Result<(), Error> {
        for paragraph in list {
            let (mut line, mut later) = (String::new(), Vec::new());
            for piece in &paragraph.pieces {
                match piece {
                    Piece::Text(text) => line += text,
                    Piece::Note { mark, .. } => {
                        line += mark;
                        later.push(piece);
                    }
                    Piece::Header(content) => self.margin(content)?,
                    Piece::Footer(content) => footers.push(content),
                    // An object that floats beside a sentence must not split it.
                    Piece::Table(Table { inline: false, .. }) | Piece::Frame { inline: false, .. }
                        if !line.trim().is_empty() =>
                    {
                        later.push(piece);
                    }
                    Piece::Table(_) | Piece::Frame { .. } => {
                        if !line.trim().is_empty() {
                            self.text(&std::mem::take(&mut line));
                        }
                        self.object(piece, footers)?;
                    }
                }
            }
            // An object alone in its paragraph leaves no empty line behind.
            if !line.trim().is_empty() || paragraph.pieces.iter().all(|piece| matches!(piece, Piece::Text(_)))
            {
                self.text(&line);
            }
            for piece in later {
                self.object(piece, footers)?;
            }
        }
        Ok(())
    }

    fn text(&mut self, text: &str) {
        for line in text.split('\n') {
            self.line(line);
        }
    }

    fn object<'d>(&mut self, piece: &'d Piece, footers: &mut Vec<&'d [Paragraph]>) -> Result<(), Error> {
        match piece {
            Piece::Table(table) => self.table(table, footers),
            Piece::Frame { content, .. } | Piece::Note { content, .. } => self.paragraphs(content, footers),
            _ => Ok(()),
        }
    }

    /// Count a label that is written again.
    fn repeat(&mut self, label: String) -> Result<String, Error> {
        self.repeated += label.len();
        if self.repeated > MAX_UNPACKED { Err(Error::TooLarge) } else { Ok(label) }
    }

    fn table<'d>(&mut self, table: &'d Table, footers: &mut Vec<&'d [Paragraph]>) -> Result<(), Error> {
        self.places = self.places.saturating_add(table.rows.saturating_mul(table.columns));
        if self.places > MOST_PLACES {
            return Err(Error::TooLarge);
        }
        let grid = grid(table)?;
        // Two tables in a row must not be read as one.
        if self.lines.last().is_some_and(|line| line.contains('\t')) {
            self.end_block();
        }
        let texts: Vec<_> = table.cells.iter().map(|cell| Flat::of(&cell.content)).collect();
        let (mut in_row, mut in_column) = (vec![0; table.rows], vec![0; table.columns]);
        // Columns in which text starts. The others only come from cells of different widths.
        let mut is_used = vec![false; table.columns];
        for (cell, flat) in table.cells.iter().zip(&texts) {
            is_used[cell.column] |= !flat.text.is_empty();
            if is_value(&flat.text) {
                in_row[cell.row] += 1;
                in_column[cell.column] = 1;
            }
        }
        // The evidence search needs a label in every column of a row of numbers and a heading
        // above every column of numbers. Elsewhere, as in a form, it would only repeat the text.
        let has_numbers = in_row.iter().any(|count| *count > 1);
        let repeats = |cell: &Cell| {
            has_numbers && cell.column == 0
                || in_row[cell.row] > 1
                || in_column[cell.column..][..cell.column_span].iter().sum::<u32>() > 1
        };
        let repeats: Vec<_> = table.cells.iter().map(repeats).collect();
        // A row of years is read as the heading only if nothing stands before the years, so the
        // heading above the row labels is not repeated in the other heading rows.
        let first_numbers = in_row.iter().position(|count| *count > 0).unwrap_or(0);
        let labels = in_column.iter().position(|count| *count > 0).unwrap_or(0);
        let is_corner = |cell: &Cell, row| {
            row > cell.row && row < first_numbers && cell.column + cell.column_span <= labels
        };
        let mut notes = Vec::new();
        // How far right every label above a column reaches.
        let mut above: Vec<Option<usize>> = vec![None; table.columns];
        for (row, places) in grid.chunks(table.columns).enumerate() {
            let (first, flat) = (&table.cells[places[0]], &texts[places[0]]);
            if places.iter().all(|index| *index == places[0]) {
                // One cell across the whole table holds ordinary paragraphs. An empty one only
                // spaces the rows, and an empty line would end the table for the evidence search.
                if first.row == row && !flat.is_empty() {
                    self.paragraphs(&first.content, footers)?;
                }
                continue;
            }
            // How far down every label before the current cell reaches.
            let (mut line, mut left) = (Vec::new(), None::<usize>);
            let (mut has_own_text, mut nested) = (false, Vec::new());
            for (column, index) in places.iter().enumerate() {
                let (cell, flat) = (&table.cells[*index], &texts[*index]);
                let is_label = !flat.text.is_empty() && !is_value(&flat.text);
                let is_short = flat.text.chars().count() <= LONGEST_LABEL;
                let text = if cell.row == row && cell.column == column {
                    has_own_text |= !flat.text.is_empty();
                    nested.extend(&flat.tables);
                    notes.extend(&flat.notes);
                    footers.extend(&flat.footers);
                    // A number is clear if all labels above and beside it reach as far as its cell.
                    // One without any label is clear if it has a name, as in 기획부 (25).
                    let is_named = flat.text.starts_with(char::is_alphabetic);
                    let is_clear = (cell.column_span == 1
                        || above[column].map_or(is_named, |right| right >= column + cell.column_span))
                        && (cell.row_span == 1
                            || left.map_or(is_named, |bottom| bottom >= row + cell.row_span));
                    if is_value(&flat.text) && !is_clear {
                        self.cautions.add(Caution::MergedNumber, 1);
                        format!("{} [합친 칸]", flat.text)
                    } else {
                        flat.text.clone()
                    }
                } else if is_label
                    && is_short
                    && !is_corner(cell, row)
                    && (cell.column == column || repeats[*index])
                {
                    self.repeat(flat.text.clone())?
                } else if is_label && !is_short && cell.column == column && column < labels && in_row[row] > 0
                {
                    let name = shortened(&flat.text);
                    if name.is_empty() {
                        self.cautions.add(Caution::LongLabel, 1);
                    }
                    self.repeat(name)?
                } else {
                    String::new()
                };
                if is_used[column] {
                    line.push(text);
                }
                if is_label {
                    let (right, bottom) = (cell.column + cell.column_span, cell.row + cell.row_span);
                    above[column] = Some(above[column].map_or(right, |edge| edge.min(right)));
                    left = Some(left.map_or(bottom, |edge| edge.min(bottom)));
                }
            }
            if has_own_text {
                self.lines.push(line.join("\t"));
            }
            for table in nested {
                self.cautions.add(Caution::NestedTable, 1);
                self.table(table, footers)?;
            }
        }
        self.end_block();
        for note in notes {
            self.paragraphs(note, footers)?;
        }
        Ok(())
    }
}

/// The cell at each place of the table, row by row.
fn grid(table: &Table) -> Result<Vec<usize>, Error> {
    const BROKEN: Error = Error::Damaged("표");
    const FREE: usize = usize::MAX;
    let mut grid = vec![FREE; table.rows * table.columns];
    for (index, Cell { row, column, row_span, column_span, .. }) in table.cells.iter().enumerate() {
        let (bottom, right) = (row.saturating_add(*row_span), column.saturating_add(*column_span));
        if *row_span == 0 || *column_span == 0 || bottom > table.rows || right > table.columns {
            return Err(BROKEN);
        }
        for row in *row..bottom {
            for place in &mut grid[row * table.columns + column..row * table.columns + right] {
                if std::mem::replace(place, index) != FREE {
                    return Err(BROKEN);
                }
            }
        }
    }
    if grid.is_empty() || grid.contains(&FREE) { Err(BROKEN) } else { Ok(grid) }
}

/// The content of a cell that shares its line with others.
#[derive(Default)]
struct Flat<'d> {
    text: String,
    tables: Vec<&'d Table>,
    notes: Vec<&'d [Paragraph]>,
    footers: Vec<&'d [Paragraph]>,
}

impl<'d> Flat<'d> {
    fn of(content: &'d [Paragraph]) -> Self {
        let mut flat = Self::default();
        flat.read(content);
        flat.text = flat.text.split_whitespace().collect::<Vec<_>>().join(" ");
        flat
    }

    fn is_empty(&self) -> bool {
        self.text.is_empty() && self.tables.is_empty() && self.footers.is_empty()
    }

    fn read(&mut self, content: &'d [Paragraph]) {
        for paragraph in content {
            for piece in &paragraph.pieces {
                match piece {
                    Piece::Text(text) => self.text += text,
                    Piece::Table(table) => self.tables.push(table),
                    Piece::Frame { content, .. } | Piece::Header(content) => {
                        self.text.push(' ');
                        self.read(content);
                    }
                    Piece::Note { mark, content } => {
                        self.text += mark;
                        self.notes.push(content);
                    }
                    Piece::Footer(content) => self.footers.push(content),
                }
            }
            self.text.push(' ');
        }
    }
}

/// The first words of a long name with …, or nothing for sentences: 여성친화도시 조성 및 양성평등….
fn shortened(name: &str) -> String {
    let ends = |mark| name.contains(&format!("{mark} ")) || name.ends_with(mark);
    if name.chars().count() > LONGEST_NAME || ["다.", "요.", "함.", "임."].into_iter().any(ends) {
        return String::new();
    }
    let room = name.char_indices().nth(LONGEST_LABEL - 1).map_or(name.len(), |(end, _)| end);
    let start = &name[..room];
    let whole = if name[room..].starts_with(' ') { None } else { start.rfind(' ') };
    let start = whole.map_or(start, |space| &start[..space]);
    // Half a number would be another one.
    let start = if whole.is_none() && name[start.len()..].starts_with(|c: char| c.is_ascii_digit()) {
        start.trim_end_matches(|c: char| c.is_ascii_digit() || ",.".contains(c))
    } else {
        start
    };
    format!("{}…", start.trim_end())
}

/// Whether a short text gives an amount. In a merged cell it must not be
/// repeated under other headings, unlike a label such as 2024년 or 1~3월.
fn is_value(text: &str) -> bool {
    const ORDINAL: [&str; 10] = ["월", "분기", "반기", "학년", "학기", "차", "급", "호", "과", "단계"];
    if text.chars().count() > LONGEST_LABEL {
        return false;
    }
    let mut rest = text;
    while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
        let before = rest[..start].chars().next_back();
        let is_first = start == 0 && rest.len() == text.len();
        rest = &rest[start..];
        if let Some(behind) = after_date(rest, before, is_first) {
            rest = behind;
            continue;
        }
        let end = rest.find(|c: char| !c.is_ascii_digit() && c != ',' && c != '.').unwrap_or(rest.len());
        let number = rest[..end].trim_end_matches([',', '.']);
        rest = &rest[number.len()..];
        let after = rest.trim_start();
        let is_whole = number.chars().all(|c| c.is_ascii_digit());
        let is_short = is_whole && number.len() <= 2;
        // A telephone number or a code.
        if is_whole && number.len() > 1 && number.starts_with('0') {
            return false;
        }
        let is_name = match before {
            Some('제' | '\'' | '’' | '‘') => true,
            // 대안1 or FY2024, but not 약100명 or 총1200.
            Some(c) if c.is_alphabetic() => {
                (is_short || c.is_ascii()) && !after.starts_with(char::is_alphabetic)
            }
            _ => false,
        };
        // 1. 서론
        let is_heading = is_first
            && after
                .strip_prefix(['.', ')'])
                .is_some_and(|title| title.trim_start().starts_with(char::is_alphabetic));
        let is_range = after
            .strip_prefix(['~', '～', '∼', '-', '–'])
            .is_some_and(|to| to.trim_start().starts_with(|c: char| c.is_ascii_digit()));
        // 3호, but not 500호, which counts homes. An age or a school year is never an amount.
        let is_ordinal = is_short && ORDINAL.iter().any(|unit| after.starts_with(unit))
            || after.starts_with('세')
            || after.starts_with("학년도");
        // The end of a range tells what its start is.
        if !(is_whole && (is_name || is_heading || is_range || is_ordinal)) {
            return true;
        }
    }
    false
}

/// What follows a year or a date, such as 2024, 2024년(p), 2024. 1. 2. or ’24.1월, at the start.
fn after_date(text: &str, before: Option<char>, is_first: bool) -> Option<&str> {
    let digits = |text: &str| text.bytes().take_while(u8::is_ascii_digit).count();
    let is_year = |text: &str| {
        let next = text[digits(text)..].trim_start().chars().next();
        digits(text) == 4
            && (text.starts_with("19") || text.starts_with("20"))
            && next.is_none_or(|next| "년.~～∼-–/()".contains(next))
    };
    let is_short_year = digits(text) == 2 && matches!(before, Some('\'' | '’' | '‘'));
    let is_named = text[digits(text)..].trim_start().starts_with('년');
    if !is_short_year && !(is_year(text) && (is_first || is_named)) {
        return None;
    }
    // The month, the day and the end of a period, but not the amount in 2024년 50억원.
    let mut rest = &text[digits(text)..];
    loop {
        let part = rest.trim_start_matches(|c: char| c.is_whitespace() || "년월일.~～∼-–/()’'".contains(c));
        let behind = &part[digits(part)..];
        let unit = behind.trim_start();
        let is_part = matches!(digits(part), 1 | 2)
            && (unit.is_empty()
                || unit.starts_with("분기")
                || unit.starts_with(|c| "월일.~～∼-–/)".contains(c)));
        if !is_part && !is_year(part) {
            return Some(rest);
        }
        rest = behind;
    }
}

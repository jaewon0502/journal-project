//! Read a PDF without Poppler, keeping table columns aligned.
//!
//! An editor compares article claims with this text, so a file is refused
//! whenever a part of it may be missing or wrong.

use crate::{Error, PageProblem, damage};
use hayro_interpret::font::{Glyph, GlyphId, GlyphRun, PositionedGlyph};
use hayro_interpret::hayro_cmap::{BfString, WritingMode};
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::{self, Dict};
use hayro_interpret::hayro_syntax::page::Page;
use hayro_interpret::kurbo::{Affine, BezPath, PathEl, Point, Rect, Shape, Vec2};
use hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache,
    InterpreterSettings, InterpreterWarning, Paint, SoftMask, interpret_page,
};
use std::iter::repeat_n;
use std::ops::Range;
use std::sync::{Arc, Mutex};
use unicode_width::UnicodeWidthStr;

/// Lines further apart than this many character sizes belong to separate blocks.
const BLOCK_GAP: f64 = 2.6;

/// Extract text with columns aligned and a form feed after each page.
pub fn layout_text(data: &[u8]) -> Result<String, Error> {
    let pdf = Pdf::new(data.to_vec()).map_err(|_| Error::Unreadable)?;
    if !damage::file_is_sound(data, &pdf) {
        return Err(Error::Unreadable);
    }
    let cache = InterpreterCache::new();
    let mut text = String::new();
    for (index, page) in pdf.pages().iter().enumerate() {
        let glyphs = read_page(&pdf, page, &cache).map_err(|problem| Error::Page(index + 1, problem))?;
        text += &arrange(glyphs);
        text.push('\u{c}');
    }
    Ok(text)
}

fn read_page<'a>(
    pdf: &'a Pdf,
    page: &Page<'a>,
    cache: &InterpreterCache<'a>,
) -> Result<Vec<Placed>, PageProblem> {
    if !damage::page_is_sound(pdf, page) {
        return Err(PageProblem::Incomplete);
    }
    let warning = Arc::new(Mutex::new(None));
    let sink = warning.clone();
    let settings = InterpreterSettings {
        warning_sink: Arc::new(move |found| *sink.lock().unwrap() = Some(found)),
        ..Default::default()
    };
    let page_area = Rect::new(0.0, 0.0, 1.0, 1.0);
    // /Rotate only turns the page for display. The reader follows the text direction instead.
    let mut context = Context::new(Affine::IDENTITY, page_area, cache, pdf.xref(), settings);
    let area = page.media_box();
    let area = Rect::new(area.x0, area.y0, area.x1, area.y1);
    let mut reader = PageReader { area, ..Default::default() };
    interpret_page(page, &mut context, &mut reader);
    if reader.outlines >= 100 && reader.outlines > reader.glyphs.len() {
        reader.problem.get_or_insert(PageProblem::Drawn);
    }
    match (*warning.lock().unwrap(), reader.problem) {
        (Some(InterpreterWarning::UnsupportedFont), _) => Err(PageProblem::Font),
        (Some(_), _) => Err(PageProblem::Incomplete),
        (None, Some(problem)) => Err(problem),
        (None, None) => Ok(reader.glyphs),
    }
}

/// A character with its place in the drawing order and its position in points:
/// `left` along the text direction of the page, `baseline` across it, both
/// growing in reading order.
struct Placed {
    order: usize,
    left: f64,
    right: f64,
    baseline: f64,
    size: f64,
    text: String,
}

impl Placed {
    fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }
}

/// Collects the characters of a page. Only text matters, so drawing is ignored.
#[derive(Default)]
struct PageReader {
    area: Rect,
    /// The direction of the first text, which the rest of the page has to share.
    direction: Option<Vec2>,
    glyphs: Vec<Placed>,
    /// The /ActualText of each open marked-content sequence, emptied once used.
    replacements: Vec<Option<String>>,
    problem: Option<PageProblem>,
    drew: bool,
    /// Drawn shapes that have the size and the curves of a character.
    outlines: usize,
}

impl PageReader {
    fn read_glyph<'a>(&mut self, glyph: &PositionedGlyph<'a>, props: &DrawProps<'a>, vertical: bool) {
        let place = props.transform * glyph.transform();
        let origin = place * Point::ZERO;
        let end = place * Point::new(advance(glyph), 0.0);
        let text = match self.replacements.iter_mut().flatten().next() {
            Some(replacement) if replacement.is_empty() => {
                // The first glyph of the sequence already carries the text of this one.
                if let (Some(first), Some(direction)) = (self.glyphs.last_mut(), self.direction) {
                    first.right = first.right.max(end.to_vec2().dot(direction));
                }
                return;
            }
            Some(replacement) => std::mem::take(replacement),
            None => match unicode(glyph, &props.paint) {
                Some(text) => text,
                None => {
                    self.problem.get_or_insert(PageProblem::Unmapped);
                    return;
                }
            },
        };
        let (along, up) =
            (place * Point::new(1000.0, 0.0) - origin, place * Point::new(0.0, 1000.0) - origin);
        let blank = text.trim().is_empty();
        if blank && self.direction.is_none() {
            return;
        }
        let shape = Rect::from_points(origin, end).union(Rect::from_points(origin, origin + up));
        if !blank && !shape.overlaps(self.area) {
            self.problem.get_or_insert(PageProblem::Outside);
        }
        let direction = *self.direction.get_or_insert(along.normalize());
        let down = -direction.turn_90();
        // Even a small slope moves the far end of a long row to another line.
        let straight = along.dot(direction) > 0.0 && along.dot(down).abs() < 0.002 * along.dot(direction);
        if !vertical && straight && up.dot(down) < 0.0 {
            let (left, right) = (origin.to_vec2().dot(direction), end.to_vec2().dot(direction));
            self.glyphs.push(Placed {
                order: self.glyphs.len(),
                left,
                right,
                baseline: origin.to_vec2().dot(down),
                size: -up.dot(down),
                text,
            });
        } else if !blank {
            self.problem.get_or_insert(PageProblem::Direction);
        }
    }
}

impl<'a> Device<'a> for PageReader {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        self.drew = true;
        for glyph in run.glyphs() {
            self.read_glyph(glyph, &props, run.writing_mode() == WritingMode::Vertical);
        }
    }

    fn begin_marked_content(&mut self, _: &[u8], properties: Option<&Dict<'_>>) {
        let text = properties.and_then(|found| found.get::<object::String>("ActualText"));
        let text = text.and_then(|text| text_string(text.as_bytes())).filter(|text| !text.is_empty());
        self.replacements.push(text.map(|text| text.replace(char::is_control, " ")));
    }

    fn end_marked_content(&mut self) {
        self.replacements.pop();
    }

    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'_>, mode: &DrawMode) {
        self.drew = true;
        let curves =
            path.elements().iter().filter(|part| matches!(part, PathEl::CurveTo(..) | PathEl::QuadTo(..)));
        if matches!(mode, DrawMode::Fill(_)) && curves.count() > 1 {
            let area = props.transform.transform_rect_bbox(path.bounding_box());
            self.outlines += usize::from((3.0..30.0).contains(&area.height()) && area.width() < 40.0);
        }
    }

    fn draw_image(&mut self, _: Image<'_, '_>, _: ImageDrawProps<'_>) {
        self.drew = true;
    }

    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'_>>, _: BlendMode, _: bool, _: bool) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

fn advance(glyph: &Glyph) -> f64 {
    match glyph {
        Glyph::Outline(glyph) => glyph.advance_width(),
        Glyph::Type3(glyph) => glyph.advance_width(),
    }
    .unwrap_or(500.0)
    .into()
}

/// Return the characters a glyph stands for, or `None` if it has no usable
/// Unicode value.
fn unicode<'a>(glyph: &Glyph<'a>, paint: &Paint<'a>) -> Option<String> {
    let text = match glyph.as_unicode()? {
        BfString::Char(c) => c.to_string(),
        BfString::String(text) => text,
    }
    .replace(char::is_control, "");
    let is_hidden = |c: char| {
        c.is_whitespace()
            || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}'..='\u{2064}' | '\u{feff}')
    };
    if !text.chars().all(is_hidden) {
        return (!text.contains(char::REPLACEMENT_CHARACTER)).then_some(text);
    }
    match (is_visible(glyph, paint), text.is_empty()) {
        (false, _) => Some(" ".to_owned()),
        // A symbol recorded as a space or a hidden character would vanish, so leave a mark in its place.
        (true, false) => Some(char::REPLACEMENT_CHARACTER.to_string()),
        (true, true) => None,
    }
}

fn is_visible<'a>(glyph: &Glyph<'a>, paint: &Paint<'a>) -> bool {
    match glyph {
        // Fonts without a space draw a box for it, which is no symbol.
        Glyph::Outline(glyph) => {
            glyph.glyph_id() != GlyphId::NOTDEF && glyph.outline().bounding_box().area() > 0.0
        }
        Glyph::Type3(glyph) => {
            let mut drawing = PageReader::default();
            glyph.interpret(&mut drawing, Affine::IDENTITY, Affine::IDENTITY, paint);
            drawing.drew
        }
    }
}

/// Decode a PDF text string, or `None` if a character has no known value.
pub(crate) fn text_string(bytes: &[u8]) -> Option<String> {
    if let Some(utf16) = bytes.strip_prefix(b"\xFE\xFF") {
        let units: Vec<_> = utf16
            .chunks(2)
            .map(|pair| Some(u16::from_be_bytes(pair.try_into().ok()?)))
            .collect::<Option<_>>()?;
        return String::from_utf16(&units).ok();
    }
    if let Some(utf8) = bytes.strip_prefix(b"\xEF\xBB\xBF") {
        return String::from_utf8(utf8.to_vec()).ok();
    }
    // The upper half of PDFDocEncoding differs from Latin-1, so only ASCII is taken as is.
    bytes.is_ascii().then(|| String::from_utf8_lossy(bytes).into_owned())
}

/// Lay the characters out as text lines, with columns at their page position.
fn arrange(glyphs: Vec<Placed>) -> String {
    let mut lines: Vec<Vec<Placed>> = Vec::new();
    for mut run in runs(glyphs) {
        let near = lines.iter().rev().take_while(|line| are_level(&line[0], &run[0], 0.35)).count();
        let near = &lines[lines.len() - near..];
        let mut repeated = count_repeated(near, &run);
        // Two labels may begin alike without being the same.
        if near.iter().any(|line| would_mix(line, &run, repeated)) {
            repeated = 0;
        }
        // Labels printed over each other stay apart, or their digits would mix.
        let joins = near.last().is_some_and(|line| !would_mix(line, &run, repeated));
        run.drain(..repeated);
        match lines.last_mut() {
            _ if run.is_empty() => {}
            Some(line) if joins => line.extend(run),
            _ => lines.push(run),
        }
    }
    join_broken_numbers(&mut lines);
    lines.retain(|line| !line.iter().all(Placed::is_blank));
    let grid = Grid::fit(&lines);
    let (mut text, mut above) = (String::new(), None);
    for line in lines {
        let size = line.iter().map(|glyph| glyph.size).fold(0.0, f64::max);
        let baseline = line[0].baseline;
        // Searches take a blank line for the end of a table.
        if above.is_some_and(|above| baseline - above > BLOCK_GAP * size) {
            text.push('\n');
        }
        above = Some(baseline);
        text += &grid.line(line);
    }
    text
}

/// Split the characters into runs drawn from left to right, sorted by baseline.
fn runs(mut glyphs: Vec<Placed>) -> Vec<Vec<Placed>> {
    glyphs.sort_by(|a, b| a.baseline.total_cmp(&b.baseline));
    for i in 1..glyphs.len() {
        if are_level(&glyphs[i - 1], &glyphs[i], 0.002) {
            glyphs[i].baseline = glyphs[i - 1].baseline;
        }
    }
    glyphs.sort_by(|a, b| a.baseline.total_cmp(&b.baseline).then(a.order.cmp(&b.order)));
    let mut runs: Vec<Vec<Placed>> = Vec::new();
    for glyph in glyphs {
        let continues = |last: &Placed| last.baseline == glyph.baseline && last.left <= glyph.left;
        match runs.last_mut() {
            Some(run) if run.last().is_some_and(|last| is_copy(last, &glyph)) => {}
            Some(run) if run.last().is_some_and(continues) => run.push(glyph),
            _ => runs.push(vec![glyph]),
        }
    }
    runs
}

/// Count the characters at the start of a run that only repeat earlier ones. A
/// bold word is drawn twice, and the text after it may continue the second copy.
fn count_repeated(lines: &[Vec<Placed>], run: &[Placed]) -> usize {
    let is_known =
        |glyph: &&Placed| glyph.is_blank() || lines.iter().flatten().any(|other| is_copy(other, glyph));
    let count = run.iter().take_while(is_known).count();
    if run[..count].iter().all(Placed::is_blank) { 0 } else { count }
}

/// Whether a run, without its repeated start, covers other characters of a line.
fn would_mix(line: &[Placed], run: &[Placed], repeated: usize) -> bool {
    let (repeats, rest) = run.split_at(repeated);
    line.iter()
        .filter(|other| !repeats.iter().any(|glyph| is_copy(other, glyph)))
        .any(|other| rest.iter().any(|glyph| overlap(other, glyph)))
}

/// Whether a character is drawn again a hair apart, to look bold.
fn is_copy(first: &Placed, second: &Placed) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 0.1 * second.size;
    first.text == second.text
        && near(first.left, second.left)
        && near(first.baseline, second.baseline)
        && near(first.size, second.size)
}

/// Whether two baselines are closer than a share of the character size.
fn are_level(upper: &Placed, lower: &Placed, share: f64) -> bool {
    lower.baseline - upper.baseline < share * upper.size.max(lower.size)
}

fn overlap(a: &Placed, b: &Placed) -> bool {
    let limit = 0.15 * a.size.min(b.size);
    !a.is_blank() && !b.is_blank() && a.right - b.left > limit && b.right - a.left > limit
}

/// Whether two digits belong to different numbers, such as a value and its footnote mark.
fn is_raised_digit(first: &Placed, second: &Placed) -> bool {
    let (upper, lower) = if first.baseline < second.baseline { (first, second) } else { (second, first) };
    first.text.ends_with(|c: char| c.is_ascii_digit())
        && second.text.starts_with(|c: char| c.is_ascii_digit())
        && !are_level(upper, lower, 0.1)
}

/// Characters of a line without a gap between them.
struct Word {
    glyphs: Range<usize>,
    text: String,
    left: f64,
    right: f64,
}

fn words(line: &[Placed]) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    for (i, glyph) in line.iter().enumerate().filter(|(_, glyph)| !glyph.is_blank()) {
        match words.last_mut() {
            Some(word) if word.glyphs.end == i && glyph.left - word.right < 0.12 * glyph.size => {
                word.glyphs.end += 1;
                word.text += &glyph.text;
                word.right = glyph.right;
            }
            _ => words.push(Word {
                glyphs: i..i + 1,
                text: glyph.text.clone(),
                left: glyph.left,
                right: glyph.right,
            }),
        }
    }
    words
}

/// Join a number that its table cell broke in two, such as 12,03 over 6. The
/// rest of the row often runs between the two parts.
fn join_broken_numbers(lines: &mut [Vec<Placed>]) {
    for line in lines.iter_mut() {
        line.sort_by(|a, b| a.left.total_cmp(&b.left));
    }
    for upper in 0..lines.len() {
        for lower in upper + 1..lines.len().min(upper + 3) {
            while let Some((start, end)) = find_broken_number(&lines[upper], &lines[lower]) {
                lines[lower].drain(end.glyphs);
                lines[upper][start.glyphs.end - 1].text += &end.text;
                let is_free = |row: &[Placed]| {
                    row.iter().all(|other| other.right <= start.left || other.left >= start.right)
                };
                if lower == upper + 2 && is_free(&lines[upper + 1]) {
                    let number: Vec<_> = lines[upper].drain(start.glyphs).collect();
                    lines[upper + 1].extend(number);
                    lines[upper + 1].sort_by(|a, b| a.left.total_cmp(&b.left));
                }
            }
        }
    }
}

fn find_broken_number(upper: &[Placed], lower: &[Placed]) -> Option<(Word, Word)> {
    let ends = words(lower);
    let are_ends = ends.iter().all(|end| end.text.len() < 3 && end.text.bytes().all(|b| b.is_ascii_digit()));
    if !are_ends || !are_level(upper.first()?, lower.first()?, 2.0) {
        return None;
    }
    words(upper).into_iter().find_map(|start| {
        let (whole, group) = start.text.rsplit_once(',')?;
        let is_number = whole.ends_with(|c: char| c.is_ascii_digit())
            && !group.is_empty()
            && group.bytes().all(|b| b.is_ascii_digit());
        let fits = |end: &&Word| {
            group.len() + end.text.len() == 3 && end.left < start.right && end.right > start.left
        };
        let end = ends.iter().position(|end| is_number && fits(&end))?;
        Some((start, words(lower).swap_remove(end)))
    })
}

/// Maps page positions to text columns.
struct Grid {
    left: f64,
    column: f64,
}

impl Grid {
    /// Use the average character width of the page as the column width.
    fn fit(lines: &[Vec<Placed>]) -> Self {
        let (mut left, mut width, mut columns) = (f64::MAX, 0.0, 0);
        for glyph in lines.iter().flatten().filter(|glyph| !glyph.is_blank()) {
            left = left.min(glyph.left);
            width += glyph.right - glyph.left;
            columns += glyph.text.width().max(1);
        }
        Self { left, column: width / columns.max(1) as f64 }
    }

    fn line(&self, mut glyphs: Vec<Placed>) -> String {
        glyphs.sort_by(|a, b| a.left.total_cmp(&b.left));
        let (mut line, mut last, mut after_blank) = (String::new(), None::<Placed>, false);
        for glyph in glyphs {
            if glyph.is_blank() {
                after_blank = true;
                continue;
            }
            // A stray glyph far off the page would need endless padding.
            let column = ((glyph.left - self.left) / self.column).round().min(1000.0) as usize;
            let is_raised = last.as_ref().is_some_and(|last| is_raised_digit(last, &glyph));
            let padding = match last.map(|last| (glyph.left - last.right) / glyph.size) {
                None => column,
                Some(gap) if gap < 0.12 => usize::from(is_raised || after_blank && gap > -0.1),
                Some(gap) if gap < 0.9 => 1,
                Some(_) => column.saturating_sub(line.width()).max(2),
            };
            line.extend(repeat_n(' ', padding));
            line += &glyph.text;
            last = Some(glyph);
            after_blank = false;
        }
        if !line.is_empty() {
            line.push('\n');
        }
        line
    }
}

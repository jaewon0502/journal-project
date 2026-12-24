//! Keep raised digits apart from the figures they touch in the text of Poppler.
//!
//! Its text puts a note number right behind its figure, so 7 with note 3 would
//! read as 73. The word boxes of the same page show which digits are raised.
//! `tools/prepare_pdf_source.py` follows the same rules.

use std::iter::zip;

/// A word of the box output, with its place on the page growing right and down.
struct Word {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    text: String,
}

/// The words of a printed line, and their texts without and with small digits.
struct Line {
    words: Vec<Word>,
    plain: Vec<Vec<char>>,
    small: Vec<Vec<char>>,
}

/// Mark the raised digits of all pages, given the output of `pdftotext -layout` and, if it
/// could be made, of `-bbox-layout`. Return the text and what the editor has to check.
pub fn mark_pages(text: String, boxes: Option<String>) -> (String, Vec<String>) {
    let pages: Vec<_> = text.strip_suffix('\u{c}').unwrap_or(&text).split('\u{c}').collect();
    let boxes = boxes.unwrap_or_default();
    let boxes: Vec<_> = boxes.split("<page ").skip(1).collect();
    if boxes.len() != pages.len() {
        let note = "숫자에 각주 번호가 섞였는지 확인하지 못했습니다. 원본 PDF와 대조하세요.";
        return (text, vec![note.to_owned()]);
    }
    let (mut marked, mut notes) = (String::new(), Vec::new());
    for (i, (page, boxes)) in zip(pages, boxes).enumerate() {
        let (page, unsure) = mark_figures(page, boxes);
        marked += &page;
        marked.push('\u{c}');
        let mut figures: Vec<String> = Vec::new();
        for figure in unsure.iter().map(|figure| format!("‘{figure}’")) {
            if !figures.contains(&figure) {
                figures.push(figure);
            }
        }
        if !figures.is_empty() {
            let (number, figures) = (i + 1, figures.join(", "));
            notes.push(format!(
                "{number}쪽 {figures}에는 각주 번호가 섞였을 수 있습니다. 원본 PDF와 대조하세요."
            ));
        }
    }
    (marked, notes)
}

/// Write raised digits that touch a figure as ¹²³ in the text of a page. Return the text and
/// the figures that may hold a note number.
fn mark_figures(page: &str, boxes: &str) -> (String, Vec<String>) {
    let lines: Vec<_> = boxes.split("<line ").skip(1).map(read_line).collect();
    let rows: Vec<Vec<char>> = page.split('\n').map(|row| row.chars().collect()).collect();
    let (mut marked, mut unsure) = (rows.clone(), parted_marks(&lines, page));
    for line in lines.iter().filter(|line| line.plain != line.small) {
        let Line { words, plain, small } = line;
        let mut printed = Vec::new();
        for other in &lines {
            let marks = other.join(&other.small);
            for place in line.places(&other.join(&other.plain)) {
                printed.push(zip(place, small).all(|(at, word)| marks[at..].starts_with(word)));
            }
        }
        let mut found = Vec::new();
        for (number, row) in rows.iter().enumerate() {
            found.extend(line.places(row).into_iter().map(|place| (number, place)));
        }
        if found.len() == printed.len() && printed.iter().all(|same| *same) {
            for (number, place) in found {
                for (at, word) in zip(place, small) {
                    marked[number][at..at + word.len()].copy_from_slice(word);
                }
            }
            continue;
        }
        for i in (0..words.len()).filter(|&i| plain[i] != small[i]) {
            let before = i.checked_sub(1).map(|i| &words[i]).filter(|before| touch(before, &words[i]));
            let after = words.get(i + 1).filter(|after| touch(&words[i], after));
            let near = [before, Some(&words[i]), after].into_iter().flatten().map(|word| word.text.as_str());
            unsure.push(near.collect());
        }
    }
    let marked: Vec<String> = marked.iter().map(|row| row.iter().collect()).collect();
    (marked.join("\n"), unsure)
}

/// Raised digits that touch a figure on the paper but stand in another line of the boxes, as
/// the page joins them.
fn parted_marks(lines: &[Line], page: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let kept =
            zip(&line.words, zip(&line.plain, &line.small)).filter(|(_, (plain, small))| plain == small);
        for mark in kept.map(|(mark, _)| mark).filter(|mark| is_mark(&mark.text)) {
            let others =
                lines.iter().enumerate().filter(|(j, _)| *j != i).flat_map(|(_, other)| &other.words);
            for figure in others.filter(|figure| figure.top < mark.bottom && is_raised(mark, figure)) {
                if ends_figure(&figure.text) && touch(figure, mark) {
                    found.push(figure.text.clone() + &mark.text);
                } else if starts_digit(&figure.text) && ends_digit(&mark.text) && touch(mark, figure) {
                    found.push(mark.text.clone() + &figure.text);
                }
            }
        }
    }
    found.retain(|figure| {
        let mut places = page.match_indices(figure);
        places.any(|(at, _)| !ends_digit(&page[..at]) && !starts_digit(&page[at + figure.len()..]))
    });
    found.sort();
    found.dedup();
    found
}

fn read_line(boxes: &str) -> Line {
    let words: Vec<_> = boxes.split("<word ").skip(1).filter_map(read_word).collect();
    let plain = words.iter().map(|word| word.text.chars().collect()).collect();
    let small = small_marks(&words).iter().map(|text| text.chars().collect()).collect();
    Line { words, plain, small }
}

/// Read `xMin="1.5" yMin="2" xMax="3" yMax="4">text</word>`.
fn read_word(source: &str) -> Option<Word> {
    let (place, rest) = source.split_once('>')?;
    let mut sides = place.split('"').skip(1).step_by(2).map_while(|side| side.parse().ok());
    let (left, top, right, bottom) = (sides.next()?, sides.next()?, sides.next()?, sides.next()?);
    let text = rest.split_once("</word>")?.0;
    let text = text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"");
    Some(Word { left, top, right, bottom, text: text.replace("&apos;", "'").replace("&amp;", "&") })
}

/// The texts of a line, with raised digits that touch a figure as ¹²³.
fn small_marks(words: &[Word]) -> Vec<String> {
    // The run is what stands before a word without a gap: 5 and 만 may differ in size.
    let (mut texts, mut figure, mut run) = (Vec::new(), None, String::new());
    for (i, word) in words.iter().enumerate() {
        let close = i > 0 && touch(&words[i - 1], word);
        let after = close && ends_figure(&run) && figure.is_some_and(|figure| is_raised(word, figure));
        let before = words.get(i + 1).is_some_and(|next| {
            ends_digit(&word.text) && starts_digit(&next.text) && touch(word, next) && is_raised(word, next)
        });
        let raised = (after || before) && is_mark(&word.text);
        texts.push(if raised { word.text.chars().map(small).collect() } else { word.text.clone() });
        if !raised || figure.is_none() {
            if !close {
                run.clear();
            }
            run += &word.text;
            figure = Some(word);
        }
    }
    texts
}

fn ends_digit(text: &str) -> bool {
    text.ends_with(|c: char| c.is_ascii_digit())
}

/// 5만 is a figure too: with note 3 it would read as 5만3.
fn ends_figure(text: &str) -> bool {
    ends_digit(text.trim_end_matches(['십', '백', '천', '만', '억', '조']))
}

fn starts_digit(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_digit())
}

fn is_mark(text: &str) -> bool {
    text.contains(|c: char| c.is_ascii_digit())
        && text.chars().all(|c| c.is_ascii_digit() || "+-−=(),".contains(c))
}

/// The small form of a digit or a sign, as in text from a Hangul document.
fn small(c: char) -> char {
    zip("0123456789+-−=()".chars(), "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁻⁼⁽⁾".chars())
        .find(|(from, _)| *from == c)
        .map_or(c, |(_, to)| to)
}

/// Whether a word is printed smaller and higher than the figure beside it.
///
/// A box ends at the descent of its font. A smaller word on the same baseline therefore ends
/// higher too, by up to 0.35 of the difference in height.
fn is_raised(mark: &Word, figure: &Word) -> bool {
    let height = figure.bottom - figure.top;
    let share = (mark.bottom - mark.top) / height;
    share > 0.45 && share < 0.9 && figure.bottom - mark.bottom > (0.35 * (1.0 - share) + 0.02) * height
}

/// The space between two words in a line, as a share of their height.
fn gap(left: &Word, right: &Word) -> f64 {
    (right.left - left.right) / (left.bottom - left.top).max(right.bottom - right.top).max(0.01)
}

fn touch(left: &Word, right: &Word) -> bool {
    gap(left, right).abs() < 0.15
}

impl Line {
    /// Whether the line has a space before a word.
    fn parted(&self, i: usize) -> bool {
        i > 0 && gap(&self.words[i - 1], &self.words[i]) >= 0.15
    }

    /// The line with the given texts of its words, and a space only where there is one.
    fn join(&self, texts: &[Vec<char>]) -> Vec<char> {
        let mut line = Vec::new();
        for (i, text) in texts.iter().enumerate() {
            line.extend(self.parted(i).then_some(' '));
            line.extend(text);
        }
        line
    }

    /// Where the words of this line follow each other in a text: the start of each word, for
    /// places that overlap too.
    ///
    /// Poppler puts at most one space between words that touch. The cells 7 and 2 are not the
    /// figure 72.
    fn places(&self, text: &[char]) -> Vec<Vec<usize>> {
        let mut found = Vec::new();
        for start in 0..text.len() {
            let (mut at, mut place) = (start, Vec::new());
            for (i, word) in self.plain.iter().enumerate() {
                let spaces = text[at..].iter().take_while(|c| **c == ' ').count();
                let fits = if self.parted(i) { spaces > 0 } else { spaces <= usize::from(i > 0) };
                if !fits || !text[at + spaces..].starts_with(word) {
                    break;
                }
                place.push(at + spaces);
                at += spaces + word.len();
            }
            let alone = start == 0 || text[start - 1].is_whitespace();
            if alone && place.len() == self.plain.len() && text.get(at).is_none_or(|c| c.is_whitespace()) {
                found.push(place);
            }
        }
        found
    }
}

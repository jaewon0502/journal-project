//! The figures of one excerpt, with the units of its headings and the names beside them.

use super::beside::{self, Base, Side};
use super::dates::{self, Date, Span};
use super::lists::List;
use super::parse::{Amount, Figure, Label, Reading, fold, lines, number_at, read, within};
use super::statistics::{self, Statistic};
use super::units::Unit;
use journal_source::finder::TableRows;
use journal_source::js::{after, trim};
use journal_source::names;
use journal_source::re;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::ops::Range;
use std::rc::Rc;
use std::sync::OnceLock;

pub(super) struct Source {
    pub text: String,
    pub figures: Vec<Figure>,
    /// Where each figure stands, and the names beside it.
    pub places: Vec<Place>,
    pub dates: Vec<Date>,
    pub spans: Vec<Span>,
    /// What can be counted, once a figure asks.
    pub lists: OnceLock<Vec<List>>,
    /// A second reading of two lines. It can hold a value, and it is no base for arithmetic.
    pub again: bool,
}

/// The place of a figure and its names: the words since the last amount, or the row and the
/// column of a table. Years, months and age groups are names too.
#[derive(Clone, Debug, Default)]
pub(super) struct Place {
    pub names: Vec<String>,
    /// How many of the last names are its own. The others come from an earlier amount.
    pub own: usize,
    pub line: usize,
    pub column: usize,
    /// The header of its table.
    pub table: Option<usize>,
    /// 60명이 선정됐다: the word after it.
    pub after: Option<String>,
    /// 이 가운데 20명 is a part of the amounts before it.
    pub part: bool,
    /// Whether it is a figure of a study that measures no amount.
    pub statistic: Statistic,
    /// What a change is measured against, and whether money was made or lost.
    pub base: Option<Base>,
    pub side: Option<Side>,
    /// 계 in a row that lacks the cells of its labels.
    pub unnamed_total: bool,
}

/// How many excerpts, and how many bytes of them, stay read.
const KEPT: usize = 16;
const KEPT_BYTES: usize = 1 << 20;

/// Read every excerpt. The sentences of an article share their sources, and nearly all of the time
/// goes into reading them, so the last ones are kept.
pub(super) fn read_all(excerpts: &[String]) -> Vec<Rc<Source>> {
    type Kept = VecDeque<(String, Vec<Rc<Source>>)>;
    thread_local!(static LAST: RefCell<Kept> = const { RefCell::new(VecDeque::new()) });
    let mut last = LAST.take();
    let mut sources = vec![];
    for excerpt in excerpts.iter().filter(|excerpt| !excerpt.trim().is_empty()) {
        let known = last.iter().position(|(text, _)| text == excerpt).and_then(|at| last.remove(at));
        let known = known.unwrap_or_else(|| (excerpt.clone(), read_one(excerpt)));
        sources.extend(known.1.iter().cloned());
        last.push_front(known);
        let bytes = |last: &Kept| last.iter().map(|(text, _)| text.len()).sum::<usize>();
        while last.len() > KEPT || last.len() > 1 && bytes(&last) > KEPT_BYTES {
            last.pop_back();
        }
    }
    LAST.set(last);
    sources
}

/// A number that a line break cuts, 1,⏎234명, is read whole, and its lines are read again as they
/// stand.
fn read_one(excerpt: &str) -> Vec<Rc<Source>> {
    let cut = re!(r"\d,(?:\n(?=\d{3}(?!\d))|\d\n(?=\d{2}(?!\d))|\d{2}\n(?=\d(?!\d)))");
    let mut sources = vec![];
    let text = fold(excerpt);
    let breaks: Vec<usize> = cut.match_all(&text).iter().map(|found| found.end() - 1).collect();
    let mut whole = String::with_capacity(text.len());
    let (mut from, mut again) = (0, String::new());
    for at in breaks {
        whole.push_str(&text[from..at]);
        from = at + 1;
        let start = text[..at].rfind('\n').map_or(0, |n| n + 1);
        let end = text[from..].find('\n').map_or(text.len(), |n| from + n);
        again.push_str(&text[start..end]);
        again.push('\n');
    }
    whole.push_str(&text[from..]);
    sources.push(Rc::new(Source::read(whole, false)));
    if !again.is_empty() {
        sources.push(Rc::new(Source::read(again, true)));
    }
    sources
}

impl Source {
    fn read(text: String, again: bool) -> Self {
        let mut figures = read(&text);
        apply_headings(&text, &mut figures);
        let dates = dates::all(&text, &figures);
        let spans = dates::spans(&text, &figures);
        share_unit_in_brackets(&text, &mut figures);
        // 5명 of an article can be one side of 5-4.
        for figure in &mut figures {
            if let [Reading::Score(goals)] = figure.readings[..] {
                figure.readings.extend(goals.map(|goal| Reading::Amount(Amount::whole(goal))));
            }
        }
        let mut places = places(&text, &figures);
        statistics::mark(&text, &mut figures, &mut places);
        for (figure, place) in figures.iter_mut().zip(&places) {
            let unit = place.names.last().and_then(|name| Unit::named(name));
            if let ([Reading::Amount(amount)], Some(unit)) = (&mut figure.readings[..], unit)
                && amount.unit == Unit::Bare
                && amount.value.fract() == 0.0
            {
                amount.unit = unit;
            }
            choose_unit(figure, place);
        }
        Self { text, figures, places, dates, spans, lists: OnceLock::new(), again }
    }
    pub fn readings(&self) -> impl Iterator<Item = &Reading> {
        self.figures.iter().flat_map(|figure| &figure.readings)
    }
    pub fn labels(&self) -> impl Iterator<Item = &Label> {
        self.readings().filter_map(|reading| match reading {
            Reading::Label(label) => Some(label),
            _ => None,
        })
    }
}

/// Give numbers without a unit the unit of their row, 이용률(%), or of the heading above
/// them, (단위: 천 명). A heading with several units leaves several readings, because nothing
/// says which row or column has which unit. Only units in the cells of a header go by column.
fn apply_headings(text: &str, figures: &mut [Figure]) {
    let (mut heading, mut by_column): (Vec<Amount>, bool) = (vec![], false);
    for line in lines(text) {
        let own = printed_units(&text[line.clone()]);
        let numbers: Vec<usize> =
            within(figures, &line).filter(|i| figures[*i].bare() && figures[*i].date().is_none()).collect();
        let declared = text[line].contains("단위");
        if !own.is_empty() && (numbers.is_empty() || declared) {
            heading.clone_from(&own);
            by_column = !declared;
        }
        let (units, paired) = if own.is_empty() { (&heading, by_column) } else { (&own, true) };
        for (place, number) in numbers.iter().enumerate().filter(|_| !units.is_empty()) {
            let one = paired && units.len() == numbers.len();
            let fitting = if one { &units[place..=place] } else { &units[..] };
            let Some(bare) = figures[*number].amounts().find(|amount| amount.unit == Unit::Bare).cloned()
            else {
                continue;
            };
            figures[*number].readings = fitting
                .iter()
                .map(|unit| {
                    Reading::Amount(Amount {
                        value: bare.value * unit.value,
                        step: bare.step * unit.value,
                        size: unit.value,
                        unit: unit.unit,
                        text: format!("{}{}", bare.text, unit.text),
                        ..bare.clone()
                    })
                })
                .collect();
        }
    }
}

/// Of the units of a heading, 고용률 takes the percent, and 28,416 cannot be one.
fn choose_unit(figure: &mut Figure, place: &Place) {
    let share = |reading: &Reading| match reading {
        Reading::Amount(amount) => matches!(amount.unit, Unit::Percent | Unit::Point),
        _ => false,
    };
    let shares = figure.readings.iter().filter(|reading| share(reading)).count();
    if shares == 0 || shares == figure.readings.len() || figure.amounts().count() < 2 {
        return;
    }
    let own = &place.names[place.names.len() - place.own..];
    let large = figure.amounts().any(|amount| (amount.value / amount.size).abs() >= 1000.0);
    if large {
        figure.readings.retain(|reading| !share(reading));
    } else if own.iter().any(|name| re!(r"(?:률|율|비중|구성비)$").test(name)) {
        figure.readings.retain(share);
    }
}

/// 900백만원(본예산 700 / 추경 200) prints the unit of its parts once.
fn share_unit_in_brackets(text: &str, figures: &mut [Figure]) {
    for i in 1..figures.len() {
        let (earlier, rest) = figures.split_at_mut(i);
        let Some(bare) = rest[0].amounts().find(|_| rest[0].readings.len() == 1).cloned() else { continue };
        let part = |whole: &&Figure| {
            let gap = &text[whole.range.end..rest[0].range.start];
            gap.starts_with('(') && !gap.contains([')', '\n'])
        };
        let whole = earlier.iter().rev().take(8).find(part).and_then(|whole| whole.amounts().next());
        let Some(whole) = whole.filter(|whole| whole.unit != Unit::Bare && bare.unit == Unit::Bare) else {
            continue;
        };
        let size = whole.size * number_at(&whole.text, 0).map_or(1.0, |number| number.scale);
        if bare.value * size <= whole.value {
            let unit = whole.text.trim_start_matches(|c: char| c.is_ascii_digit() || ".,".contains(c));
            let (value, step, text) = (bare.value * size, bare.step * size, format!("{}{unit}", bare.text));
            rest[0].readings.push(Reading::Amount(Amount {
                value,
                step,
                size,
                unit: whole.unit,
                text,
                ..bare
            }));
        }
    }
}

/// The units that a line prints in brackets after a word, each as the amount of one.
fn printed_units(line: &str) -> Vec<Amount> {
    let declared = re!(r"단위\s?:?\s?([^()\[\]\n]{1,24})").match_all(line);
    // 신뢰구간(95%) names its level and no unit of the numbers behind it.
    let bracketed =
        re!(r"[가-힣A-Za-z](?<!신뢰\s?구간|[Ii]nterval|CI)\s?[(\[]([^()\[\]\n]{1,10})[)\]]").match_all(line);
    let words = declared.iter().chain(&bracketed).filter_map(|found| found.get(1));
    words.flat_map(|words| words.split([',', '·'])).filter_map(|word| unit_of(trim(word))).collect()
}

fn unit_of(word: &str) -> Option<Amount> {
    let counted = word.starts_with(|c: char| c.is_ascii_digit());
    let one = if counted { word.to_owned() } else { format!("1{word}") };
    let figures = read(&one);
    let [figure] = &figures[..] else { return None };
    let amount = figure.amounts().find(|amount| amount.unit != Unit::Bare)?;
    // 사망률(0.5%) and 40 patients (0.5%) print a share. Only (1,000명) is also a unit.
    if counted && matches!(amount.unit, Unit::Percent | Unit::Point) {
        return None;
    }
    (figure.range == (0..one.len())).then(|| Amount { text: word.to_owned(), ..amount.clone() })
}

/// The most names of one figure. A text without figures can be long.
const MOST_NAMES: usize = 40;

/// Where each figure stands, with the names beside it.
pub(super) fn places(text: &str, figures: &[Figure]) -> Vec<Place> {
    let mut places = vec![Place::default(); figures.len()];
    let mut header: Option<Header> = None;
    let merged = merged_rows(text);
    for (number, line) in lines(text).enumerate() {
        let amounts: Vec<usize> = within(figures, &line).filter(|i| counts(&figures[*i])).collect();
        for (column, amount) in amounts.iter().enumerate() {
            (places[*amount].line, places[*amount].column) = (number, column);
        }
        let Some(first) = amounts.first() else {
            // Between the names of the columns and a row stand the labels, 가람 alone, and marks for a gap.
            let inside = merged
                .as_ref()
                .is_some_and(|(rows, _)| rows.is_below_heading(number) || text[line.clone()].trim() == "[…]");
            if !line.is_empty() && !inside {
                header = Some(Header { number, line, ruled: None, spaced: None });
            }
            continue;
        };
        let ruled = text[line.clone()].contains(['|', '\t']);
        let gaps =
            amounts.windows(2).map(|pair| &text[figures[pair[0]].range.end..figures[pair[1]].range.start]);
        if !ruled && (amounts.len() < 2 || !gaps.into_iter().all(|gap| gap.trim().is_empty())) {
            in_prose(text, figures, &line, &amounts, &mut places);
            continue;
        }
        let mut row = words(text, line.start..figures[*first].range.start, figures, false);
        let (mut cell, mut from) = (0, line.start);
        if let Some((merged, lines)) = &merged {
            let label = |(column, label): (usize, &usize)| {
                let line = &lines[*label];
                let cell = merged.cell(*label, &text[line.clone()], column)?;
                Some(words(text, line.start + cell.start..line.start + cell.end, figures, false))
            };
            let labels = merged.labels(number).iter().enumerate().filter_map(label).flatten();
            row = labels.chain(row).collect();
            if let Some(header) = header.as_ref().filter(|_| merged.missing(number) > 0) {
                let count = |line: &Range<usize>| ruled_cells(text, line.clone()).len();
                cell = count(&header.line).saturating_sub(count(&line));
            }
        }
        for (column, amount) in amounts.iter().enumerate() {
            let to = figures[*amount].range.start;
            cell += text[from..to].matches(['|', '\t']).count();
            from = to;
            let place = &mut places[*amount];
            place.names.clone_from(&row);
            if let Some(header) = &mut header {
                place.table = Some(header.number);
                let cells = header.cells(text, figures, ruled);
                let column =
                    if ruled { Some(cell) } else { (cells.len() + column).checked_sub(amounts.len()) };
                place.names.extend(column.and_then(|n| cells.get(n)).into_iter().flatten().cloned());
            }
            place.own = place.names.len();
            place.unnamed_total = merged.as_ref().is_some_and(|(rows, _)| rows.is_unnamed_total(number));
        }
    }
    beside::mark(text, figures, &mut places);
    places
}

/// The lines of an excerpt and the rows of its tables, if one stands or can stand under a merged cell.
fn merged_rows(text: &str) -> Option<(TableRows, Vec<Range<usize>>)> {
    if !text.contains(['|', '\t']) {
        return None;
    }
    let rows = TableRows::read(lines(text).map(|line| (&text[line], true)));
    rows.has_merged().then(|| (rows, lines(text).collect()))
}

/// The line above a table with the names in its cells.
struct Header {
    number: usize,
    line: Range<usize>,
    ruled: Option<Vec<Vec<String>>>,
    spaced: Option<Vec<Vec<String>>>,
}

impl Header {
    fn cells(&mut self, text: &str, figures: &[Figure], ruled: bool) -> &[Vec<String>] {
        let line = &self.line;
        let names = |cells: Vec<Range<usize>>| {
            cells.into_iter().map(|cell| words(text, cell, figures, false)).collect()
        };
        if ruled {
            self.ruled.get_or_insert_with(|| names(ruled_cells(text, line.clone())))
        } else {
            self.spaced.get_or_insert_with(|| names(spaced_cells(text, line.clone())))
        }
    }
}

/// Whether a figure is an amount and no name of a group or a time.
pub(super) fn counts(figure: &Figure) -> bool {
    matches!(figure.readings[..], [Reading::Amount(_), ..])
        && !figure.readings.iter().any(|r| matches!(r, Reading::Label(_)))
}

/// The words between two amounts belong to the second. A later item leaves out what it shares
/// with the first: 신청은 해솔읍 63명, 누리읍 41명.
/// A word that says how an item changed or since when, and names none.
fn tells_a_change(name: &str) -> bool {
    re!(r"^(?:(?:상승|하락|증가|감소)(?:하고|하며|했고|했으나|했으며|하였고|하였으나|하였으며)?|(?:전년|전월|전기|전분기|전주)(?:동월|동기)?\s?대비)$")
        .test(name)
}

fn in_prose(text: &str, figures: &[Figure], line: &Range<usize>, amounts: &[usize], places: &mut [Place]) {
    let (mut from, mut longest) = (line.start, vec![]);
    for (nth, amount) in amounts.iter().enumerate() {
        let to = figures[*amount].range.start;
        if let Some(end) = re!(r"[다요][.!?]\s|[;。]").match_all(&text[from..to]).last() {
            (from, longest) = (from + end.end(), vec![]);
        }
        let gap = &text[from..to];
        // 25개 자치구 중 12곳: the words before 중 name the whole.
        let part =
            re!(r"(?:^|[)\s])(?:중|가운데)(?:에서|에는|에|엔)?\s").match_all(gap).last().map(|c| c.end());
        let part = part.filter(|_| nth > 0 || re!(r"^\s?이\s?(?:중|가운데)").test(gap));
        let mut own = words(text, from + part.unwrap_or(0)..to, figures, false);
        // 응답자의 35% is a share of them and says nothing about who they are.
        let share = figures[*amount].amounts().any(|amount| amount.unit == Unit::Percent);
        if share && re!(r"(?:자|전체)의\s?(?:약\s?)?$").test(gap) {
            own.pop();
        }
        // 2025년 이용률은 전년 57%에서: 전년 replaces the year.
        let earlier = re!(
            r"(?:전년|지난해|작년|전월|전분기)(?:도|\s?동기|\s?같은\s[가-힣]+)?(?!\s?[가-힣]*\s?(?:대비|보다|비해|비교|부터|이후|에\s이어))[^.!?]*$"
        );
        let replaced = earlier.test(gap);
        let gap = gap.trim_start();
        // 전월대비 0.1% 상승, 전년동월대비 2.1% 상승: the second rate is about the same item.
        let second_rate =
            share && part.is_none() && !own.is_empty() && own.iter().all(|name| tells_a_change(name));
        if second_rate {
            // 상승 belongs to the rate before it, and 상승률 in a sentence is no name of this one.
            own.retain(|name| name.ends_with("대비"));
        }
        // 300명(전년 대비 20명) is about the first amount. 300명 중 20명 and 5%인 20명 are a part of it.
        let shared = if second_rate || gap.starts_with('(') && !gap.contains(')') {
            longest.len()
        } else if part.is_some() || re!(r"^인(?![가-힣])").test(gap) {
            0
        } else {
            longest.len().saturating_sub(own.len())
        };
        let one = |i: usize| figures[i].amounts().any(|amount| amount.value == 1.0 && amount.unit.counts());
        let last = nth.checked_sub(1).map(|n| amounts[n]);
        let rate = last.filter(|last| gap.is_empty() && one(*last)).map(|last| places[last].own);
        let place = &mut places[*amount];
        (place.own, place.part) = (own.len(), part.is_some());
        // 교육비 1인 15만 원: the name belongs to both amounts.
        if let Some(one) = rate {
            place.own = one;
        }
        place.names = longest[..shared].iter().chain(&own).cloned().collect();
        if replaced {
            let year = |name: &String| re!(r"^\d{4}년$").test(name);
            place.own -= place.names[shared..].iter().filter(|name| year(name)).count();
            place.names.retain(|name| !year(name));
        }
        if !second_rate && shared + own.len() >= longest.len() {
            longest = longest[..shared].iter().chain(&own).cloned().collect();
        }
        from = figures[*amount].range.end;
        let next = amounts.get(nth + 1).map_or(line.end, |next| figures[*next].range.start);
        if let Some((name, end)) = name_after(&text[from..next]) {
            places[*amount].after = Some(name.to_owned());
            from += end;
        }
        // 63명(해솔읍)
        if let Some(bracket) = re!(r"^\s?\(([^()\d]+)\)").exec(after(&text[..next], from, 60)) {
            let start = from + bracket.end() - bracket.get(1).map_or(0, str::len) - 1;
            let names = words(text, start..from + bracket.end(), figures, false);
            places[*amount].own += names.len();
            places[*amount].names.extend(names);
            from += bracket.end();
        }
    }
}

pub(super) fn ruled_cells(text: &str, line: Range<usize>) -> Vec<Range<usize>> {
    let cells = text[line.clone()].split(['|', '\t']).scan(line.start, |at, cell| {
        let start = *at;
        *at += cell.len() + 1;
        Some(start..start + cell.len())
    });
    cells.collect()
}

fn spaced_cells(text: &str, line: Range<usize>) -> Vec<Range<usize>> {
    let found = re!(r"\S+(?: \S+)*?(?=\s{2}|$)|\S+").match_all(&text[line.clone()]);
    let wide = text[line.clone()].trim().contains("  ");
    let cells = if wide { found } else { re!(r"\S+").match_all(&text[line.clone()]) };
    cells.iter().map(|cell| line.start + cell.start()..line.start + cell.end()).collect()
}

/// The names in a part of the text, without particles. A name before 보다 is what another one is
/// compared with: 찬성보다 많은 61%. It is left out unless `compared` is set.
pub(super) fn words(text: &str, range: Range<usize>, figures: &[Figure], compared: bool) -> Vec<String> {
    let mut names = vec![];
    let mut at = range.start;
    let plain = |words: &str, names: &mut Vec<String>| {
        let words = beside::one_time(words, compared);
        for word in re!(r"[가-힣A-Za-z]+").match_all(&words) {
            if !compared && word.all().ends_with("보다") {
                continue;
            }
            let name = re!(
                r"(?<=[가-힣]{2})(?:에서는|에서도|에서|에게|에는|에도|에만|으로|부터|까지|보다|이었던|였던|이던|[은는이가을를의에로와과도만])$"
            )
            .remove_first(word.all());
            let name = match name.as_str() {
                "남" | "남자" => "남성".to_owned(),
                "여" | "여자" => "여성".to_owned(),
                "계" => "합계".to_owned(),
                _ => name,
            };
            let bound =
                matches!(name.as_str(), "이상" | "이하" | "이내" | "미만" | "초과" | "가운데" | "단위");
            if name.chars().count() > 1 && !bound {
                names.push(name);
            }
        }
    };
    for figure in &figures[within(figures, &range)] {
        plain(&text[at..figure.range.start], &mut names);
        // A cell can end inside a figure such as 제3 조.
        at = figure.range.end.min(range.end);
        if !compared && text[at..].starts_with("보다") {
            continue;
        }
        for reading in &figure.readings {
            match reading {
                Reading::Date(date, part) => {
                    names.extend(date.get(*part).map(|n| Date::default().with(*part, n).show()));
                }
                Reading::Clock(minutes, _) => names.push(format!("{}:{:02}", minutes / 60, minutes % 60)),
                Reading::Label(label) => names.push(format!("{}{}", label.number, label.kind)),
                Reading::Amount(_) | Reading::Score(_) => {}
            }
        }
    }
    plain(&text[at..range.end], &mut names);
    for quarter in 1..=4 {
        let month = |n: u32| names.contains(&format!("{n}월"));
        if month(quarter * 3 - 2) && month(quarter * 3) {
            names.push(format!("{quarter}분기"));
        }
    }
    if names.len() > MOST_NAMES {
        names.drain(MOST_NAMES / 2..names.len() - MOST_NAMES / 2);
    }
    names
}

/// The words of the titles: 화재 발생 현황 보고, and no sentence such as 2025년 별관을 개관했다. A
/// title can end with its date in brackets. The cells of a header are names of their amounts already.
pub(super) fn title_words(source: &Source) -> Vec<String> {
    let mut titles = vec![];
    for line in lines(&source.text) {
        let mut from = line.start;
        let ends = re!(r"[.!?]\s").match_all(&source.text[line.clone()]);
        let ends: Vec<usize> = ends.iter().map(|end| line.start + end.start()).chain([line.end]).collect();
        for to in ends {
            let title = &source.text[from..to];
            let dated = re!(r"\([^()]*\)\s*$").exec(title).map_or(to, |date| from + date.start());
            let told = source.figures[within(&source.figures, &(from..dated))].iter();
            let year = |figure: &Figure| figure.date().is_some_and(|(_, part)| part == dates::Part::Year);
            if !title.contains(['|', '\t'])
                && !re!(r"[다요죠까]\.?\s*$").test(title)
                && !told.clone().any(|figure| counts(figure) || year(figure))
            {
                titles.extend(words(&source.text, from..to, &source.figures, true));
            }
            from = to;
        }
    }
    titles
}

/// The word that says what the counted ones do, with its end: 40%가 반대했다, 3명은 중상이다.
pub(super) fn name_after(tail: &str) -> Option<(&str, usize)> {
    let word = re!(r"^[은는이가]\s([가-힣]{2,}?)(?:[하했한할해되됐된돼]|이다|이었|였|으로|로|에|(?=[,.]|$))")
        .exec(after(tail, 0, 24))?;
    Some((word.get(1)?, word.end()))
}

/// The noun that a figure describes: 52%인 남성.
pub(super) fn noun_after(tail: &str) -> Option<&str> {
    let word =
        re!(r"^인\s([가-힣]{2,}?)(?:보다|에서|으로|부터|까지|[은는이가을를의에로와과도만])?(?![가-힣])")
            .exec(after(tail, 0, 24))?;
    word.get(1)
}

pub(super) fn same_name(a: &str, b: &str) -> bool {
    let number = |name: &str| name.starts_with(|c: char| c.is_ascii_digit());
    a == b || !number(a) && !number(b) && (a.contains(b) || b.contains(a) || names::is_same(a, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn beside(text: &str) -> Vec<(String, String)> {
        let source = one(text);
        let amount = |i: usize| {
            counts(&source.figures[i]).then(|| source.figures[i].amounts().next().unwrap().text.clone())
        };
        let names = source.places.iter().enumerate();
        names.filter_map(|(i, place)| Some((amount(i)?, place.names.join(" ")))).collect()
    }
    fn one(text: &str) -> Rc<Source> {
        read_all(&[text.to_owned()]).remove(0)
    }
    fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
        expected.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
    }

    #[test]
    fn a_heading_gives_its_unit() {
        let source = one("(단위: 백만원)\n예산 3,800 12.5\n집행률(%) 12.5\n인원(명) 40\n회원 1,200명");
        let texts: Vec<_> =
            source.figures.iter().flat_map(Figure::amounts).map(|a| (a.text.as_str(), a.value)).collect();
        let expected = [("3,800백만원", 3.8e9), ("12.5백만원", 1.25e7), ("12.5%", 12.5), ("40명", 40.0)];
        assert_eq!(texts[..4], expected);
        assert_eq!(texts[4..], [("1,200명", 1200.0)]);
    }

    #[test]
    fn a_heading_with_two_units_leaves_both() {
        let read = |text: &str| -> Vec<Vec<String>> {
            let units = |figure: &Figure| figure.amounts().map(|amount| amount.text.clone()).collect();
            one(text).figures.iter().filter(|figure| figure.date().is_none()).map(units).collect()
        };
        // The columns are years, so the order of the units says nothing. 3,800 is no share.
        assert_eq!(
            read("(단위: 백만원, %)\n구분 2023년 2024년\n예산 3,800 4,200\n집행률 91.2 93.5"),
            [["3,800백만원"], ["4,200백만원"], ["91.2%"], ["93.5%"]]
        );
        assert_eq!(read("(단위: 백만원, %)\n구분 2023년\n지원 91"), [["91백만원", "91%"]]);
        // The header of a table gives each column its own unit.
        assert_eq!(read("읍면 | 신청(명) | 비율(%)\n해솔읍 | 63 | 12"), [["63명"], ["12%"]]);
    }

    #[test]
    fn a_table_gives_the_row_and_the_column() {
        let expected = pairs(&[
            ("63", "해솔읍 신청"),
            ("20", "해솔읍 선정"),
            ("41", "누리읍 신청"),
            ("18", "누리읍 선정"),
        ]);
        assert_eq!(beside("읍면 | 신청 | 선정\n해솔읍 | 63 | 20\n누리읍 | 41 | 18"), expected);
        assert_eq!(beside("읍면   신청   선정\n해솔읍   63   20\n누리읍   41   18"), expected);
        assert_eq!(
            beside("구분 2025 2026\n이용률(%) 57 61"),
            pairs(&[("57%", "이용률 2025년"), ("61%", "이용률 2026년")])
        );
    }

    #[test]
    fn prose_leaves_out_what_the_first_item_said() {
        assert_eq!(
            beside("신청은 해솔읍 63명, 누리읍 41명이다."),
            pairs(&[("63명", "신청 해솔읍"), ("41명", "신청 누리읍")])
        );
        assert_eq!(
            beside("해솔읍은 신청 63명 선정 20명, 누리읍은 신청 41명 선정 18명"),
            pairs(&[
                ("63명", "해솔읍 신청"),
                ("20명", "해솔읍 선정"),
                ("41명", "누리읍 신청"),
                ("18명", "누리읍 선정")
            ])
        );
        assert_eq!(
            beside("이용률(%) 2025년 57 2026년 61"),
            pairs(&[("57%", "이용률 2025년"), ("61%", "이용률 2026년")])
        );
        assert_eq!(beside("63명(해솔읍), 41명(누리읍)"), pairs(&[("63명", "해솔읍"), ("41명", "누리읍")]));
    }
}

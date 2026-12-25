//! Notes on the figures of a sentence that the cited excerpts do not show.
//!
//! The notes are advice beside a row. They change no verdict and are never stored. Where a
//! figure can be read in several ways, one way that the excerpts hold is enough: a wrong note
//! costs the editor more than a missing one.
//!
//! * `parse` reads amounts, dates, clock times and labels, with `units` and `dates`.
//! * `source` adds the units of headings and the names beside each amount.
//! * `terms` sorts the amounts of the excerpts by the names and the times of the sentence.
//! * `beside` tells what a change is measured against, and a profit from a loss.
//! * `cues` reads the words that ask for arithmetic, and `lists` finds what can be counted.
//! * `derive` compares values and looks for one step of arithmetic.
//! * `years` tells which years 지난해 and 올해 are, if the article has a date.

mod beside;
mod cues;
mod dates;
mod derive;
mod lists;
mod parse;
mod source;
mod statistics;
mod terms;
mod units;
mod years;

use cues::{Cue, cue_after, cue_before};
use dates::{Date, Part};
use derive::{Goal, Match, Step};
use journal_source::js::{Caps, after, before, is_invisible};
use journal_source::re;
use parse::{Amount, Figure, Label, Reading, Sign};
use serde::Serialize;
use source::{Place, Source};
use statistics::Statistic;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::sync::OnceLock;
use terms::{Series, Term, Vocabulary, distinct, terms};
use units::Unit;

/// Why a figure has a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// No excerpt has the value.
    Missing,
    /// The value stands there with another unit, such as % for %p.
    Unit,
    /// A page, table or article number differs from the labels in the excerpts.
    Label,
    /// The value stands only beside another item or year.
    OtherItem,
    /// The value stands there as a rise and the sentence tells of a fall, or the other way round.
    Direction,
    /// The sentence names a year and no excerpt does.
    NoYear,
    /// The value belongs to another year than the 지난해 or 올해 of the sentence.
    OtherYear,
}

/// A figure that the excerpts do not hold.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Unsupported {
    /// UTF-16 offsets into the sentence.
    pub start: usize,
    pub end: usize,
    /// The words between the offsets.
    pub text: String,
    pub reason: Reason,
    /// The year that the sentence means, 2025년, when the value belongs to another one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<String>,
    /// The year or the years that the excerpts give the value: 2024년.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub found: Option<String>,
    /// The calculation that leads to the value of the other year.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub how: Option<String>,
}

/// A figure that follows from the excerpts in one step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Calculated {
    /// UTF-16 offsets into the sentence.
    pub start: usize,
    pub end: usize,
    /// The words between the offsets.
    pub text: String,
    /// The calculation for the editor: `52억 원 - 47억 원 = 5억 원`.
    pub how: String,
}

/// The figures of a sentence that need a note, in their order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct NumberCheck {
    pub unsupported: Vec<Unsupported>,
    pub calculated: Vec<Calculated>,
}

/// The year from which 지난해 and 올해 count, if the text starts with a calendar date.
pub fn article_year(date: &str) -> Option<u32> {
    years::article_year(date)
}

/// Whether a text prints an amount whose period, unit and denominator an editor should check: 24마리,
/// 2505.01, 12.4대 1. A date, a time, an age, a number in words and the number of a thing (제12조, 3호선) are
/// none.
pub(crate) fn measures(text: &str) -> bool {
    let text = parse::fold(text);
    // 신청 기간은 30일이다 and 영업정지 15일 are lengths. 기간은 3일부터 names a day.
    let days = re!(
        r"(?:기간|일수|회기|정지)[은는이가을를]?\s?\d+일(?!\s?(?:부터|까지|에(?!서)|오전|오후|자))|\d일\s?(?:이내|안에)"
    );
    if days.test(&text) {
        return true;
    }
    parse::read(&text).iter().filter(|figure| source::counts(figure)).any(|figure| {
        let printed = &text[figure.range.clone()];
        let (earlier, tail) = (&text[..figure.range.start], &text[figure.range.end..]);
        printed.starts_with(|c: char| c.is_ascii_digit())
            && figure.amounts().any(|amount| match amount.unit {
                // 4.3 사건 and 11.24. are days, and 챗GPT 4.5 is a version.
                Unit::Bare => {
                    let day = re!(r"^(?:1[0-2]|[1-9])\.(?:3[01]|[12]\d|[1-9])$").test(printed);
                    let measured = re!(r"(?:규모|[률율수점])[은는이가]?\s?$").test(earlier);
                    amount.step < 1.0 && (measured || !day && !re!(r"[A-Za-z]\s?$").test(earlier))
                }
                Unit::Age => false,
                // 버스 4대를, but not 4대강 and 3대 특검.
                Unit::Thing if printed.ends_with('대') => {
                    !re!(r"^\s?(?![를가의도은는로와])[가-힣]").test(tail)
                }
                Unit::Mass => !re!(r"^\s?(?:급\s)?[가-힣]{0,3}(?:트럭|화물차)").test(tail),
                // 2번 출구, 3동 and 1인 시위 are names.
                _ => !re!(r"[번동]$|^1인$").test(&amount.text),
            })
    })
}

/// Compare the figures of a sentence with all excerpts together. Speech sources and content
/// sources need a call each: a transcript holds every figure that the speaker said. Without the
/// date of the article nothing is said about the years of 지난해 and 올해.
pub fn unsupported_numbers(sentence: &str, excerpts: &[String], article_date: Option<&str>) -> NumberCheck {
    let sources = source::read_all(excerpts);
    if sources.is_empty() {
        return NumberCheck::default();
    }
    let text = parse::fold(sentence);
    let figures = parse::read(&text);
    let page = Comparison::new(&text, &figures, &sources, article_date.and_then(article_year));
    let mut check = NumberCheck::default();
    let mut other_year = false;
    let mut last_date: Option<usize> = None;
    // Where the characters that folding keeps stand in the sentence, in UTF-16 units.
    let mut at = 0;
    let mut places = vec![];
    for c in sentence.chars() {
        if !is_invisible(c) {
            places.push(at..at + c.len_utf16());
        }
        at += c.len_utf16();
    }
    for (i, figure) in figures.iter().enumerate() {
        let range = &figure.range;
        let characters = |at: usize| text[..at].chars().count();
        let (start, end) = (places[characters(range.start)].start, places[characters(range.end) - 1].end);
        let words = |start: usize, end: usize| {
            String::from_utf16_lossy(
                &sentence.encode_utf16().skip(start).take(end - start).collect::<Vec<_>>(),
            )
        };
        match page.judge(i, figure) {
            Answer::Held => {}
            Answer::Calculated(how) => {
                check.calculated.push(Calculated { start, end, text: words(start, end), how })
            }
            Answer::OtherYear { meant, found, how } => check.unsupported.push(Unsupported {
                start,
                end,
                text: words(start, end),
                reason: Reason::OtherYear,
                year: Some(format!("{meant}년")),
                found: Some(found),
                how,
            }),
            Answer::Unsupported(reason) => {
                // The parts of one date make one note.
                let joined = figure.date().is_some()
                    && last_date.is_some_and(|end| text[end..range.start].trim().is_empty());
                match check.unsupported.last_mut() {
                    Some(note) if joined && note.reason == reason => {
                        (note.end, note.text) = (end, words(note.start, end));
                    }
                    _ => check.unsupported.push(Unsupported {
                        start,
                        end,
                        text: words(start, end),
                        reason,
                        year: None,
                        found: None,
                        how: None,
                    }),
                }
                last_date = figure.date().map(|_| range.end);
                other_year |= figure.date().is_some_and(|(_, part)| part == Part::Year);
            }
        }
    }
    // The excerpts tell of other years, so a calculation with their values explains nothing.
    if other_year {
        check.calculated.clear();
    }
    check
}

/// UTF-16 units that belong to a figure, and those of its sentence. A text without an end can
/// be long.
const NEAR: usize = 60;
const WIDE: usize = 400;

enum Answer {
    /// The excerpts hold the figure, or they cannot tell.
    Held,
    Calculated(String),
    Unsupported(Reason),
    /// The excerpts hold the figure for another year than the one that the sentence means.
    OtherYear {
        meant: u32,
        found: String,
        how: Option<String>,
    },
}

struct Comparison<'a> {
    text: &'a str,
    figures: &'a [Figure],
    places: Vec<Place>,
    vocabulary: Vocabulary,
    /// All names of the sentence.
    all: u128,
    sources: &'a [Rc<Source>],
    terms: Vec<Term<'a>>,
    dates: Vec<Date>,
    /// Whether an excerpt says 올해 or 지난달.
    relative: [OnceLock<bool>; 3],
    /// The pairs of figures in 48억 원에서 61억 원으로.
    routes: Vec<(usize, usize)>,
    article_year: Option<u32>,
    /// The names of the excerpts, once a sentence with 지난해 asks, and the words looked up.
    names: OnceLock<HashSet<String>>,
    known: RefCell<HashMap<String, bool>>,
    /// Whether an excerpt counts years that do not start in January.
    school_years: OnceLock<bool>,
    /// The tables by excerpt and header line, and whether their years are those of reports.
    report_tables: RefCell<HashMap<(usize, usize), bool>>,
}

impl<'a> Comparison<'a> {
    fn new(
        text: &'a str,
        figures: &'a [Figure],
        sources: &'a [Rc<Source>],
        article_year: Option<u32>,
    ) -> Self {
        let places = source::places(text, figures);
        let nouns = figures.iter().filter_map(|figure| {
            let tail = &text[figure.range.end..];
            source::name_after(tail).map(|(name, _)| name).or_else(|| source::noun_after(tail))
        });
        let mut words = source::words(text, 0..text.len(), figures, true);
        for (half, quarters) in [("상반기", ["1분기", "2분기"]), ("하반기", ["3분기", "4분기"])]
        {
            if text.contains(half) {
                words.extend(quarters.map(str::to_owned));
            }
        }
        let vocabulary = Vocabulary::new(
            words
                .iter()
                .cloned()
                .chain(nouns.map(str::to_owned))
                .chain(places.iter().flat_map(|p| p.names.clone())),
        );
        let mut terms = terms(sources, &vocabulary);
        for (i, figure) in figures.iter().enumerate().take(128) {
            for amount in figure.amounts() {
                for term in &mut terms {
                    if amount.unit.fits(term.amount.unit) && amount.agrees(term.amount.value).is_some() {
                        term.printed |= 1 << i;
                    }
                }
            }
        }
        let amounts: Vec<usize> =
            (0..figures.len().min(128)).filter(|i| source::counts(&figures[*i])).collect();
        let route = |pair: &[usize]| {
            let tail = |i: usize| after(text, figures[i].range.end, 8);
            let from = re!(r"^에서\s").test(tail(pair[0]));
            (from && re!(r"^(?:으로|로)(?![가-힣])").test(tail(pair[1]))).then(|| (pair[0], pair[1]))
        };
        let routes = amounts.windows(2).filter_map(route).collect();
        let dates = unique_dates(sources);
        let all = vocabulary.shared(&words);
        Self {
            text,
            figures,
            places,
            vocabulary,
            all,
            sources,
            terms,
            dates,
            relative: Default::default(),
            routes,
            article_year,
            names: OnceLock::new(),
            known: RefCell::default(),
            school_years: OnceLock::new(),
            report_tables: RefCell::default(),
        }
    }

    fn judge(&self, place: usize, figure: &Figure) -> Answer {
        let mut answer = Answer::Held;
        for reading in &figure.readings {
            let read = match reading {
                Reading::Amount(amount) => self.amount(place, figure, amount),
                Reading::Date(date, part) => self.date(figure, date, *part),
                Reading::Clock(minutes, certain) => self.clock(*minutes, *certain),
                Reading::Score(goals) => self.score(*goals, &self.text[figure.range.end..]),
                Reading::Label(label) => match self.label(label) {
                    // An amount that is a label too, such as 20대, needs a label that is equal.
                    None if figure.readings.len() > 1 => continue,
                    None | Some(true) => Answer::Held,
                    Some(false) => Answer::Unsupported(Reason::Label),
                },
            };
            match read {
                Answer::Unsupported(_) if self.is_printed_pair(figure) => return Answer::Held,
                Answer::Unsupported(Reason::OtherItem) => return read,
                Answer::Unsupported(_) if matches!(answer, Answer::Unsupported(_)) => {}
                Answer::Unsupported(_) => answer = read,
                read => return read,
            }
        }
        answer
    }

    fn amount(&self, place: usize, figure: &Figure, amount: &Amount) -> Answer {
        // The year in 1년 전보다 is a base and no figure.
        let time = matches!(amount.unit, Unit::Months | Unit::Minutes) && amount.value == amount.size;
        if time && beside::begins_with_a_past(&self.text[figure.range.end..]) {
            return Answer::Held;
        }
        let (mut hits, mut others, mut opposite) = (vec![], vec![], vec![]);
        let (mut other_unit, mut other_side, mut shown) = (false, false, None);
        let cue = match cue_before(&self.text[..figure.range.start], Sign::None) {
            Cue::None => cue_after(after(self.text, figure.range.end, NEAR)),
            cue => cue,
        };
        // 17개 시도지사 are 17명.
        let loose = |value: &Amount| value.unit == Unit::Person && re!(r"[개곳]$").test(&amount.text);
        // In 표결은 5대 4였다 the 5대 are 5명 and no machines.
        let tail = &self.text[figure.range.end..];
        let vote = self.text[figure.range.clone()].ends_with('대') && re!(r"^\s?\d").test(tail);
        let mut held = self.is_number_of(amount);
        for term in &self.terms {
            let value = term.amount;
            match amount.agrees(value.value) {
                Some(kind) if !amount.unit.fits(value.unit) => {
                    held |= kind == Match::Same && loose(value);
                    let mistaken = kind == Match::Same && amount.unit.is_mistaken_for(value.unit);
                    held |= mistaken && vote;
                    other_unit |= mistaken && !vote;
                }
                Some(_) if self.is_other_side(place, term) => {
                    opposite.push(term);
                    other_side = true;
                }
                Some(_) if self.is_opposite(place, cue, amount, term) => opposite.push(term),
                Some(kind) => {
                    hits.push(term);
                    let sign = if kind == Match::Same { "=" } else { "≒" };
                    let converted = kind == Match::Rounded || value.size != amount.size;
                    // 320 in a table of 억 원 reads as the same words, and so does -9 for a fall of 9.
                    let same = value.text.replace(' ', "") == amount.text.replace(' ', "");
                    let converted = converted && !same;
                    // An equal value needs no explanation.
                    let how = converted.then_some((term, sign));
                    shown = Some(shown.map_or(how, |shown: Option<_>| shown.and(how)));
                }
                None if amount.unit.fits(value.unit) => others.push(term),
                None => {}
            }
        }
        // The 95% beside a ratio of risks is no rival of it. The result is one of an end of its
        // interval, unless the sentence tells of the interval too.
        match hits.first().map(|hit| hit.place.statistic) {
            Some(Statistic::Ratio) => others.retain(|other| other.place.statistic != Statistic::Uncertainty),
            Some(Statistic::Uncertainty) if statistics::tells_of_an_interval(self.text, &figure.range) => {
                others.retain(|other| other.place.statistic == Statistic::Uncertainty)
            }
            _ => {}
        }
        // An index of 116.38 is no rival of its own rate, which is printed with a %.
        let share = |term: &Term| matches!(term.amount.unit, Unit::Percent | Unit::Point);
        if hits.iter().all(|hit| share(hit)) && !others.iter().all(|other| share(other)) {
            let rates: Vec<Series> = hits.iter().map(|hit| Series::new(hit)).collect();
            let is_index = |other: &Term| rates.iter().any(|rate| rate.same_item(&Series::new(other)));
            others.retain(|other| share(other) || !is_index(other));
        }
        // 2.7% beside 전년 동월 대비 and 0.4% beside 전월 대비 are two items. A figure without a base, such as
        // the index itself, is no rival of a change.
        if let Some(base) = self.places[place].base {
            let same = |term: &Term| term.place.base == Some(base);
            if hits.iter().any(|hit| same(hit)) {
                hits.retain(|hit| same(hit));
                others.retain(|other| same(other));
                opposite.retain(|other| same(other));
            } else if !hits.is_empty()
                && hits.iter().all(|hit| hit.place.base.is_some())
                && others.iter().any(|other| same(other))
            {
                return Answer::Unsupported(Reason::OtherItem);
            } else if hits.is_empty() && opposite.iter().any(|other| same(other)) {
                opposite.retain(|other| same(other));
                others.retain(|other| same(other));
            }
        }
        if let Some(how) = shown {
            if let Some(answer) = self.other_year(place, figure, amount, &hits) {
                return answer;
            }
            // 0.4% beside 국내총생산 is a rise, and beside 수출 it is a fall.
            let own = self.vocabulary.shared(&self.places[place].names);
            return match how {
                _ if beside_others(own, &hits, opposite.iter()) => Answer::Unsupported(Reason::Direction),
                _ if self.names_another_item(place, figure, cue, &hits, &others) => {
                    Answer::Unsupported(Reason::OtherItem)
                }
                Some((term, sign)) => {
                    // Equal values of two years: no year can be named.
                    let one_year = hits.iter().all(|hit| hit.year() == term.year());
                    let value = if one_year { term.dated_text() } else { term.text() };
                    Answer::Calculated(format!("{value} {sign} {}", amount.text))
                }
                None => Answer::Held,
            };
        }
        let another = || self.names_another_item(place, figure, cue, &opposite, &others);
        // A loss that is printed as a profit needs no arithmetic.
        if other_side && !another() {
            return Answer::Unsupported(Reason::Direction);
        }
        if let Some(answer) = self.calculate(place, figure, amount) {
            return answer;
        }
        if held || self.is_unsure(place, amount) {
            return Answer::Held;
        }
        // From 57% to 61% are 4%p and no 4%.
        let points = Amount { unit: Unit::Point, ..amount.clone() };
        let other_unit = other_unit
            || amount.unit == Unit::Percent
                && matches!(self.goal(place, figure, &points).derive(), Step::Found(_));
        // The other direction of another item says nothing about this one. A loss is printed all the same:
        // 영업손실 312억원(전년 영업이익 105억원).
        let turned = other_side || !opposite.is_empty() && !another();
        Answer::Unsupported(match (other_unit, turned) {
            (true, _) => Reason::Unit,
            (_, true) => Reason::Direction,
            _ => Reason::Missing,
        })
    }

    /// The answer for a value that belongs to another year than the sentence means at every place.
    fn other_year(&self, place: usize, figure: &Figure, amount: &Amount, hits: &[&Term]) -> Option<Answer> {
        let meant = self.meant_year(place, amount)?;
        let years: BTreeSet<u32> = hits.iter().map(|hit| self.year_of(hit, meant)).collect::<Option<_>>()?;
        let tail = &self.text[figure.range.end..];
        let own = |term: &&Term| {
            term.base && amount.unit.fits(term.amount.unit) && self.calendar(term) == Some(meant)
        };
        // A text of 2026 can tell of 2025 without a word about it. So a later year counts only
        // beside a value of the year that is meant.
        let alone = || years.iter().any(|year| *year > meant) && !self.terms.iter().any(|term| own(&term));
        let reached =
            |term: &Term| years::is_limit(tail, amount.value.abs(), term.amount.value.abs()) && own(&term);
        if years.contains(&meant) || alone() || self.terms.iter().any(reached) {
            return None;
        }
        let found = match years.len() {
            1..=3 => years.iter().map(|year| format!("{year}년")).collect::<Vec<_>>().join("·"),
            many => format!("{}년 등 {many}개 연도", years.first()?),
        };
        Some(Answer::OtherYear { meant, found, how: None })
    }

    /// One step of arithmetic with the excerpts. The values must be of the year that the
    /// sentence means, if the date of the article tells it.
    fn calculate(&self, place: usize, figure: &Figure, amount: &Amount) -> Option<Answer> {
        let goal = self.goal(place, figure, amount);
        let found = match goal.derive() {
            Step::Unsure => return Some(Answer::Held),
            Step::Found(how) => Some(how),
            Step::None => None,
        };
        let Some(year) = self.meant_year(place, amount) else { return found.map(Answer::Calculated) };
        // A change is one of its later year.
        let years = |how: &str| -> BTreeSet<u32> {
            let years = re!(r"(?:19|20)\d\d(?=년)").match_all(how);
            years.iter().filter_map(|year| year.all().parse().ok()).collect()
        };
        let last = |how: &str| years(how).last().copied();
        let is_own = |last: u32| {
            let beside = |term: &&Term| term.base && term.year() == Some(&format!("{last}년"));
            self.terms.iter().filter(beside).all(|term| self.year_of(term, year).is_some())
        };
        // 2019년 ~ 2026년 is a length of time and no value of a year.
        let another =
            |how: &String| !how.contains(" ~ ") && last(how).is_some_and(|last| last != year && is_own(last));
        if found.as_ref().is_some_and(|how| !another(how)) {
            return found.map(Answer::Calculated);
        }
        // Without a year the change of the last one is taken. The year that is meant has its own.
        let until = format!("{year}년");
        let known = self.terms.iter().filter(|term| term.year().is_none_or(|year| year <= &until[..]));
        let known: Vec<Term> = known.cloned().collect();
        // Among several years a difference over two of them is mostly chance.
        let is_near = |how: &str| {
            let years = years(how);
            years.iter().zip(years.iter().skip(1)).all(|(a, b)| b - a == 1)
        };
        match (Goal { terms: &known, ..goal }).derive() {
            Step::Found(how) if last(&how) == Some(year) => {
                let first = found.filter(|_| !is_near(&how));
                Some(Answer::Calculated(first.unwrap_or(how)))
            }
            Step::Unsure if found.is_some() => Some(Answer::Held),
            _ => found.map(|how| Answer::OtherYear {
                meant: year,
                found: last(&how).map_or(String::new(), |last| format!("{last}년")),
                how: Some(how),
            }),
        }
    }

    /// The year that 지난해 or 올해 means for a figure.
    fn meant_year(&self, place: usize, amount: &Amount) -> Option<u32> {
        let article = self.article_year?;
        let year = years::meant_year(self.text, self.figures, place, article, &|word| self.is_name(word))?;
        // An article of this year uses the last figures there are: 올해 대책은 41만 명을 겨냥한다.
        // So they are wrong only if the excerpts have some of this year.
        let share = matches!(amount.unit, Unit::Percent | Unit::Point | Unit::Times);
        let of_the_year = |term: &Term| {
            term.base && (share || amount.unit.fits(term.amount.unit)) && self.calendar(term) == Some(year)
        };
        (year < article || self.terms.iter().any(of_the_year)).then_some(year)
    }

    /// Whether a word of the sentence names an amount of the excerpts or stands in a title.
    fn is_name(&self, word: &str) -> bool {
        if let Some(known) = self.known.borrow().get(word) {
            return *known;
        }
        let names = self.names.get_or_init(|| {
            let places = self.sources.iter().flat_map(|source| &source.places);
            let names = places.flat_map(|place| place.names.iter().chain(&place.after)).cloned();
            names.chain(self.sources.iter().flat_map(|source| source::title_words(source))).collect()
        });
        // 쌀 is too short for a name.
        let short = |text: &str| {
            let mut found = text.match_indices(word);
            found.any(|(at, _)| !text[..at].ends_with(|c: char| c.is_alphabetic()))
        };
        let known = if word.chars().count() > 1 {
            names.iter().any(|name| years::is_like(name, word))
        } else {
            self.sources.iter().any(|source| short(&source.text))
        };
        self.known.borrow_mut().insert(word.to_owned(), known);
        known
    }

    /// The calendar year of an amount of the excerpts, if the year beside it surely is its own.
    /// `meant` is the year that the sentence means.
    fn year_of(&self, term: &Term, meant: u32) -> Option<u32> {
        // A report or a count of 1 January 2026 can tell of 2025, and none can tell of 2027.
        self.calendar(term).filter(|year| *year <= meant || !self.is_report(term, *year))
    }

    /// The year beside an amount.
    fn calendar(&self, term: &Term) -> Option<u32> {
        *term.calendar.get_or_init(|| {
            let school = || self.sources.iter().any(|source| years::has_school_years(&source.text));
            if *self.school_years.get_or_init(school) {
                return None;
            }
            let year = term.year().or_else(|| term.year_right_before());
            let year = year.and_then(|year| year.trim_end_matches('년').parse().ok());
            if term.place.table.is_some() {
                return year;
            }
            let source = &self.sources[term.source];
            let year = year.or_else(|| years::whole_year(before(&source.text, term.start, NEAR)))?;
            (!years::is_told_apart(self.words_after_year(term, year))).then_some(year)
        })
    }

    /// Whether the year beside an amount can be the one of a report or of a count on a day.
    fn is_report(&self, term: &Term, year: u32) -> bool {
        if term.place.names.iter().any(|name| re!(r"^\d+일$").test(name)) {
            return true;
        }
        let Some(header) = term.place.table else {
            return years::is_report(self.words_after_year(term, year));
        };
        let mut reports = self.report_tables.borrow_mut();
        *reports.entry((term.source, header)).or_insert_with(|| {
            let text = &self.sources[term.source].text;
            text.split('\n').nth(header).is_some_and(years::dates_reports)
        })
    }

    fn words_after_year(&self, term: &Term, year: u32) -> &str {
        let source = &self.sources[term.source];
        years::words_after_year(&source.text, &source.figures[..term.figure], term.start, year)
    }

    fn goal<'g>(&'g self, place: usize, figure: &Figure, amount: &'g Amount) -> Goal<'g> {
        let (start, end) = (figure.range.start, figure.range.end);
        // The last amount before the figure. A date between the two belongs to the figure.
        let earlier = self.figures[..place].iter().rposition(source::counts);
        let from = earlier.map_or(0, |i| self.figures[i].range.end);
        let own = self.vocabulary.shared(&self.places[place].names);
        let route = self.routes.iter().find(|(from, to)| *from != place && *to != place);
        let route = route.map(|(from, to)| (1 << from, 1 << to));
        let unit = |i: &usize| self.figures[*i].amounts().next().map(|amount| amount.unit);
        let mut earlier = (0..place.min(128)).rev().filter(|i| source::counts(&self.figures[*i]));
        let last_two = earlier.next().zip(earlier.next()).filter(|(to, from)| unit(to) == unit(from));
        let last_two = last_two.map(|(to, from)| (1 << from, 1 << to));
        Goal {
            amount,
            sentence: &self.text
                [start - before(self.text, start, WIDE).len()..end + after(self.text, end, WIDE).len()],
            gap: &self.text[from..start],
            lead: before(self.text, start, NEAR),
            tail: after(self.text, end, NEAR),
            own,
            all: self.all,
            after: source::name_after(&self.text[end..])
                .map_or(0, |(word, _)| self.vocabulary.shared(&[word.to_owned()])),
            vocabulary: &self.vocabulary,
            bit: 1_u128.checked_shl(place as u32).unwrap_or(0),
            route,
            last_two,
            sources: self.sources,
            terms: &self.terms,
        }
    }

    /// Whether the excerpt prints a value as the opposite result: 410억 원 적자 beside 당기순이익 410억 원, and
    /// 9도 beside -9℃ where neither of the two is a difference and no word tells of frost.
    fn is_other_side(&self, place: usize, term: &Term) -> bool {
        let own = &self.places[place];
        if let (Some(own), Some(printed)) = (own.side, term.place.side) {
            return own.is_opposite(printed);
        }
        let cold = re!(
            r"영하|영상|영점|마이너스|추[웠위운]|낮|내[려렸린리]|떨어|하강|하락|편차|차이|차가|보다|일교차"
        );
        let change = || {
            term.place.base.is_some()
                || term.place.names.iter().any(|name| re!(r"차$|변화|변동").test(name))
                || cue_after(after(self.text, self.figures[place].range.end, NEAR)) != Cue::None
        };
        term.amount.unit == Unit::Degree
            && term.amount.sign == Sign::Minus
            && self.figures[place]
                .amounts()
                .all(|amount| amount.unit == Unit::Degree && amount.sign == Sign::None)
            && !cold.test(self.text)
            && !change()
    }

    /// Whether a value of the excerpt has the other sign: 5% 늘었다 beside -5%.
    fn is_opposite(&self, place: usize, cue: Cue, amount: &Amount, term: &Term) -> bool {
        // ▲ can be either.
        if [amount.sign, term.amount.sign].contains(&Sign::Triangle) {
            return false;
        }
        // 2만 명 늘었다 beside 전년동월대비 2만명 감소.
        let same_base = self.places[place].base.is_some_and(|base| term.place.base == Some(base));
        let text = &self.sources[term.source].text;
        // A loss that shrinks by 30억 원 is a result that rises by 30억 원.
        let mirrored = || {
            let figure = &self.figures[place].range;
            let own = beside::change_of_a_loss(
                before(self.text, figure.start, WIDE),
                after(self.text, figure.end, NEAR),
            );
            let Some(own) = own else { return false };
            // The label 영업이익(손실) is both.
            if term.place.table.is_some() {
                let names = &term.place.names;
                return names.iter().any(|name| beside::change_of_a_loss(name, "") == Some(!own));
            }
            let line = before(text, term.start, NEAR).rsplit('\n').next().unwrap_or_default();
            beside::change_of_a_loss(line, after(text, term.end, NEAR)) == Some(!own)
        };
        if cue != Cue::None && mirrored() {
            return false;
        }
        let falls = || {
            let near = [before(text, term.start, 30), after(text, term.end, 30)];
            near.iter().any(|near| {
                re!(r"감소|줄[어었인]|하락|내[렸려린]|떨어|적자|손실|영하|마이너스|△|▲|▼|▽|인하|낮|역성장|감액").test(near)
            })
        };
        match (amount.sign, term.amount.sign) {
            (Sign::Minus, Sign::None | Sign::Plus) => !falls(),
            (Sign::Plus, Sign::Minus) => true,
            (Sign::None, Sign::Minus) => cue == Cue::Change(Some(true)),
            // 58 in the column 증감 is a rise, unless its line says otherwise.
            (Sign::None, Sign::None | Sign::Plus)
                if term.place.table.is_some()
                    && term.place.names.iter().any(|name| re!(r"^(?:증감|변화)(?!폭)").test(name)) =>
            {
                let (start, end) = (text[..term.start].rfind('\n'), text[term.end..].find('\n'));
                let line = &text[start.map_or(0, |at| at + 1)..end.map_or(text.len(), |at| term.end + at)];
                cue == Cue::Change(Some(false)) && !re!(r"감소|감액|감축|삭감|축소|줄|△|▲|▼|▽").test(line)
            }
            (Sign::None, Sign::None) if matches!(amount.unit, Unit::Percent | Unit::Point) || same_base => {
                let Cue::Change(Some(up)) = cue else { return false };
                let line = text[..term.start].rfind('\n').map_or(0, |at| at + 1);
                // 3.12p(+0.36%) 상승
                let behind = re!(r"^\([^()]{1,20}\)").remove_first(after(text, term.end, NEAR));
                let beside = cue_after(&behind);
                let beside = if beside == Cue::None {
                    cue_before(&text[line..term.start], Sign::None)
                } else {
                    beside
                };
                beside == Cue::Change(Some(!up))
            }
            _ => false,
        }
    }

    /// Whether a value of the sentence stands in the excerpts only beside another item.
    fn names_another_item(
        &self,
        place: usize,
        figure: &Figure,
        cue: Cue,
        hits: &[&Term],
        others: &[&Term],
    ) -> bool {
        // The words beside 7대 4 name both numbers.
        if figure.bare() && re!(r"\d\s?대\s?$").test(before(self.text, figure.range.start, 6)) {
            return false;
        }
        // Nobody can tell whose 계 it is where a merged cell above is left out.
        if hits.iter().any(|hit| hit.place.unnamed_total) {
            return false;
        }
        // The margin of error of a survey is no result.
        let error = |term: &&Term| term.place.names.iter().any(|name| name.contains("오차"));
        if hits.iter().all(error) && !self.text.contains("오차") {
            return true;
        }
        // 31억 원 깎였다 stands in the column 증감, and 예산 is the name of another column.
        let change = |term: &Term| {
            let names = &term.place.names;
            term.place.table.is_some()
                && names.iter().any(|name| re!(r"^(?:증감|증가|감소|변동|변화)").test(name))
        };
        let changes: Vec<&Term> = others.iter().filter(|term| change(term)).copied().collect();
        let others = if matches!(cue, Cue::Change(_)) && hits.iter().any(|hit| change(hit)) {
            &changes
        } else {
            others
        };
        // The word after a figure can say anything, so only items in one form are compared.
        let own = self.vocabulary.shared(&self.places[place].names);
        let tail = &self.text[figure.range.end..];
        let form = |term: &Term| term.place.names.len();
        let one_form = hits.windows(2).all(|pair| form(pair[0]) == form(pair[1]));
        let alike = || others.iter().filter(|other| one_form && form(hits[0]) == form(other));
        // 52%인 남성 names its item afterwards.
        if let Some(noun) = source::noun_after(tail) {
            return beside_others(self.vocabulary.shared(&[noun.to_owned()]), hits, others.iter());
        }
        if beside_others(own, hits, others.iter()) {
            return true;
        }
        let after = source::name_after(tail).map(|(word, _)| self.vocabulary.shared(&[word.to_owned()]));
        after.is_some_and(|after| beside_others(own | after, hits, alike()))
    }

    /// Figures that a text uses loosely, so that a note would mostly be wrong.
    fn is_unsure(&self, place: usize, amount: &Amount) -> bool {
        let figure = &self.figures[place];
        let (earlier, tail) = (before(self.text, figure.range.start, 2), &self.text[figure.range.end..]);
        // 코로나19, 한 명, 1년 새.
        let name = amount.unit == Unit::Bare && earlier.ends_with(|c| ('가'..='힣').contains(&c));
        let one = amount.text.starts_with('한')
            || amount.value == 1.0 && amount.unit.counts() && re!(r"^(?:당|에|마다)").test(tail);
        let time = matches!(amount.unit, Unit::Months | Unit::Minutes);
        let clocks = self
            .sources
            .iter()
            .flat_map(|source| source.readings())
            .filter(|r| matches!(r, Reading::Clock(..)));
        let known = self.dates.len() > 1 || amount.size < 1440.0 && clocks.take(2).count() > 1;
        let since = time
            && !known
            && re!(r"^\s?(?:전|만에|만의|새|사이|뒤|후)").test(tail)
            && !self.tells_of_such_a_period(place, amount, tail);
        let since = since
            || time
                && re!(r"^\s?연속").test(tail)
                && !self.sources.iter().any(|source| source.text.contains("연속"));
        // A table without its heading: 38억 원 may be 3,800 of (백만원).
        let headless = amount.unit == Unit::Won
            && self.terms.iter().map(|term| term.amount).any(|value| {
                let bare = value.unit == Unit::Bare && value.value >= 100.0;
                bare && [1e3, 1e4, 1e6, 1e8].iter().any(|size| amount.agrees(value.value * size).is_some())
            });
        name || one || time && amount.value == amount.size || since || headless
    }

    /// Whether an excerpt states another period for the same thing: 공포 후 6개월 beside 공포 3개월 뒤, 공장은
    /// 3년 뒤 beside 공장은 2년 뒤, 실업률은 3년 만에 최고 beside 실업률은 5년 만에 최고. Other periods say
    /// nothing, because the article can have counted its own from two dates.
    fn tells_of_such_a_period(&self, place: usize, amount: &Amount, tail: &str) -> bool {
        let start = self.figures[place].range.start;
        let periods: Vec<&Amount> = if let Some(record) = record(tail) {
            // 2021년 이후 최고 is a period too.
            if self.sources.iter().any(|source| re!(r"이후|이래").test(&source.text)) {
                return false;
            }
            let names = self.vocabulary.shared(&self.places[place].names);
            let same = |term: &&Term| {
                let behind = after(&self.sources[term.source].text, term.end, 12);
                self::record(behind) == Some(record) && names & term.shared != 0
            };
            self.terms.iter().filter(same).map(|term| term.amount).collect()
        } else if re!(r"^\s?(?:뒤|후)(?:인|에|에는|엔|의|부터|면|쯤)?(?![가-힣])").test(tail)
            && let Some(from) = counted_from(before(self.text, start, 16), tail)
        {
            // Of a factory a year says as much as a period, and what has happened can be counted.
            let law = re!("^(?:공포|시행|발효)").test(from);
            let year = |date: &Date| date.get(Part::Year).is_some();
            if !law && (self.dates.iter().any(year) || re!(r"[았었였했됐]다").test(tail)) {
                return false;
            }
            let same = |term: &&Term| {
                let text = &self.sources[term.source].text;
                counted_from(before(text, term.start, 16), after(text, term.end, 12)) == Some(from)
            };
            self.terms.iter().filter(same).map(|term| term.amount).collect()
        } else {
            return false;
        };
        // 38개월 can be told as 3년, and 1년 is no other word for 3개월 or 6개월.
        let differs = |other: &&Amount| {
            other.unit == amount.unit
                && (other.value - amount.value).abs() >= amount.size.max(other.size) / 2.0
        };
        !periods.is_empty() && periods.iter().all(differs)
    }

    fn date(&self, figure: &Figure, date: &Date, part: Part) -> Answer {
        let dates = &self.dates;
        if dates::holds(date, part, dates) || self.is_day_of_report(figure, part) {
            return Answer::Held;
        }
        let named = dates.iter().any(|date| date.get(part).is_some());
        let (kind, relative) = match part {
            // 전년 is the year before one that is named, if any is.
            Part::Year if named => {
                let earlier = self.sources.iter().any(|source| source.text.contains("전년"));
                let own = date.get(part).map(|year| year + 1);
                if earlier && dates.iter().any(|date| date.get(part) == own) {
                    return Answer::Held;
                }
                (0, re!(r"올해|금년|당해|지난해|작년|내년"))
            }
            Part::Year => (1, re!(r"올해|금년|당해|지난해|작년|전년|내년")),
            _ => (2, re!(r"이달|지난달|다음\s?달|전월|당월|이날|당일|전날")),
        };
        let said = || self.sources.iter().any(|source| relative.test(&source.text));
        if *self.relative[kind].get_or_init(said) {
            return Answer::Held;
        }
        Answer::Unsupported(if part == Part::Year && !named { Reason::NoYear } else { Reason::Missing })
    }

    /// 구는 5일 이렇게 밝혔다: the day of the report is not in its source.
    fn is_day_of_report(&self, figure: &Figure, part: Part) -> bool {
        let report =
            re!(r"(?:밝혔|말했|전했|설명했|강조했|주장했|발표했|알렸|덧붙였|보도했|공개했)(?:다|고|으며)");
        let earlier = before(self.text, figure.range.start, 12);
        let alone = !re!(r"\d월\s?$").test(earlier);
        let after_speaker = re!(r"[은는이가]\s(?:지난\s|오는\s)?(?:\d{1,2}월\s?)?$").test(earlier);
        matches!(part, Part::Day | Part::Month)
            && report.test(self.text)
            && (after_speaker || alone && part == Part::Day)
    }

    fn clock(&self, minutes: u32, certain: bool) -> Answer {
        let mut clocks = self.sources.iter().flat_map(|source| source.readings());
        let held = clocks.any(|reading| match reading {
            Reading::Clock(other, sure) if certain && *sure => minutes == *other,
            Reading::Clock(other, _) => minutes % 720 == other % 720,
            _ => false,
        });
        if held { Answer::Held } else { Answer::Unsupported(Reason::Missing) }
    }

    /// Whether the two numbers of a score stand in the excerpts, whichever side comes first: in one piece, as
    /// the sum of the quarters or of two games, or apart, 해솔 3골, 가람 1골.
    /// `tail` is the text behind the score. A record prints the final score and seldom the one at half
    /// time, so nothing is said about 전반을 1-0으로 앞선 채.
    fn score(&self, goals: [u32; 2], tail: &str) -> Answer {
        let [a, b] = goals;
        let printed = |goal: u32| {
            let same = |reading: &Reading| match reading {
                Reading::Amount(amount) => amount.value == f64::from(goal),
                Reading::Label(label) => label.number == goal.to_string(),
                _ => false,
            };
            // The numbers of another score are no goals of this one.
            let whole = |figure: &&Figure| !matches!(figure.readings[..], [Reading::Score(_), ..]);
            let figures = self.sources.iter().flat_map(|source| &source.figures).filter(whole);
            figures.filter(|figure| figure.readings.iter().any(same)).count()
        };
        let apart = || printed(a) > usize::from(a == b) && printed(b) > 0;
        let between = re!(r"^\s?으?로\s(?:[가-힣]+\s){0,3}?(?:앞[섰서선]|뒤[졌진지])").test(tail)
            || re!(r"^\s?으?로\s(?:[가-힣]+\s){0,3}?(?:끝|마[쳤치친무])").test(tail)
                && re!(r"전반|쿼터|피리어드|\d(?:세트|회)|이닝").test(self.text);
        let held =
            between || re!(r"합계|합산|통산|종합|누적").test(self.text) || self.prints_pair(goals) || apart();
        if held { Answer::Held } else { Answer::Unsupported(Reason::Missing) }
    }

    /// Whether an excerpt prints two numbers as a score, or games whose scores make them.
    fn prints_pair(&self, [a, b]: [u32; 2]) -> bool {
        self.sources.iter().any(|source| {
            let pairs = re!(r"(?<!\d)(\d{1,3})\s?[-:대~]\s?(\d{1,3})(?!\d)").match_all(&source.text);
            let pairs: Vec<[u32; 2]> = pairs.iter().filter_map(both).collect();
            (0..pairs.len()).any(|from| {
                let sums = pairs[from..].iter().take(9).scan([0, 0], |sum, pair| {
                    *sum = [sum[0] + pair[0], sum[1] + pair[1]];
                    Some(*sum)
                });
                sums.into_iter().any(|sum| sum == [a, b] || sum == [b, a])
            })
        })
    }

    /// 5대4로 판결했다 beside 5-4 의견: no list knows every word for a vote or a game, so a pair that the
    /// excerpts print is one, whatever the sentence says about it.
    fn is_printed_pair(&self, figure: &Figure) -> bool {
        if !matches!(figure.readings[..], [Reading::Amount(_), ..]) {
            return false;
        }
        let pair =
            re!(r"^(\d{1,3})\s?[-:대]\s?(\d{1,3})(?!\d|[.,]\d)").exec(&self.text[figure.range.start..]);
        let pair = pair.or_else(|| {
            let earlier = before(self.text, figure.range.start, 6);
            let start =
                figure.range.start - re!(r"(?<![\d,.])\d{1,3}\s?[-:대]\s?$").exec(earlier)?.all().len();
            re!(r"^(\d{1,3})\s?[-:대]\s?(\d{1,3})(?!\d|[.,]\d)").exec(&self.text[start..])
        });
        pair.as_ref().and_then(both).is_some_and(|goals| self.prints_pair(goals))
    }

    /// Whether the excerpts hold a label. `None` when they have none of its kind.
    fn label(&self, label: &Label) -> Option<bool> {
        let same =
            self.sources.iter().flat_map(|source| source.labels()).filter(|other| other.kind == label.kind);
        let same = same.map(|other| other.number == label.number);
        // A driver of 67 is in the 60대.
        let group = label.number.parse::<f64>().ok().filter(|_| label.kind == "연령대");
        let ages = self.terms.iter().map(|term| term.amount).filter(|amount| amount.unit == Unit::Age);
        let ages = ages.filter_map(|age| group.map(|from| (from..from + 10.0).contains(&age.value)));
        same.chain(ages).reduce(|a, b| a || b)
    }

    /// 9회 beside 제9회.
    fn is_number_of(&self, amount: &Amount) -> bool {
        let Some(found) = re!(r"^(\d+)\s?([회차대])$").exec(&amount.text) else { return false };
        let is = |label: &Label| {
            Some(label.kind.as_str()) == found.get(2) && Some(label.number.as_str()) == found.get(1)
        };
        self.sources.iter().flat_map(|source| source.labels()).any(is)
    }
}

/// Whether a value stands only beside other names. For every place of the value there must be
/// another amount that bears all names shared with that place, and one more of the sentence.
fn beside_others<'t>(names: u128, hits: &[&Term], others: impl Iterator<Item = &'t &'t Term<'t>>) -> bool {
    let others = distinct(others.map(|other| other.shared & names));
    distinct(hits.iter().map(|hit| hit.shared & names))
        .iter()
        .all(|here| others.iter().any(|other| other != here && other & here == *here))
}

/// 최고, 최저 or 최대 after 3년 만에.
fn record(tail: &str) -> Option<&str> {
    re!(r"^\s?만[에의]?\s(최[가-힣])").exec(tail)?.get(1)
}

/// What a period counts from: a law (공포 후 6개월, 공포 3개월 뒤) or something that is to come (공장은 2년 뒤).
fn counted_from<'t>(earlier: &'t str, tail: &str) -> Option<&'t str> {
    if let Some(found) = re!(r"(공포|시행|발효)[가-힣]?\s?(?:이후|후|뒤)\s(?:약\s)?$").exec(earlier)
    {
        return found.get(1);
    }
    let later = re!(r"^\s?(?:(?:뒤|후)(?![가-힣]{2})|이?\s?(?:경과|지[나난]))").test(tail);
    let found = re!(r"(공포|시행|발효|[가-힣]+[은는이가])\s(?:약\s)?$").exec(earlier).filter(|_| later)?;
    found.get(1)
}

/// The two numbers of a score.
fn both(pair: &Caps) -> Option<[u32; 2]> {
    Some([pair.get(1)?.parse().ok()?, pair.get(2)?.parse().ok()?])
}

/// The dates of all excerpts, each once. A long table repeats its dates.
fn unique_dates(sources: &[Rc<Source>]) -> Vec<Date> {
    let mut seen = BTreeSet::new();
    let dates = sources.iter().flat_map(|source| source.dates.iter().copied());
    dates.filter(|date| seen.insert(date.key())).collect()
}

#[cfg(test)]
mod tests;

//! The amounts of all excerpts with the names that they share with the sentence, and their
//! order in time.

use super::parse::Amount;
use super::source::{Place, Source, counts, same_name};
use super::statistics::Statistic;
use journal_source::re;
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::OnceLock;

/// The names of a sentence. A set of them is a number with a bit for each.
pub(super) struct Vocabulary {
    names: Vec<String>,
    times: u128,
    dates: u128,
}

impl Vocabulary {
    pub fn new(words: impl IntoIterator<Item = String>) -> Self {
        let mut names: Vec<String> = vec![];
        for word in words {
            if names.len() < 128 && !names.contains(&word) {
                names.push(word);
            }
        }
        let times = (0..names.len()).filter(|i| is_time(&names[*i])).fold(0, |set, i| set | 1 << i);
        let date = |i: &usize| names[*i].starts_with(|c: char| c.is_ascii_digit());
        let dates = (0..names.len()).filter(date).fold(0, |set, i| set | 1 << i) & times;
        Self { names, times, dates }
    }
    /// The names of the sentence that one of these names repeats.
    pub fn shared(&self, words: &[String]) -> u128 {
        words.iter().fold(0, |set, word| set | self.like(word))
    }
    fn like(&self, word: &str) -> u128 {
        let alike = self.names.iter().enumerate().filter(|(_, name)| same_name(name, word));
        alike.fold(0, |set, (i, _)| set | 1 << i)
    }
    /// The names that say when.
    pub fn times(&self) -> u128 {
        self.times
    }
    /// The names of times that are numbers: 2024년 and no 전년.
    pub fn dates(&self) -> u128 {
        self.dates
    }
}

/// An amount of the excerpts.
#[derive(Clone)]
pub(super) struct Term<'s> {
    pub amount: &'s Amount,
    pub place: &'s Place,
    /// The excerpt and the figure in it.
    pub source: usize,
    pub figure: usize,
    /// The names that the sentence has too.
    pub shared: u128,
    /// Those of them that are its own and no names of an earlier amount.
    pub own: u128,
    /// Another figure of the sentence has this value.
    pub printed: u128,
    /// 합계, 총예산, 전체 학생.
    pub total: bool,
    /// It can take part in a calculation.
    pub base: bool,
    pub dated: bool,
    pub end: usize,
    pub start: usize,
    /// The calendar year beside it, once a sentence with 지난해 asks.
    pub calendar: OnceLock<Option<u32>>,
}

pub(super) fn terms<'s>(sources: &'s [Rc<Source>], vocabulary: &Vocabulary) -> Vec<Term<'s>> {
    let mut known: HashMap<&str, (u128, bool)> = HashMap::new();
    let mut look = |name: &'s str| {
        let total = re!(r"^(?:총|합계|소계|누계|전체|재적|재석|정원)|합계$");
        *known.entry(name).or_insert_with(|| (vocabulary.like(name), total.test(name)))
    };
    let mut terms = vec![];
    for (source, excerpt) in sources.iter().enumerate() {
        for (figure, (found, place)) in excerpt.figures.iter().zip(&excerpt.places).enumerate() {
            let names = place.names.iter().chain(&place.after);
            let shared = names.fold(0, |set, name| set | look(name).0);
            let own = &place.names[place.names.len() - place.own..];
            let total = own.iter().any(|name| look(name).1);
            let own = own.iter().chain(&place.after).fold(0, |set, name| set | look(name).0);
            terms.extend(found.amounts().map(|amount| Term {
                amount,
                place,
                source,
                figure,
                shared,
                own,
                printed: 0,
                // A year is no amount, and neither is a day or an age group.
                base: counts(found) && !excerpt.again && place.statistic == Statistic::No,
                dated: found.date().is_some(),
                total,
                start: found.range.start,
                end: found.range.end,
                calendar: OnceLock::new(),
            }));
        }
    }
    terms
}

/// Each set once. The rows of a table mostly repeat the last one.
pub(super) fn distinct(sets: impl IntoIterator<Item = u128>) -> BTreeSet<u128> {
    let mut last = None;
    sets.into_iter().filter(|set| last.replace(*set) != Some(*set)).collect()
}

/// The sets that are not inside another one. A term with fewer names of the sentence than a
/// rival stands beside another item.
pub(super) fn largest(sets: impl IntoIterator<Item = u128>) -> BTreeSet<u128> {
    let sets = distinct(sets);
    // So many different sets single nothing out.
    if sets.len() > 400 {
        return sets;
    }
    sets.iter().filter(|a| !sets.iter().any(|b| *b != **a && *a & b == **a)).copied().collect()
}

impl Term<'_> {
    pub fn is(&self, other: &Term) -> bool {
        (self.source, self.figure) == (other.source, other.figure)
    }
    pub fn same_line(&self, other: &Term) -> bool {
        (self.source, self.place.line) == (other.source, other.place.line)
    }
    /// The amount for the editor with its sign.
    pub fn text(&self) -> String {
        if self.amount.value < 0.0 { format!("-{}", self.amount.text) } else { self.amount.text.clone() }
    }
    /// The amount with its year, 8,120백만원(2024년). An editor sees that 지난해 is another one.
    pub fn dated_text(&self) -> String {
        self.year().map_or(self.text(), |year| format!("{}({year})", self.text()))
    }
    /// The one year that its row and column say, or the words right before it.
    pub fn year(&self) -> Option<&str> {
        let Place { names, own, table, .. } = self.place;
        let near = if table.is_some() { &names[..] } else { &names[names.len().saturating_sub(*own)..] };
        let mut years = near.iter().filter(|name| re!(r"^(?:19|20)\d\d년$").test(name));
        let year = years.next()?;
        years.all(|other| other == year).then_some(year)
    }
    /// The year that stands right before an amount in a text. The date of a title before it,
    /// (2026년 2월 발표), is another matter.
    pub fn year_right_before(&self) -> Option<&str> {
        let Place { names, own, table, .. } = self.place;
        // The year of an earlier amount is no word of this one.
        let last = names.last().filter(|_| table.is_none() && *own > 0)?;
        re!(r"^(?:19|20)\d\d년$").test(last).then_some(last)
    }
}

/// A term with its item and its time, for comparing many of them.
pub(super) struct Series<'t> {
    pub term: &'t Term<'t>,
    item: BTreeSet<&'t str>,
    when: When,
}

impl<'t> Series<'t> {
    pub fn new(term: &'t Term<'t>) -> Self {
        let names = term.place.names.iter().map(String::as_str);
        let item = names.filter(|name| !is_time(name) && !is_filler(name)).collect();
        Self { term, item, when: When::of(&term.place.names) }
    }
    /// Whether two amounts differ in time only.
    pub fn same_item(&self, other: &Self) -> bool {
        let inside = |a: &Self, b: &Self| a.item.iter().all(|a| b.item.iter().any(|b| same_name(a, b)));
        inside(self, other) || inside(other, self)
    }
    pub fn year(&self) -> Option<u32> {
        self.when.date[0]
    }
    /// The order in time, if the names or the words between the two say it.
    pub fn compare(&self, other: &Self, sources: &[Rc<Source>]) -> Option<Ordering> {
        let order = self.when.compare(&other.when);
        if order.is_some() {
            return order;
        }
        let (a, b) = (self.term, other.term);
        let (first, last, order) =
            if a.start < b.start { (a, b, Ordering::Less) } else { (b, a, Ordering::Greater) };
        let from_to = first.same_line(last) && last.place.column == first.place.column + 1 && {
            let gap = &sources[first.source].text[first.end..last.start];
            re!(r"^\s?에서\s|→|⇒|➜|->|=>").test(gap)
        };
        from_to.then_some(order)
    }
}

const EARLIER: &str = "전년|지난해|작년|전월|지난달|전분기|직전|당초|기존|현행|종전|이전|예년|과거";
const NOW: &str = "올해|금년|당해|변경|개정|조정|이번|현재|당월|이달";
const LATER: &str = "내년|향후|목표|다음";

pub(super) fn is_time(name: &str) -> bool {
    re!(r"^\d+(?:년|분기|월|일|회|차|기|단계|주차)$|^\d+:\d\d$").test(name)
        || re!(format!("^(?:{EARLIER}|{NOW}|{LATER})")).test(name)
}

/// Words beside an amount that name no item.
fn is_filler(name: &str) -> bool {
    re!(r"^(?:대비|동기|동월|같은|기간|증가|감소|증감|상승|하락|늘어|줄어|에서|으로|기준|약|각각|이던|이었|지난|최근|높|낮|많|적은|비해|보다)")
        .test(name)
}

/// When an amount holds: the numbers of its date from the year on, and a word such as 전년.
#[derive(Debug, Default, PartialEq)]
struct When {
    date: [Option<u32>; 5],
    word: Option<i8>,
}

impl When {
    fn of(names: &[String]) -> Self {
        let mut when = Self::default();
        for name in names {
            if let Some(found) = re!(r"^(\d+)(년|분기|월|일|회|차|기|단계|주차)$").exec(name) {
                let place = match found.get(2) {
                    Some("년") => 0,
                    Some("분기" | "월") => 1,
                    Some("일") => 2,
                    _ => 4,
                };
                let number = found.get(1).and_then(|n| n.parse::<u32>().ok());
                let months = if found.get(2) == Some("분기") { 3 } else { 1 };
                when.date[place] = number.map(|n| n.saturating_mul(months));
            } else if let Some(clock) = re!(r"^(\d+):(\d\d)$").exec(name) {
                let part = |group| clock.get(group).and_then(|n| n.parse::<u32>().ok());
                when.date[3] = part(1).zip(part(2)).map(|(hours, minutes)| hours * 60 + minutes);
            } else {
                for (words, order) in [
                    (re!(format!("^(?:{EARLIER})")), -1),
                    (re!(format!("^(?:{NOW})")), 0),
                    (re!(format!("^(?:{LATER})")), 1),
                ] {
                    if words.test(name) {
                        when.word = Some(order);
                    }
                }
            }
        }
        when
    }
    fn compare(&self, other: &Self) -> Option<Ordering> {
        for (a, b) in self.date.iter().zip(&other.date) {
            match (a, b) {
                (Some(a), Some(b)) if a != b => return Some(a.cmp(b)),
                (Some(_), None) | (None, Some(_)) => break,
                _ => {}
            }
        }
        let word = |when: &Self| when.word.unwrap_or(0);
        Some(word(self).cmp(&word(other))).filter(|order| order.is_ne())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(a: &str, b: &str) -> Option<Ordering> {
        let when = |names: &str| When::of(&names.split(' ').map(str::to_owned).collect::<Vec<_>>());
        when(a).compare(&when(b))
    }

    #[test]
    fn dates_and_words_put_amounts_in_order() {
        for (a, b) in [
            ("예산 2024년", "예산 2025년"),
            ("2024년 4분기", "2025년 1분기"),
            ("9월", "10월"),
            ("예산 전년", "예산"),
            ("당초", "변경"),
            ("6:00", "12:00"),
            ("8회", "9회"),
            ("올해", "내년"),
        ] {
            assert_eq!(order(a, b), Some(Ordering::Less), "{a} {b}");
            assert_eq!(order(b, a), Some(Ordering::Greater), "{b} {a}");
        }
        for (a, b) in [("가동", "나동"), ("2024년", "2024년"), ("2024년", "3월"), ("올해", "신청")]
        {
            assert_eq!(order(a, b), None, "{a} {b}");
        }
    }

    #[test]
    fn a_smaller_set_of_names_belongs_to_another_item() {
        assert_eq!(largest([0b01, 0b11, 0b100, 0]).into_iter().collect::<Vec<_>>(), [0b11, 0b100]);
        assert_eq!(largest([0, 0]).into_iter().collect::<Vec<_>>(), [0]);
    }
}

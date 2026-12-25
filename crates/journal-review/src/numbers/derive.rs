//! Finds one step of arithmetic that leads from the excerpts to a figure.
//!
//! A long excerpt holds a pair of amounts for nearly every value. So a pair counts only when its
//! names, its place and its order in time fit the words of the sentence. A pair that fits in
//! value but not surely in its words gives neither a calculation nor a note.

use super::cues::{Cue, cue_after, cue_anywhere, cue_before};
use super::dates::Date;
use super::lists::{Kind, lists};
use super::parse::{Amount, Bound, Figure, Label, Reading};
use super::source::{Source, words};
use super::statistics::Statistic;
use super::terms::{Series, Term, Vocabulary, largest};
use super::units::Unit;
use journal_source::js::{Re, after, unique};
use journal_source::re;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::rc::Rc;

/// Among this many amounts a pair needs no names.
const FEW: usize = 6;
/// More amounts than this cannot be told apart by their names.
const MOST: usize = 60;

/// Whether a value supports a figure as written, exactly or as a rounded value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Match {
    Same,
    Rounded,
}

impl Amount {
    /// Compare the sizes of two values. The signs are compared elsewhere.
    pub fn agrees(&self, value: f64) -> Option<Match> {
        let (own, value) = (self.value.abs(), value.abs());
        let error = (value - own).abs();
        if error <= 1e-9 * own.max(value).max(1.0) {
            return Some(Match::Same);
        }
        let tenth = own * 0.1;
        let half = self.step / 2.0;
        let within = match self.bound {
            Bound::AtLeast => value > own && error < self.coarse_step().max(tenth),
            Bound::AtMost => value < own && error <= tenth,
            Bound::About => error <= (self.coarse_step() / 2.0).min(tenth),
            // 전용 84.97㎡ is always called 84㎡.
            Bound::Exact if self.unit == Unit::Area && !self.rounded && value > own && error < self.step => {
                true
            }
            // Half up, or cut off when the difference is tiny: 3,214.8억 as 3,214억.
            // A sentence also rounds an average of 421.3명 to 421명.
            Bound::Exact if self.rounded || value.fract() != 0.0 => {
                let near =
                    if value > own { error < half * (1.0 - 1e-9) } else { error <= half * (1.0 + 1e-9) };
                let cut =
                    !matches!(self.unit, Unit::Percent | Unit::Point) && error < self.step.min(own * 0.002);
                near && error <= tenth || cut
            }
            Bound::Exact => false,
        };
        within.then_some(Match::Rounded)
    }
    /// The step of a round figure: 100 for 1,200 and 10,000 for 5만.
    fn coarse_step(&self) -> f64 {
        let (mut step, own) = (self.step, self.value.abs());
        while step > 0.0 && step < own && (own / (step * 10.0)).fract().abs() < 1e-9 {
            step *= 10.0;
        }
        step
    }
}

/// What the excerpts say about a figure that they do not print.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Step {
    /// The calculation for the editor.
    Found(String),
    /// A calculation fits, but the words do not say that it is the right one.
    Unsure,
    None,
}

impl Step {
    fn or(self, other: impl FnOnce() -> Self) -> Self {
        match self {
            Self::Found(_) => self,
            Self::Unsure => match other() {
                Self::None => self,
                other => other,
            },
            Self::None => other(),
        }
    }
    fn weak(self, weak: bool) -> Self {
        if weak && self != Self::None { Self::Unsure } else { self }
    }
}

/// The calculations that fit, by the values that they use.
#[derive(Default)]
struct Fits {
    /// By their words without the years of the values.
    sure: BTreeMap<String, String>,
    unsure: bool,
}

impl Fits {
    fn add(&mut self, how: Option<String>, sure: bool) {
        match how {
            Some(how) if sure => {
                let plain = re!(r"\(\d{4}년\)").replace_all(&how, |_| String::new());
                // The same values of two years: no year can be named.
                let shown = self.sure.entry(plain.clone()).or_insert_with(|| how.clone());
                if *shown != how {
                    *shown = plain;
                }
            }
            how => self.unsure |= how.is_some(),
        }
    }
    /// Several calculations that fit are chance.
    fn settle(self) -> Step {
        match (self.sure.len(), self.unsure) {
            (1, _) => Step::Found(self.sure.into_values().next().unwrap_or_default()),
            (0, false) => Step::None,
            _ => Step::Unsure,
        }
    }
}

/// The figure to explain, the words around it and the amounts of the excerpts.
pub(super) struct Goal<'a> {
    pub amount: &'a Amount,
    pub sentence: &'a str,
    /// The words since the amount before it, and the words after it.
    pub gap: &'a str,
    /// The words before it with the amounts between them.
    pub lead: &'a str,
    pub tail: &'a str,
    /// The names beside the figure, and those of the whole sentence.
    pub own: u128,
    pub all: u128,
    /// The word after the figure: 40%가 반대했다.
    pub after: u128,
    pub vocabulary: &'a Vocabulary,
    /// The place of the figure among the figures of the sentence.
    pub bit: u128,
    /// The places of the two amounts in 48억 원에서 61억 원으로.
    pub route: Option<(u128, u128)>,
    /// The places of the two amounts before the figure.
    pub last_two: Option<(u128, u128)>,
    pub sources: &'a [Rc<Source>],
    pub terms: &'a [Term<'a>],
}

/// Among so many amounts one pair is chance. The names of the sentence may still mean one.
fn too_many(named: bool) -> Step {
    if named { Step::Unsure } else { Step::None }
}

/// How well an amount fits as the whole of a part.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Whole {
    Named,
    Likely,
    Possible,
}

type Terms<'t> = Vec<&'t Term<'t>>;

impl<'a> Goal<'a> {
    fn says(&self, cue: &Re) -> bool {
        cue.test(self.sentence)
    }
    fn is(&self, value: f64, how: impl FnOnce() -> String) -> Option<String> {
        let sign = if self.amount.agrees(value)? == Match::Same { "=" } else { "≒" };
        Some(format!("{} {sign} {}", how(), self.amount.text))
    }

    pub fn derive(&self) -> Step {
        let (cue, near) = self.cue();
        let first = match self.amount.unit {
            Unit::Percent => self.lower_risk(cue, near).or(|| self.percent(cue, near)),
            Unit::Times => self.times(cue),
            _ => self.difference(cue).weak(!near),
        };
        first
            .or(|| self.sum())
            .or(|| self.rest())
            .or(|| self.per_or_product())
            .or(|| self.time_between())
            .or(|| self.count())
    }

    /// The cue of the figure, and whether it stands beside it.
    fn cue(&self) -> (Cue, bool) {
        let near = match cue_before(self.gap, self.amount.sign) {
            Cue::None => cue_after(self.tail),
            cue => cue,
        };
        if near != Cue::None {
            return (near, true);
        }
        (cue_anywhere(self.sentence), false)
    }

    /// The amounts whose unit and value pass a test.
    fn fitting(&self, test: impl Fn(&Amount) -> bool) -> Terms<'a> {
        self.terms.iter().filter(|term| term.base).filter(|term| test(term.amount)).collect()
    }
    /// The amounts that stand beside the names of the figure, or beside those of the sentence.
    fn named(&self, terms: &[&'a Term<'a>], names: u128) -> Terms<'a> {
        let pick = |names: u128| -> Terms<'a> {
            let sets = largest(terms.iter().map(|term| term.shared & names));
            terms.iter().copied().filter(|term| sets.contains(&(term.shared & names))).collect()
        };
        let own = pick(self.own & names);
        if own.len() < terms.len() { own } else { pick(self.all & names) }
    }
    /// Whether another figure of the sentence has this value.
    fn printed(&self, term: &Term) -> bool {
        term.printed & !self.bit != 0
    }
    /// The amounts beside the names, and those that the sentence prints.
    fn named_or_printed(&self, terms: &[&'a Term<'a>], names: u128) -> Terms<'a> {
        let mut found = self.named(terms, names);
        if found.len() < terms.len() {
            let known: HashSet<_> = found.iter().map(|term| (term.source, term.figure)).collect();
            let new = |term: &&&Term| !known.contains(&(term.source, term.figure));
            let more: Terms =
                terms.iter().filter(|term| self.printed(term)).filter(new).copied().take(MOST).collect();
            found.extend(more);
        }
        found
    }
    /// Units that one step leads to the unit of the figure.
    fn same_unit(&self, amount: &Amount) -> bool {
        match self.amount.unit {
            Unit::Point => matches!(amount.unit, Unit::Percent | Unit::Bare),
            unit => unit.fits(amount.unit),
        }
    }

    // One step from two amounts of one unit.

    fn difference(&self, cue: Cue) -> Step {
        let minus = |a: &Term, b: &Term| {
            let (high, low) = if a.amount.value >= b.amount.value { (a, b) } else { (b, a) };
            let low_text =
                if low.amount.value < 0.0 { format!("({})", low.dated_text()) } else { low.dated_text() };
            self.is(high.amount.value - low.amount.value, || format!("{} - {low_text}", high.dated_text()))
        };
        let terms = || self.fitting(|amount| self.same_unit(amount));
        match cue {
            Cue::None => self.left_over(&terms()),
            Cue::Change(up) => self.change(&terms(), up, minus),
            Cue::Compare(high) if self.with_past() => self.change(&terms(), high, minus),
            Cue::Compare(high) => self.compare(&terms(), high, minus),
        }
    }

    /// 내국인 2만 2,440명 beside 모두 2만 6,400명 and 외국인 3,960명. The words do not say it, but
    /// an exact value of four digits is hardly chance among so few amounts.
    fn left_over(&self, terms: &[&'a Term<'a>]) -> Step {
        let digits = self.amount.value / self.amount.coarse_step();
        if digits < 1000.0 || terms.len() > FEW {
            return Step::None;
        }
        let exact = |a: &Term, b: &Term| {
            a.source == b.source
                && self.amount.agrees((a.amount.value - b.amount.value).abs()) == Some(Match::Same)
        };
        let any = terms.iter().enumerate().any(|(i, a)| terms[i + 1..].iter().any(|b| exact(a, b)));
        if any { Step::Unsure } else { Step::None }
    }

    /// 위험비 0.80: the risk is 20% lower. Only a sentence that tells of the fall of a risk can mean
    /// that, and among several ratios only the one whose item it names.
    fn lower_risk(&self, cue: Cue, near: bool) -> Step {
        let Some(item) = self.lower_risk_of(cue, near) else { return Step::None };
        let ratios: Terms = self.terms.iter().filter(|term| self.is_ratio(term)).collect();
        // 위험비 stands beside every ratio, so 위험 names none of them.
        let common = ["위험비", "발생률비", "상대위험도", "비교위험도"].map(str::to_owned);
        let item = self.vocabulary.shared(&words(&item, 0..item.len(), &[], true));
        let item = item & !self.vocabulary.shared(&common);
        let one = |terms: &[&'a Term<'a>]| {
            let first = *terms.first()?;
            terms.iter().all(|term| term.amount.value == first.amount.value).then_some(first)
        };
        let sets = largest(ratios.iter().map(|ratio| ratio.shared & item));
        let named: Terms =
            ratios.iter().copied().filter(|ratio| sets.contains(&(ratio.shared & item))).collect();
        let ratio = one(&ratios).or_else(|| one(&named).filter(|ratio| ratio.shared & item != 0));
        let how = |ratio: &'a Term<'a>| {
            self.is(100.0 * (1.0 - ratio.amount.value), || format!("1 - {}", ratio.text()))
        };
        ratio.filter(|ratio| ratio.amount.value < 1.0).and_then(how).map_or(Step::None, Step::Found)
    }

    /// Whether an amount is a ratio of risks. In hazard ratios of 0.70 (0.54-0.92) for stroke and 0.95
    /// (0.80-1.13) for cancer the name stands beside the first one only.
    fn is_ratio(&self, term: &Term) -> bool {
        let next = self.sources[term.source].places.get(term.figure + 1).map(|place| place.statistic);
        let has_interval = term.amount.step < 1.0 && next == Some(Statistic::Uncertainty);
        term.amount.unit == Unit::Bare
            && (term.place.statistic == Statistic::Ratio
                || term.place.statistic == Statistic::No && has_interval)
    }

    /// The words that name the risk, if the figure says how much it fell: 사망 위험을 20% 낮췄다, 20%의
    /// 사망 위험 감소, 예방 효과는 20%. 통증이 20% 줄었다 tells of no risk, and 사망률은 20%였다 of no fall.
    fn lower_risk_of(&self, cue: Cue, near: bool) -> Option<String> {
        const RISK: &str = r"(?:위험|(?<!(?:매출|비용|수익|소득)\s?)발생|발병|사망|재발|입원|감염)(?:\s?위험)?(?:도|성|률|율)?";
        const FALL: &str = "(?:낮|줄[이인어었여였]|감소|떨어)";
        const ABOUT: &str = r"^(?:나|이나)?(?:\s?(?:가량|정도|쯤|가까이|이상|넘게))?";
        const WORDS: &str = r"(?:(?!커|높|뛰|늘)[가-힣]+(?<![은는이가을를의에서로도고])\s){0,3}";
        // 환자의 20%가 are a share, and 사망률이 20%로 or 20%까지 떨어졌다 ends there.
        let level = re!(r"^(?:[은는가]\s|으?로(?![가-힣]))").test(self.tail)
            || self.tail.starts_with("까지") && !re!(r"[을를]\s?(?:약\s|최대\s)?$").test(self.gap);
        if level {
            return None;
        }
        // 신약은 | 심부전 입원을
        let from = |start: usize| {
            let topics = re!(r"[은는이가]\s").match_all(&self.gap[..start]);
            &self.gap[topics.last().map_or(0, |topic| topic.end())..]
        };
        let after =
            re!(format!(r"{ABOUT}\s(?:덜|적게)\s{RISK}|{ABOUT}\s예방[하했한할]|^의\s{WORDS}{RISK}\s{FALL}"));
        if let Some(found) = after.exec(self.tail) {
            let last = self.gap.trim_end().rfind(' ').unwrap_or(0);
            return Some(format!("{} {}", from(last), found.all()));
        }
        let rate = re!(format!(
            r"(?:{RISK}\s?(?:감소|억제)|예방)\s?(?:효과|효능|폭|정도|비율|율|률)[은는이가도]\s(?:약|최대|평균|무려)?\s?$"
        ));
        // Between the risk and the figure stands nothing else that can fall: 위험이 큰 환자의 통증이 20%.
        let risk = re!(format!(r"{RISK}[은는이가을를도]\s(?:[가-힣]+(?<![은는이가을를도의])\s){{0,4}}$"));
        let falls = || match cue {
            Cue::Change(Some(up)) | Cue::Compare(Some(up)) if near => !up,
            _ => re!(format!(r"{ABOUT}\s{WORDS}{FALL}")).test(self.tail),
        };
        let found = rate.exec(self.gap).or_else(|| risk.exec(self.gap).filter(|_| falls()))?;
        Some(from(found.start()).to_owned())
    }

    /// A share, or a change in percent: (new - old) ÷ old.
    fn percent(&self, cue: Cue, near: bool) -> Step {
        let terms = self.fitting(|amount| {
            !matches!(amount.unit, Unit::Percent | Unit::Point | Unit::Times) && amount.value > 0.0
        });
        let rate = |old: &Term, new: &Term| {
            let (old_value, new_value) = (old.amount.value, new.amount.value);
            let (high, low) = if new_value >= old_value { (new, old) } else { (old, new) };
            self.is(100.0 * (new_value - old_value) / old_value, || {
                format!("({} - {}) ÷ {}", high.dated_text(), low.dated_text(), old.dated_text())
            })
        };
        let left = |old: &Term, new: &Term| {
            self.is(100.0 * new.amount.value / old.amount.value, || {
                format!("{} ÷ {}", new.dated_text(), old.dated_text())
            })
        };
        // 절반으로 줄었다 and 지난해의 80% name what is left.
        let of_past = re!(r"(?:지난해|작년|전년|전월|전분기|당초|\d년\s?전)[가-힣\s]{0,8}의\s?(?:약\s?)?$")
            .test(self.gap);
        let after = re!(r"^\s?(?:으로|로)\s?(?:더\s|크게\s)?").exec(self.tail).map(|c| cue_after(c.rest()));
        if let Some(Cue::Change(up)) = after {
            return self.change(&terms, up, left);
        }
        if of_past {
            // 지난해 신청자의 70% can be a share within that year too.
            return self.change(&terms, None, left).or(|| self.share(&terms));
        }
        match cue {
            Cue::Change(up) if near => self.change(&terms, up, rate),
            Cue::Compare(high) if near && high.is_some() && self.with_past() => {
                self.change(&terms, high, rate)
            }
            Cue::Compare(high) if near && high.is_some() => self.compare(&terms, high, rate),
            Cue::Change(up) => self.share(&terms).or(|| self.change(&terms, up, rate).weak(true)),
            _ => self.share(&terms),
        }
    }

    fn times(&self, cue: Cue) -> Step {
        let terms = self.fitting(|amount| amount.unit != Unit::Times && amount.value > 0.0);
        let ratio = |old: &Term, new: &Term| {
            let value = new.amount.value / old.amount.value;
            let same = old.amount.unit.fits(new.amount.unit) && value >= 1.0;
            self.is(value, || format!("{} ÷ {}", new.dated_text(), old.dated_text())).filter(|_| same)
        };
        let either = |a: &Term, b: &Term| {
            if a.amount.value <= b.amount.value { ratio(a, b) } else { ratio(b, a) }
        };
        // 두 배로 늘었다
        let after = re!(r"^\s?(?:으로|로|가\s?넘게|넘게|가량|정도|이상)\s?")
            .exec(self.tail)
            .map(|c| cue_after(c.rest()));
        match after.filter(|cue| *cue != Cue::None).unwrap_or(cue) {
            Cue::Change(Some(false)) => Step::None,
            Cue::Change(Some(true)) => self.change(&terms, Some(true), ratio),
            _ => self.change(&terms, None, ratio).or(|| self.compare(&terms, None, either)),
        }
    }

    /// Whether the words before the figure compare it with an earlier time.
    fn with_past(&self) -> bool {
        re!(r"(?:전년|지난해|작년|전월|지난달|전분기|직전|당초|기존|종전|예년|\d\s?(?:년|개월|달|분기)\s?전|동기|같은\s기간)[가-힣\s]{0,10}(?:보다|대비|비해|견줘)")
            .test(self.gap)
            || re!(r"^\s?전[가-힣\s]{0,8}(?:보다|대비|비해)").test(self.gap)
    }

    /// Two amounts of one item at two times, the earlier one first.
    fn change(
        &self,
        terms: &[&'a Term<'a>],
        up: Option<bool>,
        how: impl Fn(&Term, &Term) -> Option<String>,
    ) -> Step {
        let goes = |old: &Term, new: &Term| match new.amount.value.total_cmp(&old.amount.value) {
            Ordering::Greater => up != Some(false),
            Ordering::Less => up != Some(true),
            Ordering::Equal => false,
        };
        let mut fits = Fits::default();
        // 48억 원에서 61억 원으로 names both amounts.
        if let Some((from, to)) = self.route {
            let at = |bit: u128| terms.iter().filter(move |term| term.printed & bit != 0).take(FEW);
            for (old, new) in at(from).flat_map(|old| at(to).map(move |new| (old, new))) {
                fits.add(how(old, new).filter(|_| goes(old, new)), true);
            }
            if at(from).next().is_some() && at(to).next().is_some() {
                return fits.settle();
            }
        }
        // 봄 학기 120명, 가을 학기 150명으로 30명 늘었다
        if let Some((from, to)) = self.last_two {
            let at = |bit: u128| terms.iter().filter(move |term| term.printed & bit != 0).take(FEW);
            for (old, new) in at(from).flat_map(|old| at(to).map(move |new| (old, new))) {
                fits.add(how(old, new).filter(|_| goes(old, new)), true);
            }
            if !fits.sure.is_empty() {
                return fits.settle();
            }
        }
        let named = self.named(terms, !self.vocabulary.times());
        if named.len() > MOST {
            return too_many(named.len() < terms.len());
        }
        // A later clause can leave out the item, and then one of the two has the names.
        let all = terms.len() > named.len() && terms.len() <= FEW;
        for terms in [Some(&named[..]), all.then_some(terms)].into_iter().flatten() {
            let series: Vec<Series> = terms.iter().map(|term| Series::new(term)).collect();
            let mut comparable = false;
            for (i, a) in series.iter().enumerate() {
                for b in &series[i + 1..] {
                    let times = self.all & self.vocabulary.times();
                    let named = [a, b].iter().any(|one| named.iter().any(|term| term.is(one.term)))
                        || [a, b].iter().all(|one| one.term.shared & times != 0);
                    if a.term.is(b.term)
                        || !named
                        || !a.same_item(b)
                        || !a.term.amount.unit.fits(b.term.amount.unit)
                    {
                        continue;
                    }
                    comparable = true;
                    let (old, new) = match a.compare(b, self.sources) {
                        Some(Ordering::Less) => (a, b),
                        Some(_) => (b, a),
                        None => {
                            for (old, new) in [(a, b), (b, a)] {
                                fits.add(how(old.term, new.term).filter(|_| goes(old.term, new.term)), false);
                            }
                            continue;
                        }
                    };
                    if let Some(how) = how(old.term, new.term).filter(|_| goes(old.term, new.term))
                        && let Some(sure) = self.is_the_time(old, new, &series)
                    {
                        fits.add(Some(how), sure);
                    }
                }
            }
            if comparable {
                break;
            }
        }
        fits.settle()
    }

    /// Whether the sentence can mean these two times: `None` if not, and `false` if it does not
    /// say so.
    fn is_the_time(&self, old: &Series, new: &Series, series: &[Series]) -> Option<bool> {
        let family = || series.iter().filter(|other| other.same_item(old));
        let after = |a: &Series, b: &Series| a.compare(b, self.sources) == Some(Ordering::Less);
        let years = old.year().zip(new.year()).map(|(old, new)| new - old);
        if let Some(back) = re!(r"(\d+)년\s?(?:전|새|만에)[^\d]*$")
            .exec(self.lead)
            .and_then(|c| c.get(1)?.parse::<u32>().ok())
            && years.is_some_and(|years| years != back)
        {
            return None;
        }
        let last_year = re!(r"전년|지난해|작년").test(self.gap);
        if last_year && years.is_some_and(|years| years != 1) {
            return None;
        }
        let just_before = re!(r"전월|지난달|전분기|직전|한\s달").test(self.gap);
        if just_before && family().any(|other| after(old, other) && after(other, new)) {
            return None;
        }
        let times = self.all & self.vocabulary.times();
        let one_of = |one: &Series| one.term.shared & times;
        let named = |one: &Series| one_of(one).count_ones();
        let best = family().map(named).max().unwrap_or(0);
        let top = family().filter(|one| named(one) == best).count();
        if best > 0 && top < family().count() {
            // 2024년에는 전년보다 늘었다 ends in the named year.
            let dated = (one_of(old) & self.vocabulary.dates()) != 0;
            let (old, new) = (named(old) == best, named(new) == best);
            let ends = (last_year || just_before) && dated;
            return (if top > 1 { old && new } else { new || old && !ends }).then_some(true);
        }
        if self.printed(old.term) || self.printed(new.term) {
            return Some(true);
        }
        // Without a time the sentence speaks of the last one.
        let latest = !family().any(|other| after(new, other));
        if last_year && best == 0 && !latest {
            return None;
        }
        let beside = !family().any(|other| after(old, other) && after(other, new));
        let first = !family().any(|other| after(other, old));
        Some(latest && (beside || first))
    }

    /// Two items: 해솔읍은 누리읍보다 22명 많다, 두 동의 격차는 5억 원이다.
    fn compare(
        &self,
        terms: &[&'a Term<'a>],
        high: Option<bool>,
        how: impl Fn(&Term, &Term) -> Option<String>,
    ) -> Step {
        let compared = re!(r"([가-힣A-Za-z0-9]{2,})(?:\([^()]*\))?보다").match_all(self.sentence);
        let compared: Vec<String> =
            compared.iter().filter_map(|found| found.get(1)).map(str::to_owned).collect();
        let reference = self.vocabulary.shared(&compared);
        // 해솔읍보다 names one of the two, and the words beside the figure name the other.
        let mut named = self.named_or_printed(terms, u128::MAX);
        let others: Terms = terms.iter().copied().filter(|term| term.shared & reference != 0).collect();
        let sets = largest(others.iter().map(|term| term.shared & self.all));
        if named.len() <= MOST {
            let others = others.iter().filter(|term| sets.contains(&(term.shared & self.all)));
            let new = others.filter(|term| !named.iter().any(|t| t.is(term)));
            let new: Terms = new.copied().take(MOST).collect();
            named.extend(new);
        }
        if named.len() < 2 && terms.len() <= FEW {
            named = terms.to_vec();
        }
        if named.len() > MOST {
            return too_many(named.len() < terms.len());
        }
        let few = |term: &Term| {
            named.len() <= FEW || named.iter().filter(|other| other.source == term.source).count() <= FEW
        };
        let mut fits = Fits::default();
        for (i, a) in named.iter().enumerate() {
            for b in &named[i + 1..] {
                let (names_a, names_b) = (a.shared & self.all, b.shared & self.all);
                let both_named = names_a & !names_b != 0 && names_b & !names_a != 0;
                let both_printed = self.printed(a) && self.printed(b);
                let close = a.source == b.source && few(a) || named.len() <= FEW;
                // 정원 95 and 현원 83 in the row of totals
                let totals = a.total && b.total && a.same_line(b);
                let table = a.place.table.is_some() && b.place.table.is_some() && a.source == b.source;
                let aligned = !table || a.same_line(b) || a.place.column == b.place.column;
                if a.is(b)
                    || !a.amount.unit.fits(b.amount.unit)
                    || !aligned
                    || !(both_named || both_printed || close || totals)
                {
                    continue;
                }
                // The base is the one that stands before 보다, or else the smaller one of 많다.
                let base = match (a.shared & reference != 0, b.shared & reference != 0) {
                    (true, false) => Some((b, a)),
                    (false, true) => Some((a, b)),
                    _ => None,
                };
                let (item, base, known) = match (base, high) {
                    (Some((item, base)), _) => (item, base, true),
                    (None, Some(false)) if a.amount.value < b.amount.value => (a, b, false),
                    (None, Some(false)) => (b, a, false),
                    _ if a.amount.value > b.amount.value => (a, b, false),
                    _ => (b, a, false),
                };
                let goes = match high {
                    Some(high) if known => (item.amount.value > base.amount.value) == high,
                    _ => true,
                };
                fits.add(how(base, item).filter(|_| goes), both_named || both_printed || close);
            }
        }
        fits.settle()
    }

    /// 60명 ÷ 120명: the part stands beside the names of the sentence, and the whole beside the
    /// same names without the one that makes the part.
    fn share(&self, terms: &[&'a Term<'a>]) -> Step {
        // 재석의원의 64.7%가 찬성했다 names the part after the figure.
        let own = self.own | self.after;
        let mut parts = self.named_or_printed(terms, u128::MAX);
        for names in [own, self.all] {
            let sets = largest(terms.iter().map(|term| term.shared & names));
            let new = |term: &&&Term| {
                sets.contains(&(term.shared & names)) && !parts.iter().any(|part| part.is(term))
            };
            if parts.len() <= MOST && sets.len() < FEW && !sets.contains(&0) {
                let new: Terms = terms.iter().filter(new).copied().take(MOST + 1).collect();
                parts.extend(new);
            }
        }
        let singled = parts.len() < terms.len();
        let few = terms.len() <= FEW;
        if parts.len() > MOST {
            return too_many(singled);
        }
        // 선정 비율, 선정률.
        let measure = re!(r"([가-힣]{2,})(?:[률율]|\s?(?:비율|비중|몫))").match_all(self.gap);
        let measure = measure
            .last()
            .and_then(|found| found.get(1))
            .map(|word| self.vocabulary.shared(&[word.to_owned()]));
        let mut fits = Fits::default();
        for part in &parts {
            // 찬성률 45% beside a table of 신청 and 선정 is another subject.
            if part.place.table.is_some() && part.shared & self.all == 0 {
                continue;
            }
            let names = part.shared & if part.shared & own != 0 { own } else { self.all };
            let last = names.checked_ilog2().map_or(0, |bit| 1 << bit);
            let replaced = measure.filter(|measure| measure & names != 0).unwrap_or(last);
            let rest = names & !replaced;
            let place = |whole: &Term| {
                let together = part.source == whole.source;
                let column = part.place.column == whole.place.column;
                let kept = rest & !whole.shared == 0;
                if part.place.table.is_some() && whole.place.table == part.place.table && together {
                    // 처리 ÷ 접수 of one year
                    let of_time = column && rest & self.vocabulary.times() != 0 && kept;
                    // 신청자의 70%가 지원을 받았다 names both rows.
                    let (a, b) = (part.own & self.all, whole.own & self.all);
                    let both = column && a & !b != 0 && b & !a != 0;
                    return (part.same_line(whole) || whole.total && column || of_time || both)
                        .then_some(Whole::Likely);
                }
                let inside = part.place.names.len() > whole.place.names.len()
                    && part.place.names.starts_with(&whole.place.names)
                    && !whole.place.names.is_empty();
                if whole.total && (together || few) || inside && together {
                    Some(Whole::Named)
                } else if kept && (singled || few) {
                    Some(Whole::Likely)
                } else {
                    // The part has a name of its own: 산불 596건, 입산자 실화 171건.
                    (together && names & !part.own & !whole.shared == 0).then_some(Whole::Possible)
                }
            };
            let wholes = terms.iter().filter(|whole| {
                !whole.is(part)
                    && part.amount.unit.fits(whole.amount.unit)
                    && part.amount.value <= whole.amount.value
            });
            let wholes: Vec<_> = wholes.filter_map(|whole| Some((place(whole)?, whole))).collect();
            // 120명(일반 80명, 우선 40명): 80명 is no whole beside the 120명.
            let named = wholes.iter().any(|(place, _)| *place == Whole::Named);
            for (place, whole) in wholes.iter().filter(|(place, _)| !named || *place == Whole::Named) {
                let how = self.is(100.0 * part.amount.value / whole.amount.value, || {
                    format!("{} ÷ {}", part.dated_text(), whole.dated_text())
                });
                // One item at two times is no part and whole.
                let in_time = || {
                    let (part, whole) = (Series::new(part), Series::new(whole));
                    part.same_item(&whole) && part.compare(&whole, self.sources).is_some()
                };
                let how = how.filter(|_| whole.total || !in_time());
                fits.add(how, (singled || few) && *place != Whole::Possible);
            }
        }
        // 전체의 42.8%: the whole can be the largest amount of the excerpt, or the sum of a list.
        if few && re!(r"전체").test(self.lead) {
            for part in terms.iter().filter(|part| part.shared & self.all != 0) {
                let same =
                    |whole: &&&Term| whole.source == part.source && part.amount.unit == whole.amount.unit;
                let list: Vec<f64> = terms.iter().filter(same).map(|term| term.amount.value).collect();
                let largest = list.iter().copied().fold(0.0, f64::max);
                let wholes = [largest, list.iter().sum()];
                let share = |whole: &f64| self.amount.agrees(100.0 * part.amount.value / whole).is_some();
                fits.unsure |= wholes.iter().filter(|whole| **whole > part.amount.value).any(share);
            }
        }
        fits.settle()
    }

    // Other steps.

    /// The sum of a row, of a column or of the items that the sentence names.
    fn sum(&self) -> Step {
        if matches!(self.amount.unit, Unit::Point | Unit::Times) {
            return Step::None;
        }
        // Without a word such as 모두 only a whole list is added up, and nothing is rounded.
        let all = self.says(re!(
            r"모두|합[계쳐치친하한]|통틀|전체|누적|[상하]반기|더[하해한]|(?<![가-힣])총(?:\s|\d|액|계|원|인원|사업비|예산|수)"
        ));
        let terms = self.fitting(|amount| self.same_unit(amount));
        let items = |terms: &[&'a Term<'a>]| -> Terms<'a> {
            terms.iter().copied().filter(|term| !term.total && !term.place.part).collect()
        };
        let named = items(&self.named(&terms, !self.vocabulary.times()));
        let terms = items(&terms);
        let singled = named.len() < terms.len();
        let mut lists: Vec<Terms> = vec![];
        let mut rows: BTreeMap<(usize, usize), Terms> = BTreeMap::new();
        let mut columns: BTreeMap<(usize, Option<usize>, usize), Terms> = BTreeMap::new();
        for term in &named {
            rows.entry((term.source, term.place.line)).or_default().push(term);
            columns.entry((term.source, term.place.table, term.place.column)).or_default().push(term);
        }
        if singled || named.len() <= 30 {
            lists.push(named.clone());
        }
        // 교육비 15만 원(재료비 3만 원)을 더하면: one amount for each name
        let own: Terms = terms.iter().filter(|term| term.own & self.own != 0).copied().take(MOST).collect();
        let masks: BTreeSet<u128> = own.iter().map(|term| term.own & self.own).collect();
        if masks.len() == own.len() {
            lists.push(own);
        }
        // 상반기 names the first and the second quarter.
        let timed = |term: &&&Term| term.shared & self.all & self.vocabulary.times() != 0;
        lists.push(named.iter().filter(timed).copied().collect());
        lists.extend(rows.into_values().chain(columns.into_values()));
        let mut fits = Fits::default();
        for list in &lists {
            if list.len() < 2 || !self.adds_up(list) {
                continue;
            }
            let sum = list.iter().map(|term| term.amount.value).sum();
            let how = || {
                let texts: Vec<_> = list.iter().map(|term| term.dated_text()).collect();
                match &texts[..] {
                    [a, b, .., z] if texts.len() > 4 => format!("{a} + {b} + … + {z}"),
                    texts => texts.join(" + "),
                }
            };
            let exact = self.amount.agrees(sum) == Some(Match::Same);
            fits.add(self.is(sum, how).filter(|_| all || exact), all || list.len() > 2);
            // 긍정 평가를 합하면: two answers that stand side by side.
            if self.amount.unit == Unit::Percent && all && !singled && list.len() <= FEW {
                for pair in list.windows(2) {
                    let sum = pair[0].amount.value + pair[1].amount.value;
                    fits.add(
                        self.is(sum, || format!("{} + {}", pair[0].dated_text(), pair[1].dated_text())),
                        true,
                    );
                }
            }
        }
        fits.settle()
    }

    /// 2024년 100명 and 2025년 125명 are no 225명, unless the sentence adds up the years.
    fn adds_up(&self, list: &[&'a Term<'a>]) -> bool {
        let mut figures = list.iter().map(|term| (term.source, term.figure)).collect::<Vec<_>>();
        figures.dedup();
        if figures.len() < list.len() {
            return false;
        }
        // The change on the month and the change on the year make no sum.
        let bases: Vec<_> = list.iter().filter_map(|term| term.place.base).collect();
        if bases.windows(2).any(|pair| pair[0] != pair[1]) {
            return false;
        }
        // 100 ~ 200명 are two ends.
        let ends = list.windows(2).any(|pair| {
            let gap = pair[0].source == pair[1].source && pair[0].end <= pair[1].start;
            let gap =
                gap.then(|| after(&self.sources[pair[0].source].text[pair[0].end..pair[1].start], 0, 12));
            gap.is_some_and(|gap| re!(r"^[가-힣]{0,2}\s?(?:~|-|→|에서|부터)\s?$").test(gap))
        });
        if ends {
            return false;
        }
        let over_time = re!(
            r"누적|\d\s?(?:년|개월|달|분기|일|주)(?:간|\s?동안|\s?새)|통틀|부터|[년월일.]\s?~|들어|상반기|하반기|연간"
        );
        let series: Vec<Series> = list.iter().take(MOST).map(|term| Series::new(term)).collect();
        let in_time = series
            .windows(2)
            .all(|pair| pair[0].same_item(&pair[1]) && pair[0].compare(&pair[1], self.sources).is_some());
        !in_time || self.says(over_time)
    }

    /// 나머지 38%: what the shares of the sentence, or all shares of an excerpt, leave.
    fn rest(&self) -> Step {
        if self.amount.unit != Unit::Percent || !self.says(re!(r"나머지|그\s?외|이외|않|탈락|불합격"))
        {
            return Step::None;
        }
        let shares = self.fitting(|amount| amount.unit == Unit::Percent);
        let printed: Terms = shares.iter().copied().filter(|term| self.printed(term)).collect();
        let mut fits = Fits::default();
        for list in [printed, shares.into_iter().take(FEW + 1).collect()] {
            let texts = || list.iter().map(|term| term.dated_text()).collect::<Vec<_>>().join(" - ");
            let rest = 100.0 - list.iter().map(|term| term.amount.value).sum::<f64>();
            if !list.is_empty() && list.len() <= FEW && rest > 0.0 {
                fits.add(self.is(rest, || format!("100% - {}", texts())), true);
                if !fits.sure.is_empty() {
                    break;
                }
            }
        }
        fits.settle()
    }

    /// 3억 원 ÷ 2,000명 = 15만 원, 30만 원 × 200명 = 6천만 원, 1,000명 × 62% = 620명.
    fn per_or_product(&self) -> Step {
        if matches!(self.amount.unit, Unit::Bare | Unit::Percent | Unit::Point | Unit::Times) {
            return Step::None;
        }
        let amounts = self.fitting(|amount| self.amount.unit.fits(amount.unit));
        let counts = |amount: &Amount| {
            let time = matches!(amount.unit, Unit::Months | Unit::Minutes);
            (amount.unit.counts() || time) && amount.value > 0.0
        };
        let numbers = self.fitting(counts);
        let shares = self.fitting(|amount| amount.unit == Unit::Percent);
        let few = amounts.len() <= FEW && numbers.len() <= FEW;
        let near = |terms: Terms<'a>| if few { terms } else { self.named_or_printed(&terms, u128::MAX) };
        let mut numbers = near(numbers);
        // 7월 이용 2,480명(31일): a day that is a number of days
        let days = |term: &&Term| term.dated && term.amount.unit == Unit::Minutes;
        numbers.extend(self.terms.iter().filter(days).take(FEW));
        numbers.extend(self.named_or_printed(&shares, u128::MAX));
        let amounts = near(amounts);
        if amounts.len().min(numbers.len()) > MOST {
            return Step::None;
        }
        let each = self.says(re!(r"당|평균|씩|꼴"));
        // 4인 가구 100만 원 are 25만 원 for each of them.
        let household = |label: &Label| label.kind.starts_with("인가").then(|| label.number.parse().ok())?;
        let households: Vec<f64> =
            self.sources.iter().flat_map(|source| source.labels()).filter_map(household).collect();
        let rate = re!(r"당|씩|각|매[월년달주일]|월\s?\d");
        let rate: Vec<bool> = self.sources.iter().map(|source| rate.test(&source.text)).collect();
        let mut fits = Fits::default();
        for a in &amounts {
            for people in households.iter().filter(|people| each && **people > 0.0).take(FEW) {
                fits.add(self.is(a.amount.value / people, || format!("{} ÷ {people}", a.dated_text())), true);
            }
            for b in numbers.iter().filter(|b| !b.is(a)) {
                let sure = few || b.same_line(a);
                let table = a.place.table.is_some() && a.place.table == b.place.table && a.source == b.source;
                if !sure && !(table && a.place.column == b.place.column) {
                    continue;
                }
                let product = || format!("{} × {}", a.dated_text(), b.dated_text());
                if b.amount.unit == Unit::Percent {
                    let part = a.amount.value * b.amount.value / 100.0;
                    // People and things have no decimals.
                    let whole = if a.amount.unit.counts() { part.round() } else { part };
                    fits.add(self.is(whole, product), sure);
                    continue;
                }
                let number = b.amount.value / b.amount.size;
                // 4,830그루 and 1,150기 are both things.
                if a.amount.unit == b.amount.unit && a.amount.unit != Unit::Thing {
                    continue;
                }
                if each {
                    let how = || format!("{} ÷ {}", a.dated_text(), b.dated_text());
                    fits.add(self.is(a.amount.value / number, how), sure);
                }
                if rate[a.source] || rate[b.source] {
                    fits.add(self.is(a.amount.value * number, product), sure);
                }
            }
        }
        fits.settle()
    }

    /// 2019년 ~ 2026년 is 7년, or 8년 with both ends, and 11:20 ~ 13:20 is 2시간.
    fn time_between(&self) -> Step {
        let unit = self.amount.unit;
        if !matches!(unit, Unit::Months | Unit::Minutes) {
            return Step::None;
        }
        let during = self.amount.text.ends_with("주간")
            || re!(r"^\s?(?:간(?![가-힣])|동안|내내|연속|일정|코스|열[리린]|이어|진행)").test(self.tail);
        let later = re!(r"^\s?(?:만에|만의|만이)").test(self.tail);
        let mut fits = Fits::default();
        let mut add = |from: &Date, to: &Date, sure: bool| {
            let Some(span) = from.until(to, unit) else { return };
            let how = || format!("{} ~ {}", from.show(), to.show());
            let full = (span / self.amount.size).floor() * self.amount.size;
            // 40년 만에 also after 40 years and 7 months.
            let full = Some(full).filter(|full| later || span - full <= span * 0.1);
            // 3월 1일 ~ 3월 14일 are 2주간, with the first day and the last.
            let both = from.with_last(to, unit).filter(|_| during);
            let how = [Some(span), full, both].into_iter().flatten().find_map(|span| self.is(span, how));
            fits.add(how, sure);
        };
        let ranges = || self.sources.iter().flat_map(|source| &source.spans).filter(|span| span.range);
        if during && ranges().next().is_some() {
            for span in ranges().take(4 * MOST) {
                add(&span.from, &span.to, true);
            }
        } else {
            let dates =
                unique(self.sources.iter().flat_map(|source| source.dates.iter().copied()).take(FEW + 1));
            if dates.len() <= FEW {
                for (i, a) in dates.iter().enumerate() {
                    for b in &dates[i + 1..] {
                        add(a, b, dates.len() == 2);
                        add(b, a, dates.len() == 2);
                    }
                }
            }
            for span in self.sources.iter().flat_map(|source| &source.spans).take(4 * MOST) {
                add(&span.from, &span.to, span.range);
            }
        }
        if unit == Unit::Minutes {
            self.hours(&mut fits);
        }
        fits.settle()
    }

    fn hours(&self, fits: &mut Fits) {
        let show = |time: u32| format!("{}:{:02}", time / 60, time % 60);
        let clock = |figure: &Figure| {
            figure.readings.iter().find_map(|reading| match reading {
                Reading::Clock(minutes, _) => Some(*minutes),
                _ => None,
            })
        };
        for source in self.sources {
            let clocks: Vec<_> = source
                .figures
                .iter()
                .filter_map(|figure| Some((clock(figure)?, &figure.range)))
                .take(4 * MOST)
                .collect();
            for pair in clocks.windows(2) {
                let ((from, first), (to, last)) = (pair[0], pair[1]);
                let gap = &source.text[first.end..last.start];
                let range = re!(r"^\s?(?:[~\-]|부터|에서)\s?(?:오전\s?|오후\s?)?$").test(gap);
                // 23:30 ~ 익일 01:30
                let next = re!(r"익일|다음\s?날|이튿날").test(gap);
                if let Some(span) =
                    (to + if next { 1440 } else { 0 }).checked_sub(from).filter(|span| *span > 0)
                {
                    // Nobody says 2시간 55분 만에.
                    let span = f64::from(span);
                    let near = self.amount.size == 60.0
                        && (span - self.amount.value).abs() <= self.amount.value * 0.05;
                    if near && span != self.amount.value {
                        fits.add(
                            Some(format!("{} ~ {} ≒ {}", show(from), show(to), self.amount.text)),
                            range || clocks.len() == 2,
                        );
                        continue;
                    }
                    let how = self.is(span, || format!("{} ~ {}", show(from), show(to)));
                    fits.add(how, range || clocks.len() == 2);
                }
            }
        }
    }

    /// 세 곳 for a list of three. Only a list that says what it lists is a calculation.
    fn count(&self) -> Step {
        let number = self.amount.value;
        if !self.amount.unit.counts() || !(2.0..=30.0).contains(&number) {
            return Step::None;
        }
        let things = matches!(self.amount.unit, Unit::Thing | Unit::Case);
        let mut step = Step::None;
        for source in self.sources.iter().filter(|source| !source.again) {
            for list in source.lists.get_or_init(|| lists(source)) {
                let fits = match list.kind {
                    Kind::Named => true,
                    // 서울, 부산, 대구에서 열렸다 is no list of people.
                    Kind::Things => things,
                    Kind::Days => self.amount.unit == Unit::Case,
                    Kind::Properties => self.amount.text.ends_with("가지"),
                };
                // An amount of the unit beside a list would be its number.
                let beside = |unit: &Unit| self.amount.unit.fits(*unit);
                if !fits
                    || list.length as f64 != number
                    || list.kind != Kind::Properties && list.units.iter().any(beside)
                {
                    continue;
                }
                let head = list.head.clone().map_or(0, |head| {
                    self.vocabulary.shared(&words(&source.text, head, &source.figures, false))
                });
                let how = || Step::Found(format!("목록을 세면 {}", self.amount.text));
                let sure = head & self.all != 0 && list.kind != Kind::Properties;
                step = step.or(|| if sure { how() } else { Step::Unsure });
            }
        }
        step
    }
}

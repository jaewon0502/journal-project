//! Finds what an excerpt lists, so that 세 곳 can be counted.

use super::dates::Part;
use super::parse::{Figure, Reading, lines, within};
use super::source::Source;
use super::units::Unit;
use journal_source::js::{after, trim, unique};
use journal_source::re;
use std::collections::BTreeSet;
use std::ops::Range;

/// Lines or words of a source that can be counted.
pub(super) struct List {
    pub length: usize,
    pub kind: Kind,
    /// The words that say what it lists.
    pub head: Option<Range<usize>>,
    /// The units of the amounts in it.
    pub units: Vec<Unit>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Named,
    Things,
    Days,
    /// - 장소: 회관
    Properties,
}

pub(super) fn lists(source: &Source) -> Vec<List> {
    let text = &source.text;
    let (mut lists, mut head): (Vec<List>, _) = (vec![], None);
    let mut marked: Option<(char, List)> = None;
    let mut rows = (0, vec![]);
    for line in lines(text) {
        let words = &text[line.clone()];
        let inside = &source.figures[within(&source.figures, &line)];
        let counted = inside.iter().filter(|figure| figure.date().is_none()).flat_map(Figure::amounts);
        // 17번 and 402번 are names of bus lines.
        let counted = counted.filter(|amount| !amount.text.ends_with('번'));
        let units = unique(counted.map(|amount| amount.unit));
        let ruled = words.contains(['|', '\t']);
        let marker =
            re!(r"^\s*(?:([-•○◦ㅇ□▪*])|[①-⑳]|\d{1,2}[.)]\s|[가-하][.)]\s)").exec(after(text, line.start, 40));
        // - 장소: 회관 names one property, and not one of several things.
        let property = re!(r"^[^:]{1,20}:").test(after(text, line.start, 24));
        let kind = if property { Kind::Properties } else { Kind::Named };
        let mark = marker.as_ref().and_then(|marker| marker.get(1).unwrap_or("1").chars().next());
        match (&mut marked, mark) {
            (Some((last, list)), Some(mark)) if *last == mark && list.kind == kind => {
                list.length += 1;
                list.units.extend(&units);
            }
            _ => {
                let list = List { length: 1, kind, head: head.clone(), units: units.clone() };
                lists.extend(
                    std::mem::replace(&mut marked, mark.map(|mark| (mark, list))).map(|(_, list)| list),
                );
            }
        }
        if ruled {
            rows = (rows.0 + 1, unique(rows.1.into_iter().chain(units)));
            continue;
        }
        lists.extend(table(std::mem::take(&mut rows)));
        if marker.is_none() && !trim(words).is_empty() {
            head = Some(line.clone());
        }
        let colon = words.rfind(':').filter(|_| !inside.iter().any(is_clock));
        let name = colon.map(|at| line.start..line.start + at);
        let kind = if colon.is_some() { Kind::Named } else { Kind::Things };
        let items = re!(r"\s?(?:[·、]|,(?!\d))\s?").split(&words[colon.map_or(0, |at| at + 1)..]);
        // 가, 나와 다 has one more.
        let last = items.last().is_some_and(|last| re!(r"[가-힣](?:와|과|및|\s및)\s").test(last));
        let length = items.len();
        let list = |length, kind| List { length, kind, head: name.clone(), units: units.clone() };
        lists.push(list(length, kind));
        lists.extend(last.then(|| list(length + 1, kind)));
        let days = inside.iter().filter_map(Figure::date).filter(|(_, part)| *part == Part::Day);
        let days: BTreeSet<_> = days.map(|(date, _)| date.key()).collect();
        lists.push(list(days.len(), Kind::Days));
    }
    lists.extend(marked.map(|(_, list)| list));
    lists.extend(table(rows));
    lists.retain(|list| (2..=30).contains(&list.length));
    lists
}

/// The rows of a table below its header.
fn table((rows, units): (usize, Vec<Unit>)) -> Option<List> {
    Some(List { length: rows.checked_sub(1)?, kind: Kind::Things, head: None, units })
}

fn is_clock(figure: &Figure) -> bool {
    figure.readings.iter().any(|reading| matches!(reading, Reading::Clock(..)))
}

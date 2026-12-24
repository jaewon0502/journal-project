//! What the suggestions need to know about each registered source.

use super::budget::BudgetPassage;
use crate::period::Period;
use crate::phase::{Phase, budget_phase, revision_phase, source_phase};
use crate::source::Source;
use crate::terms::{Terms, Wanted, terms};
use journal_source::js::{is_space, nfkc, trim};
use journal_source::re;
use std::cell::OnceCell;
use std::collections::HashMap;

/// A source with its words and what its text says about itself.
pub(super) struct IndexedSource<'s> {
    pub source: &'s Source,
    pub words: Terms,
    pub heading: Terms,
    pub phase: Option<Phase>,
    pub revision: Option<Phase>,
    pub budget: Option<Phase>,
    /// `None` when the source names an interval.
    pub period: Option<Period>,
    /// The whole text without spaces.
    pub compact: String,
    /// Indexes into [`Index::slots`].
    pub title_slots: Vec<usize>,
    pub budget_passages: OnceCell<Vec<BudgetPassage>>,
}

impl<'s> IndexedSource<'s> {
    fn new(source: &'s Source) -> Self {
        let heading = source.heading();
        let content = format!("{heading} {}", source.excerpt);
        Self {
            source,
            words: terms(&content, true),
            heading: terms(&heading, true),
            phase: source_phase(source),
            revision: revision_phase(&source.version),
            budget: budget_phase(&format!("{} {}", source.locator, source.excerpt)),
            period: Period::read(&content),
            compact: nfkc(&content).replace(is_space, ""),
            title_slots: vec![],
            budget_passages: OnceCell::new(),
        }
    }
}

pub(crate) struct Index<'s> {
    pub(super) sources: Vec<IndexedSource<'s>>,
    /// The words that otherwise identical titles have in one place.
    pub(super) slots: Vec<Vec<String>>,
}

impl<'s> Index<'s> {
    /// Two otherwise identical titles can name different places, facilities or measurements.
    /// Keep a competing title in view when its excerpt also addresses the requested subject.
    pub fn new(sources: &'s [Source]) -> Self {
        let (mut slots, mut frames) = (Vec::<Vec<String>>::new(), HashMap::<Vec<String>, usize>::new());
        let sources = sources
            .iter()
            .map(|source| {
                let mut indexed = IndexedSource::new(source);
                let title = nfkc(source.title()).to_lowercase();
                let parts: Vec<String> =
                    re!(r"\s+").split(trim(&title)).into_iter().map(str::to_owned).collect();
                if !(2..=12).contains(&parts.len()) {
                    return indexed;
                }
                for (i, part) in parts.iter().enumerate() {
                    let mut frame = parts.clone();
                    frame[i].clear();
                    let slot = *frames.entry(frame).or_insert_with(|| {
                        slots.push(vec![]);
                        slots.len() - 1
                    });
                    if !slots[slot].contains(part) {
                        slots[slot].push(part.clone());
                    }
                    indexed.title_slots.push(slot);
                }
                indexed
            })
            .collect();
        Self { sources, slots }
    }

    /// The one word of each title slot that a claim names. Two forms of one name are one word.
    pub(super) fn asked(&self, claim: &Terms) -> Vec<Option<Wanted<'_>>> {
        self.slots.iter().map(|slot| asked_word(slot, claim)).collect()
    }
}

fn asked_word<'a>(slot: &'a [String], claim: &Terms) -> Option<Wanted<'a>> {
    let named: Vec<_> = slot.iter().map(|word| Wanted::new(word)).filter(|word| claim.finds(word)).collect();
    let first = named.iter().find(|wanted| claim.has(wanted.word)).or(named.first())?;
    let is_first = |wanted: &Wanted| wanted.word == first.word || wanted.is_same(first);
    (slot.len() >= 2 && named.iter().all(is_first)).then_some(*first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_that_differ_in_one_word_share_a_slot() {
        let source = |title: &str| Source { title: Some(title.into()), ..Source::default() };
        let sources = ["북구 도서관 현황", "남구 도서관 현황", "북구 공원 현황", "도서관"].map(source);
        let index = Index::new(&sources);
        assert_eq!(index.slots.iter().filter(|slot| slot.len() == 2).count(), 2);
        let asked = |claim: &str| -> Vec<String> {
            let words = index.asked(&terms(claim, false)).into_iter().flatten();
            words.map(|wanted| wanted.word.to_owned()).collect()
        };
        assert_eq!(asked("남구 도서관"), ["남구", "도서관"]);
        assert_eq!(asked("북구와 남구 공원"), ["공원"]);
    }

    #[test]
    fn a_slot_can_hold_another_form_of_the_name_asked_for() {
        let asked = |slot: &[&str], claim: &str| {
            let slot: Vec<String> = slot.iter().map(|word| (*word).to_owned()).collect();
            asked_word(&slot, &terms(claim, false)).map(|wanted| wanted.word.to_owned())
        };
        assert_eq!(asked(&["부산광역시", "서울특별시"], "서울 도서관").as_deref(), Some("서울특별시"));
        assert_eq!(asked(&["서울특별시", "서울"], "서울 도서관").as_deref(), Some("서울"));
        // One short form of two ministries, and two places.
        assert_eq!(asked(&["산업통상부", "산업통상자원부"], "산업부 대책"), None);
        assert_eq!(asked(&["부산광역시", "서울특별시"], "서울과 부산"), None);
        assert_eq!(asked(&["서울특별시"], "서울"), None);
    }
}

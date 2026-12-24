//! What the suggestions need to know about each registered source.

use super::budget::BudgetPassage;
use crate::period::Period;
use crate::phase::{Phase, budget_phase, revision_phase, source_phase};
use crate::source::Source;
use crate::terms::{Terms, terms};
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

    /// The one word of each title slot that a claim names.
    pub(super) fn asked(&self, claim: &Terms) -> Vec<Option<&String>> {
        let only_named = |slot: &'_ Vec<String>| slot.iter().filter(|word| claim.has(word)).count() == 1;
        let slots = self.slots.iter();
        slots
            .map(|slot| {
                slot.iter().find(|word| claim.has(word)).filter(|_| slot.len() >= 2 && only_named(slot))
            })
            .collect()
    }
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
        let asked: Vec<_> = index.asked(&terms("남구 도서관", false)).into_iter().flatten().collect();
        assert_eq!(asked, ["남구", "도서관"]);
        assert!(index.asked(&terms("북구와 남구 공원", false)).into_iter().flatten().eq(["공원"]));
    }
}

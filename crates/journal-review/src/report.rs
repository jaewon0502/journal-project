//! The review of an article, passage by passage.

use crate::json::digest;
use crate::receipt::{PROTOCOL, Receipt, SavedReceipt, restore};
use crate::segments::{open_quotations, segments};
use crate::source::{Catalog, Source, source_key};
use crate::suggest::{Index, SourceMatch, Suggestion, suggest};
use crate::triage::{Triage, reports_speech, triage};
use crate::verdict::{ContentStatus, RowStatus, Status};
use crate::wording::attributed;
use journal_source::js::length;
use journal_source::re;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ops::Range;

/// UTF-16 offsets into the article.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    pub start: usize,
    pub end: usize,
}

/// The reusable part of a verdict whose content evidence only repeats the speech.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttributionDraft {
    pub status: Status,
    pub source_ids: Vec<String>,
    pub reason: String,
}

/// One passage of the article and its review.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: String,
    pub text: String,
    /// Every place where the passage repeats without a gap.
    pub positions: Vec<Position>,
    /// The passage with its neighbours.
    pub context: String,
    pub article_binding: String,
    /// An earlier verdict that only fills the form.
    pub prior_decision: Option<Receipt>,
    pub binding: String,
    pub source_key: String,
    pub hints: Vec<String>,
    pub allowed_statuses: Vec<Status>,
    pub source_matches: Vec<SourceMatch>,
    pub source_caution: Option<String>,
    pub source_ids: Vec<String>,
    pub status: RowStatus,
    pub receipt: Option<Receipt>,
    pub review_note: String,
    /// The verdict holds, and the source list is not the one that the editor saw.
    #[serde(default, skip_serializing_if = "is_unset")]
    pub sources_changed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribution_draft: Option<AttributionDraft>,
    pub needs_review: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_pending: Option<bool>,
    /// The verdict that an open edit hides, `Some(None)` when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
    pub draft_record: Option<Option<Receipt>>,
}

impl Row {
    /// The verdict on what the speaker said.
    fn content_status(&self) -> Option<ContentStatus> {
        self.receipt.as_ref()?.body.judgment.content_status()
    }
    pub(crate) fn is_unfinished(&self) -> bool {
        use Status::{Contradicted, Held, Partial};
        self.content_status() == Some(ContentStatus::Unverified)
            || matches!(self.status, RowStatus::Pending | RowStatus::Decided(Partial | Held | Contradicted))
    }
}

/// Whether a mark or a count is left out of the JSON, which then equals that of earlier versions.
pub(crate) fn is_unset<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

fn present<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Option<Option<Receipt>>, D::Error> {
    Option::deserialize(d).map(Some)
}

/// The review of a whole article.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Report {
    pub article: String,
    pub rows: Vec<Row>,
    pub pending_count: usize,
    pub complete: bool,
    pub content_supported_count: usize,
    pub content_opinion_count: usize,
    pub content_unverified_count: usize,
    pub content_contradicted_count: usize,
    pub confirmed_count: usize,
    pub attributed_count: usize,
    pub opinion_count: usize,
    pub mixed_count: usize,
    pub partial_count: usize,
    pub held_count: usize,
    pub contradicted_count: usize,
    #[serde(skip_serializing_if = "is_unset")]
    pub no_claim_count: usize,
    /// The rows with `sources_changed`.
    #[serde(skip_serializing_if = "is_unset")]
    pub sources_changed_count: usize,
}

impl Report {
    pub(crate) fn new(article: &str, rows: Vec<Row>) -> Self {
        let count = |status| rows.iter().filter(|row| row.status == RowStatus::Decided(status)).count();
        let content_count = |status| rows.iter().filter(|row| row.content_status() == Some(status)).count();
        let pending_count = rows.iter().filter(|row| row.needs_review).count();
        Self {
            article: article.to_owned(),
            pending_count,
            complete: !rows.is_empty() && pending_count == 0,
            content_supported_count: content_count(ContentStatus::Supported),
            content_opinion_count: content_count(ContentStatus::Opinion),
            content_unverified_count: content_count(ContentStatus::Unverified),
            content_contradicted_count: content_count(ContentStatus::Contradicted),
            confirmed_count: count(Status::Fact),
            attributed_count: count(Status::Attribution),
            opinion_count: count(Status::Opinion),
            mixed_count: count(Status::Mixed),
            partial_count: count(Status::Partial),
            held_count: count(Status::Held),
            contradicted_count: count(Status::Contradicted),
            no_claim_count: count(Status::NoClaim),
            sources_changed_count: rows.iter().filter(|row| row.sources_changed).count(),
            rows,
        }
    }
}

/// The places of each passage. Adjacent repetitions of one text are one passage, except speech.
fn passages(article: &str) -> Vec<Vec<Range<usize>>> {
    let blank_line = re!(r"[\r\n][ \t]*[\r\n]");
    let mut groups = Vec::<Vec<Range<usize>>>::new();
    for unit in segments(article) {
        let text = &article[unit.clone()];
        if let Some(group) = groups.last_mut()
            && let Some(last) = group.last()
            && &article[last.clone()] == text
            && !attributed().test(text)
            && !blank_line.test(&article[last.end..unit.start])
        {
            group.push(unit);
        } else {
            groups.push(vec![unit]);
        }
    }
    groups
}

/// The UTF-16 offsets of the places, which only grow from one place to the next.
fn utf16_positions(article: &str, passages: &[Vec<Range<usize>>]) -> Vec<Vec<Position>> {
    let (mut at, mut units) = (0, 0);
    let mut offset = |byte: usize| {
        units += length(&article[at..byte]);
        at = byte;
        units
    };
    let mut position = |place: &Range<usize>| Position { start: offset(place.start), end: offset(place.end) };
    passages.iter().map(|places| places.iter().map(&mut position).collect()).collect()
}

/// Whether two places are in the same paragraph, given the text between them.
fn same_paragraph(gap: &str) -> bool {
    !re!(r"\n[ \t]*\n").test(&gap.replace("\r\n", "\n").replace('\r', "\n"))
}

fn article_key(article: &str) -> String {
    digest(&(PROTOCOL, article))
}

/// The sources behind the mark `sources_changed` of a row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MarkedSources {
    pub cited: Vec<String>,
    pub uncited: Vec<String>,
    /// The sources added since the editor signed the verdict. Empty when the list changed in
    /// another way, too: the receipt holds only the checksum of the list.
    pub added: Vec<String>,
}

/// The sources that an editor may want to see again, when the row has the mark.
pub fn marked_sources(article: &str, catalog: &Catalog, row: &Row) -> Option<MarkedSources> {
    let receipt = row.receipt.as_ref().filter(|_| row.sources_changed)?;
    let judgment = &receipt.body.judgment;
    let ids = |sources: &[Source]| sources.iter().map(|source| source.id.clone()).collect::<Vec<_>>();
    let (cited, uncited) = ids(catalog.sources())
        .into_iter()
        .partition(|id| judgment.source_ids.contains(id) || judgment.content_source_ids().contains(id));
    let article_key = article_key(article);
    let signed = |count: &usize| {
        let scope = digest(&(&article_key, source_key(&catalog.sources()[..*count])));
        digest(&(&scope, &row.positions)) == receipt.body.binding
    };
    // The page adds a source at the end of the list.
    let before = (0..catalog.sources().len()).rev().find(signed);
    let added = before.map(|count| ids(&catalog.sources()[count..])).unwrap_or_default();
    Some(MarkedSources { cited, uncited, added })
}

/// Split the article into passages, suggest sources and restore the recorded verdicts.
pub fn prepare(article: &str, catalog: &Catalog, receipts: &[SavedReceipt]) -> Report {
    let article_key = article_key(article);
    let scope = digest(&(&article_key, catalog.key()));
    let index = Index::new(catalog.sources());
    let mut recorded = HashMap::<&str, Vec<&SavedReceipt>>::new();
    for receipt in receipts {
        recorded.entry(receipt.row_id()).or_default().push(receipt);
    }
    let passages = passages(article);
    let quotations = open_quotations(article);
    let row = |(i, positions): (usize, Vec<Position>)| {
        let place = &passages[i][0];
        let text = &article[place.clone()];
        let before = i.checked_sub(1).and_then(|i| passages[i].last());
        let after = passages.get(i + 1).map_or(passages[i].last(), |next| next.first()).unwrap_or(place);
        let previous = before.filter(|before| same_paragraph(&article[before.end..place.start]));
        let Suggestion { candidates, caution } = suggest(text, &index);
        let mut triage = triage(text, previous.map_or("", |before| &article[before.clone()]));
        let next = quotations.partition_point(|quotation| quotation.end <= place.start);
        let quotation = quotations.get(next).filter(|quotation| quotation.start < place.start);
        // The unit with the closing mark mostly shows itself that it is speech.
        if quotation.is_some_and(|quotation| place.end <= quotation.end || !reports_speech(text)) {
            triage.mark_as_quoted();
        }
        let Triage { hints, allowed_statuses } = triage;
        let mut row = Row {
            id: format!("unit-{}", positions[0].start),
            text: text.to_owned(),
            context: article[before.unwrap_or(place).start..after.end].to_owned(),
            article_binding: digest(&(&article_key, &positions)),
            prior_decision: None,
            binding: digest(&(&scope, &positions)),
            source_key: catalog.key().to_owned(),
            hints,
            allowed_statuses,
            source_caution: caution,
            source_ids: candidates.iter().map(|m| m.id.clone()).collect(),
            source_matches: candidates,
            positions,
            status: RowStatus::Pending,
            receipt: None,
            review_note: String::new(),
            sources_changed: false,
            attribution_draft: None,
            needs_review: true,
            draft_pending: None,
            draft_record: None,
        };
        let saved = recorded.get(row.id.as_str()).map(Vec::as_slice).unwrap_or_default();
        restore(&mut row, saved, catalog);
        row.needs_review = row.is_unfinished();
        row
    };
    let positions = utf16_positions(article, &passages);
    Report::new(article, positions.into_iter().enumerate().map(row).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn report(article: &str) -> Report {
        let catalog = Catalog::read(&json!([])).unwrap_or_else(|error| panic!("{error}"));
        prepare(article, &catalog, &[])
    }

    #[test]
    fn positions_count_utf16_units() {
        let rows = report("😀 시작했다. 끝났다.").rows;
        assert_eq!((rows[0].id.as_str(), rows[1].id.as_str()), ("unit-0", "unit-9"));
        assert_eq!(rows[1].positions, [Position { start: 9, end: 13 }]);
        assert_eq!(rows[1].context, "😀 시작했다. 끝났다.");
    }

    #[test]
    fn adjacent_repetitions_are_one_passage() {
        let rows = |article| report(article).rows.iter().map(|row| row.positions.len()).collect::<Vec<_>>();
        assert_eq!(rows("끝났다. 끝났다. 시작했다. 끝났다."), [2, 1, 1]);
        assert_eq!(rows("끝났다.\n\n끝났다."), [1, 1]);
        assert_eq!(rows("그는 “끝났다”고 말했다. 그는 “끝났다”고 말했다."), [1, 1]);
    }

    #[test]
    fn a_mark_and_its_counts_are_left_out_when_unset() {
        let plain = report("참여자는 50명이다. 사진=시청 제공");
        let mut rows = plain.rows.clone();
        let text = json!(plain).to_string();
        assert!(!text.contains("sourcesChanged") && !text.contains("noClaimCount"));
        rows[0].sources_changed = true;
        (rows[1].status, rows[1].needs_review) = (RowStatus::Decided(Status::NoClaim), false);
        let marked = Report::new(&plain.article, rows);
        assert_eq!((marked.sources_changed_count, marked.no_claim_count, marked.pending_count), (1, 1, 1));
        let saved = json!(marked);
        assert_eq!((&saved["rows"][0]["sourcesChanged"], &saved["noClaimCount"]), (&json!(true), &json!(1)));
        assert!(Report::deserialize(&saved).is_ok_and(|report| report == marked));
    }

    #[test]
    fn an_empty_article_is_not_complete() {
        let report = report(" ");
        assert!(report.rows.is_empty() && !report.complete && report.pending_count == 0);
    }
}

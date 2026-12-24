//! Open edits of ratings, and the form that they return to.

use super::binding::{bind, matches_field};
use super::dimensions::{DIMENSIONS, Dimension, DimensionInfo};
use super::rating::{Comparison, Level, Rating, RatingInput, find_row, rating_for, step, trimmed};
use super::{AssessmentInput, Reviewed, SavedAssessment, by_dimension, save};
use crate::error::Error;
use crate::json::number_text;
use crate::loose::{self, Field, is_truthy, number};
use crate::report::Report;
use crate::source::Source;
use serde::{Serialize, Serializer};
use serde_json::{Value, json};

/// The input fields of a rating form.
pub const DRAFT_FIELDS: [&str; 12] = [
    "level",
    "rowId",
    "quote",
    "sourceId",
    "sourceQuote",
    "compareRowId",
    "compareQuote",
    "compareSourceId",
    "compareSourceQuote",
    "reason",
    "impact",
    "direction",
];

/// The text of every field of a rating form.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftFields {
    pub level: String,
    pub row_id: String,
    pub quote: String,
    pub source_id: String,
    pub source_quote: String,
    pub compare_row_id: String,
    pub compare_quote: String,
    pub compare_source_id: String,
    pub compare_source_quote: String,
    pub reason: String,
    pub impact: String,
    pub direction: String,
}

/// `String(value)`, and empty text for `null`.
fn text_of(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Number(number) => number_text(number.as_f64().unwrap_or_default()),
        Value::Bool(value) => value.to_string(),
        Value::Array(items) => items.iter().map(text_of).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

/// The form fields of a rating or of another draft.
pub fn copy_fields(raw: &Value) -> DraftFields {
    let text = |key: &str| text_of(&raw[key]);
    DraftFields {
        level: text("level"),
        row_id: text("rowId"),
        quote: text("quote"),
        source_id: text("sourceId"),
        source_quote: text("sourceQuote"),
        compare_row_id: text("compareRowId"),
        compare_quote: text("compareQuote"),
        compare_source_id: text("compareSourceId"),
        compare_source_quote: text("compareSourceQuote"),
        reason: text("reason"),
        impact: text("impact"),
        direction: text("direction"),
    }
}

impl From<&RatingInput> for DraftFields {
    fn from(rating: &RatingInput) -> Self {
        let text = |field: &Field<String>| field.text().to_owned();
        Self {
            level: match rating.level.get() {
                Some(Level::Step(level)) => level.to_string(),
                Some(Level::NotApplicable) => "na".into(),
                None => String::new(),
            },
            row_id: text(&rating.row_id),
            quote: text(&rating.quote),
            source_id: text(&rating.source_id),
            source_quote: text(&rating.source_quote),
            compare_row_id: text(&rating.compare_row_id),
            compare_quote: text(&rating.compare_quote),
            compare_source_id: text(&rating.compare_source_id),
            compare_source_quote: text(&rating.compare_source_quote),
            reason: text(&rating.reason),
            impact: text(&rating.impact),
            direction: text(&rating.direction),
        }
    }
}

/// The rating that an open edit replaces.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Earlier {
    #[default]
    None,
    /// It still holds.
    Rating(Rating),
    /// It lacks a second citation, so it only fills the form.
    Fields(Box<DraftFields>),
    /// It cannot be read any more.
    Unreadable,
}

/// One open edit of a rating.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftRating {
    pub fields: DraftFields,
    pub earlier: Earlier,
    /// The earlier rating has the mark `Assessment::sources_changed`, and gets it back with
    /// the rating.
    pub sources_changed: bool,
}

impl Serialize for DraftRating {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Flat<'a> {
            #[serde(flatten)]
            fields: &'a DraftFields,
            #[serde(skip_serializing_if = "Option::is_none")]
            previous: Option<&'a Rating>,
            #[serde(skip_serializing_if = "Option::is_none")]
            legacy_previous: Option<Option<&'a DraftFields>>,
            #[serde(skip_serializing_if = "Option::is_none")]
            sources_changed: Option<bool>,
        }
        let (previous, legacy_previous) = match &self.earlier {
            Earlier::None => (None, None),
            Earlier::Rating(rating) => (Some(rating), None),
            Earlier::Fields(fields) => (None, Some(Some(&**fields))),
            Earlier::Unreadable => (None, Some(None)),
        };
        let sources_changed = self.sources_changed.then_some(true);
        Flat { fields: &self.fields, previous, legacy_previous, sources_changed }.serialize(serializer)
    }
}

/// The open edits of the ratings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RatingDraft {
    pub binding: String,
    /// The dimension that the editor had open, or empty.
    pub active_id: String,
    #[serde(serialize_with = "by_dimension")]
    pub entries: Vec<(Dimension, DraftRating)>,
}

/// What remains of the open edits after the source list changed.
#[derive(Default)]
pub(super) struct CarriedDraft {
    pub draft: Option<RatingDraft>,
    /// The earlier ratings that hold although their edit does not, with their mark.
    pub returned: Vec<(Dimension, RatingInput, bool)>,
    /// The dimensions that lost their edit or their earlier rating.
    pub lost: Vec<Dimension>,
}

impl RatingDraft {
    /// Check each edit and the rating that it replaces on their own: `holds` accepts one whose
    /// citations did not change.
    pub(super) fn carry(
        &self,
        after: &Reviewed,
        list_changed: bool,
        holds: impl Fn(&RatingInput) -> bool,
    ) -> CarriedDraft {
        let mut draft = DraftInput::read(&json!(self));
        draft.binding = Field::Given(bind(&after.report));
        let (mut returned, mut lost) = (vec![], vec![]);
        draft.entries.retain_mut(|(id, entry)| {
            let edit_holds = holds(&loose::read(&json!(entry.fields)));
            let had_earlier = entry.previous.is_some() || entry.legacy_previous.is_some();
            entry.previous = entry.previous.take().filter(&holds);
            entry.legacy_previous = entry.legacy_previous.take().filter(&holds);
            let earlier_holds = entry.previous.is_some() || entry.legacy_previous.is_some();
            entry.sources_changed |= list_changed;
            if !edit_holds || (had_earlier && !earlier_holds) {
                lost.push(*id);
            }
            if edit_holds {
                return true;
            }
            if let Some(rating) = entry.previous.take() {
                returned.push((*id, rating, entry.sources_changed));
                return false;
            }
            // An earlier rating with one source only fills the form.
            let legacy = entry.legacy_previous.as_ref().map(DraftFields::from);
            let has_legacy = legacy.is_some();
            entry.fields = legacy.unwrap_or_default();
            has_legacy
        });
        CarriedDraft { draft: restore_draft(&after.report, &after.sources, &draft, None), returned, lost }
    }
}

/// Open edits as a work file holds them, before any check.
#[derive(Clone, Debug, Default)]
pub struct DraftInput {
    binding: Field<String>,
    active_id: Field<String>,
    entries: Vec<(Dimension, EntryInput)>,
}

#[derive(Clone, Debug)]
struct EntryInput {
    fields: DraftFields,
    previous: Option<RatingInput>,
    added_source_binding: Field<String>,
    /// An earlier rating with one source, as form fields.
    legacy_previous: Option<RatingInput>,
    sources_changed: bool,
}

impl DraftInput {
    pub fn read(raw: &Value) -> Self {
        let entries = raw["entries"].as_object();
        let entry = |info: &DimensionInfo| Some((info.id, EntryInput::read(entries?.get(info.id.id())?)?));
        Self {
            binding: Field::from(raw["binding"].as_str().map(str::to_owned)),
            active_id: Field::from(raw["activeId"].as_str().map(str::to_owned)),
            entries: DIMENSIONS.iter().filter_map(entry).collect(),
        }
    }
}

impl EntryInput {
    fn read(entry: &Value) -> Option<Self> {
        let is_text = |key: &str| matches!(entry.get(key), None | Some(Value::Null | Value::String(_)));
        if !(entry.is_object() || entry.is_array()) || !DRAFT_FIELDS.iter().all(|key| is_text(key)) {
            return None;
        }
        let truthy = |key: &str| entry.get(key).filter(|value| is_truthy(value));
        Some(Self {
            fields: copy_fields(entry),
            previous: truthy("previous").map(loose::read),
            added_source_binding: Field::from(entry["addedSourceBinding"].as_str().map(str::to_owned)),
            legacy_previous: truthy("legacyPrevious").map(one_source_rating),
            sources_changed: entry["sourcesChanged"] == true,
        })
    }
}

/// An earlier draft with one source holds its level as text and the later fields as empty text.
fn one_source_rating(draft: &Value) -> RatingInput {
    let level = draft.get("level").map(|level| match level {
        Value::Bool(flag) => f64::from(*flag),
        level => number(&text_of(level)),
    });
    let mut rating: RatingInput = loose::read(draft);
    rating.level = Field::from(step(level));
    if !rating.compare_source_id.is_truthy() && !rating.compare_source_quote.is_truthy() {
        (rating.compare_source_id, rating.compare_source_quote) = (Field::Absent, Field::Absent);
    }
    rating
}

/// The form fields of an earlier rating that has no usable second citation.
fn prior_standards_draft(report: &Report, sources: &[Source], rating: &RatingInput) -> Option<DraftFields> {
    let Some(Level::Step(level)) = rating.level.get() else { return None };
    let one_source =
        rating.compare_source_id == Field::Absent && rating.compare_source_quote == Field::Absent;
    let comparison = if one_source { Comparison::OneSource } else { Comparison::TwoSources };
    match rating_for(Dimension::Standards, rating, report, sources, comparison) {
        Ok(checked) => one_source.then(|| DraftFields::from(&RatingInput::from(&checked))),
        Err(Error::ComparisonNeedsReview(_)) => {
            let distorted = |field| if *level > 0 { trimmed(field).to_owned() } else { String::new() };
            Some(DraftFields {
                impact: distorted(&rating.impact),
                direction: distorted(&rating.direction),
                ..DraftFields::from(rating)
            })
        }
        Err(_) => None,
    }
}

fn restore_entry(
    dimension: Dimension,
    entry: &EntryInput,
    current: bool,
    report: &Report,
    sources: &[Source],
) -> Option<DraftRating> {
    let standards = dimension == Dimension::Standards;
    let added_source =
        standards && entry.previous.is_none() && matches_field(&entry.added_source_binding, report);
    let fields = &entry.fields;
    let known_level = matches!(fields.level.as_str(), "" | "0" | "1" | "2" | "3")
        || (dimension.info().allow_na && fields.level == "na");
    let known_row = |id: &str| id.is_empty() || find_row(report, id).is_some();
    let known_source = |id: &str| id.is_empty() || sources.iter().any(|source| source.id == id);
    if !(current || added_source)
        || !known_level
        || !known_row(&fields.row_id)
        || !known_source(&fields.source_id)
        || !known_source(&fields.compare_source_id)
        || !known_row(&fields.compare_row_id)
    {
        return None;
    }
    let as_fields = |rating| {
        prior_standards_draft(report, sources, rating)
            .map_or(Earlier::Unreadable, |fields| Earlier::Fields(Box::new(fields)))
    };
    let mut earlier = Earlier::None;
    if let Some(previous) = &entry.previous {
        let input = AssessmentInput {
            ratings: vec![(dimension.id().to_owned(), previous.clone())],
            ..AssessmentInput::default()
        };
        match save(report, sources, Some(&input)).map(|mut saved| saved.ratings.pop()) {
            Ok(Some((_, rating))) => earlier = Earlier::Rating(rating),
            _ if standards => earlier = as_fields(previous),
            _ => {}
        }
    }
    if let Some(legacy) = entry.legacy_previous.as_ref().filter(|_| standards)
        && !matches!(earlier, Earlier::Rating(_))
    {
        earlier = as_fields(legacy);
    }
    let sources_changed = entry.sources_changed && matches!(earlier, Earlier::Rating(_));
    Some(DraftRating { fields: fields.clone(), earlier, sources_changed })
}

/// The open edits that still fit the report.
pub fn restore_draft(
    report: &Report,
    sources: &[Source],
    raw: &DraftInput,
    saved: Option<&SavedAssessment>,
) -> Option<RatingDraft> {
    let current = matches_field(&raw.binding, report);
    let mut entries: Vec<_> = raw
        .entries
        .iter()
        .filter_map(|(id, entry)| Some((*id, restore_entry(*id, entry, current, report, sources)?)))
        .collect();
    let saved = saved.filter(|saved| saved.is_about(report) && matches_field(&saved.binding, report));
    let standards = saved.and_then(|saved| {
        saved
            .ratings
            .as_ref()?
            .iter()
            .find(|(id, _)| id == Dimension::Standards.id())
            .map(|(_, rating)| rating)
    });
    if let Some(legacy) = standards.and_then(|rating| prior_standards_draft(report, sources, rating)) {
        let earlier = Earlier::Fields(Box::new(legacy.clone()));
        match entries.iter_mut().find(|(id, _)| *id == Dimension::Standards) {
            None => {
                let entry = DraftRating { fields: legacy, earlier, sources_changed: false };
                entries.push((Dimension::Standards, entry));
            }
            Some((_, entry)) if matches!(entry.earlier, Earlier::None | Earlier::Unreadable) => {
                entry.earlier = earlier;
            }
            Some(_) => {}
        }
    }
    let active = raw.active_id.text();
    let active_id = entries.iter().find(|(id, _)| id.id() == active).map_or("", |(id, _)| id.id());
    (!entries.is_empty()).then(|| RatingDraft { binding: bind(report), active_id: active_id.into(), entries })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_holds_text_only() {
        let fields =
            copy_fields(&json!({"level": 1, "quote": "가", "reason": null, "impact": ["나", null, 2]}));
        assert_eq!((fields.level.as_str(), fields.quote.as_str()), ("1", "가"));
        assert_eq!((fields.reason.as_str(), fields.impact.as_str()), ("", "나,,2"));
        assert_eq!(json!(fields).as_object().map(|fields| fields.len()), Some(DRAFT_FIELDS.len()));
    }

    #[test]
    fn an_earlier_draft_with_one_source_has_no_second_citation() {
        let rating =
            one_source_rating(&json!({"level": "2", "compareSourceId": "", "compareSourceQuote": ""}));
        assert_eq!((rating.level, rating.compare_source_id), (Field::Given(Level::Step(2)), Field::Absent));
        assert_eq!(one_source_rating(&json!({"level": "na"})).level, Field::Absent);
        // A second citation that is not text still makes a two-source rating.
        assert!(one_source_rating(&json!({"compareSourceId": 5})).compare_source_id.is_malformed());
    }
}

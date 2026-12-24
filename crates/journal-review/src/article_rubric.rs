//! Port of `tools/rust_parity/reference/article-rubric.js`: ratings of a whole article.
//!
//! The report must come from [`crate::report::prepare`], which alone restores and
//! validates receipts. Never pass rows rebuilt from file labels.

mod accuracy;
mod bias;
mod binding;
mod comparison;
mod dimensions;
mod draft;
mod rating;

use crate::error::{Result, refuse};
use crate::loose::{self, Field};
use crate::report::Report;
use crate::source::Source;
use accuracy::accuracy_for;
pub use accuracy::{Accuracy, Category, ClassifiedRow};
use bias::bias_for;
pub use bias::{Bias, BiasItem};
pub use binding::{bind, matches};
use binding::{bind_core, matches_field, same_verdicts};
pub use dimensions::{DIMENSIONS, Dimension, DimensionInfo, SEVERITY_LABELS};
use draft::CarriedDraft;
pub use draft::{
    DRAFT_FIELDS, DraftFields, DraftInput, DraftRating, Earlier, RatingDraft, copy_fields, restore_draft,
};
use journal_source::js::unique;
pub use rating::{Assessed, Level, Rating, RatingInput, SecondCitation};
use rating::{Comparison, find_row, rating_for};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;
use std::collections::HashSet;

pub const VERSION: &str = "journal-article-rubric-v1";

/// Values by dimension, in the order they were added.
fn by_dimension<V: Serialize, S: Serializer>(
    entries: &[(Dimension, V)],
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    serializer.collect_map(entries.iter().map(|(dimension, value)| (dimension, value)))
}

/// The checked ratings of an article.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Assessment {
    pub version: &'static str,
    pub binding: String,
    pub core_binding: String,
    /// The rows with the headline or the main conclusion.
    pub core_row_ids: Vec<String>,
    #[serde(serialize_with = "by_dimension")]
    pub ratings: Vec<(Dimension, Rating)>,
    /// The ratings that hold although the source list changed. Rating again removes the mark.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sources_changed: Vec<Dimension>,
}

/// The ratings that a form submits.
#[derive(Clone, Debug, Default)]
pub struct AssessmentInput {
    core_row_ids: Vec<Option<String>>,
    ratings: Vec<(String, RatingInput)>,
    sources_changed: Vec<Dimension>,
}

fn text_items(value: &Value) -> Option<Vec<Option<String>>> {
    Some(value.as_array()?.iter().map(|item| item.as_str().map(str::to_owned)).collect())
}

fn rating_items(value: &Value) -> Option<Vec<(String, RatingInput)>> {
    Some(value.as_object()?.iter().map(|(id, rating)| (id.clone(), loose::read(rating))).collect())
}

/// The marked ratings, which a form or a work file names in `sourcesChanged`.
fn marks(value: &Value) -> Vec<Dimension> {
    let names = value["sourcesChanged"].as_array().into_iter().flatten();
    names.filter_map(|name| Dimension::named(name.as_str()?)).collect()
}

/// The marks that still have a rating, in the order of the ratings.
fn kept_marks(marks: &[Dimension], ratings: &[(Dimension, Rating)]) -> Vec<Dimension> {
    ratings.iter().map(|(dimension, _)| *dimension).filter(|dimension| marks.contains(dimension)).collect()
}

impl AssessmentInput {
    /// `None` when the form has another layout.
    pub fn read(input: &Value) -> Option<Self> {
        Some(Self {
            core_row_ids: text_items(&input["coreRowIds"])?,
            ratings: rating_items(&input["ratings"])?,
            sources_changed: marks(input),
        })
    }
}

/// Check the ratings that an editor entered.
pub fn save(report: &Report, sources: &[Source], input: Option<&AssessmentInput>) -> Result<Assessment> {
    if report.rows.is_empty() {
        return refuse("먼저 기사 본문으로 검토 항목을 만드세요.");
    }
    let Some(input) = input else { return refuse("기사 평가 입력 형식을 확인하세요.") };
    let core_row_ids: Option<Vec<String>> = input.core_row_ids.iter().cloned().collect();
    let core_row_ids = core_row_ids.filter(|ids| {
        ids.iter().all(|id| find_row(report, id).is_some())
            && ids.iter().collect::<HashSet<_>>().len() == ids.len()
    });
    let Some(core_row_ids) = core_row_ids else {
        return refuse("현재 기사에서 제목 또는 핵심 결론에 해당하는 항목을 선택하세요.");
    };
    if input.ratings.iter().any(|(id, _)| Dimension::named(id).is_none()) {
        return refuse("알 수 없는 편향 기준이 있습니다.");
    }
    let mut ratings = vec![];
    for DimensionInfo { id, .. } in &DIMENSIONS {
        if let Some((_, rating)) = input.ratings.iter().find(|(name, _)| name == id.id()) {
            ratings.push((*id, rating_for(*id, rating, report, sources, Comparison::TwoSources)?));
        }
    }
    Ok(Assessment {
        version: VERSION,
        binding: bind(report),
        core_binding: bind_core(report),
        core_row_ids,
        sources_changed: kept_marks(&input.sources_changed, &ratings),
        ratings,
    })
}

/// Ratings as a work file holds them, before any check.
#[derive(Clone, Debug, Default)]
pub struct SavedAssessment {
    version: Field<String>,
    binding: Field<String>,
    core_binding: Field<String>,
    core_row_ids: Option<Vec<Option<String>>>,
    ratings: Option<Vec<(String, RatingInput)>>,
    sources_changed: Vec<Dimension>,
}

impl SavedAssessment {
    /// `None` when the work file has no ratings.
    pub fn read(value: &Value) -> Option<Self> {
        #[derive(Default, Deserialize)]
        #[serde(rename_all = "camelCase", default)]
        struct Bindings {
            version: Field<String>,
            binding: Field<String>,
            core_binding: Field<String>,
        }
        let Bindings { version, binding, core_binding } = loose::read(value);
        (!value.is_null()).then(|| Self {
            version,
            binding,
            core_binding,
            core_row_ids: text_items(&value["coreRowIds"]),
            ratings: rating_items(&value["ratings"]),
            sources_changed: marks(value),
        })
    }
    fn is_about(&self, report: &Report) -> bool {
        self.version.text() == VERSION && self.core_binding.text() == bind_core(report)
    }
}

impl From<&Assessment> for SavedAssessment {
    fn from(assessment: &Assessment) -> Self {
        let ratings = assessment.ratings.iter();
        Self {
            version: Field::Given(assessment.version.to_owned()),
            binding: Field::Given(assessment.binding.clone()),
            core_binding: Field::Given(assessment.core_binding.clone()),
            core_row_ids: Some(assessment.core_row_ids.iter().cloned().map(Some).collect()),
            ratings: Some(
                ratings.map(|(dimension, rating)| (dimension.id().to_owned(), rating.into())).collect(),
            ),
            sources_changed: assessment.sources_changed.clone(),
        }
    }
}

/// The current state of an article assessment.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Evaluation {
    pub accuracy: Accuracy,
    pub bias: Bias,
    /// The part of the saved assessment that still holds.
    pub saved: Option<Assessment>,
    /// Part of the saved assessment no longer holds.
    pub stale: bool,
}

/// Summarize the verdicts, with the saved ratings that still fit the report.
pub fn evaluate(report: &Report, sources: &[Source], stored: Option<&SavedAssessment>) -> Evaluation {
    let (mut saved, mut stale) = (None, stored.is_some());
    if let Some(stored) = stored.filter(|stored| !report.rows.is_empty() && stored.is_about(report)) {
        // Core selections bind to the article alone. An obsolete ID or a damaged
        // citation in one dimension does not invalidate the other selections.
        let ids = stored.core_row_ids.as_deref().unwrap_or_default();
        let known = ids.iter().flatten().filter(|id| find_row(report, id).is_some());
        let core_row_ids: Vec<String> = unique(known.cloned());
        stale = stored.core_row_ids.is_none() || core_row_ids.len() != ids.len() || stored.ratings.is_none();
        let stored_ratings = stored.ratings.as_deref().unwrap_or_default();
        let mut ratings = vec![];
        if !stored_ratings.is_empty() && matches_field(&stored.binding, report) {
            for (id, raw) in stored_ratings {
                let checked = Dimension::named(id).and_then(|dimension| {
                    let rating = rating_for(dimension, raw, report, sources, Comparison::TwoSources).ok()?;
                    Some((dimension, rating))
                });
                stale |= checked.is_none();
                ratings.extend(checked);
            }
        } else {
            stale |= !stored_ratings.is_empty();
        }
        saved = Some(Assessment {
            version: VERSION,
            binding: bind(report),
            core_binding: bind_core(report),
            core_row_ids,
            sources_changed: kept_marks(&stored.sources_changed, &ratings),
            ratings,
        });
    }
    let (core, ratings) = saved.as_ref().map(|s| (&s.core_row_ids[..], &s.ratings[..])).unwrap_or_default();
    Evaluation { accuracy: accuracy_for(report, core), bias: bias_for(ratings), saved, stale }
}

/// A report with the sources that it was made with.
#[derive(Clone, Debug, Deserialize)]
pub struct Reviewed {
    pub report: Report,
    pub sources: Vec<Source>,
}

impl Reviewed {
    fn source(&self, id: &str) -> Option<&Source> {
        self.sources.iter().find(|source| source.id == id)
    }
    /// Whether the source with this id, if there is one, is the same in both.
    fn has_same(&self, other: &Self, id: &str) -> bool {
        match (self.source(id), other.source(id)) {
            (Some(a), Some(b)) => a.is_same(b),
            (a, b) => a.is_none() && b.is_none(),
        }
    }
    fn source_key(&self) -> Option<&str> {
        self.report.rows.first().map(|row| &*row.source_key)
    }
}

/// The ratings and open edits after a change of the source list. A field is left out when
/// what the page holds did not fit the earlier report, or no longer fits.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Carried {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assessment: Option<Assessment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft: Option<Option<RatingDraft>>,
    /// The dimensions that lost their rating, their open edit or the rating that the edit
    /// replaces, because a cited source changed.
    pub dropped: Vec<Dimension>,
}

/// Take ratings and open edits along when only the source list or the binding of a verdict
/// changed. What cites an unchanged source stays, with a mark when the list changed. When only an
/// open edit cites a changed source, the rating that it replaces comes back.
pub fn carry(
    before: &Reviewed,
    after: &Reviewed,
    saved: Option<&SavedAssessment>,
    draft: &DraftInput,
) -> Carried {
    if !same_verdicts(&before.report, &after.report) {
        return Carried::default();
    }
    let list_changed = before.source_key() != after.source_key();
    let holds = |rating: &RatingInput| {
        [&rating.source_id, &rating.compare_source_id].iter().all(|id| before.has_same(after, id.text()))
    };
    let stored = saved;
    let saved =
        saved.filter(|saved| saved.is_about(&before.report) && matches_field(&saved.binding, &before.report));
    let earlier = restore_draft(&before.report, &before.sources, draft, saved);
    let CarriedDraft { draft, returned, lost } =
        earlier.as_ref().map(|draft| draft.carry(after, list_changed, holds)).unwrap_or_default();
    let start = || {
        // No rating was left when the edit began, or the page holds one that no longer fits.
        let kept = evaluate(&before.report, &before.sources, stored).saved;
        kept.or_else(|| save(&before.report, &before.sources, Some(&AssessmentInput::default())).ok())
    };
    let base = match saved {
        None if returned.is_empty() => None,
        None => start().as_ref().map(SavedAssessment::from),
        Some(saved) => Some(saved.clone()),
    };
    let assessment = base.and_then(|mut kept| {
        kept.binding = Field::Given(bind(&after.report));
        if let Some(ratings) = &mut kept.ratings {
            ratings.retain(|(_, rating)| holds(rating));
            for (id, rating, marked) in returned {
                if ratings.iter().all(|(name, _)| name != id.id()) {
                    ratings.push((id.id().to_owned(), rating));
                    kept.sources_changed.extend(marked.then_some(id));
                }
            }
            let place = |name: &str| DIMENSIONS.iter().position(|info| info.id.id() == name);
            ratings.sort_by_key(|(name, _)| place(name));
        }
        if list_changed {
            kept.sources_changed = DIMENSIONS.iter().map(|info| info.id).collect();
        }
        evaluate(&after.report, &after.sources, Some(&kept)).saved
    });

    let kept: Vec<_> = assessment.iter().flat_map(|saved| &saved.ratings).map(|(id, _)| *id).collect();
    // An earlier rating with one source goes on as an open edit.
    let went_on = |id: &Dimension| {
        let mut open = draft.iter().flat_map(|draft: &RatingDraft| &draft.entries);
        open.any(|(open, entry)| open == id && matches!(entry.earlier, Earlier::Fields(_)))
    };
    let rated = saved.and_then(|saved| saved.ratings.as_ref()).into_iter().flatten();
    let rated = rated.filter_map(|(id, _)| Dimension::named(id));
    let dropped = unique(rated.filter(|id| !kept.contains(id) && !went_on(id)).chain(lost));
    let draft = earlier.map(|_| draft);
    Carried { assessment, draft, dropped }
}

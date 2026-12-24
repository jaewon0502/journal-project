//! One rating with the passages that it rests on.

use super::comparison::{Citation, comparison_evidence};
use super::dimensions::{Dimension, DimensionInfo};
use crate::error::{Result, refuse};
use crate::loose::Field;
use crate::report::{Report, Row};
use crate::source::Source;
use journal_source::js::{length, trim};
use serde::de::{Deserializer, Error as _};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;

/// How far the article misleads, or that the question does not apply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    NotApplicable,
    /// 0 to 3.
    Step(u8),
}

impl<'de> Deserialize<'de> for Level {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        match Value::deserialize(deserializer)? {
            Value::String(text) if text == "na" => Ok(Self::NotApplicable),
            Value::Number(number) => step(number.as_f64()).ok_or_else(|| D::Error::custom("not a level")),
            _ => Err(D::Error::custom("not a level")),
        }
    }
}

pub(super) fn step(number: Option<f64>) -> Option<Level> {
    number.filter(|n| [0.0, 1.0, 2.0, 3.0].contains(n)).map(|n| Level::Step(n as u8))
}

/// A rating as a form or a work file holds it, before any check.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RatingInput {
    pub level: Field<Level>,
    pub row_id: Field<String>,
    pub quote: Field<String>,
    pub source_id: Field<String>,
    pub source_quote: Field<String>,
    pub compare_row_id: Field<String>,
    pub compare_quote: Field<String>,
    pub compare_source_id: Field<String>,
    pub compare_source_quote: Field<String>,
    pub reason: Field<String>,
    pub impact: Field<String>,
    pub direction: Field<String>,
}

/// The second source passage of a comparison.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecondCitation {
    pub compare_source_id: String,
    pub compare_source_quote: String,
}

/// A checked rating with its citations.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Assessed {
    pub level: u8,
    pub row_id: String,
    pub quote: String,
    pub source_id: String,
    pub source_quote: String,
    pub reason: String,
    /// What a reader would judge differently. Empty at level 0.
    pub impact: String,
    pub compare_quote: String,
    pub compare_row_id: String,
    #[serde(flatten)]
    pub second: Option<SecondCitation>,
    /// Whom the distortion favours. Empty at level 0.
    pub direction: String,
}

/// The rating of one dimension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rating {
    NotApplicable { reason: String },
    Assessed(Box<Assessed>),
}

impl Serialize for Rating {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct NotApplicable<'a> {
            level: &'static str,
            reason: &'a str,
        }
        match self {
            Self::NotApplicable { reason } => NotApplicable { level: "na", reason }.serialize(serializer),
            Self::Assessed(rating) => rating.serialize(serializer),
        }
    }
}

impl From<&Rating> for RatingInput {
    fn from(rating: &Rating) -> Self {
        let given = |text: &String| Field::Given(text.clone());
        match rating {
            Rating::NotApplicable { reason } => {
                Self { level: Field::Given(Level::NotApplicable), reason: given(reason), ..Self::default() }
            }
            Rating::Assessed(rating) => Self {
                level: Field::Given(Level::Step(rating.level)),
                row_id: given(&rating.row_id),
                quote: given(&rating.quote),
                source_id: given(&rating.source_id),
                source_quote: given(&rating.source_quote),
                compare_row_id: given(&rating.compare_row_id),
                compare_quote: given(&rating.compare_quote),
                compare_source_id: rating.second.as_ref().map(|s| s.compare_source_id.clone()).into(),
                compare_source_quote: rating.second.as_ref().map(|s| s.compare_source_quote.clone()).into(),
                reason: given(&rating.reason),
                impact: given(&rating.impact),
                direction: given(&rating.direction),
            },
        }
    }
}

/// The text without its outer spaces, empty when there is none.
pub(super) fn trimmed(field: &Field<String>) -> &str {
    trim(field.text())
}

pub(super) fn find_row<'r>(report: &'r Report, id: &str) -> Option<&'r Row> {
    report.rows.iter().find(|row| row.id == id)
}

/// Whether the second article passage is somewhere else than the first.
fn second_anchor(report: &Report, row: &Row, quote: &str, comparison: &str, compare_row_id: &str) -> bool {
    if comparison.is_empty() {
        return false;
    }
    let before = |text: &str, at: Option<usize>| at.map(|at| length(&text[..at]));
    let Some(offset) = before(&row.text, row.text.find(quote)) else { return false };
    let disjoint =
        |first: usize, other: usize| other + length(comparison) <= first || other >= first + length(quote);
    if !compare_row_id.is_empty() {
        let Some(other) = find_row(report, compare_row_id) else { return false };
        let (Some(first_at), Some(last_at)) = (
            before(&other.text, other.text.find(comparison)),
            before(&other.text, other.text.rfind(comparison)),
        ) else {
            return false;
        };
        let (Some(own), Some(first), Some(last)) =
            (row.positions.first(), other.positions.first(), other.positions.last())
        else {
            return false;
        };
        // Adjacent repeated units can share a row ID. Their original article
        // occurrences are distinct; two copies of one physical span are not.
        let own = own.start + offset;
        return disjoint(own, first.start + first_at) || disjoint(own, last.start + last_at);
    }
    // Before the comparison row was stored, a unique global excerpt identified it.
    let at = report.article.find(comparison).filter(|at| report.article.rfind(comparison) == Some(*at));
    before(&report.article, at)
        .is_some_and(|other| row.positions.iter().all(|position| disjoint(position.start + offset, other)))
}

/// Which citations a comparison of standards needs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Comparison {
    TwoSources,
    /// Before the second citation was required.
    OneSource,
}

/// Check a rating of one dimension.
pub(super) fn rating_for(
    dimension: Dimension,
    rating: &RatingInput,
    report: &Report,
    sources: &[Source],
    comparison: Comparison,
) -> Result<Rating> {
    let DimensionInfo { title, allow_na, .. } = dimension.info();
    let reason = trimmed(&rating.reason).to_owned();
    if reason.is_empty() {
        return refuse(format!("{title}의 판정 이유를 적으세요."));
    }
    let level = match rating.level.get() {
        Some(Level::NotApplicable) if *allow_na => return Ok(Rating::NotApplicable { reason }),
        Some(Level::Step(level)) => *level,
        _ => return refuse(format!("{title}의 적용 가능한 단계를 선택하세요.")),
    };
    let quote = trimmed(&rating.quote);
    let row = rating.row_id.get().and_then(|id| find_row(report, id));
    let Some(row) = row.filter(|row| !quote.is_empty() && row.text.contains(quote)) else {
        return refuse(format!("{title}의 기사 구절을 선택한 항목에서 그대로 옮기세요."));
    };
    let source_quote = trimmed(&rating.source_quote);
    let source = rating.source_id.get().and_then(|id| sources.iter().find(|source| source.id == *id));
    let Some(source) = source.filter(|s| !source_quote.is_empty() && s.excerpt.contains(source_quote)) else {
        return refuse(format!("{title}에서 대조한 원자료와 발췌문 속 실제 구절을 입력하세요."));
    };
    let distorted = |field: &Field<String>| if level > 0 { trimmed(field).to_owned() } else { String::new() };
    let impact = distorted(&rating.impact);
    if level > 0 && impact.is_empty() {
        return refuse(format!("{title} 때문에 독자의 어떤 판단이 어떻게 달라지는지 적으세요."));
    }
    let (mut compare_quote, mut compare_row_id) = ("", "");
    if matches!(dimension, Dimension::Framing | Dimension::Standards) {
        (compare_quote, compare_row_id) = (trimmed(&rating.compare_quote), rating.compare_row_id.text());
        if rating.compare_row_id.is_malformed()
            || !second_anchor(report, row, quote, compare_quote, compare_row_id)
        {
            return refuse(format!(
                "{title}에서 비교한 다른 기사 구절을 위치가 분명하고 첫 구절과 겹치지 않게 옮기세요."
            ));
        }
    }
    let second = if dimension == Dimension::Standards && comparison == Comparison::TwoSources {
        let compare_row = if compare_row_id.is_empty() {
            report.rows.iter().find(|row| row.text.contains(compare_quote))
        } else {
            find_row(report, compare_row_id)
        };
        let first = Citation { quote, row, source, source_quote };
        Some(comparison_evidence(rating, sources, first, compare_quote, compare_row)?)
    } else {
        None
    };
    Ok(Rating::Assessed(Box::new(Assessed {
        level,
        row_id: row.id.clone(),
        quote: quote.to_owned(),
        source_id: source.id.clone(),
        source_quote: source_quote.to_owned(),
        reason,
        impact,
        compare_quote: compare_quote.to_owned(),
        compare_row_id: compare_row_id.to_owned(),
        second,
        direction: distorted(&rating.direction),
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_level_is_a_whole_step_or_na() {
        let level = |value| crate::loose::read::<RatingInput>(&json!({ "level": value })).level;
        assert_eq!(level(json!(3)), Field::Given(Level::Step(3)));
        assert_eq!(level(json!("na")), Field::Given(Level::NotApplicable));
        for value in [json!(4), json!(-1), json!(1.5), json!("1"), json!(true)] {
            assert!(level(value).is_malformed());
        }
    }

    #[test]
    fn a_rating_reads_back_as_its_input() {
        let rating = Rating::NotApplicable { reason: "비교할 주장이 없다".into() };
        assert_eq!(json!(rating), json!({"level": "na", "reason": "비교할 주장이 없다"}));
        let input: RatingInput = crate::loose::read(&json!(rating));
        assert_eq!(input.level, RatingInput::from(&rating).level);
    }
}

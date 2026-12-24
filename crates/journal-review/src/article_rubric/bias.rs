//! Summarizes the ratings of all dimensions.

use super::dimensions::{DIMENSIONS, Dimension, SEVERITY_LABELS};
use super::rating::Rating;
use serde::Serialize;

/// One dimension and its rating, if any.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BiasItem {
    pub id: Dimension,
    pub title: &'static str,
    pub rating: Option<Rating>,
}

/// How far the article misleads, over all dimensions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bias {
    pub assessed: usize,
    pub not_applicable: usize,
    pub unknown: usize,
    pub max_level: Option<u8>,
    pub summary: String,
    pub items: Vec<BiasItem>,
}

pub(super) fn bias_for(ratings: &[(Dimension, Rating)]) -> Bias {
    let rating =
        |id| ratings.iter().find(|(dimension, _)| *dimension == id).map(|(_, rating)| rating.clone());
    let items: Vec<_> =
        DIMENSIONS.iter().map(|d| BiasItem { id: d.id, title: d.title, rating: rating(d.id) }).collect();
    let levels: Vec<u8> = items
        .iter()
        .filter_map(|item| match &item.rating {
            Some(Rating::Assessed(rating)) => Some(rating.level),
            _ => None,
        })
        .collect();
    let not_applicable =
        items.iter().filter(|item| matches!(item.rating, Some(Rating::NotApplicable { .. }))).count();
    let unknown = items.len() - levels.len() - not_applicable;
    let max_level = levels.iter().copied().max();
    let mut summary = match max_level {
        None => "근거를 대조해 단계가 정해진 기준이 없습니다.".into(),
        Some(0) => format!("대조한 {}개 기준에서 뚜렷한 치우침을 찾지 못했습니다.", levels.len()),
        Some(level) => format!(
            "대조한 기준에서 확인된 가장 큰 영향은 {level}단계({})입니다.",
            SEVERITY_LABELS[usize::from(level)]
        ),
    };
    if unknown > 0 {
        summary += &format!(" 자료 또는 판단이 부족한 기준은 {unknown}개입니다.");
    }
    if not_applicable > 0 {
        summary += &format!(" 적용 대상에서 제외한 기준은 {not_applicable}개입니다.");
    }
    Bias { assessed: levels.len(), not_applicable, unknown, max_level, summary, items }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dimensions_without_a_rating_stay_unknown() {
        let excluded = Rating::NotApplicable { reason: "비교할 주장이 없다".into() };
        let bias = bias_for(&[(Dimension::Standards, excluded)]);
        assert_eq!((bias.assessed, bias.not_applicable, bias.unknown, bias.max_level), (0, 1, 3, None));
        assert!(bias.summary.contains("3개입니다") && bias.summary.contains("1개입니다"));
    }
}

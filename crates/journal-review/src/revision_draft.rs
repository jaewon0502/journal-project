//! Port of `tools/rust_parity/reference/revision-draft.js`: a copy of the article
//! with checked corrections.
//!
//! Only accept reports rebuilt by the engine or from a work file. Saved JSON and
//! unsaved form values are not validated review decisions.

use crate::error::{Result, refuse};
use crate::report::{Position, Report, Row};
use crate::verdict::{RowStatus, Status, Verdict};
use journal_source::js::trim;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One checked correction at one place of the article, in UTF-16 offsets.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Correction {
    pub row_id: String,
    pub start: usize,
    pub end: usize,
    pub original: String,
    pub replacement: String,
    /// The checksum of the receipt, which covers the article and the cited evidence.
    pub binding: String,
}

/// The corrections that recorded verdicts support, in article order.
pub fn proposals(report: &Report) -> Result<Vec<Correction>> {
    let mut items = vec![];
    let offsets = byte_offsets(&report.article);
    let passage = |at: &Position| report.article.get(*offsets.get(at.start)?..*offsets.get(at.end)?);
    for row in &report.rows {
        let Some((replacement, binding)) = checked_correction(row) else { continue };
        for position in &row.positions {
            if position.start >= position.end || passage(position) != Some(&row.text) {
                return refuse("정정할 구절의 위치가 현재 원문과 다릅니다.");
            }
            items.push(Correction {
                row_id: row.id.clone(),
                start: position.start,
                end: position.end,
                original: row.text.clone(),
                replacement: replacement.to_owned(),
                binding: binding.to_owned(),
            });
        }
    }
    items.sort_by_key(|item| item.start);
    Ok(items)
}

/// The correction and the receipt checksum of a row without an open edit.
fn checked_correction(row: &Row) -> Option<(&str, &str)> {
    let receipt = row.receipt.as_ref()?;
    let Verdict::Contradicted { correction: Some(correction) } = &receipt.body.judgment.verdict else {
        return None;
    };
    let current = row.draft_pending != Some(true)
        && row.status == RowStatus::Decided(Status::Contradicted)
        && receipt.body.row_id == row.id
        && !receipt.body.binding.is_empty()
        && (receipt.body.binding == row.binding || row.sources_changed)
        && !receipt.body.article_binding.is_empty()
        && receipt.body.article_binding == row.article_binding
        && !receipt.checksum.is_empty();
    let changed = !trim(correction).is_empty() && trim(correction) != trim(&row.text);
    (current && changed).then_some((correction, &receipt.checksum))
}

/// The byte offset of every UTF-16 offset. The middle of a surrogate pair gets no character boundary.
fn byte_offsets(text: &str) -> Vec<usize> {
    text.char_indices().flat_map(|(at, ch)| at..at + ch.len_utf16()).chain([text.len()]).collect()
}

/// The article with the selected corrections, which a form holds as JSON.
pub fn apply(report: &Report, selections: &Value) -> Result<String> {
    let Some(selections) = selections.as_array().filter(|selections| !selections.is_empty()) else {
        return refuse("적용할 정정 문구를 한 곳 이상 선택하세요.");
    };
    let current = proposals(report)?;
    let find = |selection: &Value| {
        let selection = selection.is_object().then(|| Correction::deserialize(selection).ok())??;
        // The last of the corrections that start at one place counts.
        let last = current.partition_point(|item| item.start <= selection.start).checked_sub(1)?;
        Some(&current[last]).filter(|item| **item == selection)
    };
    let Some(mut selected) = selections.iter().map(find).collect::<Option<Vec<_>>>() else {
        return refuse("원문이나 확인한 정정 문구가 바뀌었습니다. 현재 검토 결과에서 다시 선택하세요.");
    };
    selected.sort_by_key(|item| item.start);
    let offsets = byte_offsets(&report.article);
    let (mut text, mut cursor) = (String::new(), 0);
    for item in selected {
        if item.start < cursor {
            return refuse("같은 위치나 겹치는 구절을 두 번 선택했습니다.");
        }
        text += &report.article[offsets[cursor]..offsets[item.start]];
        text += &item.replacement;
        cursor = item.end;
    }
    Ok(text + &report.article[offsets[cursor]..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_inside_an_emoji_is_no_character_boundary() {
        let (text, offsets) = ("가😀나", byte_offsets("가😀나"));
        assert_eq!(offsets, [0, 3, 4, 7, 10]);
        assert_eq!((text.get(offsets[1]..offsets[3]), text.get(offsets[1]..offsets[2])), (Some("😀"), None));
    }
}

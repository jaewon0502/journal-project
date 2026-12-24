//! The verdicts that an editor can give a passage.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// An editor's verdict on a passage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Fact,
    Attribution,
    Opinion,
    Mixed,
    Partial,
    Held,
    Contradicted,
    /// The passage makes no claim: a byline, a credit or a label.
    #[serde(rename = "no-claim")]
    NoClaim,
}

impl Status {
    /// The verdicts that every plain passage allows. `NoClaim` is not one of them.
    pub const ALL: [Self; 7] = [
        Self::Fact,
        Self::Attribution,
        Self::Opinion,
        Self::Mixed,
        Self::Partial,
        Self::Held,
        Self::Contradicted,
    ];
}

/// The verdict on a passage, if there is one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RowStatus {
    #[default]
    Pending,
    #[serde(untagged)]
    Decided(Status),
}

/// The verdict on what a quoted speaker said.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ContentStatus {
    Unverified,
    Opinion,
    Supported,
    Contradicted,
}

/// What the evidence says about the words of a quoted speaker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    Unverified,
    Opinion { reason: String },
    Supported { reason: String, source_ids: Vec<String> },
    Contradicted { reason: String, source_ids: Vec<String>, claim: String },
}

/// The editor's check that reported words are true, and not only that somebody said them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportedFact {
    /// Sorted, at least one. The sources that show the fact, beside the record of the speech.
    pub content_source_ids: Vec<String>,
    /// The editor checked that a source which names a speaker is still a record, and does not
    /// only tell the words again.
    pub record_checked: bool,
}

/// A verdict with the parts of the passage that it covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// `reported` is set when the passage reports speech and the editor checked its content.
    Fact {
        reported: Option<ReportedFact>,
    },
    Attribution(Content),
    Opinion,
    Mixed {
        fact_span: String,
        opinion_span: String,
        /// As in `Fact`.
        reported: Option<ReportedFact>,
    },
    Partial {
        fact_span: String,
        remaining_spans: Vec<String>,
    },
    Held,
    /// The correction is set when the editor checked that the evidence supports it.
    Contradicted {
        correction: Option<String>,
    },
    NoClaim,
}

/// A checked verdict and its grounds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "FlatJudgment", into = "FlatJudgment")]
pub struct Judgment {
    pub verdict: Verdict,
    /// Sorted.
    pub source_ids: Vec<String>,
    pub reason: String,
}

/// The fields of a judgment in the order that receipt checksums cover. A new field goes
/// last and is left out when unset, so that the checksums of older receipts still hold.
#[derive(Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct FlatJudgment {
    status: RowStatus,
    source_ids: Vec<String>,
    reason: String,
    acknowledged: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    content_status: Option<ContentStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    content_checked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    content_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    content_source_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    content_claim: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    correction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    correction_checked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fact_span: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    opinion_span: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    remaining_spans: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reported_fact_checked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    content_record_checked: Option<bool>,
}

impl FlatJudgment {
    /// Whether the content fields are those of the verdict, no more and no fewer. Dropping
    /// a field or filling a gap would change what a receipt says.
    fn has_fitting_content(&self, status: Status) -> bool {
        use ContentStatus::*;
        let content = self.content_status;
        let judged = matches!(content, Some(Opinion | Supported | Contradicted));
        let compared = matches!(content, Some(Supported | Contradicted));
        let reported = self.reported_fact_checked;
        let sourced = self.content_source_ids.as_ref().is_some_and(|ids| !ids.is_empty());
        let may_be_reported = matches!(status, Status::Fact | Status::Mixed) && sourced;
        content.is_some() == (status == Status::Attribution)
            && self.content_checked == judged.then_some(true)
            && self.content_reason.is_some() == judged
            && self.content_source_ids.is_some() == (compared || reported.is_some())
            && self.content_claim.is_some() == (content == Some(Contradicted))
            && reported.is_none_or(|checked| checked && may_be_reported)
            && self.content_record_checked.is_none_or(|checked| checked && reported.is_some())
    }
}

impl Judgment {
    /// The judgment of a saved receipt, when it says no more and no less than the receipt.
    /// Reading a report is less strict: it drops a correction that nobody checked, and spans
    /// that the verdict does not use. Unknown fields do not count.
    pub(crate) fn read_exact(saved: &Value) -> Option<Self> {
        let judgment = Self::deserialize(saved).ok()?;
        let same = FlatJudgment::deserialize(saved).ok()? == FlatJudgment::from(judgment.clone());
        same.then_some(judgment)
    }
    pub fn status(&self) -> Status {
        match self.verdict {
            Verdict::Fact { .. } => Status::Fact,
            Verdict::Attribution(_) => Status::Attribution,
            Verdict::Opinion => Status::Opinion,
            Verdict::Mixed { .. } => Status::Mixed,
            Verdict::Partial { .. } => Status::Partial,
            Verdict::Held => Status::Held,
            Verdict::Contradicted { .. } => Status::Contradicted,
            Verdict::NoClaim => Status::NoClaim,
        }
    }
    pub fn content_status(&self) -> Option<ContentStatus> {
        let Verdict::Attribution(content) = &self.verdict else { return None };
        Some(match content {
            Content::Unverified => ContentStatus::Unverified,
            Content::Opinion { .. } => ContentStatus::Opinion,
            Content::Supported { .. } => ContentStatus::Supported,
            Content::Contradicted { .. } => ContentStatus::Contradicted,
        })
    }
    /// The sources that check what a speaker said, for every verdict that has them.
    pub(crate) fn content_source_ids(&self) -> &[String] {
        match &self.verdict {
            Verdict::Attribution(
                Content::Supported { source_ids, .. } | Content::Contradicted { source_ids, .. },
            ) => source_ids,
            Verdict::Fact { reported: Some(reported) } | Verdict::Mixed { reported: Some(reported), .. } => {
                &reported.content_source_ids
            }
            _ => &[],
        }
    }
}

impl From<Judgment> for FlatJudgment {
    fn from(judgment: Judgment) -> Self {
        let (status, content_status) = (judgment.status(), judgment.content_status());
        let mut flat = Self {
            status: RowStatus::Decided(status),
            source_ids: judgment.source_ids,
            reason: judgment.reason,
            acknowledged: true,
            content_status,
            ..Self::default()
        };
        let mut set_reported = |reported: Option<ReportedFact>| {
            flat.reported_fact_checked = reported.is_some().then_some(true);
            flat.content_record_checked =
                reported.as_ref().filter(|reported| reported.record_checked).map(|_| true);
            flat.content_source_ids = reported.map(|reported| reported.content_source_ids);
        };
        match judgment.verdict {
            Verdict::Fact { reported } => set_reported(reported),
            Verdict::Attribution(content) => {
                let (reason, source_ids, claim) = match content {
                    Content::Unverified => (None, None, None),
                    Content::Opinion { reason } => (Some(reason), None, None),
                    Content::Supported { reason, source_ids } => (Some(reason), Some(source_ids), None),
                    Content::Contradicted { reason, source_ids, claim } => {
                        (Some(reason), Some(source_ids), Some(claim))
                    }
                };
                flat.content_checked = reason.is_some().then_some(true);
                (flat.content_reason, flat.content_source_ids, flat.content_claim) =
                    (reason, source_ids, claim);
            }
            Verdict::Mixed { fact_span, opinion_span, reported } => {
                set_reported(reported);
                (flat.fact_span, flat.opinion_span) = (Some(fact_span), Some(opinion_span));
            }
            Verdict::Partial { fact_span, remaining_spans } => {
                (flat.fact_span, flat.remaining_spans) = (Some(fact_span), Some(remaining_spans));
            }
            Verdict::Contradicted { correction } => {
                flat.correction_checked = correction.is_some().then_some(true);
                flat.correction = correction;
            }
            Verdict::Opinion | Verdict::Held | Verdict::NoClaim => {}
        }
        flat
    }
}

impl TryFrom<FlatJudgment> for Judgment {
    type Error = &'static str;

    fn try_from(flat: FlatJudgment) -> std::result::Result<Self, &'static str> {
        let RowStatus::Decided(status) = flat.status else { return Err("a receipt needs a verdict") };
        if !flat.has_fitting_content(status) {
            return Err("a receipt has content fields that do not fit its verdict");
        }
        let text = |field: Option<String>| field.unwrap_or_default();
        let reported = |ids: Option<Vec<String>>| {
            let checked = flat.reported_fact_checked == Some(true);
            checked.then(|| ReportedFact {
                content_source_ids: ids.unwrap_or_default(),
                record_checked: flat.content_record_checked == Some(true),
            })
        };
        let verdict = match status {
            Status::Fact => Verdict::Fact { reported: reported(flat.content_source_ids) },
            Status::Opinion => Verdict::Opinion,
            Status::Held => Verdict::Held,
            Status::NoClaim => Verdict::NoClaim,
            Status::Attribution => {
                let (reason, source_ids) =
                    (text(flat.content_reason), flat.content_source_ids.unwrap_or_default());
                let status = flat.content_status.ok_or("an attribution needs a content status")?;
                Verdict::Attribution(match status {
                    ContentStatus::Unverified => Content::Unverified,
                    ContentStatus::Opinion => Content::Opinion { reason },
                    ContentStatus::Supported => Content::Supported { reason, source_ids },
                    ContentStatus::Contradicted => {
                        Content::Contradicted { reason, source_ids, claim: text(flat.content_claim) }
                    }
                })
            }
            Status::Mixed => Verdict::Mixed {
                fact_span: text(flat.fact_span),
                opinion_span: text(flat.opinion_span),
                reported: reported(flat.content_source_ids),
            },
            Status::Partial => Verdict::Partial {
                fact_span: text(flat.fact_span),
                remaining_spans: flat.remaining_spans.unwrap_or_default(),
            },
            Status::Contradicted => Verdict::Contradicted {
                correction: flat.correction.filter(|_| flat.correction_checked == Some(true)),
            },
        };
        Ok(Self { verdict, source_ids: flat.source_ids, reason: flat.reason })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A fact with other fields.
    fn flat(fields: &Value) -> Value {
        let mut flat =
            json!({"status": "fact", "sourceIds": ["a"], "reason": "대조했다", "acknowledged": true});
        if let (Some(flat), Some(fields)) = (flat.as_object_mut(), fields.as_object()) {
            flat.extend(fields.clone());
        }
        flat
    }
    fn read(fields: &Value) -> Option<Judgment> {
        Judgment::deserialize(flat(fields)).ok()
    }

    #[test]
    fn a_judgment_keeps_every_field() {
        let whole = |fields: &Value| {
            let judgment = read(fields)?;
            // A checksum covers every field in its order.
            assert_eq!(json!(judgment).to_string(), flat(fields).to_string());
            Some(judgment)
        };
        for fields in [
            json!({}),
            json!({"status": "no-claim"}),
            json!({"status": "attribution", "contentStatus": "unverified"}),
            json!({"status": "attribution", "contentStatus": "opinion", "contentChecked": true, "contentReason": "평가다"}),
            json!({"status": "mixed", "factSpan": "가", "opinionSpan": "나"}),
        ] {
            assert_eq!(whole(&fields).map(|judgment| judgment.content_source_ids().len()), Some(0));
        }
        for fields in [
            json!({"contentSourceIds": ["b"], "reportedFactChecked": true}),
            json!({"status": "mixed", "contentSourceIds": ["b"], "factSpan": "가", "opinionSpan": "나", "reportedFactChecked": true}),
            json!({"contentSourceIds": ["b"], "reportedFactChecked": true, "contentRecordChecked": true}),
            json!({"status": "attribution", "contentStatus": "supported", "contentChecked": true, "contentReason": "대조했다", "contentSourceIds": ["b"]}),
        ] {
            let judgment = whole(&fields);
            assert_eq!(judgment.as_ref().map(Judgment::content_source_ids), Some(&["b".to_owned()][..]));
        }
    }

    #[test]
    fn a_field_that_the_verdict_does_not_use_is_refused() {
        for fields in [
            json!({"contentSourceIds": ["b"]}),
            json!({"contentStatus": "unverified"}),
            json!({"contentSourceIds": ["b"], "reportedFactChecked": false}),
            json!({"status": "opinion", "reportedFactChecked": true}),
            json!({"contentRecordChecked": true}),
            json!({"contentSourceIds": ["b"], "reportedFactChecked": true, "contentRecordChecked": false}),
            json!({"status": "attribution", "contentStatus": "unverified", "contentChecked": true}),
            json!({"status": "attribution", "contentStatus": "unverified", "contentReason": "대조했다"}),
            json!({"status": "attribution", "contentStatus": "opinion", "contentSourceIds": ["b"]}),
            json!({"status": "attribution", "contentStatus": "supported", "contentChecked": true, "contentReason": "대조했다", "contentSourceIds": ["b"], "contentClaim": "가"}),
        ] {
            assert_eq!(read(&fields), None, "{fields}");
        }
    }

    #[test]
    fn a_missing_field_is_not_filled_in() {
        let spoken = |status: &str| json!({"status": "attribution", "contentStatus": status, "contentChecked": true, "contentReason": "대조했다"});
        let mut supported = spoken("supported");
        supported["contentSourceIds"] = json!(["b"]);
        let mut contradicted = supported.clone();
        contradicted["contentStatus"] = json!("contradicted");
        contradicted["contentClaim"] = json!("가");
        let reported = json!({"contentSourceIds": ["b"], "reportedFactChecked": true});
        let mut mixed = json!({"status": "mixed", "factSpan": "가", "opinionSpan": "나"});
        mixed["contentSourceIds"] = json!([]);
        mixed["reportedFactChecked"] = json!(true);
        assert_eq!(read(&mixed), None);
        mixed["contentSourceIds"] = json!(["b"]);
        for (whole, needed) in [
            (spoken("opinion"), &["contentChecked", "contentReason"][..]),
            (supported, &["contentChecked", "contentReason", "contentSourceIds"]),
            (contradicted, &["contentChecked", "contentReason", "contentSourceIds", "contentClaim"]),
            (reported, &["contentSourceIds"]),
            (mixed, &["contentSourceIds"]),
        ] {
            assert!(read(&whole).is_some(), "{whole}");
            for field in needed {
                let mut changed = whole.clone();
                changed[field] = Value::Null;
                assert_eq!(read(&changed), None, "{field} of {whole}");
                if whole[field] == true {
                    changed[field] = json!(false);
                    assert_eq!(read(&changed), None, "{field} of {whole}");
                }
            }
        }
        assert_eq!(read(&json!({"contentSourceIds": [], "reportedFactChecked": true})), None);
    }

    #[test]
    fn a_saved_receipt_is_read_exactly() {
        let exact = |fields: &Value| Judgment::read_exact(&flat(fields)).is_some();
        assert!(exact(&json!({"protocol": "journal-review/1"})));
        for fields in [
            json!({"acknowledged": false}),
            json!({"factSpan": "가"}),
            json!({"status": "contradicted", "correction": "나"}),
            json!({"status": "partial", "factSpan": "가"}),
        ] {
            assert!(read(&fields).is_some() && !exact(&fields), "{fields}");
        }
    }

    #[test]
    fn no_claim_is_not_a_verdict_for_every_passage() {
        assert_eq!(json!(Status::NoClaim), "no-claim");
        assert!(!Status::ALL.contains(&Status::NoClaim));
    }
}

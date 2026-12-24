//! The verdicts that an editor can give a passage.

use serde::{Deserialize, Serialize};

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
}

impl Status {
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

/// A verdict with the parts of the passage that it covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Fact,
    Attribution(Content),
    Opinion,
    Mixed {
        fact_span: String,
        opinion_span: String,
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

/// The fields of a judgment in the order that receipt checksums cover.
#[derive(Default, Serialize, Deserialize)]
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
}

impl Judgment {
    pub fn status(&self) -> Status {
        match self.verdict {
            Verdict::Fact => Status::Fact,
            Verdict::Attribution(_) => Status::Attribution,
            Verdict::Opinion => Status::Opinion,
            Verdict::Mixed { .. } => Status::Mixed,
            Verdict::Partial { .. } => Status::Partial,
            Verdict::Held => Status::Held,
            Verdict::Contradicted { .. } => Status::Contradicted,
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
    /// The sources that check what the speaker said.
    pub(crate) fn content_source_ids(&self) -> &[String] {
        match &self.verdict {
            Verdict::Attribution(
                Content::Supported { source_ids, .. } | Content::Contradicted { source_ids, .. },
            ) => source_ids,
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
        match judgment.verdict {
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
            Verdict::Mixed { fact_span, opinion_span } => {
                (flat.fact_span, flat.opinion_span) = (Some(fact_span), Some(opinion_span));
            }
            Verdict::Partial { fact_span, remaining_spans } => {
                (flat.fact_span, flat.remaining_spans) = (Some(fact_span), Some(remaining_spans));
            }
            Verdict::Contradicted { correction } => {
                flat.correction_checked = correction.is_some().then_some(true);
                flat.correction = correction;
            }
            Verdict::Fact | Verdict::Opinion | Verdict::Held => {}
        }
        flat
    }
}

impl TryFrom<FlatJudgment> for Judgment {
    type Error = &'static str;

    fn try_from(flat: FlatJudgment) -> std::result::Result<Self, &'static str> {
        let RowStatus::Decided(status) = flat.status else { return Err("a receipt needs a verdict") };
        let text = |field: Option<String>| field.unwrap_or_default();
        let verdict = match status {
            Status::Fact => Verdict::Fact,
            Status::Opinion => Verdict::Opinion,
            Status::Held => Verdict::Held,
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
            Status::Mixed => {
                Verdict::Mixed { fact_span: text(flat.fact_span), opinion_span: text(flat.opinion_span) }
            }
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

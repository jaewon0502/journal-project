//! Checks a verdict before it is recorded.

mod byline;
mod reported;
mod settled;

use crate::address::origin_address;
use crate::error::Error;
use crate::json::compare;
use crate::loose::{self, Field};
use crate::reading::only_opinion;
use crate::source::{Catalog, Source, nonblank, related_documents};
use crate::spans::{checked_clause, outside, strict_span, unchecked_parts};
use crate::speech::{SpeechScope, excerpt_identity, only_reports, single_assertion};
use crate::triage::{cites_a_record, reports_speech};
use crate::verdict::{Content, ContentStatus, Judgment, Status, Verdict};
use crate::wording::{ends_in_value_judgment, event_fact, forecast, has_assessment, quantitative};
use journal_source::js::trim;
use journal_source::re;
use serde::Deserialize;
use serde_json::Value;
use std::borrow::Cow;
use std::collections::HashSet;
use std::ops::Range;

use RefusalKind::{Independence, Input, MissingSource, WordRule};
pub(crate) use byline::is_byline_or_credit;
use reported::require_reported_spans;
pub(crate) use reported::{divides_reported_words, require_other_evidence, require_reported_fact};
pub use reported::{needs_record_check, retold_speech_caution};
use reported::{reported_fact, require_fitting_tick};

const EXPECTATION: &str =
    "전망은 발언 당시의 예상으로 기록하세요. 실제 결과를 판단할 자료가 부족하면 내용 미확인으로 남겨 주세요.";
const SWAPPED: &str = "평가로 표시한 구절에 확인할 사실이 있거나 사실과 평가 구절의 위치가 바뀌었습니다.";

/// A verdict as a form or a work file holds it, before any check.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DecisionInput {
    pub status: Field<Status>,
    pub source_ids: Field<Vec<String>>,
    pub reason: Field<String>,
    pub acknowledged: Field<bool>,
    pub content_status: Field<ContentStatus>,
    pub content_checked: Field<bool>,
    pub content_reason: Field<String>,
    pub content_source_ids: Field<Vec<String>>,
    pub correction: Field<String>,
    pub correction_checked: Field<bool>,
    pub fact_span: Field<String>,
    pub opinion_span: Field<String>,
    /// On a passage that reports speech: a source other than the speech shows the fact.
    pub reported_fact_checked: Field<bool>,
    /// A content source that names a speaker is a record, and does not only tell the words again.
    pub content_record_checked: Field<bool>,
}

impl DecisionInput {
    pub fn read(value: &Value) -> Self {
        loose::read(value)
    }
}

/// What the refusal of a verdict rests on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusalKind {
    /// The wording of the passage does not allow the verdict. Only this kind can change
    /// for an old record when the word rules change.
    WordRule,
    /// A source for the content is the speech record again, or a copy of it.
    Independence,
    /// A source for the content only repeats turns of the cited speech.
    RepeatedSpeech,
    /// A needed source is not chosen, not registered or named twice.
    MissingSource,
    /// A field is empty, malformed or does not fit the passage.
    Input,
}

/// A refused verdict. As an [`Error`] it is only its message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub kind: RefusalKind,
    pub error: Error,
    /// The field of [`DecisionInput`] to look at, by its name in the page.
    pub field: Option<&'static str>,
}

/// Names the field that a check is about. The name that is nearest to the check stands.
trait At {
    fn at(self, field: &'static str) -> Self;
}

impl<T> At for Result<T, Refusal> {
    fn at(self, field: &'static str) -> Self {
        self.map_err(|refusal| Refusal { field: refusal.field.or(Some(field)), ..refusal })
    }
}

impl RefusalKind {
    pub(crate) fn refuse<T>(self, message: impl Into<Cow<'static, str>>) -> Result<T, Refusal> {
        Err(self.with(Error::Refused(message.into())))
    }
    fn with(self, error: Error) -> Refusal {
        Refusal { kind: self, error, field: None }
    }
}

impl From<Refusal> for Error {
    fn from(refusal: Refusal) -> Self {
        refusal.error
    }
}

/// The ids when each is registered and none repeats.
fn known_ids(ids: &Field<Vec<String>>, catalog: &Catalog) -> Option<Vec<String>> {
    let ids = ids.get()?;
    let distinct: HashSet<_> = ids.iter().collect();
    if distinct.len() != ids.len() || ids.iter().any(|id| catalog.get(id).is_none()) {
        return None;
    }
    let mut ids = ids.clone();
    ids.sort_by(|a, b| compare(a, b));
    Some(ids)
}

/// Whether a fact on this text needs a source of its own beside the record of the speech.
pub fn needs_another_source(text: &str) -> bool {
    reports_speech(text) && !cites_a_record(text)
}

/// Whether a fact on this text can hold such a source without needing it: 군 통계에 따르면 ….
pub fn can_hold_another_source(text: &str) -> bool {
    cites_a_record(text)
}

/// Check a verdict on `text` against the verdicts that the passage allows. Whether the content
/// sources only repeat the speech is a separate check, `speech::repeats_speech`.
pub(crate) fn judge(
    text: &str,
    allowed: &[Status],
    decision: &DecisionInput,
    catalog: &Catalog,
) -> Result<Judgment, Refusal> {
    if decision.acknowledged != Field::Given(true) {
        return Input.refuse("원문과 판단 범위를 직접 확인했다는 표시가 필요합니다.").at("acknowledged");
    }
    let choose_status = "이 구간의 발언·평가·사실 범위를 구분하는 처리를 선택하세요.";
    let Some(status) = decision.status.get().copied() else {
        return Input.refuse(choose_status).at("status");
    };
    if !allowed.contains(&status) {
        return WordRule.refuse(choose_status).at("status");
    }
    if !nonblank(decision.reason.text()) {
        return Input.refuse("판단 이유 또는 추가로 확인할 내용을 적으세요.").at("reason");
    }
    let Some(source_ids) = known_ids(&decision.source_ids, catalog) else {
        return MissingSource.refuse("목록에서 확인한 근거를 다시 선택하세요.").at("sourceIds");
    };
    if source_ids.is_empty() && !matches!(status, Status::Opinion | Status::Held | Status::NoClaim) {
        return MissingSource.refuse("직접 확인한 원자료를 하나 이상 선택하세요.").at("sourceIds");
    }
    // 군 통계에 따르면 …: that record is enough. An older verdict on such words can hold two sources.
    let two_sources = decision.reported_fact_checked == Field::Given(true)
        || decision.content_source_ids.get().is_some_and(|ids| !ids.is_empty());
    let speech = matches!(status, Status::Fact | Status::Mixed)
        && (needs_another_source(text) || two_sources && reports_speech(text));
    if matches!(status, Status::Fact | Status::Mixed) {
        require_fitting_tick(decision, speech).at("contentSourceIds")?;
    }
    let verdict = match status {
        Status::Fact if speech => {
            require_reported_fact(text).at("status")?;
            let reported = reported_fact(decision, catalog, &source_ids).at("contentSourceIds")?;
            Verdict::Fact { reported: Some(reported) }
        }
        Status::Mixed if speech => {
            let fact = fact_range(text, decision)?;
            let opinion = opinion_range(text, &fact, decision)?;
            require_reported_spans(text, &fact, &opinion).at("factSpan")?;
            let reported = reported_fact(decision, catalog, &source_ids).at("contentSourceIds")?;
            Verdict::Mixed {
                fact_span: text[fact].to_owned(),
                opinion_span: text[opinion].to_owned(),
                reported: Some(reported),
            }
        }
        Status::Fact => Verdict::Fact { reported: None },
        Status::Opinion => Verdict::Opinion,
        Status::Held => Verdict::Held,
        Status::NoClaim if is_byline_or_credit(text) => Verdict::NoClaim,
        Status::NoClaim => {
            return WordRule
                .refuse(
                    "기자 이름·사진 출처·연락처만 적은 줄이 아니면 확인할 주장이 있습니다. 다른 판단을 고르세요.",
                )
                .at("status");
        }
        Status::Attribution => {
            Verdict::Attribution(check_content(text, decision, catalog, &source_ids).at("contentStatus")?)
        }
        Status::Contradicted => Verdict::Contradicted { correction: checked_correction(text, decision)? },
        Status::Partial | Status::Mixed => {
            let fact = fact_range(text, decision)?;
            checked_clause(text, &fact).map_err(|error| WordRule.with(error)).at("factSpan")?;
            let fact_span = text[fact.clone()].to_owned();
            if status == Status::Mixed {
                let opinion_span = opinion_span(text, &fact, decision).at("opinionSpan")?;
                Verdict::Mixed { fact_span, opinion_span, reported: None }
            } else {
                let remaining_spans = unchecked_parts(text, &fact);
                if !remaining_spans.iter().any(|span| re!(r"[\p{L}\p{N}]").test(span)) {
                    return Input.refuse("미확인 주장이 남는 구간을 구별하세요.").at("factSpan");
                }
                Verdict::Partial { fact_span, remaining_spans }
            }
        }
    };
    Ok(Judgment { verdict, source_ids, reason: decision.reason.text().to_owned() })
}

/// The replacement wording, when the editor gave one and checked it.
fn checked_correction(text: &str, decision: &DecisionInput) -> Result<Option<String>, Refusal> {
    let correction = decision.correction.text();
    if correction.is_empty() && !decision.correction.is_malformed() {
        return Ok(None);
    }
    let checked = decision.correction_checked == Field::Given(true);
    let is_new = nonblank(correction) && trim(correction) != trim(text);
    if !checked || !is_new {
        return Input
            .refuse("원문과 다른 정정 문구를 입력하고 근거가 정정 문구 전체를 지지하는지 확인하세요.")
            .at(if is_new { "correctionChecked" } else { "correction" });
    }
    Ok(Some(correction.to_owned()))
}

fn fact_range(text: &str, decision: &DecisionInput) -> Result<Range<usize>, Refusal> {
    strict_span(text, &decision.fact_span, "확인한 사실 구절")
        .map_err(|error| Input.with(error))
        .at("factSpan")
}

fn opinion_range(text: &str, fact: &Range<usize>, decision: &DecisionInput) -> Result<Range<usize>, Refusal> {
    let opinion = strict_span(text, &decision.opinion_span, "평가 구절")
        .map_err(|error| Input.with(error))
        .at("opinionSpan")?;
    if fact.start < opinion.end && opinion.start < fact.end {
        return Input.refuse("사실과 평가 구절이 겹칩니다.").at("opinionSpan");
    }
    Ok(opinion)
}

/// Whether the judgment holds a fact, or the two are the wrong way round.
fn swaps_fact_and_judgment(fact: &str, opinion: &str) -> bool {
    (has_assessment(fact) && !has_assessment(opinion))
        || (!forecast().test(opinion) && (quantitative().test(opinion) || event_fact().test(opinion)))
}

/// The judgment that completes a passage beside its checked fact.
fn opinion_span(text: &str, fact: &Range<usize>, decision: &DecisionInput) -> Result<String, Refusal> {
    let opinion = opinion_range(text, fact, decision)?;
    let mut spans = [fact, &opinion];
    spans.sort_by_key(|span| span.start);
    let punctuation = re!(r"^[\s\p{P}]*$");
    if outside(text, &spans).iter().any(|gap| !punctuation.test(gap)) {
        return Input.refuse(
            "사실·평가 구절에 포함되지 않은 말이 있습니다. 두 구절에 포함하거나 부분 확인으로 남겨 주세요.",
        );
    }
    let (fact, opinion) = (&text[fact.clone()], &text[opinion]);
    if swaps_fact_and_judgment(fact, opinion) {
        return WordRule.refuse(SWAPPED);
    }
    Ok(opinion.to_owned())
}

/// The passage with all kinds of quotation marks written as “ and ”.
fn unify_quotation_marks(text: &str) -> String {
    let straight_single = re!(r"(?<![A-Za-z])'([^'\n]+)'(?![A-Za-z])");
    let curly = text.replace(['‘', '「', '『'], "“").replace(['’', '」', '』'], "”");
    straight_single.replace_all(&curly, |m| format!("“{}”", m.get(1).unwrap_or_default()))
}

/// Check the verdict on what the speaker said.
fn check_content(
    original: &str,
    decision: &DecisionInput,
    catalog: &Catalog,
    speech_ids: &[String],
) -> Result<Content, Refusal> {
    let status = match decision.content_status {
        Field::Absent | Field::Null => ContentStatus::Unverified,
        Field::Malformed(_) => return Input.refuse("발언 내용의 검토 상태를 확인하세요."),
        Field::Given(status) => status,
    };
    if status == ContentStatus::Unverified {
        return Ok(Content::Unverified);
    }
    let has_reason = nonblank(decision.content_reason.text());
    if decision.content_checked != Field::Given(true) || !has_reason {
        return Input.refuse("발언 내용의 범위와 판단 이유를 확인하세요.").at(if has_reason {
            "contentChecked"
        } else {
            "contentReason"
        });
    }
    let reason = decision.content_reason.text().to_owned();
    if status == ContentStatus::Opinion {
        if !only_opinion(original) {
            return WordRule
                .refuse("발언에 남은 사실·의혹을 별도 근거로 확인하거나 내용 미확인으로 남겨 주세요.");
        }
        return Ok(Content::Opinion { reason });
    }
    let text = &*unify_quotation_marks(original);
    let scope = SpeechScope::read(text);
    require_assertion(text, &scope, status)?;
    let claim = if status == ContentStatus::Contradicted {
        Some(single_assertion(original, text, &scope).or_else(refuse_claim)?)
    } else {
        None
    };
    let Some(source_ids) = known_ids(&decision.content_source_ids, catalog).filter(|ids| !ids.is_empty())
    else {
        return MissingSource
            .refuse("발언의 내용 자체를 확인한 별도의 원자료를 선택하세요.")
            .at("contentSourceIds");
    };
    require_independent(&source_ids, speech_ids, catalog).at("contentSourceIds")?;
    Ok(match claim {
        Some(claim) => Content::Contradicted { reason, source_ids, claim },
        None => Content::Supported { reason, source_ids },
    })
}

/// Refuse a speech that holds no single statement of fact, and name the words that stand in the way.
fn refuse_claim<T>(words: Option<String>) -> Result<T, Refusal> {
    WordRule.refuse(match words {
        Some(words) => format!(
            "화자가 직접 단정한 하나의 사실 진술만 대조하세요. 이 문장은 ‘{words}’ 때문에 그렇게 볼 수 없습니다. 발언 내용 미확인으로 남겨 주세요."
        )
        .into(),
        None => Cow::from(
            "화자가 직접 단정한 하나의 사실 진술만 대조하세요. 부인·질문·약속이거나 범위가 모호하면 발언 내용 미확인으로 남겨 주세요.",
        ),
    })
}

/// The words of the speaker. Without quotation marks, all words.
fn quoted_words(text: &str, scope: &SpeechScope) -> String {
    if scope.quotes.is_empty() { text.to_owned() } else { scope.quotes.join(" ") }
}

fn is_estimate(content: &str) -> bool {
    re!(r"(?:것으로|것이라(?:고)?|으로|로)\s*(?:추정|추산)(?:된|될|됐|했|하|한|되|됩)").test(content)
}

fn refuse_estimate<T>() -> Result<T, Refusal> {
    WordRule.refuse(
        "추정치를 실제 확정된 수치로 판정하기 어려우면 내용 미확인으로 남기고, 자료가 제시한 수치의 성격을 기록하세요.",
    )
}

fn is_expectation(content: &str, has_forecast: bool) -> bool {
    let recorded_decision = re!(
        r"(?:확정|의결|가결|승인|편성|기재|기록)(?:됐|되었|했|하였|되지\s*않았|하지\s*않았|(?:돼|되어)\s*있었?)(?:다|어요|습니다)(?:고\s*\S+다)?[.!。！]?$"
    );
    let expectation = re!(r"일\s*것|일\s*전망|예측(?:한|했|이)|예상(?:이|하)|전망(?:이|하)");
    let future = re!(r"내년|내일|다음\s*(?:달|해|분기)");
    has_forecast || expectation.test(content) || (future.test(content) && !recorded_decision.test(content))
}

fn is_question(content: &str) -> bool {
    re!(r"[?？]|겠(?:다|습니)|(?:인가요|일까요|나요|습니까)[.!]?$").test(content)
}

/// The words after the last quotation, which hold the reporting verb. `None` without a quotation.
fn after_quotation(text: &str) -> Option<&str> {
    let mut rest = text[text.rfind(['”', '"'])?..].chars();
    rest.next();
    Some(rest.as_str())
}

/// Whether the speaker denies, asks or promises something instead of stating it.
pub(crate) fn is_denied(text: &str) -> bool {
    let after = after_quotation(text);
    let denial_of_quote = re!(r"아니(?:라|었|냐)|사실이\s*아니");
    let denial_question_or_promise = re!(
        r"(?:말한|주장한|발표한|발언한|밝힌)\s*(?:적|사실)(?:이|은)?\s*없|(?:말하|주장하|발표하|발언하|밝히)지\s*않|(?:부인했|물었|되물었|반문했|질문했|약속했)다"
    );
    after.is_some_and(|after| denial_of_quote.test(after))
        || denial_question_or_promise.test(after.unwrap_or(text))
}

fn refuse_denial<T>() -> Result<T, Refusal> {
    WordRule.refuse(
        "부인·질문·약속의 원발언을 확인하고, 발언 속 표현을 독립된 사실로 단정하기 어려우면 내용 미확인으로 남겨 주세요.",
    )
}

/// Refuse to judge estimates, expectations, judgments, questions and denials as facts.
fn require_assertion(text: &str, scope: &SpeechScope, status: ContentStatus) -> Result<(), Refusal> {
    if scope.frame_fact && status == ContentStatus::Supported {
        return WordRule.refuse(
            "인용 밖에도 확인할 사실이 있습니다. 발언 귀속만 기록하거나, 독립적으로 확인한 절이 있으면 ‘일부 사실만 확인’을 골라 그 구절을 지정하세요.",
        );
    }
    let content = quoted_words(text, scope);
    if is_estimate(&content) {
        return refuse_estimate();
    }
    if is_expectation(&content, scope.has_forecast) {
        return WordRule.refuse(EXPECTATION);
    }
    if let [quote] = &scope.quotes[..]
        && only_reports(trim(after_quotation(text).unwrap_or(text)))
        && ends_in_value_judgment(quote)
    {
        return WordRule
            .refuse("화자의 가치 판단은 의견으로 기록하고, 함께 언급된 사실은 범위를 구분해 확인하세요.");
    }
    if is_question(&content) || is_denied(text) { refuse_denial() } else { Ok(()) }
}

/// Refuse sources that only carry the speech again.
pub(crate) fn require_independent(
    source_ids: &[String],
    speech_ids: &[String],
    catalog: &Catalog,
) -> Result<(), Refusal> {
    let unreadable = |error| Independence.with(error);
    let speech: Vec<&Source> = speech_ids.iter().filter_map(|id| catalog.get(id)).collect();
    let speech_documents = related_documents(catalog.sources(), &speech).map_err(unreadable)?;
    let speech_excerpts: HashSet<String> =
        speech.iter().map(|source| excerpt_identity(&source.excerpt)).collect();
    for source in source_ids.iter().filter_map(|id| catalog.get(id)) {
        if speech_documents.contains(&origin_address(&source.url).map_err(unreadable)?)
            || speech_excerpts.contains(&excerpt_identity(&source.excerpt))
        {
            return Independence.refuse(
                "발언과 다른 원자료가 필요합니다. 같은 문서, 그 문서를 재인용한 자료, 같은 발췌문은 발언 내용의 독립 근거가 될 수 없습니다.",
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn catalog() -> Catalog {
        let source = |id: &str, url: &str, excerpt: &str| json!({"id": id, "url": url, "locator": "1쪽", "version": "확정", "excerpt": excerpt});
        let sources = json!([
            source("speech", "https://a.example/speech", "시장: 참여자는 50명이다."),
            source("record", "https://b.example/record", "참여자 47명"),
            source("copy", "https://c.example/copy", "“시장: 참여자는 50명이다.”"),
        ]);
        Catalog::read(&sources).unwrap_or_else(|error| panic!("{error}"))
    }

    fn check(text: &str, fields: serde_json::Value) -> std::result::Result<Verdict, String> {
        let mut input = json!({"acknowledged": true, "reason": "대조했다", "sourceIds": ["speech"]});
        if let (Some(input), Some(fields)) = (input.as_object_mut(), fields.as_object()) {
            input.extend(fields.clone());
        }
        let judged = judge(text, &Status::ALL, &DecisionInput::read(&input), &catalog());
        judged.map(|judgment| judgment.verdict).map_err(|refusal| refusal.error.to_string())
    }

    #[test]
    fn a_verdict_needs_grounds() {
        assert_eq!(
            check("참여자는 50명이다.", json!({"status": "fact"})),
            Ok(Verdict::Fact { reported: None })
        );
        for missing in [
            json!({"status": "fact", "acknowledged": false}),
            json!({"status": "fact", "reason": " "}),
            json!({"status": "fact", "sourceIds": []}),
            json!({"status": "fact", "sourceIds": ["speech", "speech"]}),
            json!({"status": "fact", "sourceIds": ["none"]}),
            json!({"status": "unknown"}),
        ] {
            assert!(check("참여자는 50명이다.", missing).is_err());
        }
        assert_eq!(
            check("참여자는 50명이다.", json!({"status": "held", "sourceIds": []})),
            Ok(Verdict::Held)
        );
    }

    #[test]
    fn a_correction_must_be_checked_and_different() {
        let text = "참여자는 50명이다.";
        let corrected = |correction: &str, checked: bool| {
            check(
                text,
                json!({"status": "contradicted", "correction": correction, "correctionChecked": checked}),
            )
        };
        assert_eq!(corrected("", false), Ok(Verdict::Contradicted { correction: None }));
        assert!(
            corrected("참여자는 47명이다.", true).is_ok() && corrected("참여자는 47명이다.", false).is_err()
        );
        assert!(corrected(" 참여자는 50명이다. ", true).is_err());
    }

    #[test]
    fn the_words_of_a_speaker_need_another_record() {
        let text = "시장은 “참여자는 50명이다.”라고 말했다.";
        let content = |status: &str, ids: &[&str]| {
            let fields = json!({"status": "attribution", "contentStatus": status, "contentChecked": true, "contentReason": "명부와 대조했다", "contentSourceIds": ids});
            check(text, fields)
        };
        let claim = "참여자는 50명이다.".to_owned();
        let (reason, source_ids) = ("명부와 대조했다".to_owned(), vec!["record".to_owned()]);
        assert_eq!(
            content("contradicted", &["record"]),
            Ok(Verdict::Attribution(Content::Contradicted { reason, source_ids, claim }))
        );
        assert!(content("supported", &["speech"]).is_err() && content("supported", &[]).is_err());
        assert!(content("supported", &["copy"]).is_err() && content("opinion", &[]).is_err());
        assert_eq!(
            check(text, json!({"status": "attribution"})),
            Ok(Verdict::Attribution(Content::Unverified))
        );
    }

    #[test]
    fn fact_and_judgment_cover_the_whole_passage() {
        let text = "예산은 3억 원이고 의회는 무책임하다.";
        let spans = |fact: &str, opinion: &str| {
            check(text, json!({"status": "mixed", "factSpan": fact, "opinionSpan": opinion}))
        };
        assert!(spans("예산은 3억 원이고", "의회는 무책임하다.").is_ok());
        assert!(spans("예산은 3억 원이고", "의회는 무책임하다").is_ok());
        assert!(spans("예산은 3억 원이고", "무책임하다.").is_err());
        assert!(spans("의회는 무책임하다.", "예산은 3억 원이고").is_err());
    }

    #[test]
    fn only_a_passage_without_a_sign_of_a_claim_makes_no_claim() {
        let no_claim = |text: &str, reason: &str| {
            let input =
                json!({"acknowledged": true, "reason": reason, "status": "no-claim", "sourceIds": []});
            let judged = judge(text, &[Status::NoClaim], &DecisionInput::read(&input), &catalog());
            judged.map(|judgment| judgment.verdict).map_err(|refusal| refusal.kind)
        };
        // A byline has no source.
        assert_eq!(no_claim("김하나 기자 hana@press.example", "바이라인이다"), Ok(Verdict::NoClaim));
        assert_eq!(no_claim("김하나 기자", " "), Err(Input));
        for claim in ["참여자 50명", "예산안 의결", "시장 횡령 의혹", "“예산이 부족하다”"]
        {
            assert_eq!(no_claim(claim, "제목이다"), Err(WordRule), "{claim}");
        }
        assert!(check("김하나 기자", json!({"status": "no-claim"})).is_err());
    }

    #[test]
    fn a_refusal_says_what_it_rests_on() {
        let kind = |text: &str, fields: serde_json::Value| {
            let mut input = json!({"acknowledged": true, "reason": "대조했다", "sourceIds": ["speech"], "contentChecked": true, "contentReason": "명부와 대조했다"});
            if let (Some(input), Some(fields)) = (input.as_object_mut(), fields.as_object()) {
                input.extend(fields.clone());
            }
            judge(text, &Status::ALL, &DecisionInput::read(&input), &catalog())
                .err()
                .map(|refusal| refusal.kind)
        };
        let plain = "예산은 3억 원이고 의회는 무책임하다.";
        for (fields, expected) in [
            (json!({"status": "fact"}), None),
            (json!({"status": "fact", "acknowledged": false}), Some(Input)),
            (json!({"status": "unknown"}), Some(Input)),
            (json!({"status": "fact", "sourceIds": []}), Some(MissingSource)),
            (json!({"status": "fact", "sourceIds": ["none"]}), Some(MissingSource)),
            (json!({"status": "partial", "factSpan": "없다"}), Some(Input)),
            (json!({"status": "partial", "factSpan": "예산은 3억"}), Some(WordRule)),
        ] {
            assert_eq!(kind(plain, fields.clone()), expected, "{fields}");
        }
        let speech = |status: &str, ids: &[&str]| {
            let fields = json!({"status": "attribution", "contentStatus": status, "contentSourceIds": ids});
            kind("시장은 “참여자는 50명이다.”라고 말했다.", fields)
        };
        assert_eq!(speech("supported", &["record"]), None);
        assert_eq!(speech("opinion", &[]), Some(WordRule));
        assert_eq!(speech("supported", &[]), Some(MissingSource));
        assert_eq!(speech("supported", &["copy"]), Some(Independence));
    }

    /// The page moves to this field and marks it.
    #[test]
    fn a_refusal_names_the_field() {
        let field = |text: &str, fields: serde_json::Value| {
            let mut input = json!({"acknowledged": true, "reason": "대조했다", "sourceIds": ["speech"]});
            if let (Some(input), Some(fields)) = (input.as_object_mut(), fields.as_object()) {
                input.extend(fields.clone());
            }
            let judged = judge(text, &Status::ALL, &DecisionInput::read(&input), &catalog());
            judged.err().map(|refusal| refusal.field.unwrap_or("none"))
        };
        let plain = "예산은 3억 원이고 의회는 무책임하다.";
        for (fields, expected) in [
            (json!({"status": "fact"}), None),
            (json!({"status": "fact", "acknowledged": false}), Some("acknowledged")),
            (json!({"status": "unknown"}), Some("status")),
            (json!({"status": "no-claim"}), Some("status")),
            (json!({"status": "fact", "reason": ""}), Some("reason")),
            (json!({"status": "fact", "sourceIds": []}), Some("sourceIds")),
            (json!({"status": "partial"}), Some("factSpan")),
            (json!({"status": "partial", "factSpan": "예산은 3억"}), Some("factSpan")),
            (json!({"status": "mixed", "factSpan": "예산은 3억 원이고"}), Some("opinionSpan")),
            (
                json!({"status": "mixed", "factSpan": "의회는 무책임하다", "opinionSpan": "예산은 3억 원이고"}),
                Some("opinionSpan"),
            ),
            (
                json!({"status": "contradicted", "correction": "예산은 2억 원이다."}),
                Some("correctionChecked"),
            ),
            (
                json!({"status": "contradicted", "correction": plain, "correctionChecked": true}),
                Some("correction"),
            ),
        ] {
            assert_eq!(field(plain, fields.clone()), expected, "{fields}");
        }
        let speech = "시장은 “참여자는 50명이다.”라고 말했다.";
        let content = json!({"status": "attribution", "contentStatus": "supported"});
        assert_eq!(field(speech, content), Some("contentReason"));
        let content =
            json!({"status": "attribution", "contentStatus": "supported", "contentReason": "대조했다"});
        assert_eq!(field(speech, content), Some("contentChecked"));
        assert_eq!(field(speech, json!({"status": "fact"})), Some("contentSourceIds"));
        let told = json!({"status": "fact", "reportedFactChecked": true, "contentSourceIds": ["copy"]});
        assert_eq!(field(speech, told), Some("contentSourceIds"));
    }
}

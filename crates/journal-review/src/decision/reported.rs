//! Checks the verdicts that take the words of a speaker as a fact: `fact`, and the factual part
//! of `mixed`, on a passage that reports speech.
//!
//! The rules are at least as strict as those for an attribution with supported content. That
//! the passage reports speech is the frozen answer of `triage::reports_speech`.

use super::RefusalKind::{Input, MissingSource, RepeatedSpeech, WordRule};
use super::settled::{require_settled, tells_an_act};
use super::{
    At, DecisionInput, EXPECTATION, Refusal, SWAPPED, is_denied, is_estimate, is_expectation, is_question,
    known_ids, refuse_denial, refuse_estimate, require_assertion, require_independent, unify_quotation_marks,
};
use crate::loose::Field;
use crate::reading::{Clause, Kind, Place, read};
use crate::source::{Catalog, Source};
use crate::speech::{
    REPEATED_SPEECH_NOTE, Retelling, SpeechScope, Telling, asks_for_a_thing, closes_a_judgment,
    repeats_speech, retelling,
};
use crate::verdict::{ContentStatus, ReportedFact};
use crate::wording::{allegation, forecast, has_assessment};
use journal_source::js::trim;
use journal_source::re;
use std::ops::Range;

const OTHER_SOURCE: &str = "원발언이 아닌 별도 자료로 내용을 확인하세요.";
const NO_CONTENT_SOURCE: &str =
    "‘말한 내용을 확인한 자료’에서 자료를 하나 이상 고르세요. 원발언 자료는 쓸 수 없습니다.";

/// The tick that the content was checked and the content sources belong to a passage that
/// reports speech, and only there.
pub(super) fn require_fitting_tick(decision: &DecisionInput, speech: bool) -> Result<(), Refusal> {
    let ticked = decision.reported_fact_checked == Field::Given(true);
    if speech && !ticked {
        let chosen = decision.content_source_ids.get().is_some_and(|ids| !ids.is_empty());
        let refusal = Input.refuse(if chosen { OTHER_SOURCE } else { NO_CONTENT_SOURCE });
        return if chosen { refusal.at("reportedFactChecked") } else { refusal };
    }
    if !speech && (ticked || decision.content_source_ids.get().is_some_and(|ids| !ids.is_empty())) {
        return Input.refuse(
            "발언을 전하는 문장이 아닙니다. 발언 내용을 확인한 자료의 선택을 지우고, 사실을 확인한 자료를 근거로 고르세요.",
        );
    }
    Ok(())
}

/// The sources that show the fact itself.
pub(super) fn reported_fact(
    decision: &DecisionInput,
    catalog: &Catalog,
    speech_ids: &[String],
) -> Result<ReportedFact, Refusal> {
    let ids = known_ids(&decision.content_source_ids, catalog).filter(|ids| !ids.is_empty());
    let Some(content_source_ids) = ids else { return MissingSource.refuse(NO_CONTENT_SOURCE) };
    require_other_evidence(&content_source_ids, speech_ids, catalog)?;
    let record_checked = decision.content_record_checked == Field::Given(true);
    if let Some(source) = find_source(&content_source_ids, catalog, Retelling::Unclear)
        && !record_checked
    {
        // A word rule, so that a receipt from before a change of the rules stays readable.
        return WordRule
            .refuse(format!(
                "‘{}’ 자료에 말한 사람이나 발표가 나옵니다. 말을 다시 전한 글이면 다른 자료를 고르고, 사실을 직접 적은 기록이면 그렇게 확인했다고 표시하세요.",
                trim(&source.heading())
            ))
            .at("contentRecordChecked");
    }
    Ok(ReportedFact { content_source_ids, record_checked })
}

fn find_source<'a>(ids: &[String], catalog: &'a Catalog, kind: Retelling) -> Option<&'a Source> {
    ids.iter().filter_map(|id| catalog.get(id)).find(|source| retelling(&source.excerpt) == kind)
}

/// Refuse sources that can only show that the words were said.
pub(crate) fn require_other_evidence(
    source_ids: &[String],
    speech_ids: &[String],
    catalog: &Catalog,
) -> Result<(), Refusal> {
    require_independent(source_ids, speech_ids, catalog)?;
    if let Some(source) = find_source(source_ids, catalog, Retelling::Yes) {
        return RepeatedSpeech.refuse(format!(
            "‘{}’ 자료는 발언을 다시 전한 내용입니다. {OTHER_SOURCE}",
            trim(&source.heading())
        ));
    }
    if repeats_speech(source_ids, speech_ids, catalog) {
        return RepeatedSpeech.refuse(REPEATED_SPEECH_NOTE);
    }
    Ok(())
}

/// A warning about a content source of an attribution, where such a source is still allowed.
pub fn retold_speech_caution(excerpt: &str) -> Option<&'static str> {
    match retelling(excerpt) {
        Retelling::Yes => Some(
            "이 발췌도 누군가의 말을 전합니다. 말한 내용이 맞는지는 명부·결산표·현장 기록 등 다른 원자료로 확인하세요.",
        ),
        Retelling::Unclear => Some(
            "이 발췌에 말한 사람이나 발표가 나옵니다. 말을 다시 전한 글인지, 사실을 직접 적은 기록인지 확인하세요.",
        ),
        Retelling::No => None,
    }
}

/// Whether a fact on reported words needs `contentRecordChecked` with this content source.
pub fn needs_record_check(excerpt: &str) -> bool {
    retelling(excerpt) == Retelling::Unclear
}

/// Refuse a statement that its own reporting verb takes back, asks or promises.
fn require_affirmed(text: &str, telling: &Telling) -> Result<(), Refusal> {
    let taken_back = re!(
        r"없(?!이)|않|(?<!잘)못|아니|부인[했하]|반문|묻|물[었어으]|질[문의](?!에)|되물|따[지졌]|약속|모[르른]|몰[라랐]"
    );
    if taken_back.test(&text[telling.ending.clone()]) || is_denied(&unify_quotation_marks(text)) {
        return refuse_denial();
    }
    Ok(())
}

/// Refuse a passage whose reported words cannot be a fact. `triage` can ask this before it
/// offers the verdict.
pub(crate) fn require_reported_fact(text: &str) -> Result<(), Refusal> {
    let telling = Telling::read(text);
    require_affirmed(text, &telling)?;
    if telling.asks {
        return refuse_denial();
    }
    if let Some(own) = telling.beside.first() {
        return WordRule.refuse(format!(
            "발언 밖에도 확인할 말이 있습니다: ‘{}’. 발언 귀속만 기록하거나, 독립적으로 확인한 절이 있으면 ‘일부 사실만 확인’을 골라 그 구절을 지정하세요.",
            &text[own.clone()]
        ));
    }
    let statement: Vec<_> = telling.said.iter().map(|words| &text[words.clone()]).collect();
    let text = &*unify_quotation_marks(text);
    require_assertion(text, &SpeechScope::read(text), ContentStatus::Supported)?;
    statement.into_iter().try_for_each(require_settled)
}

/// Whether the span holds the whole clause. `false` stands for a clause that it does not
/// touch. Marks at the ends of the clause may stay outside.
fn holds(text: &str, span: &Range<usize>, clause: &Range<usize>) -> Result<bool, Refusal> {
    let (start, end) = (span.start.max(clause.start), span.end.min(clause.end));
    if start >= end || !re!(r"[\p{L}\p{N}]").test(&text[start..end]) {
        return Ok(false);
    }
    let marks = re!(r#"^[\s,.。!?…“”‘’"'()\[\]]*$"#);
    if marks.test(&text[clause.start..start]) && marks.test(&text[end..clause.end]) {
        return Ok(true);
    }
    WordRule.refuse(format!("구절을 끝까지 옮겨 적으세요: ‘{}’", &text[clause.clone()]))
}

/// Refuse spans that do not divide reported words into a fact and a judgment. Only the speaker,
/// the time or place of the speech and the reporting verb may stay outside both.
pub(crate) fn require_reported_spans(
    text: &str,
    fact: &Range<usize>,
    opinion: &Range<usize>,
) -> Result<(), Refusal> {
    let outside =
        |words: &str| WordRule.refuse(format!("사실·평가 구절에 포함되지 않은 말이 있습니다: ‘{words}’"));
    let telling = Telling::read(text);
    // “예산을 확보했다”며 “꼭 착공하겠다”고 약속했다: the verb promises the judgment, not the fact.
    let ending = &text[telling.ending.clone()];
    let about_the_judgment = opinion.start >= fact.end && closes_a_judgment(ending);
    if !about_the_judgment {
        require_affirmed(text, &telling)?;
    }
    let clauses = read(text).clauses;
    for own in telling.beside.iter().filter(|own| !(about_the_judgment && **own == telling.ending)) {
        // An act of the article itself belongs to the fact. A demand can be the judgment.
        let is_judgment = |clause: &Clause| clause.kind == Kind::Nonfactual && clause.place != Place::Frame;
        let mut inside = clauses.iter().filter(|c| c.range.start < own.end && own.start < c.range.end);
        if !holds(text, fact, own)?
            && !(holds(text, opinion, own).at("opinionSpan")? && inside.all(is_judgment))
        {
            return outside(&text[own.clone()]);
        }
    }
    let (mut facts, mut has_judgment) = (vec![], false);
    for clause in &clauses {
        let words = &text[clause.range.clone()];
        let in_fact = holds(text, fact, &clause.range)?;
        let in_opinion = holds(text, opinion, &clause.range).at("opinionSpan")?;
        if clause.place == Place::Frame {
            continue;
        }
        if !in_fact && !in_opinion {
            return outside(words);
        }
        // Without quotation marks a clause can hold the speaker and the reporting verb.
        let part = |said: &Range<usize>| {
            let (start, end) = (said.start.max(clause.range.start), said.end.min(clause.range.end));
            (start < end).then(|| &text[start..end])
        };
        let stated = telling.said.iter().find_map(part).unwrap_or(words);
        let tells_more = tells_an_act(stated) && !(in_opinion && asks_for_a_thing(stated));
        let is_judgment = clause.kind == Kind::Nonfactual && !allegation().test(words) && !tells_more;
        if (in_fact && clause.kind == Kind::Nonfactual) || (in_opinion && !is_judgment) {
            return WordRule.refuse(format!("{SWAPPED} 다시 볼 구절: ‘{words}’"));
        }
        if in_fact {
            facts.push(stated);
        }
        has_judgment |= in_opinion;
    }
    if facts.is_empty() || !has_judgment {
        return WordRule.refuse("사실 구절과 평가 구절에 발언의 절을 하나 이상씩 넣으세요.");
    }
    // The verb asks or demands what stands last.
    if telling.asks && fact.start > opinion.start {
        return refuse_denial();
    }
    let facts = facts.join(" ");
    if is_estimate(&facts) {
        return refuse_estimate();
    }
    if is_expectation(&facts, forecast().test(&facts)) {
        return WordRule.refuse(EXPECTATION);
    }
    if is_question(&facts) {
        return refuse_denial();
    }
    require_settled(&facts)?;
    // The clauses were sorted above, so a figure in an expectation (50만 명을 넘길 것) is no swap.
    if has_assessment(&text[fact.clone()]) && !has_assessment(&text[opinion.clone()]) {
        return WordRule.refuse(SWAPPED);
    }
    Ok(())
}

/// Whether the passage can be cut once between its clauses into a fact and a judgment that
/// `require_reported_spans` accepts. `triage` offers `mixed` only then.
pub(crate) fn divides_reported_words(text: &str) -> bool {
    let reading = read(text);
    if !(reading.has(Kind::Factual) && reading.has(Kind::Nonfactual)) {
        return false;
    }
    let clauses = reading.clauses;
    let stated = |part: &[Clause]| {
        let mut ranges = part.iter().filter(|c| c.place != Place::Frame).map(|c| c.range.clone());
        let first = ranges.next()?;
        let end = ranges.next_back().map_or(first.end, |last| last.end);
        Some(first.start..end)
    };
    let whole = |part: &[Clause]| Some(part.first()?.range.start..part.last()?.range.end);
    (1..clauses.len()).any(|cut| {
        let (before, after) = clauses.split_at(cut);
        [(stated(before), stated(after)), (whole(before), whole(after))].into_iter().any(|parts| {
            let (Some(before), Some(after)) = parts else { return false };
            require_reported_spans(text, &before, &after).is_ok()
                || require_reported_spans(text, &after, &before).is_ok()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::super::{RefusalKind, judge};
    use super::*;
    use crate::verdict::{Judgment, Status, Verdict};
    use serde_json::{Value, json};

    const REPORTED: &str = "대변인은 신청자가 지난달 420명이었다고 말했다.";
    const QUOTED: &str = "구청장은 “방문객이 120만 명을 넘었고 내년에도 늘어날 것”이라고 말했다.";

    fn catalog(excerpt: &str) -> Catalog {
        let source = |id: &str, excerpt: &str| json!({"id": id, "title": id, "url": format!("https://{id}.example/"), "locator": "1쪽", "version": "확정", "excerpt": excerpt});
        let minutes = "대변인: 신청자는 지난달 420명이었다.";
        Catalog::read(&json!([source("minutes", minutes), source("table", excerpt)]))
            .unwrap_or_else(|error| panic!("{error}"))
    }

    fn check_with(excerpt: &str, text: &str, fields: Value) -> Result<Judgment, Refusal> {
        let mut input = json!({"status": "fact", "acknowledged": true, "reason": "대조했다", "sourceIds": ["minutes"], "contentSourceIds": ["table"], "reportedFactChecked": true});
        if let (Some(input), Some(fields)) = (input.as_object_mut(), fields.as_object()) {
            input.extend(fields.clone());
        }
        judge(text, &[Status::Fact, Status::Mixed], &DecisionInput::read(&input), &catalog(excerpt))
    }
    fn check(text: &str, fields: Value) -> Result<Judgment, Refusal> {
        check_with("접수 현황 420건", text, fields)
    }
    fn kind(result: Result<Judgment, Refusal>) -> Option<RefusalKind> {
        result.err().map(|refusal| refusal.kind)
    }
    fn mixed(text: &str, fact: &str, opinion: &str) -> Result<Judgment, Refusal> {
        check(text, json!({"status": "mixed", "factSpan": fact, "opinionSpan": opinion}))
    }

    #[test]
    fn a_reported_fact_needs_the_tick_and_another_source() {
        let reported = ReportedFact { content_source_ids: vec!["table".into()], record_checked: false };
        let judged = check(REPORTED, json!({}));
        assert_eq!(judged.map(|judgment| judgment.verdict), Ok(Verdict::Fact { reported: Some(reported) }));
        for (fields, expected) in [
            (json!({"reportedFactChecked": false}), Input),
            (json!({"reportedFactChecked": null}), Input),
            (json!({"contentSourceIds": []}), MissingSource),
            (json!({"contentSourceIds": ["none"]}), MissingSource),
            (json!({"contentSourceIds": ["minutes"]}), RefusalKind::Independence),
        ] {
            assert_eq!(kind(check(REPORTED, fields.clone())), Some(expected), "{fields}");
        }
    }

    #[test]
    fn a_source_that_only_retells_the_speech_shows_no_fact() {
        for excerpt in [
            "대변인은 신청자가 지난달 420명이었다고 말했다.",
            "지난달 신청자는 420명이라고 대변인이 전했다.",
            "신청자 420명(대변인 설명)",
            "대변인은 “신청자는 지난달 420명이었다”라고 말했다.",
        ] {
            let refusal = check_with(excerpt, REPORTED, json!({})).err();
            assert!(
                refusal.is_some_and(|refusal| refusal.kind == RepeatedSpeech
                    && refusal.error.to_string().contains("‘table 1쪽’"))
            );
            assert!(retold_speech_caution(excerpt).is_some());
        }
        assert_eq!(retold_speech_caution("접수 현황 420건"), None);
    }

    /// Each is refused as a supported attribution, too, except the two conditions.
    #[test]
    fn a_denial_a_question_an_estimate_or_a_condition_is_no_fact() {
        for text in [
            "대변인은 신청자가 420명이라고 말한 적이 없다고 밝혔다.",
            "대변인은 신청자가 420명이라고 말하지 않았다.",
            "대변인은 신청자가 420명으로 추산됐다고 밝혔다.",
            "대변인은 “신청자가 420명을 넘었나”라고 물었다.",
            "국장은 이용자가 300명을 넘었다면 증축했을 것이라고 말했다.",
            "국장은 “이용자가 300명을 넘었다면, 증축했다”고 말했다.",
            "국장은 이용자가 300명을 넘을 예정이라고 말했다.",
            "국장은 직원 300명이 쓰는 청사를 새로 지을 계획이라고 말했다.",
            "국장은 직원 300명이 쓰는 청사를 새로 세울 방침이라고 말했다.",
            "국장은 올해 직원 30명을 줄일 방침이라고 밝혔다.",
            "시장은 의회가 예산 3억 원을 삭감한 데 대해 “이용자가 300명이었다”고 말했다.",
        ] {
            assert_eq!(kind(check(text, json!({}))), Some(WordRule), "{text}");
            assert!(require_reported_fact(text).is_err());
        }
        for text in [
            REPORTED,
            "국장은 3월 계획보다 이용자가 300명 늘었다고 말했다.",
            "국장은 직원 30명이 증축을 계획했다고 말했다.",
            "국장은 개발 계획에 주민 300명이 동의했다고 말했다.",
            "국장은 지난달 서울 시설 계획이 의결됐다고 말했다.",
            "국장은 “서울 전망대 이용자가 300명이었다”고 말했다.",
            "통계에 따르면 이용자는 300명이었다.",
            "국장은 지난해와 비교하면 이용자가 20% 늘었다고 말했다.",
        ] {
            assert_eq!(kind(check(text, json!({}))), None, "{text}");
        }
    }

    /// The article reports the words and takes them back, or asks for them.
    #[test]
    fn a_verb_that_does_not_affirm_the_words_makes_no_fact() {
        for text in [
            "대변인은 “신청자가 420명이다”라고 말한 바 없다.",
            "대변인은 “신청자가 420명이라니”라며 되묻기만 했다.",
            "대변인은 신청자가 420명이냐고 따지며 자료를 요구했다고 전했다.",
            "기자는 신청자가 420명이냐고 질의했다고 전했다.",
            "대변인은 신청자가 420명으로 보인다고 말했다.",
            "대변인은 신청자가 420명 정도로 짐작된다고 말했다.",
            "대변인은 신청자가 420명에 이를 수 있다고 말했다.",
            "대변인은 센터가 5월 개관 예정이라고 말했다.",
        ] {
            assert_eq!(kind(check(text, json!({}))), Some(WordRule), "{text}");
        }
        let quoted = "“이용자는 300명이었고 의회는 무책임하다”";
        for text in
            [format!("시장은 {quoted}고 말한 바 없다고 밝혔다."), format!("시장은 {quoted}고 말하지 않았다.")]
        {
            assert_eq!(kind(mixed(&text, "이용자는 300명이었고", "의회는 무책임하다")), Some(WordRule));
        }
        let guess = "시장은 “이용자는 300명으로 보이고, 의회는 무책임하다”고 말했다.";
        assert_eq!(kind(mixed(guess, "이용자는 300명으로 보이고,", "의회는 무책임하다")), Some(WordRule));
    }

    #[test]
    fn an_act_that_the_article_tells_itself_is_named() {
        for (text, own) in [
            ("시장은 “신청자가 420명이었다”고 말하고 국장을 해임했다.", "고 말하고 국장을 해임했다"),
            ("시장은 “신청자가 420명이었다”며 국장을 해임했다.", "며 국장을 해임했다"),
            ("창고가 불에 타자 시장은 “신청자가 420명이었다”고 말했다.", "창고가 불에 타자 시장은"),
            (
                "시장은 창고가 무너진 자리에서 “신청자가 420명이었다”고 말했다.",
                "시장은 창고가 무너진 자리에서",
            ),
            ("시장은 신청자가 420명이었다고 말한 뒤 사퇴했다.", "고 말한 뒤 사퇴했다"),
        ] {
            let refusal = check(text, json!({})).err().map(|refusal| refusal.error.to_string());
            assert!(refusal.is_some_and(|refusal| refusal.contains(&format!("‘{own}’"))), "{text}");
        }
        for text in [
            "김가은 대변인은 24일 기자들과 만나 “신청자가 420명이었다”면서 이같이 말했다.",
            "신청자가 420명이었다고 한 관계자는 전했다.",
            "이에 대해 시장은 “신청자가 420명이었다”고 답했다.",
            "시장은 “신청자가 420명이었다”고 취재진 질문에 답했다.",
        ] {
            assert_eq!(kind(check(text, json!({}))), None, "{text}");
        }
        // The article's act belongs to the fact, and never to the judgment.
        let text = "시장은 “이용자는 300명이었고 의회는 무책임하다”며 국장을 해임했다.";
        for opinion in ["의회는 무책임하다", "의회는 무책임하다”며 국장을 해임했다."]
        {
            let refusal = mixed(text, "이용자는 300명이었고", opinion).err();
            assert!(
                refusal.is_some_and(|refusal| refusal.error.to_string().contains("‘며 국장을 해임했다’"))
            );
        }
    }

    #[test]
    fn a_judgment_that_holds_an_event_is_named() {
        for event in ["의회는 직원을 내쫓은 무책임한 조직", "국장은 사임했다", "창고는 불에 타 없어졌다"]
        {
            let quoted = if event.ends_with('다') { "”고" } else { "”이라고" };
            let text = format!("시장은 “이용자는 300명이었고 {event}{quoted} 말했다.");
            let refusal = mixed(&text, "이용자는 300명이었고", event).err();
            assert!(refusal.is_some_and(|refusal| {
                let message = refusal.error.to_string();
                message.starts_with(SWAPPED) && message.contains(event)
            }));
        }
    }

    #[test]
    fn a_record_that_names_a_speaker_needs_a_second_tick() {
        let ledger = "접수 대장에 따르면 지난달 신청자는 420명이다.";
        let refusal = check_with(ledger, REPORTED, json!({})).err();
        assert!(refusal.is_some_and(
            |refusal| refusal.kind == WordRule && refusal.error.to_string().contains("‘table 1쪽’")
        ));
        assert!(needs_record_check(ledger) && retold_speech_caution(ledger).is_some());
        for (excerpt, tick) in [(ledger, true), ("접수 현황 420건", true), ("접수 현황 420건", false)]
        {
            let judged = check_with(excerpt, REPORTED, json!({"contentRecordChecked": tick}));
            let judged = judged.unwrap_or_else(|refusal| panic!("{}", refusal.error));
            assert!(
                matches!(&judged.verdict, Verdict::Fact { reported: Some(r) } if r.record_checked == tick)
            );
        }
        // The tick does not turn a retelling into a record.
        let retold = "지난달 신청자는 420명이라는 게 대변인의 설명이다.";
        let ticked = check_with(retold, REPORTED, json!({"contentRecordChecked": true}));
        assert_eq!(kind(ticked), Some(RepeatedSpeech));
        assert!(!needs_record_check(retold));
        // Without speech there is nothing to tick.
        let plain =
            json!({"reportedFactChecked": null, "contentSourceIds": [], "contentRecordChecked": true});
        let judged = check("신청자는 420명이다.", plain);
        assert_eq!(judged.map(|judgment| judgment.verdict), Ok(Verdict::Fact { reported: None }));
    }

    #[test]
    fn a_plain_passage_has_no_content_source() {
        let plain = "신청자는 420명이다.";
        assert_eq!(kind(check(plain, json!({}))), Some(Input));
        assert_eq!(kind(check(plain, json!({"reportedFactChecked": null}))), Some(Input));
        let judged = check(plain, json!({"reportedFactChecked": null, "contentSourceIds": []}));
        assert_eq!(judged.map(|judgment| judgment.verdict), Ok(Verdict::Fact { reported: None }));
        // An old filing row is no speech row.
        let old = json!({"reportedFactChecked": null, "contentSourceIds": null});
        assert_eq!(kind(check("회사는 매출 30억 원을 공시했다.", old)), None);
    }

    #[test]
    fn a_fact_and_a_judgment_divide_the_words_of_a_speaker() {
        let judged = mixed(QUOTED, "방문객이 120만 명을 넘었고", "내년에도 늘어날 것");
        let reported = Some(ReportedFact { content_source_ids: vec!["table".into()], record_checked: false });
        let (fact_span, opinion_span) = ("방문객이 120만 명을 넘었고".into(), "내년에도 늘어날 것".into());
        let verdict = Verdict::Mixed { fact_span, opinion_span, reported };
        assert_eq!(judged.map(|judgment| judgment.verdict), Ok(verdict));
        let indirect = "대변인은 신청자가 지난달 420명이었고 내년에도 늘어날 것이라고 말했다.";
        let (fact, opinion) = ("대변인은 신청자가 지난달 420명이었고", "내년에도 늘어날 것이라고 말했다.");
        assert_eq!(kind(mixed(indirect, fact, opinion)), None);
        for (fact, opinion) in [
            // A cut clause, on each side.
            ("120만 명", "내년에도 늘어날 것"),
            ("방문객이 120만 명을 넘었고", "늘어날 것"),
            ("내년에도 늘어날 것", "방문객이 120만 명을 넘었고"),
            // Only the frame, or only a mark.
            ("방문객이 120만 명을 넘었고", "이라고 말했다."),
            ("“", "내년에도 늘어날 것"),
        ] {
            assert_eq!(kind(mixed(QUOTED, fact, opinion)), Some(WordRule), "{fact} / {opinion}");
        }
        let no_tick = json!({"status": "mixed", "factSpan": "방문객이 120만 명을 넘었고", "opinionSpan": "내년에도 늘어날 것", "reportedFactChecked": false});
        assert_eq!(kind(check(QUOTED, no_tick)), Some(Input));
    }

    #[test]
    fn what_stays_outside_both_spans_is_named() {
        let text = "시장은 “이용자는 300명이었고 직원은 20명이었고 앞으로도 늘어날 것”이라고 말했다.";
        let refusal = mixed(text, "이용자는 300명이었고", "앞으로도 늘어날 것").err();
        assert!(refusal.is_some_and(|refusal| refusal.error.to_string().contains("‘직원은 20명이었고’")));
        // The narrator states a fact beside the quotation.
        let text = "의회가 3억 원을 삭감하자 시장은 “이용자는 300명이었고 의회는 무책임하다”고 말했다.";
        let (fact, opinion) = ("이용자는 300명이었고", "의회는 무책임하다");
        assert_eq!(kind(mixed(text, fact, opinion)), Some(WordRule));
        let whole = "의회가 3억 원을 삭감하자 시장은 “이용자는 300명이었고";
        assert_eq!(kind(mixed(text, whole, opinion)), None);
    }

    #[test]
    fn neither_span_hides_what_the_words_leave_open() {
        for (text, fact, opinion) in [
            (
                "시장은 “이용자는 300명으로 추산됐고 의회는 무책임하다”고 말했다.",
                "이용자는 300명으로 추산됐고",
                "의회는 무책임하다",
            ),
            (
                "시장은 “이용자가 300명을 넘었다면, 증축했고 의회는 무책임하다”고 말했다.",
                "이용자가 300명을 넘었다면, 증축했고",
                "의회는 무책임하다",
            ),
            (
                "시장은 “이용자는 300명이었고 국장은 횡령을 저지른 무능한 사람”이라고 말했다.",
                "이용자는 300명이었고",
                "국장은 횡령을 저지른 무능한 사람",
            ),
            (
                "시장은 “이용자는 300명이었고 의회는 무책임하다”고 말한 적이 없다고 밝혔다.",
                "이용자는 300명이었고",
                "의회는 무책임하다",
            ),
        ] {
            assert_eq!(kind(mixed(text, fact, opinion)), Some(WordRule), "{text}");
        }
    }

    /// The most common forms of a fact beside a judgment in one speech.
    #[test]
    fn a_figure_a_promise_or_a_request_can_stand_in_the_judgment() {
        for (text, fact, opinion) in [
            (
                "시장은 “지난해 관광객이 40만 명이었다”며 “올해는 50만 명을 넘길 것”이라고 말했다.",
                "지난해 관광객이 40만 명이었다",
                "올해는 50만 명을 넘길 것",
            ),
            (
                "원장은 “결석률이 12%까지 올랐다”며 “돌봄 공백이 커질 가능성이 높다”고 분석했다.",
                "결석률이 12%까지 올랐다",
                "돌봄 공백이 커질 가능성이 높다",
            ),
            (
                "군수는 “부지 3곳을 샀다”며 “내년에 꼭 착공하겠다”고 거듭 약속했다.",
                "부지 3곳을 샀다",
                "내년에 꼭 착공하겠다",
            ),
            (
                "의원은 “수업료가 4.2% 올랐는데 도는 무엇을 하고 있느냐”고 따져 물었다.",
                "수업료가 4.2% 올랐는데",
                "도는 무엇을 하고 있느냐",
            ),
            (
                "조합장은 “쌀값이 9% 떨어졌다”며 정부에 대책 마련을 촉구했다.",
                "쌀값이 9% 떨어졌다",
                "며 정부에 대책 마련을 촉구했다.",
            ),
        ] {
            assert!(mixed(text, fact, opinion).is_ok(), "{text} {:?}", mixed(text, fact, opinion));
            assert!(divides_reported_words(text), "{text}");
        }
        for text in [
            // The verb takes back, asks or promises the fact.
            "시장은 “올해는 50만 명을 넘길 것”이라며 “지난해 관광객이 40만 명이었느냐”고 물었다.",
            "시장은 “무책임한 말”이라며 “신청자가 420명이었다”는 보도를 부인했다.",
            "군수는 “무책임하다”며 “부지 3곳을 샀다”고 약속했다.",
            // Another act stands beside the request.
            "조합장은 “쌀값이 9% 떨어졌다”며 창고 문을 닫고 대책 마련을 촉구했다.",
            "조합장은 “쌀값이 9% 떨어졌다”며 군청에 쌀을 뿌린 뒤 대책 마련을 촉구했다.",
            // No certain fact, and no judgment.
            "변호인은 “짜맞춘 수사”라며 “무죄를 확신한다”고 말했다.",
            "시장은 “관광객이 40만 명이었다”며 “호텔 3곳이 문을 열었다”고 말했다.",
        ] {
            assert!(!divides_reported_words(text), "{text}");
        }
    }
}

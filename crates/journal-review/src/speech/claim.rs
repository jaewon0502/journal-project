//! Finds the one statement of a speaker that evidence can contradict.

use super::stated::{ends_in_no_fact, feels, meant, names_a_figure, states_something};
use super::telling::{ATTACHED, Telling, names_the_speech, reports};
use super::{SpeechScope, only_reports, quotations};
use crate::reading::{Kind, Place, read};
use crate::study;
use crate::wording::{PAST, PRESENT, assessment_word, attributed, duty, has_assessment, last_word};
use journal_source::js::{Caps, Re, trim};
use journal_source::re;

/// The one assertion inside a speech that can be contradicted as a whole, or else the words that
/// show why there is none, if they are known.
///
/// `text` is the passage with its quotation marks unified.
pub(crate) fn single_assertion(
    original: &str,
    text: &str,
    scope: &SpeechScope,
) -> Result<String, Option<String>> {
    // Old receipts rest on the first rule, so what it accepts stays accepted.
    if let Some(claim) = neutral_assertion(original, text, scope) {
        return Ok(claim);
    }
    if study::is_measured() {
        return Err(None);
    }
    let quoted = text.contains(['“', '”', '"']);
    if quoted {
        return affirmed_assertion(text, scope, quoted).map(str::to_owned);
    }
    // `Telling` divides an indirect report behind a syllable only: 7퍼센트라 | 고, but not 7%라고.
    let spoken = re!(r"(?<=\d)[%％](?=[라냐](?:고|며|면서))").replace_all(text, |_| "퍼센트".into());
    match affirmed_assertion(&spoken, scope, quoted) {
        Ok(_) => Ok(original.to_owned()),
        Err(words) if spoken == text => Err(words),
        Err(words) => Err(words.map(|words| words.replace("퍼센트", "%"))),
    }
}

/// The assertion before one of the few verbs that say nothing about it, such as 말했다.
fn neutral_assertion(original: &str, text: &str, scope: &SpeechScope) -> Option<String> {
    if scope.all_nonfactual || scope.frame_fact || !attributed().test(original) {
        return None;
    }
    let quoted = text.contains(['“', '”', '"']);
    let assertion = if quoted { quoted_assertion(text) } else { reported_assertion(text) }?;
    if !is_complete(assertion, quoted) || has_assessment(assertion) || makes_another_claim(assertion) {
        return None;
    }
    Some(if quoted { assertion } else { original }.to_owned())
}

/// The words of the only quotation, when the sentence affirms them.
fn quoted_assertion(text: &str) -> Option<&str> {
    let quote = quotations(text).into_iter().next()?;
    let (before, after) = (trim(&text[..quote.start()]), trim(quote.rest()));
    // The reporting tail must itself affirm this utterance. A final "밝혔다" alone
    // also matches "말한 적이 없다고 밝혔다", which reverses the inner quotation.
    let one_quotation = text.matches(['“', '”', '"']).count() == 2;
    (one_quotation && only_reports(after) && question_or_condition(before).is_none())
        .then(|| trim(quote.get(1).unwrap_or_default()))
}

/// The words of an indirect report, with its speaker.
fn reported_assertion(text: &str) -> Option<&str> {
    let report = re!(r"^(.+(?:다|아니라))(고\s*[^\s]+[.!。！]?)$").exec(text)?;
    let told = report.get(1)?;
    (only_reports(report.get(2)?) && !report_inside().test(told)).then_some(told)
}

fn report_inside() -> &'static Re {
    re!(r"(?:말|주장|밝|전|답|발언)(?:하지|하였|했|한|혔|힌|했다던)|(?:다고|라고)\s")
}

/// Expectations, promises, conditions and duties.
fn not_asserted() -> &'static Re {
    re!(
        r"[?？]|겠|(?:을|할|될|일)\s*(?:것|계획|방침|예정|전망)|약속(?:한|했|드)|(?:라면|다면|이면|경우에는)|해야\s*(?:한|합)"
    )
}

/// The assertion before any verb that affirms it, with the speaker before or behind it. Such a
/// verb often follows a demand or a feeling (호소했다, 우려했다), so the words themselves must state
/// something. The error holds the words that do not fit.
fn affirmed_assertion<'t>(
    text: &'t str,
    scope: &SpeechScope,
    quoted: bool,
) -> Result<&'t str, Option<String>> {
    let named = |words: &str| Err(Some(words.to_owned()).filter(|words| !words.is_empty()));
    let telling = Telling::read(text);
    let ending = &text[telling.ending.clone()];
    if !affirms(ending) {
        // “…”고 익명을 요구한 간부는 말했다: how the article describes the speaker is no reason.
        let described =
            re!(format!(r"^({ATTACHED}?)\s.*?[{}]\s(?=(?:\S+\s){{0,3}}?\S+[은는이가]\s)", *PRESENT));
        let plain = described.replace_first(ending, |found| format!("{} ", found.get(1).unwrap_or_default()));
        if plain != ending && affirms(&plain) {
            return Err(None);
        }
        return named(&re!(format!(r"^{ATTACHED}\s*")).remove_first(ending));
    }
    // `Telling` counts an ending with one of our own verbs among the words of the article. The other
    // words stand before the statement and do not change it, so they are never named as the reason.
    if telling.beside.iter().any(|own| *own != telling.ending && !only_leads(&text[own.clone()])) {
        return Err(None);
    }
    let assertion = if quoted {
        let quotes = quotations(text);
        let first = quotes.first().ok_or(None)?;
        if let Some(second) = quotes.get(1) {
            return named(second.get(1).unwrap_or_default());
        }
        if let Some(word) = question_or_condition(&text[..first.start()]) {
            return Err(Some(word));
        }
        trim(first.get(1).unwrap_or_default())
    } else {
        let [said] = &telling.said[..] else { return Err(None) };
        let told = &text[said.clone()];
        if let Some(inner) = report_inside().exec(told) {
            return Err(Some(word_around(told, &inner)));
        }
        told
    };
    if let Some(word) = not_asserted().exec(assertion) {
        return Err(Some(word_around(assertion, &word)));
    }
    if let Some(words) = meant(assertion) {
        let start = assertion[..words.start()].rfind(char::is_whitespace).map_or(0, |at| at + 1);
        let end = words.all().trim_end().len() + words.start();
        let end = assertion[end..].find(char::is_whitespace).map_or(assertion.len(), |at| end + at);
        return named(&assertion[start..end]);
    }
    // 수출이 세계 6위라 | 고: `reading` takes 라 for a demand.
    let counted = !quoted && re!(r"[은는이가]\s(?:\S+\s+)*\d[\d,.]*\s?[가-힣%％]{0,4}?라$").test(assertion);
    if !(counted || is_complete(assertion, quoted)) {
        if ends_in_no_fact(assertion, ending) {
            return named(ending_of(assertion));
        }
        if !(quoted && names_a_figure(assertion, ending)) {
            return Err(None);
        }
    }
    // 회피하고 있다 goes on and does not begin a second claim.
    let joined = re!(r"고\s(?=있)").replace_all(assertion, |_| "고".into());
    if let Some(word) = assessment_word(assertion).or_else(|| second_claim(&joined)) {
        return Err(Some(word));
    }
    // The words behind the statement can be a demand or a stance of their own: 정부를 비판했다.
    let nonfactual = || {
        let mut stated = read(text).clauses.into_iter().filter(|c| c.range.end <= telling.ending.start);
        stated.any(|clause| clause.place != Place::Frame && clause.kind == Kind::Nonfactual)
    };
    let sentence = !counted && re!(r"[다요][^\p{L}\d]?$").test(assertion);
    // 사라진다고 경고했다 tells what is to come.
    let warned = re!(r"(?:경고|우려)\S*$").test(ending)
        && re!(format!(r"[{}]다$", *PRESENT)).test(last_word(assertion));
    if telling.asks
        || asks_or_feels(assertion)
        || sentence && (warned || !states_something(assertion))
        || !counted && nonfactual()
    {
        return named(ending_of(assertion));
    }
    if scope.all_nonfactual || scope.frame_fact { Err(None) } else { Ok(assertion) }
}

/// Words that join a sentence to the one before it. `Telling` takes some of them for verbs.
fn without_connectives(words: &str) -> String {
    re!(
        r"(?<!\S)(?:하지만|그렇지만|그러나|그런데도?|그러면서도?|그러자|그럼에도|그래서|그러므로|그리고|또한?|아울러|이어서?|더불어|나아가|게다가|대신|반면|반대로|다만|한편|이에|따라서|특히|결국|끝으로|마지막으로)[,，]?(?=\s)"
    )
    .remove_all(words)
}

/// Whether the words before a statement only lead to it: a connective, the time, the place and the
/// speaker, whom a clause can describe, as in 익명을 요구한 간부는. 말했다 takes the same words.
fn only_leads(words: &str) -> bool {
    let words = without_connectives(words);
    if names_the_speech(&words) {
        return true;
    }
    // Another subject, or an act that is over, tells more than who speaks: 창고가 무너진 자리에서, 국장을
    // 해임하며, 표결이 끝난 뒤.
    let tells =
        re!(format!(r"[은는이가][,，]?$|[{}]|(?:며|면서|고|자|서|뒤|후|직후|지만|는데)[,，]?$", *PAST));
    let describes = re!(format!(r"[{}]$", *PRESENT));
    let speaker = re!(r"[가-힣A-Za-z\d)](?:은|는|이|가|께서|께서는)[,，]?$");
    let parts: Vec<&str> = words.split_whitespace().take(40).collect();
    let is_described = |at: usize| {
        let (clause, own) = parts.split_at(at);
        clause
            .split_last()
            .is_some_and(|(verb, before)| describes.test(verb) && !before.iter().any(|word| tells.test(word)))
            && names_the_speech(&own.join(" "))
    };
    parts.last().is_some_and(|last| speaker.test(last)) && (1..parts.len()).any(is_described)
}

/// Whether the words after a statement only report it and affirm it. A demand does not.
fn affirms(ending: &str) -> bool {
    let ending = &without_connectives(ending);
    // 정부를, 정부의 대응을: whom the speaker attacks with the statement. 말한 장관을 비판했다 is about the
    // words of the minister, so 말한 stays and `reports` refuses it.
    let target = re!(
        r"(?<=\s)(?:[가-힣A-Za-z]+[의과와]\s+)?[가-힣A-Za-z]+[을를]\s+(?=(?:(?:강하게|거세게|거듭|재차|정면으로)\s+)?(?:비판|비난|질타|성토|질책|규탄|맹비난|맹비판|몰아붙|쏘아붙))"
    );
    // `Telling` does not know these verbs, because a fact verdict must not rest on an exposure.
    let attack = re!(
        r"(?:(?:폭로|성토|개탄|질책|직격|맹비난|맹비판|규탄|경고|하소연|진단|분석)했|날을\s세웠|목소리를\s높였|몰아붙였|쏘아붙였|맞받(?:았|아쳤)|짚었|못\s?박았)(?=(?:다|습니다)$)"
    );
    let demand = re!(r"(?:촉구|요구|당부|요청|제안)\S*$");
    let ending = target.replace_first(ending, |_| String::new());
    reports(&attack.replace_first(&ending, |_| "비판했".into())) && !demand.test(&ending)
}

/// Whether the words ask for something or tell how the speaker feels. No record contradicts them.
fn asks_or_feels(assertion: &str) -> bool {
    let request = re!(
        r"[갑합봅납읍둡줍갚씁깁킵칩집십]시다$|(?<![가-힣])(?:왜|누가|누구|무엇|무슨|무얼|뭘|어디|언제|어떻게|얼마나)"
    );
    duty(assertion) || request.test(last_word(assertion)) || request.test(assertion) || feels(assertion)
}

fn question_or_condition(before: &str) -> Option<String> {
    let found = re!(r"[?？]|다면|라면|조건으로|가정해").exec(before)?;
    Some(word_around(before, &found))
}

/// The whole word in which a pattern was found.
fn word_around(text: &str, found: &Caps) -> String {
    let start = text[..found.start()].rfind(char::is_whitespace).map_or(0, |at| at + 1);
    let word = text[start..].split_whitespace().next().unwrap_or_default();
    word.trim_matches(|c: char| !c.is_alphanumeric()).to_owned()
}

/// The last word, and the one before it when the last one alone says little: 검토 중, 3억 원.
fn ending_of(words: &str) -> &str {
    let last = last_word(words);
    if last.chars().count() > 2 {
        return last;
    }
    let bare = words.trim_end_matches(|c: char| !c.is_alphanumeric());
    bare.rmatch_indices(char::is_whitespace).nth(1).map_or(bare, |(at, _)| bare[at..].trim_start())
}

/// Whether the words make a complete declarative statement.
///
/// Korean reports frequently omit the copula for a named, measured quantity.
/// A bare number, document title or noun phrase does not identify a proposition.
fn is_complete(assertion: &str, quoted: bool) -> bool {
    let named_measurement = re!(
        r"[가-힣](?:은|는|이|가)\s+(?:[약총]\s*)?\d[\d,.]*\s*(?:천|만|억|조)?\s*(?:원|명|건|석|곳|표|개|[%％]|퍼센트)[.!。！]?$"
    );
    let declarative = re!(r"(?:다|[았었였했됐]어요|이에요|예요)[.!。！]?$");
    let denies_a_noun = !quoted && assertion.ends_with("아니라");
    (declarative.test(assertion) || named_measurement.test(assertion) || denies_a_noun)
        && !not_asserted().test(assertion)
}

/// Whether the words hold a second claim.
fn makes_another_claim(assertion: &str) -> bool {
    second_claim(assertion).is_some()
}

/// The word that leads to a second claim. Commas and periods inside numbers do not divide claims.
fn second_claim(assertion: &str) -> Option<String> {
    let decimal_point = re!(r"(?<=\d)\.(?=\d)");
    let separator = re!(
        r"(?:,(?!\d)|(?<!\d),)|[，、;；]|[.!。！]\s*\S|(?:[았었였했됐이하되]고|지만|으나|이며|으며|면서|는데|은데|반면)\s"
    );
    let second_quantity = re!(
        r"\d[\d.,]*\s*(?:[%％]|억|조|원|명|건|표|석|곳)[^.!?]{0,60}\s+[가-힣]+(?:은|는|이|가)\s+\d[\d.,]*\s*(?:[%％]|억|조|원|명|건|표|석|곳)"
    );
    let whole = decimal_point.replace_all(assertion, |_| String::new());
    let separated = separator.exec(&whole).map(|found| word_around(&whole, &found));
    separated.or_else(|| second_quantity.exec(assertion).map(|found| word_around(assertion, &found)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claim(text: &str) -> Option<String> {
        single_assertion(text, text, &SpeechScope::read(text)).ok()
    }
    /// The words that the refusal names.
    fn stopped_by(text: &str) -> String {
        single_assertion(text, text, &SpeechScope::read(text)).err().flatten().unwrap_or_default()
    }

    #[test]
    fn a_quotation_gives_its_own_words() {
        assert_eq!(claim("시장은 “참여자는 50명이다.”라고 말했다."), Some("참여자는 50명이다.".into()));
        assert_eq!(claim("시장은 “참여자는 50명”이라고 말했다."), Some("참여자는 50명".into()));
    }

    #[test]
    fn an_indirect_report_gives_the_whole_sentence() {
        for text in [
            "시장은 참여자가 50명이었다고 말했다.",
            "시장은 참여자가 50명이었다고 했다.",
            "시장은 참여자가 1.5배라고 말했다.",
            "장관은 우리 수출이 세계 6위라고 지적했다.",
            "박 의원은 청년 실업률이 7%라고 비판했다.",
            "박 의원은 청년 실업률이 7%라고 말했다.",
            "실업률이 7%까지 올랐다고 박 의원은 말했다.",
        ] {
            assert_eq!(claim(text).as_deref(), Some(text));
        }
    }

    #[test]
    fn a_verb_that_affirms_a_statement_leaves_the_claim() {
        let said = "청년 실업률이 7%까지 올랐다";
        for verb in [
            "말했다",
            "밝혔다",
            "주장했다",
            "반박했다",
            "설명했다",
            "전했다",
            "발표했다",
            "강조했다",
            "답했다",
            "덧붙였다",
            "했다",
            "비판했다",
            "지적했다",
            "썼다",
            "적었다",
            "꼬집었다",
            "우려했다",
            "호소했다",
            "토로했다",
            "일갈했다",
            "폭로했다",
            "날을 세웠다",
            "질타했다",
            "비난했다",
            "해명했다",
            "보고했다",
            "말한 바 있다",
            "강조하고 있다",
            "경고했다",
            "몰아붙였다",
            "맞받았다",
            "짚었다",
            "하소연했다",
            "분석했다",
            // The one whom the speaker attacks stands before the verb.
            "정부를 비판했다",
            "정부의 대응을 강하게 비판했다",
        ] {
            let text = format!("박 의원은 “{said}”고 {verb}.");
            assert_eq!(claim(&text).as_deref(), Some(said), "{text}");
            let text = format!("박 의원은 {said}고 {verb}.");
            assert_eq!(claim(&text).as_deref(), Some(&*text), "{text}");
        }
        for text in [
            "“청년 실업률이 7%까지 올랐다”고 박 의원은 말했다.",
            "박 의원은 “청년 실업률이 7%까지 올랐다”며 비판했다.",
            "박 의원은 “청년 실업률이 7%까지 올랐다”고 지적하고 있다.",
            "박 의원은 3일 국회에서 “청년 실업률이 7%까지 올랐다”고 거듭 지적했다.",
        ] {
            assert_eq!(claim(text).as_deref(), Some(said), "{text}");
        }
        // The words that lead to the statement take nothing from it.
        for speaker in [
            "하지만 그는",
            "그러면서 그는",
            "또한 그는",
            "아울러 박 의원은",
            "대신 그는",
            "그리고 그는",
            "끝으로 그는",
            "반면 야당은",
            "익명을 요구한 간부는",
            "회의에 참석한 위원은",
            "사고를 목격한 이씨는",
            "3선을 지낸 박 전 의원은",
            "당시 근무했던 간호사는",
            "하지만 토론회에 나온 정 교수는",
        ] {
            for verb in ["비판했다", "지적했다", "했다", "썼다", "말했다"] {
                let text = format!("{speaker} “{said}”고 {verb}.");
                assert_eq!(claim(&text).as_deref(), Some(said), "{text}");
                let text = format!("{speaker} {said}고 {verb}.");
                assert_eq!(claim(&text).as_deref(), Some(&*text), "{text}");
            }
        }
        for text in [
            "박 의원은 “청년 실업률이 7%까지 올랐다”며 또한 강조했다.",
            "현장을 찾은 정 대변인은 “청년 실업률이 7%까지 올랐다”고 지적했다.",
            "조합을 이끄는 최 위원장은 “청년 실업률이 7%까지 올랐다”고 했다.",
        ] {
            assert_eq!(claim(text).as_deref(), Some(said));
        }
        // A present state needs somebody or something that it tells of.
        for said in
            ["정부는 책임을 회피하고 있다", "돈을 받지 않았다", "밤마다 악취가 난다", "담당자가 한 명도 없다"]
        {
            let text = format!("박 의원은 “{said}”고 비판했다.");
            assert_eq!(claim(&text).as_deref(), Some(said), "{text}");
        }
    }

    #[test]
    fn a_figure_after_its_subject_is_a_statement() {
        for said in [
            "우리 수출은 세계 6위",
            "주민 90%가 60대 이상",
            "이 다리는 전국 최초",
            "우리 시 재정자립도는 전국 최고",
            "지난해 회사는 적자",
            "공단은 5년 연속 흑자",
            "이 도로는 왕복 4차로",
            // A count of votes is no stance of the speaker.
            "주민 90%가 찬성",
            "응답자 절반이 반대",
        ] {
            for ending in ["이라고 말했다", "라며 비판했다"] {
                let text = format!("장관은 “{said}”{ending}.");
                assert_eq!(claim(&text).as_deref(), Some(said), "{text}");
            }
        }
        // Another noun can end a demand, a doubt or a judgment.
        for said in [
            "회사가 먼저 사과할 일",
            "이제는 국회가 나설 때",
            "도대체 대책이 있기는 한지 의문",
            "이건 정치가 아니라 코미디",
            "상대 공약은 헛소리",
            "5년째 이어진 이 사업은 코미디",
            "우리 목표는 세계 1위",
        ] {
            for ending in ["이라고 말했다", "라고 했다", "라며 비판했다"] {
                let text = format!("장관은 “{said}”{ending}.");
                assert_eq!((claim(&text), &*stopped_by(&text)), (None, ""), "{text}");
            }
        }
    }

    #[test]
    fn anything_but_one_affirmed_statement_is_refused() {
        for (text, words) in [
            ("시장은 “참여자는 50명이고 예산은 3억 원이다.”라고 말했다.", "50명이고"),
            ("시장은 “참여자는 50명이다.”라고 말한 적이 없다고 밝혔다.", "말한 적이 없다고 밝혔다"),
            ("시장은 “참여자는 50명일 것이다.”라고 말했다.", "50명일"),
            ("시장은 “참여자는 50명이다.”, “끝났다.”라고 말했다.", "끝났다."),
            ("시장은 “부당하다.”라고 말했다.", "부당"),
            // A demand, a question, a promise or an act behind the statement.
            ("의원은 “실업률이 7%까지 올랐다”고 촉구했다.", "촉구했다"),
            ("의원은 “실업률이 7%까지 올랐다”고 되물었다.", "되물었다"),
            ("의원은 “예산이 3억 원 늘었다”고 약속했다.", "약속했다"),
            ("의원은 “실업률이 7%까지 올랐다”며 대책을 요구했다.", "대책을 요구했다"),
            ("의원은 “실업률이 7%까지 올랐다”며 자리를 떴다.", "자리를 떴다"),
            // Words that ask, promise, expect or tell a feeling, whatever the verb is.
            ("의원은 “정부가 예산을 늘려야 한다”고 호소했다.", "늘려야 한다"),
            ("의원은 “예산을 3억 원 늘려 달라”고 호소했다.", "늘려 달라"),
            ("의원은 “함께 갑시다”라고 했다.", "갑시다"),
            ("의원은 “예산을 늘리겠다”고 했다.", "늘리겠다"),
            ("의원은 “왜 실업률이 7%나 되나”라고 비판했다.", "7%나 되나"),
            ("의원은 “누가 책임지는지 모른다”고 비판했다.", "책임지는지 모른다"),
            ("의원은 “마음이 아프다”고 했다.", "아프다"),
            ("의원은 “시민께 죄송하다”고 했다.", "죄송하다"),
            ("의원은 “이번 결정은 유감”이라고 했다.", "결정은 유감"),
            ("의원은 “우리는 반대”라고 했다.", "우리는 반대"),
            ("의원은 “요금 인상”이라고 비판했다.", ""),
            ("의원은 예산을 늘리자고 했다.", "늘리자"),
            ("의원은 시장이 사퇴하라고 했다.", "사퇴하라"),
            ("의원은 실업률이 7%냐고 했다.", "7%냐"),
            ("의원은 “사랑한다”고 적었다.", "사랑한다"),
            ("의원은 “외롭다”고 적었다.", "외롭다"),
            ("의원은 “화가 난다”고 했다.", "화가 난다"),
            ("의원은 “정부에 실망했다”고 했다.", "실망했다"),
            ("의원은 “깊이 반성한다”고 했다.", "반성한다"),
            ("의원은 “꼭 우승한다”고 했다.", "꼭 우승한다"),
            ("의원은 “우리는 물러서지 않는다”고 했다.", "않는다"),
            ("의원은 “예산을 늘릴 생각이다”라고 했다.", "늘릴 생각이다"),
            ("의원은 “출마할 뜻이 있다”고 했다.", "출마할 뜻이"),
            ("의원은 “정부가 나서야 할 때다”라고 비판했다.", "할 때다"),
            ("의원은 “책임자 처벌이 먼저다”라고 비판했다.", "먼저다"),
            ("의원은 “정부는 뭘 했는지 묻고 싶다”고 비판했다.", "했는지 묻고"),
            ("의원은 “지방이 사라질지 모른다”고 우려했다.", "사라질지 모른다"),
            ("의원은 “지방은 사라진다”고 우려했다.", "사라진다"),
            // The words of another person.
            ("의원은 “실업률이 7%까지 올랐다”고 말한 장관을 비판했다.", "말한 장관을 비판했다"),
            ("의원은 “실업률이 7%까지 올랐다”고 한 장관을 비판했다.", "한 장관을 비판했다"),
            ("참여자는 50명이다.", ""),
            // The words before a statement are no reason that a refusal can name.
            ("시장은 창고가 무너진 자리에서 “실업률이 7%까지 올랐다”고 비판했다.", ""),
            ("국장을 해임하며 시장은 “실업률이 7%까지 올랐다”고 비판했다.", ""),
            ("현장을 찾은 정 대변인은 실업률이 7%까지 올랐다고 비판했다.", ""),
            ("“실업률이 7%까지 올랐다”고 익명을 요구한 간부는 비판했다.", ""),
        ] {
            assert_eq!((claim(text), &*stopped_by(text)), (None, words), "{text}");
        }
    }

    #[test]
    fn a_study_keeps_the_verbs_that_it_was_measured_with() {
        let text = |verb| format!("시장은 “참여자는 50명이다.”라고 {verb}.");
        assert!(claim(&text("비판했다")).is_some());
        study::with_measured_rules(move || {
            assert!(claim(&text("비판했다")).is_none() && claim(&text("말했다")).is_some());
            assert_eq!(stopped_by(&text("촉구했다")), "");
        });
    }
}

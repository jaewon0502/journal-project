//! Finds quotations that a transcript gives to somebody other than the speaker in the article.

use super::quotations;
use crate::decision::is_denied;
use crate::segments::subjects_of;
use crate::study;
use crate::wording::{FUTURE, PAST, PRESENT, reporting_verb};
use journal_source::js::{Caps, length};
use journal_source::re;
use journal_source::transcript::{NamedSpeaker, Record, Voice};
use serde::Serialize;

/// Quoted words, in UTF-16 offsets of the passage, and the speaker label above them in an excerpt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OtherSpeaker {
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub label: String,
}

/// The quotations of a passage that the chosen excerpts give to another speaker. This is advice: an
/// excerpt can leave out the turn in which the named speaker says the same.
///
/// Only a passage with one named official and no other subject beside the quotations is read, and
/// only the quotations that it certainly gives to that official. That the words are nowhere in the
/// excerpts says nothing, because an excerpt is a part.
pub fn other_speakers(passage: &str, excerpts: &[String]) -> Vec<OtherSpeaker> {
    let quotes = quotations(passage);
    if study::is_measured() || quotes.is_empty() || is_denied(passage) {
        return vec![];
    }
    let starts = std::iter::once(0).chain(quotes.iter().map(Caps::end));
    let ends = quotes.iter().map(Caps::start).chain([passage.len()]);
    let beside: Vec<_> = starts.zip(ends).map(|(start, end)| &passage[start..end]).collect();
    let around = beside.join("“ ”");
    let Some(speaker) = NamedSpeaker::read(&around) else { return vec![] };
    // Neither 김가은 before 의원은 nor the 라는 of “…”라는 지적에 is another subject.
    let others = re!(r"”\S+").replace_all(&around.replacen(speaker.phrase, "", 1), |_| "”".into());
    if !subjects_of(&others).is_empty() {
        return vec![];
    }
    let records: Vec<_> = excerpts.iter().map(|excerpt| Record::read(excerpt)).collect();
    let sentence = re!(r"[^.!?。]+(?:[.!?。]+(?!\s|$)[^.!?。]*)*");
    let mut found = vec![];
    for (place, quote) in quotes.iter().enumerate() {
        let Some(words) = quote.range(1).filter(|_| says(speaker.phrase, &beside, place)) else { continue };
        for part in sentence.match_all(&passage[words.clone()]) {
            let text = part.all().trim();
            let voices: Vec<_> = records.iter().map(|record| record.voice(&speaker, &around, text)).collect();
            let other = voices.iter().find_map(|voice| match voice {
                Voice::Other(label) => Some((*label).to_owned()),
                _ => None,
            });
            if let Some(label) = other.filter(|_| !voices.contains(&Voice::Unclear)) {
                let lead = part.all().len() - part.all().trim_start().len();
                let start = length(&passage[..words.start + part.start() + lead]);
                found.push(OtherSpeaker { start, end: start + length(text), text: text.into(), label });
            }
        }
    }
    found
}

/// Whether the article certainly gives the quotation at `place` to the speaker, whose `phrase` is
/// 한서진 군수는. `beside` has the text before, between and after the quotations.
///
/// The words of somebody else are quoted beside him, too: “…”라는 지적에, “…”고 비판받았다, “…”고
/// 변명한다고 꼬집었다. So a plain verb of saying must follow at once and end the sentence.
fn says(phrase: &str, beside: &[&str], place: usize) -> bool {
    let attached = re!(r"^(?:(?:이?라)?고|라?며|면서),?\s+");
    // “…”며 “…”고 말했다: the verb behind the last quotation stands for all.
    let mut last = place;
    let rest = loop {
        let Some(found) = attached.exec(beside[last + 1]) else { return false };
        if !found.rest().is_empty() || last + 2 == beside.len() {
            break found.rest();
        }
        last += 1;
    };
    let named = |place: usize| {
        let before = beside[..=place].join("“ ”");
        before.split_once(phrase).is_some_and(|(_, between)| leads_on(phrase, between))
    };
    let named_before = named(place) && (last == place || named(last));
    let (rest, between) = match rest.strip_prefix(phrase) {
        Some(rest) => (rest, 0),
        None if named_before => (rest, 2),
        None => return false,
    };
    // 답한 집행부를 비판했다, 묻자, 할 때마다 and 변명한다고 lead to the verb of another clause.
    let leads_away = re!(format!(
        r"[{}]|(?:[{}]|(?![을를일날늘])[{}]|[고며서자니면나데]|지만|(?<!통)해)$",
        *PAST, *PRESENT, *FUTURE
    ));
    let plain = re!(r"^(?:답변)?했다[.!?]?$");
    let words: Vec<_> = rest.split_whitespace().take(between + 1).collect();
    let said = words.iter().position(|word| reporting_verb().test(word));
    words.first().is_some_and(|word| plain.test(word))
        || said.is_some_and(|said| !words[..said].iter().any(|word| leads_away.test(word)))
}

/// Whether the words between the speaker and a quotation leave him its speaker. They may only tell
/// when, where or to what he spoke: 5일 열린 본회의에서, 의원들의 질의에, “…”라며. In 집행부에서 “…” and
/// 답변을 인용해 “…” somebody else can speak.
fn leads_on(phrase: &str, between: &str) -> bool {
    const TIME: &str = "(?:일|날|달|월|(?:지난|올)해|오전|오후)";
    const OCCASION: &str = "(?:회의|회견|간담회|토론회|감사|질의|질문|발언|연설|인터뷰|브리핑|통화)에서";
    let words: Vec<_> = between.split_whitespace().map(|word| word.trim_end_matches([',', '，'])).collect();
    let simple = re!(format!(r"(?:{TIME}|{OCCASION})$|^(?:“|”라?며|”면서)$"));
    if phrase.ends_with(['이', '가']) {
        // 한서진 군수가 요구한 자료에 “…”고 답했다: the verb after 이 or 가 can be all that he does.
        return words.iter().all(|word| simple.test(word));
    }
    let other = re!(format!(r"[{}]|(?<!{OCCASION})(?<=에서)$", *PAST));
    let last = re!(r"(?:에|에게|(?:관련|대|통)해|뒤|후)$|^(?:또|이어)$");
    !words.iter().any(|word| other.test(word))
        && words.last().is_none_or(|word| simple.test(word) || last.test(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTES: &str = "○최가람 의원  내년 예산은 어떻게 됩니까?\n○기획실장 오민재  내년 예산은 줄이지 않겠습니다. 도서관은 그대로 두겠습니다.\n○군수 한서진  검토하겠습니다.";

    fn found(passage: &str, excerpts: &[&str]) -> Vec<(String, String)> {
        let excerpts: Vec<_> = excerpts.iter().map(|excerpt| (*excerpt).to_owned()).collect();
        other_speakers(passage, &excerpts).into_iter().map(|other| (other.text, other.label)).collect()
    }

    #[test]
    fn a_quotation_of_somebody_else_is_found() {
        let told = |text: &str| (text.to_owned(), "기획실장 오민재".to_owned());
        let budget = "내년 예산은 줄이지 않겠다";
        for passage in [
            "한서진 군수는 “내년 예산은 줄이지 않겠다”고 말했다.",
            "한서진 군수는 5일 열린 본회의에서 “내년 예산은 줄이지 않겠다”며 거듭 강조했다.",
            "“내년 예산은 줄이지 않겠다”고 한서진 군수는 밝혔다.",
            "정 군수는 \"내년 예산은 줄이지 않겠다\"고 했다.",
            "한서진 군수가 5일 본회의에서 “내년 예산은 줄이지 않겠다”고 말했다.",
            "한서진 군수는 의원들의 질의에 “내년 예산은 줄이지 않겠다”라고 답변했다.",
            "한서진 군수는 예산 논란과 관련해 “내년 예산은 줄이지 않겠다”고 거듭 분명히 밝혔다.",
            "한서진 군수는 “고맙다”고 말한 뒤 “내년 예산은 줄이지 않겠다”고 덧붙였다.",
            "한서진 군수는 “어떻게 됩니까”라는 물음에 “내년 예산은 줄이지 않겠다”고 답했다.",
        ] {
            assert_eq!(found(passage, &[MINUTES]), [told(budget)], "{passage}");
        }
        let chain = "한서진 군수가 “내년 예산은 줄이지 않겠다”며 “도서관은 그대로 두겠다”고 말했다.";
        assert_eq!(found(chain, &[MINUTES]).len(), 2);
        let both = "한서진 군수는 “내년 예산은 줄이지 않겠다”며 “도서관은 그대로 두겠다”고 말했다.";
        assert_eq!(found(both, &[MINUTES]), [told(budget), told("도서관은 그대로 두겠다")]);
        let joined = "한서진 군수는 “내년 예산은 줄이지 않겠다. 도서관은 그대로 두겠다”고 말했다.";
        assert_eq!(found(joined, &[MINUTES]), found(both, &[MINUTES]));
        let [other] =
            &other_speakers("한서진 군수는 “😀 내년 예산은 줄이지 않겠다”고 했다.", &[MINUTES.into()])[..]
        else {
            panic!("one quotation")
        };
        assert_eq!((other.start, other.end), (9, 9 + 17));
    }

    #[test]
    fn a_right_or_an_uncertain_speaker_gets_no_note() {
        for passage in [
            "오민재 기획실장은 “내년 예산은 줄이지 않겠다”고 말했다.",
            "오 실장은 “내년 예산은 줄이지 않겠다”고 말했다.",
            "군은 “내년 예산은 줄이지 않겠다”고 밝혔다.",
            "군수는 “내년 예산은 줄이지 않겠다”고 말했다.",
            "한서진 군수가 자리를 뜨자 오민재 실장은 “내년 예산은 줄이지 않겠다”고 말했다.",
            "한서진 군수가 묻자 주민들은 “내년 예산은 줄이지 않겠다”고 답했다.",
            "한서진 군수는 “내년 예산은 줄이지 않겠다”고 말한 적이 없다고 밝혔다.",
            "한서진 군수는 내년 예산은 줄이지 않겠다고 말했다.",
            "한서진 군수는 “검토하겠다”고 말했다.",
            "한서진 군수는 “도서관을 새로 짓겠다”고 말했다.",
            // Words that somebody was asked or told.
            "한서진 군수는 “내년 예산은 줄이지 않겠다”는 답변에 “검토하겠다”고 말했다.",
            "한서진 군수는 “내년 예산은 줄이지 않겠다”, “도서관은 그대로 두겠다” 등의 말을 들었다.",
            "한서진 군수는 “내년 예산은 줄이지 않겠다”고 하자 “검토하겠다”고 말했다.",
            "한서진 군수는 “내년 예산은 줄이지 않겠다”며 “도서관은 그대로 두겠다”고 한 직원을 칭찬했다.",
            "한서진 군수는 “내년 예산은 줄이지 않겠다”고 답했다가 말을 바꾼 직원을 꾸짖었다.",
            "한서진 군수는 “내년 예산은 줄이지 않겠다”고 약속받았다.",
            "한서진 군수는 “내년 예산은 줄이지 않겠다”라고 들었다.",
            "“내년 예산은 줄이지 않겠다”고 말했지만 한서진 군수는 “검토하겠다”고 했다.",
            "“내년 예산은 줄이지 않겠다.” 한서진 군수는 이 말에 웃었다.",
            // Or that another subject says.
            "한서진 군수는 “검토하겠다”고 했고, 담당 부서는 “내년 예산은 줄이지 않겠다”고 답했다.",
            "한서진 군수가 까닭을 묻자 “내년 예산은 줄이지 않겠다”고 답했다.",
            "한서진 군수는 실장의 보고를 인용해 “내년 예산은 줄이지 않겠다”고 말했다.",
            "한서진 군수는 관계자의 말을 빌려 “내년 예산은 줄이지 않겠다”고 전했다.",
            "한서진 군수는 집행부에서 “내년 예산은 줄이지 않겠다”고 답했다.",
            "한서진 군수는 5일 군의회에서 “내년 예산은 줄이지 않겠다”고 말했다.",
            "한서진 군수는 까닭을 물었고 “내년 예산은 줄이지 않겠다”고 답했다.",
            "한서진 군수가 요구한 자료에 “내년 예산은 줄이지 않겠다”고 답했다.",
            "한서진 군수는 증액을 요구했고 집행부도 “내년 예산은 줄이지 않겠다”고 말했다.",
        ] {
            assert!(found(passage, &[MINUTES]).is_empty(), "{passage}");
        }
        // The verb after the quotation must be a plain verb of saying that ends the sentence.
        for end in [
            "며 책임을 떠넘긴다고 비판했다",
            "고 변명한다고 꼬집었다",
            "고 하며 책임을 피한다고 지적했다",
            "고 답변서에 썼다며 비판했다",
            "고 말만 한다는 점을 지적했다",
            "고 다짐을 받아냈다",
            "고 약속을 끌어냈다",
            "라고 확답을 얻어냈다",
            "고 답한 기획실을 비판했다",
            "고 하자 다시 물었다",
            "고 할 때마다 반박했다",
            "고 답해 질타했다",
            "고 답했지만 지키지 않은 집행부를 질타했다",
            "며 고개를 숙였다",
            "며 버티는 집행부의 태도를 꼬집었다",
            "고만 답했다",
            "는 입장을 밝혔다",
        ] {
            let passage = format!("한서진 군수는 “내년 예산은 줄이지 않겠다”{end}.");
            assert!(found(&passage, &[MINUTES]).is_empty(), "{passage}");
        }
        let passage = "“내년 예산은 줄이지 않겠다.” 한서진 군수는 이렇게 말했다.";
        assert!(found(passage, &[MINUTES]).is_empty());
        let passage = "한서진 군수는 “내년 예산은 줄이지 않겠다”고 말했다.";
        // Another chosen excerpt has the turn of the speaker, or a report of the words without turns.
        for own in [
            "○군수 한서진  내년 예산은 줄이지 않겠습니다.",
            "한서진 군수는 5일 “내년 예산은 줄이지 않겠다”고 말했다.",
        ] {
            assert!(found(passage, &[MINUTES, own]).is_empty(), "{own}");
        }
        assert_eq!(found(passage, &[MINUTES, "예산 심사는 5일 열렸다."]).len(), 1);
        assert!(
            found(passage, &["내년 예산은 줄이지 않겠다.", ""]).is_empty() && found(passage, &[]).is_empty()
        );
        study::with_measured_rules(move || assert!(found(passage, &[MINUTES]).is_empty()));
    }
}

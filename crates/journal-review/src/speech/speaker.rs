//! Finds quotations that a transcript gives to somebody other than the speaker in the article.

use super::quotations;
use crate::decision::is_denied;
use crate::segments::subjects_of;
use crate::study;
use crate::wording::{is_office, names_somebody};
use journal_source::js::length;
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
/// Only a passage with one named official and nobody else beside the quotations is read. That the
/// words are nowhere in the excerpts says nothing, because an excerpt is a part.
pub fn other_speakers(passage: &str, excerpts: &[String]) -> Vec<OtherSpeaker> {
    let quotes = quotations(passage);
    if study::is_measured() || quotes.is_empty() || is_denied(passage) {
        return vec![];
    }
    let around = re!(r#"[“"]([^“”"]+)[”"]"#).replace_all(passage, |_| "“ ”".into());
    let person = |subject: &String| {
        let noun = subject.trim_end_matches(['은', '는', '이', '가']);
        names_somebody(noun) || is_office(noun)
    };
    let Some(speaker) = NamedSpeaker::read(&around) else { return vec![] };
    if subjects_of(&around).iter().filter(|subject| person(subject)).count() > 1 {
        return vec![];
    }
    let records: Vec<_> = excerpts.iter().map(|excerpt| Record::read(excerpt)).collect();
    let sentence = re!(r"[^.!?。]+(?:[.!?。]+(?!\s|$)[^.!?。]*)*");
    let mut found = vec![];
    for quote in quotes {
        let Some(words) = quote.range(1) else { continue };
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
            "한서진 군수는 5일 군의회에서 “내년 예산은 줄이지 않겠다”며 선을 그었다.",
            "“내년 예산은 줄이지 않겠다”고 한서진 군수는 밝혔다.",
            "정 군수는 \"내년 예산은 줄이지 않겠다\"고 했다.",
        ] {
            assert_eq!(found(passage, &[MINUTES]), [told(budget)], "{passage}");
        }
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
        ] {
            assert!(found(passage, &[MINUTES]).is_empty(), "{passage}");
        }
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

//! Compares the words of quoted speakers across sources.

mod claim;
mod retold;
mod scope;
mod speaker;
mod stated;
mod telling;

use crate::source::{Catalog, Source};
pub(crate) use claim::single_assertion;
use journal_source::js::{Caps, nfc, trim, trim_end};
use journal_source::re;
pub use retold::{Retelling, retelling};
pub(crate) use scope::SpeechScope;
pub use speaker::{OtherSpeaker, other_speakers};
use std::collections::HashSet;
pub(crate) use telling::{Telling, asks_for_a_thing, closes_a_judgment};

/// `고 말했다.` or another ending that only reports the words before it.
pub(crate) fn only_reports(ending: &str) -> bool {
    re!(
        r"^(?:고|이?라고|하고)\s*(?:말했다|밝혔다|주장했다|반박했다|설명했다|전했다|발표했다|강조했다|답했다|덧붙였다)[.!。！]?$"
    )
    .test(ending)
}

/// The text inside quotation marks that enclose all of `text`.
fn quoted_body(text: &str) -> Option<&str> {
    let found = re!(r#"^(?:“([^“”"‘’']+)”|"([^“”"‘’']+)"|‘([^“”"‘’']+)’|'([^“”"‘’']+)')$"#).exec(text)?;
    (1..=4).find_map(|i| found.get(i))
}

/// The sentence without its final mark.
fn sentence_end(text: &str) -> &str {
    let text = trim(text);
    let end = re!(r"(?<![.。])[.。]$|(?<=[다요죠네])[!！]$").exec(text).map_or(text.len(), |m| m.start());
    trim_end(&text[..end])
}

/// The words of an excerpt, for telling whether two excerpts are the same.
///
/// Keep measurement notation and letter case (1.5 vs 15, mW vs MW).
/// Whitespace between digits may also divide two distinct table cells.
pub(crate) fn excerpt_identity(text: &str) -> String {
    let narrow = |c| match c {
        '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        c => c,
    };
    let normalized: String = nfc(text).chars().map(narrow).collect();
    let sentence = sentence_end(&normalized);
    let body = sentence_end(quoted_body(sentence).unwrap_or(sentence));
    let body = re!(r"(?<=[가-힣]),(?=\s*[가-힣])").replace_all(body, |_| String::new());
    let body = re!(r"\s+").replace_all(&body, |_| " ".into());
    re!(r"(?<!\p{N}) | (?!\p{N})").replace_all(&body, |_| String::new())
}

const NAMED_SPEAKER: &str = r"([\p{L}][\p{L}\p{N}]*(?:[ \t]+[\p{L}][\p{L}\p{N}]*){0,2})";

/// What kind of record a source is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Record {
    /// Every labelled line is a turn.
    Transcript,
    /// A labelled line is a table row.
    Ledger,
    Other,
}

/// The speaker and the words of one line, when the line is a speech turn.
fn speech_turn(line: &str, record: Record) -> Option<String> {
    let transcript_line = re!(format!(r"^{NAMED_SPEAKER} *[:：] *(.+)$"));
    let reported_line = re!(format!(
        r"^{NAMED_SPEAKER}(?:은|는|이|가)\s+(.+?)(?:이?라고|고|이?라며|며)\s*(?:했다|말했다|밝혔다|답했다|대답했다|발표했다|주장했다|설명했다|강조했다|덧붙였다|반박했다|전했다)$"
    ));
    let label = transcript_line.exec(line);
    let labelled = label.is_some();
    let frame = label.or_else(|| reported_line.exec(sentence_end(line)))?;
    let body = sentence_end(frame.get(2)?);
    let quote = quoted_body(body);
    let said = quote.unwrap_or(body);
    // "위원장: 1.5억 원" can be a table row, not a transcript.
    let sentence = re!(r"[다요죠네][.!?。！？]?$");
    let is_turn = match record {
        Record::Transcript => true,
        Record::Ledger => false,
        Record::Other => sentence.test(said),
    };
    if labelled && !is_turn {
        return None;
    }
    if quote.is_none() && (!labelled || re!(r#"[“”"‘’']"#).test(body)) {
        return None;
    }
    let words = excerpt_identity(said);
    let speaker = re!(r"[ \t]+").replace_all(&nfc(frame.get(1)?), |_| " ".into());
    (!words.is_empty()).then(|| format!("{speaker}\n{words}"))
}

/// The turns of a source, line by line. `None` stands for a line that is not a turn.
fn speech_turns(source: &Source) -> Vec<Option<String>> {
    let line_break = re!(r"\r\n|[\r\n\u2028\u2029]");
    let speaker_or_quote = re!(r#"[:：“”"‘’']"#);
    let document_name = re!(r"(?:록|전문|명세서|표|명부|대장|원장)$");
    let transcript = re!(r"속기록|회의록|녹취록|발언록|문답록|발언\s*원문|인터뷰\s*전문");
    let ledger = re!(
        r"명세서|집계표|결산표|통계표|정산표|명부|(?:급여|등록|지급)\s*대장|(?:회계|거래|총계정)\s*원장|표\s*\d+\s*행"
    );
    let lines = line_break.split(trim(&source.excerpt)).into_iter().map(trim).filter(|line| !line.is_empty());
    let lines: Vec<_> = lines.collect();
    let heading = match &lines[..] {
        [first, _, ..] if !speaker_or_quote.test(first) && document_name.test(first) => first,
        _ => "",
    };
    let place = format!("{} {heading}", source.heading());
    let record = if ledger.test(&place) {
        Record::Ledger
    } else if transcript.test(&place) {
        Record::Transcript
    } else {
        Record::Other
    };
    lines.into_iter().map(|line| speech_turn(line, record)).collect()
}

pub(crate) const REPEATED_SPEECH_NOTE: &str = "같은 화자 표기의 발언만 다시 전한 발췌입니다. 발언 내용을 확인할 명부·결산표·현장 기록 등 다른 원자료를 선택하세요.";

/// Whether a content source only repeats turns of the cited speech.
pub(crate) fn repeats_speech(content_ids: &[String], speech_ids: &[String], catalog: &Catalog) -> bool {
    if content_ids.is_empty() {
        return false;
    }
    // A transcript may include headings and procedural notes. On the content side, every
    // line must be an identified turn before ruling out independently reported evidence.
    let turns = |id: &String| catalog.get(id).map(speech_turns).unwrap_or_default();
    let known: HashSet<String> = speech_ids.iter().flat_map(turns).flatten().collect();
    !known.is_empty()
        && content_ids.iter().map(turns).any(|turns| {
            !turns.is_empty()
                && turns.iter().all(|turn| turn.as_ref().is_some_and(|turn| known.contains(turn)))
        })
}

/// The text of every quotation.
fn quotations(text: &str) -> Vec<Caps<'_>> {
    re!(r#"[“"]([^“”"]+)[”"]"#).match_all(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turns(locator: &str, excerpt: &str) -> Vec<Option<String>> {
        speech_turns(&Source { locator: locator.into(), excerpt: excerpt.into(), ..Source::default() })
    }

    #[test]
    fn an_excerpt_keeps_its_measurements() {
        assert_eq!(excerpt_identity("“예산은  ３억 원이다。”"), excerpt_identity("예산은 3억 원이다"));
        assert_ne!(excerpt_identity("1.5 mW"), excerpt_identity("1.5 MW"));
        assert_ne!(excerpt_identity("1 5"), excerpt_identity("15"));
    }

    #[test]
    fn a_labelled_line_is_a_turn_outside_a_ledger() {
        let turn = Some("위원장\n참여자는50명이다".to_owned());
        assert_eq!(turns("3쪽", "위원장: 참여자는 50명이다.\n\n끝"), [turn.clone(), None]);
        assert_eq!(turns("3쪽", "위원장은 “참여자는 50명이다”라고 말했다."), [turn]);
        assert_eq!(turns("3쪽", "위원장: 50명"), [None]);
        assert_eq!(turns("회의록", "위원장: 50명"), [Some("위원장\n50명".to_owned())]);
        assert_eq!(turns("회의록", "출석 명부\n위원장: 50명"), [None, None]);
    }

    #[test]
    fn only_an_affirming_ending_reports() {
        assert!(only_reports("고 말했다.") && only_reports("라고 밝혔다"));
        assert!(!only_reports("고 말한 적이 없다고 밝혔다") && !only_reports("고 물었다"));
    }
}

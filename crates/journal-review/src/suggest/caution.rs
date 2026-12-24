//! What to look for when no registered source answers a passage.

use super::index::IndexedSource;
use journal_source::js::length;
use journal_source::re;

/// The one thing that a text says has changed after an event.
fn changed_subject(text: &str) -> Option<&str> {
    let change =
        re!(r"(?:줄었다|늘었다|감소했다|증가했다|낮아졌다|높아졌다|단축됐다|줄었는가|늘었는가)[.!?。]?$");
    let after_event = re!(r"(?:^|\s)(?:이후|후|뒤)(?:에는|에)?\s+([^.,;!?]{1,100})");
    let comparison = re!(r"보다|대비|절반|배로|%|퍼센트");
    let subject = re!(r"(?:^|\s)([가-힣]{2,16})(?:은|는|이|가)(?=\s)");
    let general = re!(r"^(?:수치|결과|효과|대상|것|경우)$");
    let after = after_event.exec(text).filter(|_| change.test(text))?.get(1)?;
    let subjects = subject.match_all(after);
    let [only] = &subjects[..] else { return None };
    only.get(1).filter(|subject| comparison.test(after) && !general.test(subject))
}

/// Limit caution to an expressly unresolved reference or a named post-event change.
/// A document measuring the same outcome still belongs in view when its numbers disagree.
pub(super) fn source_caution(text: &str, sources: &[IndexedSource]) -> Option<String> {
    let unclear_time = re!(
        r"(?:시점|시기|기준일|기준년도?|기준\s*연도|기간|언제)(?:을|를|이|가|은|는|에)?\s*(?:을?\s*기준(?:으로)?\s*)?(?:(?:한\s*것|삼은\s*것|말한\s*것|것)?인지|인지는|인지가|인지를)?\s*(?:불분명하다|불명확하다|명확하지\s*않다|분명하지\s*않다|알\s*수\s*없다|확인되지\s*않았다|밝혀지지\s*않았다)[.!?。]?$"
    );
    if unclear_time.test(text) {
        return Some("어느 시점이나 기간의 수치인지 기사 작성자 또는 원자료에서 확인하세요.".into());
    }
    let subject = changed_subject(text)?;
    let syllables: Vec<usize> = subject.char_indices().map(|(at, _)| at).collect();
    let stem = subject.strip_suffix(['률', '율', '량', '도']).unwrap_or(subject);
    // A shared noun also covers close compounds and differences in word spacing.
    let mut keys = vec![subject];
    if length(stem) >= 2 {
        keys.push(stem);
    }
    if syllables.len() >= 4 {
        keys.push(&subject[syllables[syllables.len() - 2]..]);
    }
    if sources.iter().any(|record| keys.iter().any(|key| record.compact.contains(key))) {
        return None;
    }
    Some(format!("‘{subject}’의 변화량과 비교 기간을 확인할 수 있는 원문 구간을 찾아보세요."))
}

#[cfg(test)]
mod tests {
    use super::super::index::Index;
    use super::*;
    use crate::source::Source;

    fn caution(text: &str, excerpt: &str) -> Option<String> {
        let sources = [Source { excerpt: excerpt.into(), ..Source::default() }];
        source_caution(text, &Index::new(&sources).sources)
    }

    #[test]
    fn an_unclear_time_is_always_a_caution() {
        let text = "이용자 수를 말한 시점은 알 수 없다.";
        assert!(caution(text, "이용자 50명").is_some_and(|text| text.contains("어느 시점")));
    }

    #[test]
    fn a_change_needs_a_source_about_its_subject() {
        let text = "제도 시행 이후 사고율이 이전보다 줄었다.";
        assert!(caution(text, "예산 3억 원").is_some_and(|text| text.contains("‘사고율’")));
        assert_eq!(caution(text, "사고 건수 3건"), None);
        assert_eq!(caution("제도 시행 이후 사고율이 줄었다.", ""), None);
    }
}

//! Finds the quotations that go on after the end of a review unit.
//!
//! A unit always ends with its line, and a straight single mark holds no unit together. So the
//! middle of a long quotation looks like a statement of the article. The cuts stay as they are,
//! because saved work rests on them. This only tells where such a quotation stands.

use crate::study;
use journal_source::js::is_space;
use journal_source::re;
use std::ops::Range;

/// The words of each quotation over several lines, and of each one between straight single marks,
/// from its opening to its closing mark. In the order of the text, and none inside another.
pub(crate) fn open_quotations(article: &str) -> Vec<Range<usize>> {
    if study::is_measured() {
        return vec![];
    }
    let mut found = vec![];
    // Only the last mark that opens can be the one that a mark closes. A mark that a new one
    // follows was never closed, and the text after it is not taken for a quotation.
    let (mut double, mut single) = (None, None);
    let mut before = None;
    for (at, ch) in article.char_indices() {
        let (end, rest) = (at + ch.len_utf8(), &article[at + ch.len_utf8()..]);
        let last = before.replace(ch);
        let after_space = last.is_none_or(|ch| is_space(ch) || "([‘’".contains(ch));
        let before_space = rest.chars().next().is_none_or(is_space);
        match ch {
            '\n' | '\r' => single = None,
            '"' if after_space && !before_space => double = Some(end),
            '“' if after_space || !attaches_to_a_verb(rest) => double = Some(end),
            '"' if after_space => {}
            '“' | '"' | '”' => {
                if let Some(start) = double.take().filter(|start| article[*start..at].contains(['\n', '\r']))
                {
                    found.push(start..at);
                }
            }
            // O'Neil has no quotation mark.
            '\'' if last.is_some_and(|ch| ch.is_ascii_alphabetic())
                && rest.starts_with(|ch: char| ch.is_ascii_alphabetic()) => {}
            // Every other single mark ends what an earlier one opened, whatever follows: '행복버스'
            // 사업. '27년 and '12·3 may be no quotations, so a mark before a figure opens none.
            '\'' => {
                let start = single.take().filter(|_| !after_space && double.is_none());
                found.extend(start.filter(|_| attaches_to_a_verb(rest)).map(|start| start..at));
                let opens = after_space && !rest.starts_with(|ch: char| is_space(ch) || ch.is_ascii_digit());
                single = opens.then_some(end);
            }
            _ => {}
        }
    }
    found.sort_by_key(|quotation| quotation.start);
    found
}

/// Whether a closing mark stands before these words: ”고 말했다, ”라며.
fn attaches_to_a_verb(rest: &str) -> bool {
    // The pattern needs five letters. A long rest would be read again at every mark.
    let rest: String = rest.chars().take(5).collect();
    re!(r"^(?:이?라고|고|하고|이?라며|며|이?라면서|면서|이?라는|는)(?![가-힣])").test(&rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quoted(article: &str) -> Vec<&str> {
        open_quotations(article).into_iter().map(|range| &article[range]).collect()
    }

    #[test]
    fn a_quotation_over_lines_reaches_from_mark_to_mark() {
        let words = "예산이 줄었다.\n시장이 업자를 만났다.\n다시는 안 된다";
        for (open, close) in [("“", "”"), ("\"", "\""), ("\"", "”"), ("“", "“")] {
            assert_eq!(quoted(&format!("박 의원은 {open}{words}{close}고 말했다.")), [words]);
        }
        // Each paragraph can open with a mark of its own. Such a paragraph shows that it is speech.
        assert_eq!(quoted("“하나다.\n“둘이다.\n셋이다.”"), ["둘이다.\n셋이다."]);
    }

    #[test]
    fn straight_single_marks_count_before_a_verb_of_saying() {
        assert_eq!(quoted("그는 '돈이 없다. 시장이 썼다'고 했다."), ["돈이 없다. 시장이 썼다"]);
        let name = "'청년수당' 제도다. 그는 '돈이 없다. O'Neil이 썼다'고 했다.";
        assert_eq!(quoted(name), ["돈이 없다. O'Neil이 썼다"]);
        for text in [
            "O'Neil이 왔다. 그는 떠났다'는 말이 돌았다.",
            "'27년 행사는 끝났다. 시장이 왔다'고 했다.",
            "그는 '돈이 없다.\n시장이 썼다'고 했다.",
            "'청년수당' 제도가 있다.",
            // The later mark before a figure closes nothing that 행복버스 opened.
            "군은 '행복버스' 사업을 시작했다. 주민 40명이 탄다. 주민들은 '100원 버스'라고 부른다.",
            "군은 '하늬페이'를 만들었다. 시민이 쓴다. 군은 이를 '2기'라고 부른다.",
            "이름은 '바람의 날', 상금은 없다. 선수가 달렸다. 주최 측은 '2027년에도 연다'고 했다.",
            "그는 '3월에 연다. 시장이 약속했다'고 했다.",
        ] {
            assert_eq!(quoted(text), [""; 0], "{text}");
        }
    }

    #[test]
    fn a_mark_that_never_closes_holds_nothing() {
        for text in [
            "시장은 “예산이 줄었다고 말했다.\n의회는 반발했다.",
            "시장은 “예산이 줄었다고 말했다.\n의회는 반발했다.\n의장은 “문제없다”고 말했다.",
            "시장은 \"예산이 줄었다고 말했다.\n의회는 반발했다.\n의장은 \"문제없다\"고 말했다.",
            "시장은 “예산이 줄었다“고 말했다.\n의회는 반발했다.\n의장은 “문제없다”고 말했다.",
            "시장은 “예산이 줄었다. 사업도 늦었다”고 말했다.\n의회는 반발했다.",
        ] {
            assert_eq!(quoted(text), [""; 0], "{text}");
        }
    }
}

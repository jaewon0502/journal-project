//! Splits an article into review units: one sentence, or one quotation with its speaker.

mod clauses;

use clauses::split_reported_clauses;
use journal_source::js::{Re, is_space, trim, trim_start};
use journal_source::re;
use std::ops::Range;

/// The quotation marks that are open at one point of a text.
#[derive(Default)]
struct OpenQuotes(Vec<char>);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    Opens,
    Closes,
    None,
}

impl OpenQuotes {
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// Take the next character of the text.
    fn read(&mut self, ch: char) -> Mark {
        // Pasted text often opens with a straight " and closes with a curly ”.
        let closes = |expected: &char| *expected == ch || (*expected == '"' && ch == '”');
        if self.0.last().is_some_and(closes) {
            self.0.pop();
            return Mark::Closes;
        }
        let closing = match ch {
            '“' => '”',
            '‘' => '’',
            '「' => '」',
            '『' => '』',
            '"' => '"',
            _ => return Mark::None,
        };
        self.0.push(closing);
        Mark::Opens
    }
}

/// A final verb that can name the speaker or the reaction after a quotation.
fn frame_verb() -> &'static Re {
    re!(
        r"(?:말|밝|전|주장|강조|설명|반박|비판|지적|촉구|반대|찬성|답|물|되물|덧붙|비난|평가|해명|요구|호소|우려|반발|질타|꼬집|반문|토로|외|올|남|높)(?:했|혔|었|였|쳤|렸|겼)다[.!?]?$"
    )
}

/// Whether the unit goes on after a quotation that ends with . ! or ?
///
/// It does when what follows attaches the quote to a speaker: a particle or verb on the
/// quote itself (”라고 · ”고 · 하며 · 등의), another double quotation in the same series, or
/// a next sentence that only names the speaker (김 의원은 이같이 말했다 · 이 같은 글을 올렸다 ·
/// 김 의원이 한 말이다 · 그가 물었다).
fn quote_continues(after: &str) -> bool {
    let attached = re!(
        r#"^(?:고\s)|^\s*(?:이?라고|이?라며|이?라면서|라는|하고|하며|하는(?!\s*수\s*없이)|하면서|하던|며\s|면서|등(?=\s|의)|[“"])"#
    );
    if attached.test(after) {
        return true;
    }
    let line = after.split(['\r', '\n']).next().unwrap_or_default();
    let end = re!(r"[.!?。！？](?=\s|$)").exec(line).map_or(line.len(), |m| m.end());
    let next = trim(&line[..end]);
    if next.is_empty() || re!(r#"[“"‘「『]"#).test(next) {
        return false;
    }
    let refers_back = re!(r"이같이|이 같이|이와 같이|이렇게|이처럼|이같은|이 같은|이와 같은|이런|이러한");
    let short = re!(r"\s+").split(next).len() <= 2;
    let speaker_answers = re!(r"^\S+(?:\s\S+)?(?:이|가|은|는)\s+\S*(?:물었|답했|되물었|반문했)다[.!?]?$");
    let names_the_words = re!(r"(?:의|한)\s*(?:말|설명|주장|지적|입장|얘기|반응|글)이다[.!?]?$");
    ((short || refers_back.test(next)) && frame_verb().test(next))
        || speaker_answers.test(next)
        || names_the_words.test(next)
}

fn is_terminator(ch: char) -> bool {
    matches!(ch, '.' | '!' | '?' | '。' | '！' | '？')
}

/// The byte ranges of the article's review units.
pub(crate) fn segments(article: &str) -> Vec<Range<usize>> {
    let (mut result, mut quotes, mut start) = (vec![], OpenQuotes::default(), 0);
    let mut emit = |limit: usize| {
        let raw = &article[start..limit];
        let text = trim(raw);
        if !text.is_empty() {
            let first = start + raw.len() - trim_start(raw).len();
            result.extend(split_reported_clauses(text).into_iter().map(|p| first + p.start..first + p.end));
        }
        start = limit;
    };
    let mut chars = article.char_indices().peekable();
    let mut previous = None;
    while let Some((at, ch)) = chars.next() {
        let (end, before) = (at + ch.len_utf8(), previous.replace(ch));
        let space_follows = chars.peek().is_some_and(|(_, next)| is_space(*next));
        // A line break always ends a unit. An unclosed quotation mark must not
        // fold later, independent sentences into one attribution-only row.
        if ch == '\n' || ch == '\r' {
            quotes = OpenQuotes::default();
            emit(end);
            continue;
        }
        let ends_sentence = match quotes.read(ch) {
            Mark::Opens => false,
            Mark::None => is_terminator(ch),
            // “…다.” 의회는 …: a quotation that ends its own sentence also ends the unit,
            // unless what follows attaches it to a speaker.
            Mark::Closes => before.is_some_and(is_terminator),
        };
        if ends_sentence
            && quotes.is_empty()
            && space_follows
            && (is_terminator(ch) || !quote_continues(&article[end..]))
        {
            emit(end);
        }
    }
    emit(article.len());
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(article: &str) -> Vec<&str> {
        segments(article).into_iter().map(|range| &article[range]).collect()
    }

    #[test]
    fn a_unit_ends_at_a_sentence_or_a_line() {
        assert_eq!(units("  참여자는 1.5배다. 끝났다!\n제목"), ["참여자는 1.5배다.", "끝났다!", "제목"]);
        assert!(units(" \n ").is_empty());
    }

    #[test]
    fn a_quotation_stays_with_its_speaker() {
        for whole in [
            "“예산이 줄었다. 사업도 늦었다.” 라고 말했다.",
            "“예산이 줄었다.” 김 의원은 이같이 말했다.",
            "“예산이 줄었나?” 기자가 물었다.",
            "“예산이 줄었다.” 김 의원의 말이다.",
            "\"예산이 줄었다.” 그가 말했다.",
        ] {
            assert_eq!(units(whole), [whole]);
        }
        assert_eq!(
            units("“예산이 줄었다.” 의회는 회의를 마쳤다."),
            ["“예산이 줄었다.”", "의회는 회의를 마쳤다."]
        );
    }

    #[test]
    fn an_unclosed_quotation_ends_with_its_line() {
        assert_eq!(
            units("“예산이 줄었다. 끝.\n다음이다. 또 있다."),
            ["“예산이 줄었다. 끝.", "다음이다.", "또 있다."]
        );
    }
}

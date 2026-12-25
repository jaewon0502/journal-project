//! Splits an article into review units: one sentence, or one quotation with its speaker.

mod clauses;
mod quoted;

use crate::study::is_measured;
use clauses::split_reported_clauses;
pub(crate) use clauses::subjects_of;
use journal_source::js::{Re, is_invisible, is_space, trim, trim_start};
use journal_source::re;
pub(crate) use quoted::open_quotations;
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
        || only_names_the_speaker(next)
}

/// Whether a verb of saying has a subject and nothing that was said. The quotation before it
/// is then its object: “….” 도로과 관계자는 말했다. But: 도로과 관계자는 일정을 설명했다.
fn only_names_the_speaker(sentence: &str) -> bool {
    let subject_and_verb = re!(
        r"^(?:\S+\s+){0,5}\S+(?:이|가|은|는)\s+(?:\S+\s+){0,2}(?:말했|밝혔|전했|답했|대답했|물었|강조했|덧붙였|주장했|설명했|토로했|호소했|외쳤)다[.!?]?$"
    );
    // 결함까지 밝혔다, 신원만 밝혔다: these particles can stand for 을. 장관에게도 names a listener.
    let content = re!(
        r"(?:[을를]|[다라냐자]고|며|면서|[다라]는|대해|관해|(?<!에게|에서|한테|께)(?:도|만|까지|조차|마저|부터))\s"
    );
    // 사고 원인은 경찰이 설명했다: the first of two subjects is what was told.
    subject_and_verb.test(sentence) && !content.test(sentence) && subjects_of(sentence).len() < 2
}

fn is_terminator(ch: char) -> bool {
    matches!(ch, '.' | '!' | '?' | '。' | '！' | '？')
}

/// Where dates such as `2026. 3. 5.` and `2026. 3. 5. ~ 4. 10.` stand. A year without a month
/// is no date, so that a sentence can end in a year.
fn dates(article: &str) -> Vec<Range<usize>> {
    const MONTH: &str = r"(?:0?[1-9]|1[0-2])\.";
    const DAY: &str = r"[ \t]*(?:0?[1-9]|[12]\d|3[01])\.(?!\d)";
    const WEEKDAY: &str = r"(?:[ \t]*\([월화수목금토일]\))?";
    // After a full date a second one can do without the year: 3. 5.부터 4. 10.까지, 3. 5. 및 4. 10.
    const NEXT: &str = r"(?:[ \t]*[~∼〜～–,·-]|부터|[ \t]+(?:및|또는|과|와)(?=[ \t]))[ \t]*";
    let date = re!(format!(
        r"(?<![\d.])(?:\d{{4}}|[’']\d\d)\.[ \t]*{MONTH}(?:{DAY}{WEEKDAY}(?:{NEXT}(?:\d{{4}}\.[ \t]*)?(?:{MONTH})?{DAY}{WEEKDAY})*|(?!\d))"
    ));
    date.match_all(article).iter().map(|date| date.start()..date.end()).collect()
}

/// Whether a full stop after these words of a unit belongs to a list mark (`1.` `가.`) or to
/// initials (`J.` `U.S.`). `rest` is the text after the full stop.
fn abbreviates(unit: &str, rest: &str) -> bool {
    let mark = re!(r"^(?:\d{1,2}|[가나다라마바사아자차카타파하])$");
    let unit = trim_start(unit);
    is_initial(unit, rest) || (unit.len() <= 3 && mark.test(unit))
}

/// Whether the last letter is the initial of a name. After a subject (전망은 A.) or a noun that
/// letters sort (비타민 C.) it ends the sentence.
fn is_initial(unit: &str, rest: &str) -> bool {
    let Some(before) = unit.strip_suffix(|ch: char| ch.is_ascii_uppercase()) else { return false };
    let sorted = re!(
        r"(?:[은는이가,]|비타민|등급|학점|평점|유형|타입|그룹|구역|구간|노선|코스|모델|단계|클래스|블록|플랜|항목|[조형급반팀동안])$"
    );
    // Only the last word counts. A pattern over the whole unit would be tried at every place.
    let word = before.split_whitespace().next_back().unwrap_or_default();
    if word.is_empty() || re!(r"(?:^|[^A-Za-z])[A-Z]\.$").test(word) || re!(r"^\s*[A-Z]\.").test(rest) {
        return !before.ends_with(char::is_alphanumeric);
    }
    before.ends_with(char::is_whitespace) && !sorted.test(word)
}

/// Whether what follows attaches the sentence before it to a verb: 무너졌다.고 썼다.
fn is_quoted_on(rest: &str) -> bool {
    re!(r"^(?:(?:고|며|면서|는)\s|이?라(?:고|며|는|면서))").test(rest)
}

/// Whether the words end like a sentence, so that no space is needed after the full stop:
/// 통과됐다.주민들은. In a list such as 가.나.다.라 no other syllable stands before 다.
fn ends_in_a_verb(unit: &str) -> bool {
    let mut back = unit.chars().rev();
    matches!(back.next(), Some('다' | '까' | '요' | '죠')) && back.next().is_some_and(is_hangul)
}

fn is_hangul(ch: char) -> bool {
    ('가'..='힣').contains(&ch)
}

/// The byte ranges of the article's review units.
pub(crate) fn segments(article: &str) -> Vec<Range<usize>> {
    let (mut result, mut quotes, mut start) = (vec![], OpenQuotes::default(), 0);
    let mut emit = |unit: Range<usize>| {
        let raw = &article[unit.clone()];
        let text = trim(raw);
        // A line of zero-width spaces looks empty. The studies counted it as a unit.
        let empty = text.chars().all(|c| is_invisible(c) || is_space(c)) && !is_measured();
        if !text.is_empty() && !empty {
            let first = unit.start + raw.len() - trim_start(raw).len();
            result.extend(split_reported_clauses(text).into_iter().map(|p| first + p.start..first + p.end));
        }
        unit.end
    };
    let mut chars = article.char_indices().peekable();
    let (dates, mut previous) = (dates(article), None);
    // `OpenQuotes` leaves out the straight single mark, which is also an apostrophe.
    let mut single_open = false;
    let in_date = |at| dates.get(dates.partition_point(|date| date.end <= at)).is_some_and(|d| d.start <= at);
    while let Some((at, ch)) = chars.next() {
        let (end, before) = (at + ch.len_utf8(), previous.replace(ch));
        // A line break always ends a unit. An unclosed quotation mark must not
        // fold later, independent sentences into one attribution-only row.
        if ch == '\n' || ch == '\r' {
            (quotes, single_open) = (OpenQuotes::default(), false);
            start = emit(start..end);
            continue;
        }
        let next = chars.peek().map(|(_, next)| *next);
        let in_a_word = |ch: Option<char>| ch.is_some_and(|ch| ch.is_ascii_alphanumeric());
        // O'Neil and '27 hold no quotation.
        if ch == '\'' && !(in_a_word(before) && in_a_word(next)) && !re!(r"^\d\d[.년]").test(&article[end..])
        {
            single_open = !single_open;
        }
        let space_follows = next.is_some_and(is_space);
        let ends_unit = match quotes.read(ch) {
            Mark::Opens => false,
            Mark::None if is_terminator(ch) && quotes.is_empty() => {
                let unit = &article[start..at];
                let sentence_follows =
                    next.is_some_and(|next| is_hangul(next) || ['“', '"', '‘', '「', '『'].contains(&next));
                let rest = &article[end..];
                (space_follows && !(ch == '.' && (in_date(at) || abbreviates(unit, rest))))
                    || (sentence_follows && !single_open && ends_in_a_verb(unit) && !is_quoted_on(rest))
            }
            Mark::None => false,
            // “…다.” 의회는 …: a quotation that ends its own sentence also ends the unit,
            // unless what follows attaches it to a speaker.
            Mark::Closes => {
                before.is_some_and(is_terminator)
                    && quotes.is_empty()
                    && space_follows
                    && !quote_continues(&article[end..])
            }
        };
        if ends_unit {
            single_open = false;
            start = emit(start..end);
        }
    }
    emit(start..article.len());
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
    fn a_line_of_invisible_characters_is_no_unit() {
        let article = "첫 줄이다.\n\u{200b}\n둘째 줄이다.\n \u{2060}\u{feff}\n셋째 \u{200b}줄이다.";
        assert_eq!(units(article), ["첫 줄이다.", "둘째 줄이다.", "셋째 \u{200b}줄이다."]);
        crate::study::with_measured_rules(move || assert_eq!(units(article).len(), 5));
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
    fn a_full_stop_inside_a_name_or_a_number_ends_nothing() {
        for whole in [
            "센터는 2027. 4. 9. 모집 공고를 냈다.",
            "접수는 2027. 4. 9. ~ 5. 12. 구청에서 한다.",
            "접수는 2027. 4. 9.~2027. 5. 12. 구청에서 한다.",
            "2027. 4. 기준 이용자는 800명이다.",
            "접수는 2027. 4. 9.부터 5. 12.까지 한다.",
            "접수는 2027. 4. 9.(금) ~ 5. 12.(수) 구청에서 한다.",
            "공연은 2027. 4. 9. 및 5. 12. 두 번 열린다.",
            "공연은 2027. 4. 9., 5. 12. 두 번 열린다.",
            "공연은 2027. 4. 9., 10. 두 번 열린다.",
            "행사는 ’27. 4. 9. 오전에 열렸다.",
            "1. 지원 대상",
            "나. 청년 30명을 뽑는다.",
            "J. K. 한은 U.S. 특사를 만났다.",
            "S. 리 감독이 영화제를 찾았다.",
        ] {
            assert_eq!(units(whole), [whole]);
        }
        assert_eq!(units("1. 지원 대상\n2. 지원 금액"), ["1. 지원 대상", "2. 지원 금액"]);
        assert_eq!(units("청년을 뽑는다. 2. 지원 금액은 같다."), ["청년을 뽑는다.", "2. 지원 금액은 같다."]);
    }

    #[test]
    fn other_full_stops_still_end_a_sentence() {
        for (article, parts) in [
            ("공사는 2027. 접수는 끝났다.", ["공사는 2027.", "접수는 끝났다."]),
            ("정원은 2027. 4명이 더 왔다.", ["정원은 2027.", "4명이 더 왔다."]),
            ("비율은 2027. 45. 끝났다.", ["비율은 2027.", "45. 끝났다."]),
            ("등급은 AA. 전망은 그대로다.", ["등급은 AA.", "전망은 그대로다."]),
            // One capital letter that is no initial.
            ("평가 등급은 C. 전망은 그대로다.", ["평가 등급은 C.", "전망은 그대로다."]),
            ("우리가 속한 조는 D. 첫 상대는 정해졌다.", ["우리가 속한 조는 D.", "첫 상대는 정해졌다."]),
            ("부족한 것은 비타민 E. 다음은 철분이다.", ["부족한 것은 비타민 E.", "다음은 철분이다."]),
            ("행사는 2027. 4. 9. 끝났다. 구청은 닫혔다.", ["행사는 2027. 4. 9. 끝났다.", "구청은 닫혔다."]),
            ("공연은 끝났다. 마. 구역은 비었다.", ["공연은 끝났다.", "마. 구역은 비었다."]),
        ] {
            assert_eq!(units(article), parts);
        }
    }

    #[test]
    fn a_missing_space_does_not_join_two_sentences() {
        for (article, parts) in [
            ("다리가 개통됐다.상인들은 반겼다.", ["다리가 개통됐다.", "상인들은 반겼다."]),
            ("다리가 개통됐다.“반갑다”고 했다.", ["다리가 개통됐다.", "“반갑다”고 했다."]),
            ("언제 열리나요?구는 답하지 않았다.", ["언제 열리나요?", "구는 답하지 않았다."]),
        ] {
            assert_eq!(units(article), parts);
        }
        // An apostrophe opens no quotation, and neither does a mark of an earlier sentence.
        for (article, parts) in [
            ("O'Neil이 왔다.상인들은 반겼다.", ["O'Neil이 왔다.", "상인들은 반겼다."]),
            (
                "'27. 4. 9. 다리가 개통됐다.상인들은 반겼다.",
                ["'27. 4. 9. 다리가 개통됐다.", "상인들은 반겼다."],
            ),
            ("그 '다리가 열렸다. 상가도 열렸다.상인들은 반겼다.", ["그 '다리가 열렸다.", "상가도 열렸다."]),
        ] {
            assert_eq!(units(article)[..2], parts);
        }
        for whole in [
            "길이는 1.5배다.",
            "누리집은 www.gu.example.kr이다.",
            "가.나.다.라 순서로 적었다.",
            "상인은 “다리가 개통됐다.반갑다”고 했다.",
            "상인은 '다리가 개통됐다.반갑다'고 했다.",
            "상인은 다리가 개통됐다.고 적었다.",
            "상인은 “개통됐다.”라고 적었다.",
            "축제가 끝났다.(사진)",
        ] {
            assert_eq!(units(whole), [whole]);
        }
    }

    #[test]
    fn a_verb_of_saying_without_an_object_belongs_to_the_quotation() {
        for whole in [
            "“다리가 늦었다.” 한가람 교통국 과장이 말했다.",
            "“다리가 늦었다.” 구청 도로과 관계자는 설명했다.",
            "“다리가 늦었다.” 상인회 한가람 회장은 현장에서 말했다.",
        ] {
            assert_eq!(units(whole), [whole]);
        }
        for (after, count) in [
            ("구청 도로과 관계자는 일정을 설명했다.", 2),
            ("구청 도로과 관계자는 다리가 곧 열린다고 말했다.", 2),
            ("구청 도로과 관계자는 현장을 떠났다.", 2),
            // 도, 만 and 까지 can stand for 을.
            ("경찰은 붕괴 원인도 설명했다.", 2),
            ("회사는 설계 오류까지 밝혔다.", 2),
            ("경찰은 운전자 이름만 밝혔다.", 2),
            ("붕괴 원인은 경찰이 설명했다.", 2),
            ("구청 관계자는 기자에게도 말했다.", 1),
        ] {
            assert_eq!(units(&format!("“다리가 늦었다.” {after}")).len(), count, "{after}");
        }
    }

    #[test]
    fn an_unclosed_quotation_ends_with_its_line() {
        assert_eq!(
            units("“예산이 줄었다. 끝.\n다음이다. 또 있다."),
            ["“예산이 줄었다. 끝.", "다음이다.", "또 있다."]
        );
    }
}

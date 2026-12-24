//! Reads a passage clause by clause: who speaks, and whether a record can confirm the clause.
//!
//! The types are settled. The reading itself is a first version from the word lists of
//! `wording` and the rules of `SpeechScope`, and nothing uses it yet. Its known limits:
//!
//! * An event that the word lists do not know (불에 탔다, 회의가 끝나자) counts as no fact. It
//!   can stay inside a `Nonfactual` clause or a `Frame`. An expectation that they do not know
//!   (줄일 예정) does not make a figure beside it unclear.
//! * Speech without quotation marks is `Reported` with its speaker and reporting verb. Beside
//!   a quotation it is a `Frame`, or `Narrator` when it holds a fact.
//! * A quoted name without a case particle after it (“노란봉투법” 처리) reads as a `Quote`.

use crate::speech::SpeechScope;
use crate::triage::{quoted_names, reports_speech};
use crate::wording::{allegation, event_fact, forecast, has_assessment, quantitative};
use journal_source::js::{Caps, trim, trim_start};
use journal_source::re;
use std::ops::Range;

/// What a clause states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An event, a record or a figure that a source can confirm.
    Factual,
    /// Only a judgment, an expectation, a demand or a question.
    Nonfactual,
    /// Neither is certain, such as an allegation, or an expectation that holds a figure.
    /// Every `Frame` is unclear.
    Unclear,
}

/// Whose words a clause holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The words of the article itself, also a fact beside a quotation.
    Narrator,
    /// Inside quotation marks of any kind. Quoted names are not quotes.
    Quote,
    /// Speech without quotation marks.
    Reported,
    /// The words beside a quotation that hold no fact by the rules of `SpeechScope`: the
    /// speaker, the date or place of the speech, and the reporting verb.
    Frame,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clause {
    /// Byte offsets into the passage, without spaces or quotation marks at the ends.
    pub range: Range<usize>,
    pub kind: Kind,
    pub place: Place,
}

/// The clauses of a passage in their order. They do not overlap, and no letter or digit
/// stays outside them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    /// The answer of `triage::reports_speech`, which is frozen. New reporting frames change
    /// the clauses and not this field. For an excerpt ask `retells_speech`.
    pub speech: bool,
    pub clauses: Vec<Clause>,
}

pub fn read(text: &str) -> Reading {
    let speech = reports_speech(text);
    let mut reading = Reading { speech, clauses: vec![] };
    let quotes = if speech { quotations(text) } else { vec![] };
    if quotes.is_empty() {
        reading.add_clauses(text, 0..text.len(), if speech { Place::Reported } else { Place::Narrator });
        return reading;
    }
    let mut at = 0;
    for quote in &quotes {
        reading.add_frame(text, at..quote.start());
        let words = (1..=3).find_map(|group| quote.range(group)).unwrap_or_default();
        reading.add_clauses(text, words, Place::Quote);
        at = quote.end();
    }
    reading.add_frame(text, at..text.len());
    reading
}

/// Whether an excerpt itself tells what somebody said: in a reporting sentence, in a credit
/// such as (대변인 설명), or as a labelled turn. It then shows that the words were said, and
/// cannot show alone that they are true.
pub fn retells_speech(excerpt: &str) -> bool {
    // An editor may put the whole excerpt in quotation marks.
    let whole = re!(r#"^\s*[“"]([^“”"]+)[”"]\s*$"#).exec(excerpt);
    let excerpt = whole.as_ref().and_then(|quote| quote.get(1)).unwrap_or(excerpt);
    let credit = re!(r"[(（][^()（）]*(?:설명|주장|발언|해명|답변|전언)[)）]");
    // "합계: 420명" is a table row, and "주: 잠정치이다." is a note below it.
    let turn = re!(
        r"(?:^|[\r\n])[ \t]*(?!(?:주\d*|비고|자료|출처|단위|참고|기준|제목)[ \t]*[:：])\p{L}[\p{L}\p{N}]*(?:[ \t]+[\p{L}\p{N}]+){0,2}[ \t]*[:：][^\r\n]*[다요죠네][.!?。！？]?[ \t]*(?:$|[\r\n])"
    );
    reports_speech(excerpt) || credit.test(excerpt) || turn.test(excerpt)
}

/// The quotations that hold speech. Single marks often only set off a name, so they need a
/// reporting ending after them.
fn quotations(text: &str) -> Vec<Caps<'_>> {
    const ENDING: &str = r"(?=(?:이?라고|고|하고|이?라며|며|이?라면서|면서)[\s,])";
    let quotation = re!(format!(
        r#"[“"]([^“”"]+)[”"]|[‘「『]([^‘’「」『』\n]+)[’」』]{ENDING}|(?<![A-Za-z])'([^'\n]+)'{ENDING}"#
    ));
    let names = quoted_names(text);
    let found = quotation.match_all(text).into_iter();
    found.filter(|quote| !names.contains(&(quote.start()..quote.end()))).collect()
}

impl Reading {
    /// Add the words before, between or after quotations. The narrator can state a fact there.
    fn add_frame(&mut self, text: &str, range: Range<usize>) {
        let words = &text[range.clone()];
        // `SpeechScope` finds the speaker and the reporting verb by the quotation beside them.
        let quote = |beside: bool| if beside { "“.”" } else { "" };
        let alone = format!("{}{words}{}", quote(range.start > 0), quote(range.end < text.len()));
        if !SpeechScope::read(&alone).frame_fact {
            self.add(text, range, Kind::Unclear, Place::Frame);
        } else if kind(words) == Kind::Factual {
            self.add(text, range, Kind::Factual, Place::Narrator);
        } else {
            self.add(text, range, Kind::Unclear, Place::Narrator);
        }
    }
    fn add_clauses(&mut self, text: &str, range: Range<usize>, place: Place) {
        let clause_end = re!(r"[,;](?!\d)|(?:[였했됐었았]고|이며|지만|으나|으며|이고)\s");
        let mut at = range.start;
        let ends = clause_end.match_all(&text[range.clone()]).into_iter().map(|end| range.start + end.end());
        for end in ends.chain([range.end]) {
            self.add(text, at..end, kind(&text[at..end]), place);
            at = end;
        }
    }
    fn add(&mut self, text: &str, range: Range<usize>, kind: Kind, place: Place) {
        let words = &text[range.clone()];
        if re!(r"[\p{L}\p{N}]").test(words) {
            let start = range.end - trim_start(words).len();
            self.clauses.push(Clause { range: start..start + trim(words).len(), kind, place });
        }
    }
}

fn kind(words: &str) -> Kind {
    let fact = quantitative().test(words) || event_fact().test(words);
    let judgment = has_assessment(words) || forecast().test(words);
    match (allegation().test(words), fact, judgment) {
        (false, true, false) => Kind::Factual,
        (false, false, true) => Kind::Nonfactual,
        _ => Kind::Unclear,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Kind::{Factual, Nonfactual, Unclear};
    use Place::{Frame, Narrator, Quote, Reported};

    fn clauses(text: &str) -> Vec<(&str, Kind, Place)> {
        read(text).clauses.into_iter().map(|c| (&text[c.range], c.kind, c.place)).collect()
    }

    #[test]
    fn each_clause_has_a_speaker_and_a_kind() {
        assert_eq!(
            clauses("예산은 3억 원이고 의회는 무책임하다."),
            [("예산은 3억 원이고", Factual, Narrator), ("의회는 무책임하다.", Nonfactual, Narrator)]
        );
        assert_eq!(
            clauses("시장은 3일 “이용자는 1,200명이었고 앞으로도 늘어날 것”이라고 말했다."),
            [
                ("시장은 3일", Unclear, Frame),
                ("이용자는 1,200명이었고", Factual, Quote),
                ("앞으로도 늘어날 것", Nonfactual, Quote),
                ("이라고 말했다.", Unclear, Frame),
            ]
        );
        assert_eq!(
            clauses("의회가 3억 원을 삭감하자 시장은 “부당하다”고 말했다."),
            [
                ("의회가 3억 원을 삭감하자 시장은", Factual, Narrator),
                ("부당하다", Nonfactual, Quote),
                ("고 말했다.", Unclear, Frame),
            ]
        );
        assert_eq!(
            clauses("시장은 이용자가 50명이었다고 말했다."),
            [("시장은 이용자가 50명이었다고 말했다.", Factual, Reported)]
        );
        assert_eq!(
            clauses("시장의 횡령 의혹이 제기됐다."),
            [("시장의 횡령 의혹이 제기됐다.", Unclear, Narrator)]
        );
    }

    #[test]
    fn a_fact_beside_a_quotation_is_never_a_frame() {
        for (outside, kind) in [
            ("의회가 횡령 의혹으로 예산 3억 원을 삭감하자 시장은", Unclear),
            ("의회가 졸속으로 예산 3억 원을 삭감하자 시장은", Unclear),
            ("직원 절반이 떠난 뒤 시장은", Unclear),
            ("회사가 두 배로 커진 뒤 대표는", Unclear),
            ("예산이 3억 원으로 줄자 시장은", Factual),
        ] {
            let text = format!("{outside} “부당하다”고 말했다.");
            assert!(SpeechScope::read(&text).frame_fact, "{text}");
            let expected =
                [(outside, kind, Narrator), ("부당하다", Nonfactual, Quote), ("고 말했다.", Unclear, Frame)];
            assert_eq!(clauses(&text), expected);
        }
        // Between and after quotations, and not in the words of the speaker's name.
        assert_eq!(
            clauses(
                "고발인은 “부당하다”고 말했다. 이용자가 50명 줄자 그는 “유감”이라며 예산을 3억 원 삭감했다."
            ),
            [
                ("고발인은", Unclear, Frame),
                ("부당하다", Nonfactual, Quote),
                ("고 말했다. 이용자가 50명 줄자 그는", Factual, Narrator),
                ("유감", Unclear, Quote),
                ("이라며 예산을 3억 원 삭감했다.", Factual, Narrator),
            ]
        );
    }

    #[test]
    fn a_figure_beside_an_expectation_is_unclear() {
        for words in [
            "방문객이 120만 명을 넘었는데 내년에도 늘어날 것",
            "방문객이 120만 명을 넘었다. 내년에도 늘어날 것",
            "예산을 삭감했는데 내년에도 늘어날 예정",
        ] {
            let text = format!("시장은 “{words}”이라고 말했다.");
            assert_eq!(clauses(&text)[1], (words, Unclear, Quote));
        }
    }

    #[test]
    fn every_kind_of_quotation_mark_holds_speech() {
        for (open, close) in [("“", "”"), ("\"", "\""), ("‘", "’"), ("'", "'"), ("「", "」"), ("『", "』")]
        {
            let text = format!("시장은 {open}신청자는 420명이다{close}라고 말했다.");
            let expected = [
                ("시장은", Unclear, Frame),
                ("신청자는 420명이다", Factual, Quote),
                ("라고 말했다.", Unclear, Frame),
            ];
            assert_eq!(clauses(&text), expected);
        }
        let nested = "시장은 “의원이 ‘악법’이라고 했다”고 말했다.";
        assert_eq!(clauses(nested)[1], ("의원이 ‘악법’이라고 했다", Nonfactual, Quote));
        // A name does not cut the speech around it.
        for (open, close) in [("“", "”"), ("\"", "\""), ("‘", "’"), ("'", "'"), ("「", "」")] {
            let text = format!("시장은 {open}청년수당{close}을 3억 원 늘렸다고 말했다.");
            assert_eq!(clauses(&text), [(&*text, Factual, Reported)]);
        }
    }

    #[test]
    fn an_excerpt_can_retell_the_speech() {
        for excerpt in [
            "대변인은 신청자가 지난달 420명이었다고 말했다.",
            "지난달 신청자는 420명이라고 대변인이 전했다.",
            "신청자 420명(대변인 설명)",
            "대변인에 따르면 신청자는 420명이다.",
            "회의록\n대변인: 신청자는 420명이다.\n위원장: 알겠습니다.",
        ] {
            assert!(retells_speech(excerpt), "{excerpt}");
        }
        for excerpt in [
            "신청자 420명",
            "“신청자 420명”",
            "지난달 신청자는 420명이다.",
            "신청 현황(3월 말)\n합계: 420명\n(단위: 명)\n주: 잠정치이다.",
        ] {
            assert!(!retells_speech(excerpt), "{excerpt}");
        }
    }

    #[test]
    fn no_word_stays_outside_the_clauses() {
        for text in [
            "",
            " \n",
            "…",
            "국회가 “노란봉투법”을 논의했다.",
            "“예산이 줄었다. 끝.",
            "😀 “가, 나”, \"다\" 라고 했다; 끝났고 ",
            "“부당하다.” 그는 이같이 말했다.",
            "시장은 ‘가, 나’라고 했고 '다'라며 「라」를 말했다.",
        ] {
            let Reading { speech, clauses } = read(text);
            assert_eq!(speech, reports_speech(text), "{text}");
            let mut at = 0;
            for end in clauses.iter().map(|clause| &clause.range).chain([&(text.len()..text.len())]) {
                assert!(!re!(r"[\p{L}\p{N}]").test(&text[at..end.start]), "{text}");
                at = end.end;
            }
        }
    }
}

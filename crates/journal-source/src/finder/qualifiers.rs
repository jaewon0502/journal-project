//! Lines near the candidates, or on the same subject, with a word that often limits a claim or
//! takes it back. This is a search for words and no verdict. No JavaScript original has it.

use super::table::{SourceRow, contents_entry, source_rows};
use super::words::{STOP, terms};
use super::{Row, passage_query};
use crate::js::{Re, length, nfkc, trim};
use crate::re;
use serde::Serialize;

/// The most lines shown.
const SHOWN: usize = 3;

/// The lines with such a word that belong to the claim.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Qualifiers<'t> {
    #[serde(borrow)]
    pub lines: Vec<Qualifier<'t>>,
    /// The candidates that hold such a word themselves.
    pub candidates: Vec<Qualifier<'t>>,
    /// Lines beyond the ones shown.
    pub more: usize,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Qualifier<'t> {
    #[serde(flatten)]
    pub row: Row<'t>,
    /// The word as it is printed.
    pub word: String,
}

/// What a word says about the text around it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// 다만 at the start of a sentence. It is about the sentence before it, whatever that says.
    Turn,
    /// The words state the limit themselves.
    Limit,
    /// The figure is not final, or it was corrected. The year of the claim is enough to tie it.
    Figure,
}

struct Found {
    kind: Kind,
    word: String,
    /// The sentence with the word, without the word.
    sentence: String,
    /// The place of the sentence in the line.
    start: usize,
}

fn patterns() -> [(Kind, &'static Re); 3] {
    [
        (Kind::Turn, re!(r"^(?:[^\p{L}\p{N}]*)(다만|단(?=\s*,|\s+\p{L}+[은는]\s)|그러나|하지만)(?=[\s,]|$)")),
        (
            Kind::Limit,
            re!(
                r"(유의(?:미)?하(?:지|진)(?:는|도)?\s*(?:않|못)|유의(?:미)?한\s+(?:\p{L}+\s+)?(?:차이|변화|효과|관계|관련성|영향)[가이는은를을도]?\s*(?:없|보이지|나타나지|확인되지|관찰되지)|(?:보기|단정하기|해석하기)(?:에?[는도]|에)?\s*어렵|단정할\s*수(?:는)?\s*없)"
            ),
        ),
        (
            Kind::Figure,
            re!(
                r"(?<!\p{L})((?:확정|결정)(?:되지|된\s*(?:것|바)[은이]?)(?:는|도)?\s*(?:않|아니|아닌|없)|미확정|잠정(?:치|적인?|\s*(?:집계|추계|추정|수치|통계|결과|자료|실적|값))|정정(?:합니다|한다|했|하였|함|됐|되었|된|자료|\s*공고)|바로잡(?:습니다|는다|았|음))"
            ),
        ),
    ]
}

/// The lines for a query beside the paragraphs that were offered for it, best first.
pub fn qualifying_lines<'t>(document: &'t str, raw_query: &str, offered: &[usize]) -> Qualifiers<'t> {
    let rows = source_rows(document);
    let query = passage_query(raw_query);
    let subject = Subject::new(query);
    let offered: Vec<usize> =
        offered.iter().filter_map(|place| place.checked_sub(1)).filter(|i| *i < rows.len()).collect();
    let near = subject.anchors(&rows, &offered);
    let mut lines = vec![];
    let mut candidates = vec![];
    for (i, row) in rows.iter().enumerate() {
        if contents_entry().test(trim(row.row.text)) {
            continue;
        }
        let belongs = |found: &Found| {
            // A claim that says so itself needs no reminder.
            let told = found.kind != Kind::Turn
                && patterns().iter().any(|(kind, word)| *kind == found.kind && word.test(query));
            !told && (offered.contains(&i) || subject.ties(&rows, i, found, &near))
        };
        let Some(found) = find(&rows, i).into_iter().find(belongs) else { continue };
        let list = if offered.contains(&i) { &mut candidates } else { &mut lines };
        list.push(Qualifier { row: row.row, word: found.word });
    }
    let distance = |line: &Qualifier| near.iter().map(|at| at.abs_diff(line.row.paragraph - 1)).min();
    lines.sort_by_key(|line| (distance(line), line.row.paragraph));
    let more = lines.len().saturating_sub(SHOWN);
    lines.truncate(SHOWN);
    lines.sort_by_key(|line| line.row.paragraph);
    Qualifiers { lines, candidates, more }
}

/// The words of a line, by sentence. A PDF breaks 유의한 차이는 / 없었다 over two lines.
fn find(rows: &[SourceRow], i: usize) -> Vec<Found> {
    let row = &rows[i];
    let line = row.row.text.trim_end();
    let goes_on = length(line) >= 25 && !re!(r"(?:[.!?。:：)”’]|[임음함됨])$").test(line);
    let next = rows
        .get(i + 1)
        .filter(|next| goes_on && next.page == row.page && next.line_index == row.line_index + 1);
    let next = next.map(|next| trim(next.row.text)).filter(|next| re!(r"^\p{L}").test(next));
    let text = &format!("{line} {}", next.unwrap_or_default());
    let mut start = 0;
    let ends = re!(r"(?<=[\p{L})”’\x22'])[.!?。]+[”’\x22')]?(?=\s|$)").match_all(text);
    let ends = ends.iter().map(|end| end.end()).chain([text.len()]);
    let sentence = |end: usize| {
        let range = start..end.max(start);
        start = range.end;
        range
    };
    let ranges: Vec<_> = ends.map(sentence).filter(|range| !trim(&text[range.clone()]).is_empty()).collect();
    let word = |range: std::ops::Range<usize>| {
        let sentence = &text[range.clone()];
        patterns().into_iter().rev().find_map(|(kind, word)| {
            let word = word.exec(sentence)?.range(1)?;
            // A word of the next line is found there.
            if range.start + word.start >= line.len() {
                return None;
            }
            let rest = format!("{} {}", &sentence[..word.start], &sentence[word.end..]);
            Some(Found { kind, word: printed(sentence, word), sentence: rest, start: range.start })
        })
    };
    ranges.into_iter().filter_map(word).collect()
}

/// The found letters up to the end of the printed word: 확정되지 않은.
fn printed(text: &str, found: std::ops::Range<usize>) -> String {
    let rest = re!(r"^\p{L}*").exec(&text[found.end..]).map_or(0, |rest| rest.end());
    text[found.start..found.end + rest].to_owned()
}

/// The words of a claim that tell its subject.
struct Subject {
    words: Vec<String>,
    /// Its numbers with their unit, and its years.
    numbers: Vec<String>,
    years: Vec<String>,
}

impl Subject {
    fn new(query: &str) -> Self {
        // The body that announces something is in every release of that body.
        let speaker = re!(r"(?<!\p{L})\p{L}{2,}[시군구도청부처원회](?=[은는이가]\s)").match_all(query);
        let speakers: Vec<&str> = speaker.iter().map(|name| name.all()).collect();
        let (mut words, mut numbers, mut years) = (vec![], vec![], vec![]);
        for term in terms(query) {
            let key = term.key;
            if re!(r"^(?:19|20)\d{2}$").test(&key) {
                years.push(key);
            } else if key.starts_with(|c: char| c.is_ascii_digit() || c == '-') {
                // 3 of 3일 is no figure of the claim.
                if length(&key) >= 3 || re!(r"[%천만억조]").test(&key) {
                    numbers.push(key);
                }
            } else if !speakers.contains(&key.as_str()) && !is_general(&key) {
                words.push(noun(key));
            }
        }
        Self { words, numbers, years }
    }

    /// How many words and figures of the claim a text has.
    fn shared(&self, text: &str) -> usize {
        let forms: Vec<String> = terms(text).into_iter().map(|term| term.key).collect();
        let words = self.words.iter().filter(|word| forms.iter().any(|form| holds(form, word))).count();
        words + self.numbers.iter().filter(|number| forms.contains(number)).count()
    }

    fn has_year(&self, text: &str) -> bool {
        self.years.iter().any(|year| text.contains(year.as_str()))
    }

    /// The candidates that are about the claim. The third one can share a single word.
    fn anchors(&self, rows: &[SourceRow], offered: &[usize]) -> Vec<usize> {
        let shared: Vec<usize> = offered.iter().map(|i| self.shared(rows[*i].row.text)).collect();
        let most = shared.iter().copied().max().unwrap_or(0);
        let is_near = |shared: usize| shared > 0 && shared * 3 >= most * 2;
        offered.iter().zip(shared).filter(|(_, shared)| is_near(*shared)).map(|(i, _)| *i).collect()
    }

    /// Whether a found word belongs to the claim.
    fn ties(&self, rows: &[SourceRow], i: usize, found: &Found, near: &[usize]) -> bool {
        let mut shared = self.shared(&found.sentence);
        // 이 수치, 위 금액
        let points =
            re!(r"(?<!\p{L})(?:이|위|해당|동)\s?(?:금액|수치|예산|비율|결과|차이|증가|감소|통계|효과)")
                .test(&found.sentence);
        shared += usize::from(points);
        let after =
            |lines: usize| near.iter().any(|at| *at < i && i - at <= lines && rows[*at].page == rows[i].page);
        let next = near.iter().any(|at| follows(rows, *at, i, found.start));
        let whole = re!(r"(?:(?<!\p{L})(?:본|이|위)|\d[년월분기]+)\s?(?:자료|통계|보고서|수치|집계)")
            .test(&found.sentence);
        match found.kind {
            Kind::Turn => next || shared >= 2 || (shared >= 1 && after(5)),
            // These words are rare, and they speak of a result that was just told.
            Kind::Limit => next || after(4) || shared >= 2 || (shared >= 1 && after(8)),
            Kind::Figure => next || whole || shared >= 1 || self.has_year(&found.sentence) || after(2),
        }
    }
}

/// Whether the sentence at `start` in line `i` comes right after the one of a candidate.
fn follows(rows: &[SourceRow], at: usize, i: usize, start: usize) -> bool {
    if at >= i || i - at > 3 || rows[at].page != rows[i].page {
        return false;
    }
    let ends = |text: &str| re!(r"[\p{L})][.!?。][”’\x22')]?\s*$").test(text);
    let before = &rows[i].row.text[..start];
    // A sentence of a PDF runs over lines. Every line of a pasted text is a paragraph.
    let mut between =
        rows[at..i].iter().map(|row| row.row.text).chain([before]).filter(|text| !trim(text).is_empty());
    let first_end = between.position(ends);
    first_end.is_none() && i - at == 1 || first_end.is_some() && between.next().is_none()
}

/// Whether a word of the text is the word of the claim, alone or in a compound such as 예산안.
fn holds(form: &str, word: &str) -> bool {
    form == word || form.starts_with(word) || (length(word) >= 3 && form.contains(word))
}

/// 도입 of 도입한다고. The line about it says 도입 시기는.
fn noun(word: String) -> String {
    let verb = re!(
        r"(?<=\p{L}{2})(?:하[였는고며면기]?|한다?|했다?|할|됐다?|되[었는고며면]?|된다?|될)(?:\p{L}{0,2})$"
    );
    verb.exec(&word).map(|end| word[..end.start()].to_owned()).unwrap_or(word)
}

/// Words of many claims that name no subject.
fn is_general(word: &str) -> bool {
    STOP.contains(word)
        || re!(r"^(?:올해|지난해|작년|내년|전년|전년대비|대비|이상|이하|최근|기준|가장|처음|모두|함께|통해|위해|늘[어었렸]\p{L}*|줄[어었였]\p{L}*|증가\p{L}*|감소\p{L}*|나타났\p{L}*|발표\p{L}*|조사됐?\p{L}*|오[른를]\p{L}*|올[랐해]\p{L}*|기록\p{L}*)$")
            .test(&nfkc(word))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finder::{Options, find};

    const CLAIM: &str = "새별시는 올해 청년 지원금 예산을 140억원으로 늘렸다고 3일 밝혔다.";
    const SOURCE: &str = "새별시 보도자료 2026년 12월 3일\n새별시는 2026년 청년 지원금 예산을 140억원으로 편성했다고 밝혔다.\n2025년 예산은 120억원이었다.\n지원 대상은 만 19세부터 34세까지다.\n다만 140억원에는 아직 확정되지 않은 도비 20억원이 포함돼 있다.";

    /// The lines shown with their word, and the candidates that hold one.
    fn read(document: &str, query: &str) -> (Vec<(usize, String)>, Vec<usize>) {
        let offered: Vec<_> =
            find(document, query, Options::default()).iter().map(|hit| hit.row.paragraph).collect();
        let found = qualifying_lines(document, query, &offered);
        let lines = found.lines.into_iter().map(|line| (line.row.paragraph, line.word)).collect();
        (lines, found.candidates.iter().map(|line| line.row.paragraph).collect())
    }

    #[test]
    fn a_line_that_limits_the_figure_is_found() {
        assert_eq!(read(SOURCE, CLAIM), (vec![(5, "확정되지 않은".into())], vec![]));
        let study = "직업훈련 효과 분석 요약\n직업훈련을 받은 청년의 취업률은 받지 않은 청년보다 4%포인트 높았다.\n분석 대상은 2024년 훈련 참가자 1,820명이다.\n훈련 참가 뒤 6개월 취업률은 61%였다.\n임금은 두 집단이 비슷했다.\n다만 나이와 학력을 통제하면 차이는 1%포인트로 줄고 통계적으로 유의하지 않았다.\n따라서 이 차이를 훈련의 효과로 보기 어렵다.";
        let (lines, _) = read(study, "가람대 연구팀은 직업훈련이 청년 취업률을 4%포인트 높였다고 밝혔다.");
        assert_eq!(lines, [(6, "유의하지 않았다".into()), (7, "보기 어렵다".into())]);
    }

    #[test]
    fn a_word_about_something_else_is_left_out() {
        let press = SOURCE.lines().take(4).collect::<Vec<_>>().join("\n");
        for other in [
            "신청서는 우편으로 낸다. 다만 등기 우편만 받는다.",
            "행정정보 공개 담당은 기획과다.",
            "야간 창구는 공사로 잠정 중단했다.",
            "새별시는 축제를 10월에 연다. 그러나 비가 오면 미룬다.",
            "이것만은 분명하다만 접수는 끝났다.",
        ] {
            assert_eq!(read(&format!("{press}\n{other}"), CLAIM), (vec![], vec![]), "{other}");
        }
    }

    #[test]
    fn a_candidate_is_named_and_not_repeated() {
        let source = "초롱군 이용자 현황\n초롱군 쉼터 이용자는 2,300명이다. 다만 이용자 가운데 840명은 두 번 셌다.\n직원은 12명이다.";
        assert_eq!(read(source, "초롱군 쉼터 이용자는 2,300명이다."), (vec![], vec![2]));
    }

    #[test]
    fn a_phrase_broken_over_two_lines_is_read() {
        let source = "가로등을 설치한 골목에서 야간 범죄 신고는 설치 전보다 21% 줄었다.\n조도는 9럭스 높아졌다. 두 골목의 감소 폭을 견주면 통계적으로 유의한 차이는\n없었다. 주민 면담도 했다.";
        assert_eq!(
            read(source, "야간 범죄 신고가 21% 줄었다."),
            (vec![(2, "유의한 차이는 없었다".into())], vec![])
        );
    }

    #[test]
    fn the_list_is_short_and_keeps_the_order_of_the_text() {
        let more = "\n다만 청년 지원금 예산은 바뀔 수 있다.".repeat(5);
        let source = format!("{SOURCE}{more}");
        let found = qualifying_lines(&source, CLAIM, &[2, 1, 3]);
        assert_eq!(found.lines.iter().map(|line| line.row.paragraph).collect::<Vec<_>>(), [5, 6, 7]);
        assert_eq!(found.more, 3);
        // Places outside the text are no candidates.
        assert!(qualifying_lines("가\n나", CLAIM, &[0, 9]).lines.is_empty());
    }

    #[test]
    fn a_claim_that_says_so_itself_needs_no_reminder() {
        let source = "11월 수출은 610억 달러다.\n* 이 자료는 잠정치임";
        assert_eq!(read(source, "11월 수출은 610억 달러다.").0, [(2, "잠정치임".into())]);
        assert!(read(source, "11월 수출은 잠정 집계로 610억 달러다.").0.is_empty());
    }
}

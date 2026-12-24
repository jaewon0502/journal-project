//! Rates in the summaries of labour force releases.

use super::answer::{Answer, LabourPassage, Marked, Passage, Reader};
use crate::finder::{SourceRow, source_rows};
use crate::js::{Re, compact, unique};
use crate::re;

mod counts;
mod years;

pub(super) use counts::{annual_counts, is_from_accepted_pdf};
pub(super) use years::annual_rows;

const RATE_NAME: &str = "경제활동참가율|고용률|실업률";
const AGE_LABEL: &str = r"\d{1,2}~\d{1,2}세|\d{1,2}세(?:이상|이하)";

/// The population and rate at the start of a compacted text.
struct Subject<'t> {
    youth: bool,
    age: Option<&'t str>,
    metric: &'t str,
    rest: &'t str,
}

impl<'t> Subject<'t> {
    fn read(text: &'t str) -> Option<Self> {
        let found = Self::pattern().exec(text)?;
        Some(Self {
            youth: found.get(1).or(found.get(4)).is_some(),
            age: found.get(2).or(found.get(3)),
            metric: found.get(5)?,
            rest: found.rest(),
        })
    }

    fn pattern() -> &'static Re {
        re!(format!(r"^(?:(청년층?)(?:\(({AGE_LABEL})\))?|({AGE_LABEL})(청년층?)?)?({RATE_NAME})"))
    }
}

fn compact_labour(text: &str) -> String {
    compact(text).replace(['∼', '〜', '–'], "~")
}

/// Unknown text on either side of the metric may qualify the population.
fn has_unknown_terms(text: &str) -> bool {
    let known = re!(
        r#"퍼센트포인트|퍼센트|포인트|전년동월|전월|전년|대비|보다|얼마나|얼마|몇|올랐|오른|올라|오르지|않았|내렸|내린|떨어졌|상승|하락|증가|감소|변동|변했|같았|동일|그대로|기록|맞습니까|맞나요|맞나|맞는가|사실인가|주장|인가요|인가|였나요|였나|했나요|했나|했는가|했다|이다|입니다|습니다|나요|다는|라는|라고|으로|에서|[이가는은을를로과와의인한했나다]|\d+(?:\.\d+)?|[%p?.!'‘’“”"]"#,
        "giu"
    );
    !known.remove_all(text).is_empty()
}

fn period_key(period: &str) -> &str {
    if period.starts_with("한해") {
        "연간"
    } else {
        re!(r"^0(?=\d월)").exec(period).map_or(period, |zero| zero.rest())
    }
}

/// A question about one rate in one year or month.
struct Asked<'q> {
    year: &'q str,
    period: &'q str,
    subject: Subject<'q>,
    /// The earlier period it compares with.
    basis: Option<&'q str>,
    asks_change: bool,
}

impl<'q> Asked<'q> {
    /// `rest` is the question without its year and period.
    fn read(year: &'q str, period: &'q str, rest: &'q str) -> Option<Self> {
        let subject = Subject::read(rest)?;
        let bases = unique(re!(r"전년동월|전월|전년").match_all(subject.rest).iter().map(|m| m.all()));
        let change =
            re!(r"%p|포인트|올랐|오른|오르지|상승|하락|증가|감소|내렸|내린|떨어졌|변동|변했|동일|같았", "iu");
        (!has_unknown_terms(subject.rest) && bases.len() <= 1).then(|| Self {
            year,
            period: period_key(period),
            basis: bases.first().copied(),
            asks_change: change.test(subject.rest),
            subject,
        })
    }

    /// Whether a summary bullet is about the same population and rate.
    fn is_about(&self, bullet: &Subject, is_main: bool) -> bool {
        let Subject { youth, age, metric, .. } = self.subject;
        bullet.metric == metric
            && (age.is_none() || bullet.age == age)
            && (!youth || bullet.youth)
            && (age.is_some() || youth || (bullet.age.is_none() && !bullet.youth && is_main))
    }

    /// Whether the comparison that a bullet states answers the question.
    fn accepts(&self, basis: Option<&str>) -> bool {
        (self.basis.is_none() || basis == self.basis)
            && (!self.asks_change || basis.is_some())
            && !(self.period == "연간" && matches!(basis, Some("전년동월" | "전월")))
    }
}

pub(super) fn labour_summary<'t>(text: &'t str, question: &str, separate: bool) -> Option<Answer<'t>> {
    let query = compact_labour(question);
    let year = re!(r"((?:19|20)\d{2})년(?:도)?(?:에는|에|의)?").exec(&query)?;
    if !re!(RATE_NAME).test(&query) || !re!(r"고용\s*동향").test(text) {
        return None;
    }
    let period = re!(
        r"((?:19|20)\d{2})년(?:도)?(?:에는|에|의)?(연간|한해(?:동안)?|(?:0?[1-9]|1[0-2])월)(?:에는|에|의)?"
    )
    .exec(&query);
    let only_year = period.is_none() && Subject::pattern().test(&query.replacen(year.all(), "", 1));
    if period.is_none() && !only_year && !re!(r"연간|한해|연평균|\d월|분기|반기").test(&query) {
        return None;
    }
    let rest = period.as_ref().map(|period| query.replacen(period.all(), "", 1)).unwrap_or_default();
    let asked = period.as_ref().and_then(|period| Asked::read(period.get(1)?, period.get(2)?, &rest));
    let mut found = summary_bullets(text, asked.filter(|_| !separate).as_ref())?;
    let several = found.len() > 1;
    let passage = found.pop().flatten().filter(|_| !several);
    let gap = if period.is_none() && query.contains("연평균") {
        Some(
            "연평균의 산출 기준을 요약에서 확인할 수 없습니다. 원표에서 지표 정의와 평균 계산 방식을 확인하세요.",
        )
    } else if only_year && !re!(r"분기|반기|\d월").test(&query) {
        Some("연간 수치인지 특정 월 수치인지 질문에 적고 원표의 기간과 대조하세요.")
    } else if passage.is_some() {
        None
    } else if several {
        Some("같은 기간과 대상의 요약 문장이 여러 가지입니다. 원자료의 범위와 정정 여부를 대조하세요.")
    } else {
        Some(
            "질문의 기간·대상·지표에 맞는 고용동향 요약 문장을 특정하지 못했습니다. 원표의 머리글과 비교 기준을 확인하세요.",
        )
    };
    let mut answer = Answer::new(passage.into_iter().map(Passage::Labour).collect());
    answer.gap = gap.map(str::to_owned).into();
    answer.reader = Some(Reader::LabourScope(Marked));
    Some(answer)
}

/// The different bullets about the rate asked for. One whose comparison does
/// not answer the question is `None`. `None` for a text without a summary.
fn summary_bullets<'t>(text: &'t str, asked: Option<&Asked>) -> Option<Vec<Option<LabourPassage<'t>>>> {
    const PERCENTAGE: &str = r"\d+(?:\.\d+)?%";
    let labour_heading = re!(r"^((?:19|20)\d{2})년(연간|(?:0?[1-9]|1[0-2])월)고용동향(?:\(요약\))?$");
    let reported_rate = re!(
        format!(
            r"^(?:\(OECD비교기준\))?[은는이가]({PERCENTAGE})(?:(?:으로|로)?(전년동월|전월|전년)(?:대비|보다|과|와)(?:[+−-]?{PERCENTAGE}(?:p|포인트)(?:상승|하락|증가|감소)|동일|같음|변동없음))?(?:이다|였다|입니다)?[.]?$"
        ),
        "iu"
    );
    let mut has_summary = false;
    let mut heading: Option<SourceRow> = None;
    let mut seen = vec![];
    let mut found = vec![];
    for source in source_rows(text) {
        let line = compact_labour(source.row.text);
        if let Some(scope) = labour_heading.exec(&line) {
            has_summary = true;
            let is_asked = asked.is_some_and(|asked| {
                scope.get(1) == Some(asked.year) && scope.get(2).map(period_key) == Some(asked.period)
            });
            heading = is_asked.then_some(source);
            continue;
        }
        // Headings scope only the consecutive summary bullets beneath them. A PDF
        // page break, prose, or a new heading ends the block, even on the same page.
        // A bullet can itself introduce a narrower section (e.g. a region).
        let bullet = line.strip_prefix(['□', '○', '●', '▪', '•']).and_then(Subject::read);
        let above = heading.take().filter(|heading| heading.page == source.page);
        let (Some(above), Some(asked), Some(bullet)) = (above, asked, bullet) else {
            continue;
        };
        heading = Some(above);
        if !asked.is_about(&bullet, line.starts_with('□')) || seen.contains(&line) {
            continue;
        }
        let Some(rate) = reported_rate.exec(bullet.rest) else {
            continue;
        };
        found.push(asked.accepts(rate.get(2)).then(|| LabourPassage {
            row: source.row,
            matched: vec![bullet.metric.to_owned()],
            context: vec![above.row],
            labour_scope: Marked,
        }));
        seen.push(line);
    }
    has_summary.then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::Gap;

    const SUMMARY: &str = "2024년 12월 고용동향(요약)\n□ 고용률은 61.4%로 전년동월대비 0.3%p 하락\n○ 청년층(15∼29세) 고용률은 44.7%로 전년동월대비 0.8%p 하락\n□ 실업률은 3.8%로 전년동월대비 0.5%p 상승";

    fn paragraph(text: &str, question: &str) -> Option<usize> {
        let answer = labour_summary(text, question, false)?;
        match answer.passages.as_slice() {
            [Passage::Labour(row)] => {
                assert_eq!((answer.gap, row.context[0].paragraph), (Gap::None, 1));
                Some(row.row.paragraph)
            }
            _ => answer.gap.message().map(|_| 0),
        }
    }

    #[test]
    fn a_bullet_answers_for_its_population_rate_and_month() {
        assert_eq!(paragraph(SUMMARY, "2024년 12월 고용률은 61.4%다"), Some(2));
        assert_eq!(paragraph(SUMMARY, "2024년 12월 청년층 고용률은 몇 %인가?"), Some(3));
        assert_eq!(paragraph(SUMMARY, "2024년 12월 실업률은 전년동월대비 0.5%p 상승했다"), Some(4));
        for other in [
            "2024년 11월 고용률",
            "2024년 12월 여성 고용률",
            "2024년 12월 고용률은 전월보다 올랐다",
            "2024년 고용률",
        ] {
            assert_eq!(paragraph(SUMMARY, other), Some(0), "{other}");
        }
        assert_eq!(paragraph(SUMMARY, "2024년 12월 취업자는 몇 명인가?"), None);
    }

    #[test]
    fn a_page_break_ends_the_summary() {
        let broken = SUMMARY.replacen("□ 고용률", "\u{c}□ 고용률", 1);
        assert_eq!(paragraph(&broken, "2024년 12월 고용률은 61.4%다"), Some(0));
    }
}

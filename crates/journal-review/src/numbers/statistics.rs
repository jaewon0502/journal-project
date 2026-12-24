//! Finds the figures of a study that measure no amount: the ends of a confidence interval,
//! p-values and ratios of risks. A pair of them fits many a figure by chance.

use super::parse::{Figure, lines, read, within};
use super::source::{Place, ruled_cells};
use journal_source::js::{Caps, Re, after, before};
use journal_source::re;
use std::ops::Range;
use std::sync::LazyLock;

/// What a figure of a study says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Statistic {
    /// An ordinary figure.
    #[default]
    No,
    /// The level or an end of a confidence interval, or a p-value: no base for arithmetic.
    Uncertainty,
    /// 위험비 0.80, hazard ratio 0.80: only 1 - 0.80 means something.
    Ratio,
}

const NUMBER: &str = r"[-+]?(?:\d+(?:[.,]\d+)*|\.\d+)";
/// With \d+ a long row of digits takes quadratic time.
const LEVEL: &str = r"\d{1,2}(?:\.\d{1,2})?\s?%\s?";
/// HR is also a department, so its value stands right behind it.
const SHORT: &str = r"(?<![A-Za-z])a?(?:HR|RR|OR)(?![A-Za-z])";
const RATIO: &str = r"(?:위험비(?!용)|상대\s?위험[도비]?|비교\s?위험도|발생률비|오즈비|교차비|승산비|(?:[Hh]azard|[Rr]isk|[Rr]ate|[Oo]dds)\s[Rr]atio|[Rr]elative\s[Rr]isk)";
/// The name of an interval: 95% 신뢰구간(CI). Without 95% a CI can be the logo of a firm.
static INTERVAL: LazyLock<String> = LazyLock::new(|| {
    format!(
        r"(?:{LEVEL})?(?:신뢰\s?구간|[Cc](?:onfidence|redible)\s(?:[Ii]nterval|[Ll]imit)s?|(?<=%\s?)C\.?I\.?(?![A-Za-z]))(?:\s?[(\[]\s?(?:{LEVEL})?(?:C\.?I\.?)?\s?[)\]])?"
    )
});
/// The two ends of an interval, which can have a unit: 11%~16%, 12.3-18.9개월, 0.72에서 0.90 사이.
/// 45%에서 40%로 is a change.
static ENDS: LazyLock<String> = LazyLock::new(|| {
    const UNIT: &str = r"\s?[^\d\s,;~()\[\]-]{0,6}\s?";
    format!(
        r"{NUMBER}(?:{UNIT}(?:to|through|and|부터|[-~/]|,(?:\s?상한(?:[은이]|값은)?)?)\s?{NUMBER}|{UNIT}에서\s?{NUMBER}(?=[^\d\n]{{0,8}}(?:사이|까지|[)\]])))"
    )
});

/// Mark the figures that a study writes as an interval, a p-value or a ratio of risks. The text
/// is folded, so ~ also stands for a long dash.
pub(super) fn mark(text: &str, figures: &mut [Figure], places: &mut [Place]) {
    let ratio = re!(format!(
        r"(?:{RATIO}{LABEL}[^\d\n.;]{{0,60}}?|{SHORT}{LABEL}[\s:=,]{{0,3}})(?=(\d*\.\d+)(?!\d|\s?[%억만천조배명건원점]))",
        LABEL = format!(r"(?:\s?[(\[]\s?{}\s?[)\]])?", *INTERVAL)
    ));
    // Only marks and small words lead to the ends. 95% 신뢰구간에서 환자는 120명에서 90명으로 is about patients.
    let interval = re!(format!(
        r"{}(?:[\s:=,]{{0,3}}(?:(?:[은는이가]|[a-z]{{2,8}}(?:\s[a-z]{{2,8}})?)\s)?[(\[]?\s?(?:하한(?:[은이]|값은)?[\s:]{{0,2}})?{})?",
        *INTERVAL, *ENDS
    ));
    let p_value = re!(
        r"(?:(?<![A-Za-z%])[Pp](?:(?:\sfor\s[a-z]+)?\s?[=<>≤≥]|[\s-]?(?:values?|값[은이]?)[\s:(=<>≤≥]{0,4})|유의\s?확률[은이]?[\s:(=<>≤≥]{0,4})\s?(?:0?\.\d+|[01](?:\.0+)?(?![\d.,%가-힣]))"
    );
    // 위험비 0.80 (0.72-0.90): nothing in the brackets says what they hold.
    let in_brackets = re!(format!(r"(?<=\d\s?)[(\[]\s?{}[^\d\n()\[\]]{{0,6}}[)\]]", *ENDS));
    // HR 4.0, IT 5.0 are the marks of two departments.
    let study = re!(format!("{RATIO}|{}", *INTERVAL)).test(text) || p_value.test(text);
    let is_ratio = |value: &Range<usize>| {
        study || re!(format!(r"^\s?[(\[]\s?{}", *ENDS)).test(after(text, value.end, 40))
    };
    let ratios = ratio.match_all(text).into_iter().filter_map(|found| found.range(1)).filter(is_ratio);
    let mut marked: Vec<_> = ratios.map(|value| (value, Statistic::Ratio)).collect();
    let uncertain = |pattern: &Re| -> Vec<_> {
        let found = pattern.match_all(text);
        found.iter().map(|found| (found.start()..found.end(), Statistic::Uncertainty)).collect()
    };
    marked.extend(uncertain(interval));
    marked.extend(in_columns(text));
    if !marked.is_empty() {
        marked.extend(uncertain(in_brackets));
    }
    marked.extend(uncertain(p_value));
    for (range, statistic) in marked {
        for at in within(figures, &range) {
            places[at].statistic = statistic;
            // The line can have given the number a unit, as in 0.80, 95% CI. A ratio has none.
            let number = &text[range.clone()];
            let number = if number.starts_with('.') { format!("0{number}") } else { number.to_owned() };
            if statistic == Statistic::Ratio
                && let Some(printed) = read(&number).pop()
            {
                figures[at].readings = printed.readings;
            }
        }
    }
}

/// Whether a sentence writes a figure as an end of a range or speaks of an interval: 최대 25.0점,
/// 21.8~25.0점, 신뢰구간의 상한은 25.0점. 평균은 25.0점이다 tells of a result.
pub(super) fn tells_of_an_interval(sentence: &str, figure: &Range<usize>) -> bool {
    let named = re!(format!(
        r"{}|신뢰\s?수준|(?:오차|추정|예측)\s?(?:구간|범위)|(?<![가-힣])(?:하한|상한)(?=[은이]\s|값|\s?\d)|유의\s?(?:확률|수준)|(?<![A-Za-z])[Pp]\s?(?:값|[=<>≤≥])",
        *INTERVAL
    ));
    let limit = re!(r"(?:최소|최대|적게는|많게는|적으면|많으면)\s(?:약\s?)?$");
    // A text without an end can be long, and each of its figures asks.
    let around = |units: usize| {
        let start = figure.start - before(sentence, figure.start, units).len();
        (start, &sentence[start..figure.end + after(sentence, figure.end, units).len()])
    };
    let (start, near) = around(30);
    // The comma of 4,310 parts no range.
    let is_end = |ends: &Caps| {
        (start + ends.start()..start + ends.end()).contains(&figure.start)
            && !re!(r"^[\d.]+,[\d.,]+$").test(ends.all())
    };
    limit.test(before(sentence, figure.start, 12))
        || re!(*ENDS).match_all(near).iter().any(is_end)
        || named.test(around(200).1)
}

/// The figures of a table by the names in its header, 위험비 | 95% 신뢰구간, or in the first cell of
/// their row.
fn in_columns(text: &str) -> Vec<(Range<usize>, Statistic)> {
    let any = re!(format!(r"{RATIO}|{}|하한|[Ll]ower", *INTERVAL));
    // 0.80 (0.72-0.90)
    let ratio = re!(r"^[^\p{L}\d.]{0,3}(\d*\.\d+)(?!\s?[\d%\p{L}~-])");
    let uncertain = re!(format!(r"^[\s<>≤≥=(\[]{{0,3}}(?:{}|{NUMBER})[^\d\n]{{0,4}}$", *ENDS));
    let end = re!(r"^\s*(?:하한|상한|[Ll]ower|[Uu]pper)(?:[값치]|\s(?:[Ll]imit|[Bb]ound))?\s*$");
    let (mut found, mut header): (Vec<_>, Vec<Statistic>) = (vec![], vec![]);
    let is_named = |names: &[Statistic]| names.iter().any(|name| *name != Statistic::No);
    let rows = if any.test(text) { rows(text) } else { vec![] };
    for Row { cells, alone, names } in rows {
        let mut own: Vec<_> = cells.iter().map(|cell| named(&text[cell.clone()])).collect();
        if names {
            // 하한 | 상한 can stand in a second line, below 95% 신뢰구간.
            let known = is_named(&own) || is_named(&header);
            for (at, name) in own.iter_mut().enumerate() {
                let cell = &text[cells[at].clone()];
                match header.get(at) {
                    _ if known && end.test(cell) => *name = Statistic::Uncertainty,
                    Some(above) if cell.trim().is_empty() => *name = *above,
                    _ => {}
                }
            }
            // A word alone names the next row.
            if !alone || is_named(&own) || own.len() >= header.len() {
                header = own;
            }
            continue;
        }
        let ruled = cells.first().is_some_and(|cell| text[cell.end..].starts_with(['|', '\t']));
        let (above, below) = (header.len(), cells.len());
        let columns = match own.first() {
            Some(name) if ruled && *name != Statistic::No => vec![*name; below],
            // The name of the row stands behind the header: 위험비 ⏎ 신뢰구간 ⏎ 사망 ⏎ 0.80 ⏎ 0.72-0.90.
            _ if alone && above > below => header[above - 1 - below..].to_vec(),
            _ => header.clone(),
        };
        for (cell, name) in cells[below.saturating_sub(columns.len())..].iter().zip(columns) {
            let words = &text[cell.clone()];
            if name == Statistic::Ratio
                && let Some(value) = ratio.exec(words).and_then(|found| found.range(1))
            {
                let (from, to) = (cell.start + value.start, cell.start + value.end);
                found.extend([(from..to, name), (to..cell.end, Statistic::Uncertainty)]);
            } else if name == Statistic::Uncertainty && uncertain.test(words) {
                found.push((cell.clone(), name));
            }
        }
    }
    found
}

/// What the name of a row or a column says about its figures.
fn named(cell: &str) -> Statistic {
    const MARKS: &str = r"[^\p{L}\d]*";
    let ratio = re!(format!(r"(?:{RATIO}|{SHORT}){MARKS}(?:[(\[].*)?$"));
    let uncertain = re!(format!(
        r"{}{MARKS}$|^{MARKS}(?:C\.?I\.?|[Pp](?:[\s-]?(?:value|값))?|유의\s?확률){MARKS}$",
        *INTERVAL
    ));
    if ratio.test(cell) {
        Statistic::Ratio
    } else if uncertain.test(cell) {
        Statistic::Uncertainty
    } else {
        Statistic::No
    }
}

/// A line of a table. Cells that each stand on a line of their own, as in a table copied from a PDF,
/// make one row too.
struct Row {
    cells: Vec<Range<usize>>,
    alone: bool,
    /// It holds names and no figures.
    names: bool,
}

fn rows(text: &str) -> Vec<Row> {
    let mut rows: Vec<Row> = vec![];
    for line in lines(text) {
        let words = &text[line.clone()];
        // An empty line ends a table, and a long one is prose.
        if words.trim().is_empty() || words.len() > 400 {
            rows.push(Row { cells: vec![], alone: false, names: true });
            continue;
        }
        let names = !re!(r"\d").test(&re!(*INTERVAL).remove_all(words));
        let cells = cells(text, &line);
        let ruled = words.contains(['|', '\t']);
        // 심혈관 사망 without a statistic beside it is one name.
        let named = |cell: &Range<usize>| named(&text[cell.clone()]) != Statistic::No;
        let alone = !ruled && (cells.len() == 1 || names && !cells.iter().any(named));
        match rows.last_mut() {
            Some(last) if alone && last.alone && last.names == names => last.cells.push(line),
            _ => rows.push(Row { cells: if alone { vec![line] } else { cells }, alone, names }),
        }
    }
    rows
}

fn cells(text: &str, line: &Range<usize>) -> Vec<Range<usize>> {
    let words = &text[line.clone()];
    if words.contains(['|', '\t']) {
        return ruled_cells(text, line.clone());
    }
    // 사망,0.80,0.72-0.90, but not 1,200 or (0.72, 0.90)
    let commas = re!(r",(?!\d{3}(?!\d))(?![^(\[]*[)\]])").match_all(words);
    if commas.len() > 1 {
        let starts = [0].into_iter().chain(commas.iter().map(|comma| comma.end()));
        let ends = commas.iter().map(|comma| comma.start()).chain([words.len()]);
        return starts.zip(ends).map(|(start, end)| line.start + start..line.start + end).collect();
    }
    let word = re!(format!(
        r"{}|{RATIO}(?:\s?\([^()]*\))?|{NUMBER}\s(?:to|[-~])\s{NUMBER}|[Pp]\s(?:value|값)|[^\s(]+(?:\s?\([^()]*\))?",
        *INTERVAL
    ));
    word.match_all(words).iter().map(|word| line.start + word.start()..line.start + word.end()).collect()
}

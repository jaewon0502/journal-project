//! The opening of a sentence that wraps after a headcount.

use super::table::Line;
use crate::js::trim;
use crate::re;
use crate::source::Row;

// Some annual reports wrap one prose bullet directly after a headcount. The
// indented percentage finishes that count; a rate follows in the same sentence.
pub(super) fn wrapped_rate_opening<'t>(query: &str, row: &Line<'t>, prev: &Line<'t>) -> Option<Row<'t>> {
    if row.table.is_some()
        || prev.table.is_some()
        || row.page != prev.page
        || row.line_index != prev.line_index + 1
        || re!(r"[\f\t|]").test(prev.row.text)
        || re!(r"[\f\t|]").test(row.row.text)
    {
        return None;
    }
    let open =
        re!(r"^( *)□\s+((?:19|20)\d{2})년\s+(\d{1,3})\s*세\s*(이상|이하)\s*(.+)$").exec(prev.row.text)?;
    let headcount = re!(
        r"^(?:취업자|실업자|경제활동인구|인구)[는가]\s+\d[\d,만천백 ]*명(?:으로|로)\s+전년\s*대비\s+\d[\d,만천백 ]*명\s*$"
    );
    let next = re!(r"^( +)\([+−-]?\d+(?:\.\d+)?%\)\s*(?:증가|감소)(?:하였|했)(?:고|으며),\s*(.+)$")
        .exec(row.row.text)?;
    if !headcount.test(open.get(5)?) || next.get(1)?.len() <= open.get(1)?.len() {
        return None;
    }
    let rate = re!(
        r"^(고용률|실업률|경제활동참가율)[은는]\s*\d+(?:\.\d+)?%로\s+전년\s*대비\s+[+−-]?\d+(?:\.\d+)?%p\s+(?:상승|하락)(?:하였음|했음|하였다|했다)?[.]?\s*$",
        "iu"
    )
    .exec(next.get(2)?)?;

    let claim = re!(
        r"^(?:((?:19|20)\d{2})\s*년\s*(?:연간\s*)?)?(\d{1,3})\s*세\s*(이상|이하)\s*(?:인구(?:의)?\s*)?(고용률|실업률|경제활동참가율)[은는이가]?\s*(.*)$"
    )
    .exec(trim(query))?;
    if claim.get(1).is_some_and(|year| Some(year) != open.get(2))
        || claim.get(2) != open.get(3)
        || claim.get(3) != open.get(4)
        || claim.get(4) != rate.get(1)
    {
        return None;
    }
    // Extra populations or periods after the metric can also narrow a claim.
    let comparison = re!(
        r"^(?:로|퍼센트|포인트|퍼센트포인트|p|전년(?:보다|대비)?|지난해(?:보다|대비)?|대비|얼마(?:나|인가|였나)?|인가|(?:올랐|내렸|늘었|줄었|떨어졌|상승했|하락했|증가했|감소했|였|이었|입니|이)(?:다|나|습니다|습니까))$",
        "iu"
    );
    if re!(r"\p{L}+").match_all(claim.get(5)?).iter().any(|word| !comparison.test(word.all())) {
        return None;
    }
    Some(prev.row)
}

#[cfg(test)]
mod tests {
    use crate::finder::{Options, find};

    #[test]
    fn a_wrapped_rate_shows_the_line_that_names_its_group() {
        let document = "  □ 2024년 15세이상 취업자는 2,857만 6천명으로 전년대비 15만 9천명\n          (0.6%) 증가하였고, 고용률은 62.7%로 전년대비 0.1%p 상승하였음";
        let options = Options { include_context: true, ..Options::default() };
        let opening = |query| {
            let hits = find(document, query, options);
            hits.iter().find(|hit| hit.row.paragraph == 2)?.wrapped_opening.map(|row| row.paragraph)
        };
        assert_eq!(opening("2024년 15세 이상 고용률은 62.7%로 올랐다"), Some(1));
        assert_eq!(opening("2023년 15세 이상 고용률은 62.7%로 올랐다"), None);
        assert_eq!(opening("2024년 15세 이상 여성 고용률은 62.7%로 올랐다"), None);
        assert_eq!(opening("2024년 15세 이상 고용률은 서울에서 62.7%로 올랐다"), None);
    }
}

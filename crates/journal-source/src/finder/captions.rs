//! Table numbers that a document prints over different titles.

use super::table::contents_entry;
use crate::js::{is_space, nfkc, trim, unique};
use crate::re;
use crate::source::lines;
use serde::Serialize;

/// The same table number printed over different titles.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TableAmbiguity {
    pub number: String,
    pub headings: Vec<TableHeading>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TableHeading {
    pub title: String,
    pub paragraph: usize,
    pub kind: HeadingKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HeadingKind {
    /// `[표 12] ...`
    Caption,
    /// `12. ...` in a statistics section
    Statistics,
}

/// The tables a query names by number whose number is not unique.
pub fn table_ambiguities(document: &str, query: &str) -> Vec<TableAmbiguity> {
    let reference = re!(
        r"(?<![\p{L}\d])(?:통계)?표\s*(\d+)(?!\d|[.\-]\d|\s*(?:개|건|장|명)(?=$|[\s.,의이가를도씩는에]))"
    );
    let query = nfkc(query);
    let numbers = unique(reference.match_all(&query).iter().filter_map(|found| found.get(1)));
    if numbers.is_empty() {
        return vec![];
    }
    let printed = table_headings(document);
    let ambiguity = |number: &str| {
        let mut titles = vec![];
        let mut headings: Vec<_> =
            printed.iter().filter(|(printed, _)| printed == number).map(|(_, heading)| heading).collect();
        headings.retain(|heading| {
            let title = heading.title.replace(is_space, "").to_lowercase();
            let is_new = !titles.contains(&title);
            titles.push(title);
            is_new
        });
        (headings.len() > 1).then(|| TableAmbiguity {
            number: number.to_owned(),
            headings: headings.into_iter().cloned().collect(),
        })
    };
    numbers.into_iter().filter_map(ambiguity).collect()
}

/// The table numbers of a document with their titles.
fn table_headings(document: &str) -> Vec<(String, TableHeading)> {
    let paragraphs: Vec<String> =
        lines(document).into_iter().map(|line| trim(&nfkc(line)).to_owned()).collect();
    let paragraphs: Vec<&str> =
        paragraphs.iter().map(String::as_str).filter(|line| !line.is_empty()).collect();
    let mut statistics = false;
    let mut headings = vec![];
    for (i, line) in paragraphs.iter().enumerate() {
        if re!(r"^(?:[□◇]\s*)?통\s*계\s*표$").test(line) {
            statistics = true;
            continue;
        }
        if re!(r"^(?:[□◇]\s*)?부\s*록(?:\s|$)").test(line) {
            statistics = false;
        }
        // Contents rows and their page leaders are not physical table headings.
        if contents_entry().test(line) {
            continue;
        }
        let caption = re!(r"^(?:\[표\s*(\d+)\]|<표\s*(\d+)>)\s+(.+)$").exec(line);
        let (number, title, kind) = if let Some(caption) = &caption {
            (caption.get(1).or(caption.get(2)), caption.get(3), HeadingKind::Caption)
        } else if statistics
            && let Some(item) = re!(r"^(\d+)\.\s+(.+)$").exec(line)
            && precedes_table(&paragraphs[i + 1..])
        {
            (item.get(1), item.get(2), HeadingKind::Statistics)
        } else {
            continue;
        };
        let (Some(number), Some(title)) = (number, title.map(trim)) else {
            continue;
        };
        if re!(r"[\p{L}]").test(title) && !re!(r"^[·.…]{2}|[.!?。]$").test(title) {
            headings
                .push((number.to_owned(), TableHeading { title: title.to_owned(), paragraph: i + 1, kind }));
        }
    }
    headings
}

// A bare "12." is a table locator only within a statistics section and
// next to units or a row of numeric data. Another numbered item ends the lookahead.
fn precedes_table(paragraphs: &[&str]) -> bool {
    let is_table = |line: &&&str| {
        re!(r"^\(?\s*단\s*위\s*[:：]|(?:^|\s)[+-]?\d[\d,.]*\s+[+-]?\d[\d,.]*(?=\s|$)").test(line)
    };
    let is_item = |line: &&&str| re!(r"^(?:\d+\.\s|\[표|<표|부\s*록)").test(line);
    paragraphs.iter().take(5).take_while(|line| !is_item(line)).any(|line| is_table(&line))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_number_over_two_titles_is_ambiguous() {
        let document = "차례\n[표 3] 이용자 수 ···· 7\n[표 3] 이용자 수\n[표 3]  이용자수\n통 계 표\n3. 시설 수\n(단위: 개)\n4. 요금\n끝.";
        let found = table_ambiguities(document, "표 3과 표 4의 수치");
        assert_eq!(found.len(), 1);
        let headings: Vec<_> =
            found[0].headings.iter().map(|h| (h.title.as_str(), h.paragraph, h.kind)).collect();
        assert_eq!(
            headings,
            [("이용자 수", 3, HeadingKind::Caption), ("시설 수", 6, HeadingKind::Statistics)]
        );
        assert!(table_ambiguities(document, "표 3개").is_empty());
        assert!(table_ambiguities(document, "표 3-1").is_empty());
    }
}

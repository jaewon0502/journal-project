//! Lines that probably join the two columns of a page. No JavaScript original has this reader.

use super::table::{SourceRow, source_rows};
use crate::js::trim;
use crate::re;

/// The fewest lines with a gap at the same place, and the narrowest column of text, in letters.
const LINES: usize = 6;
const WIDTH: usize = 14;

/// The two sides of a gap and where the second one starts.
struct Split<'t> {
    start: usize,
    left: &'t str,
    right: &'t str,
}

/// The paragraphs of the lines that join two columns of running text.
pub fn joined_columns(document: &str) -> Vec<usize> {
    let rows = source_rows(document);
    let pages = rows.chunk_by(|a, b| a.page == b.page);
    // Poppler counts a Hangul letter as one place. The reader of journal-pdf counts it as two.
    pages
        .flat_map(|page| [1, 2].into_iter().find_map(|wide| on_page(page, wide)).unwrap_or_default())
        .collect()
}

fn on_page(page: &[SourceRow], wide: usize) -> Option<Vec<usize>> {
    let splits: Vec<_> = page.iter().map(|row| splits(row.row.text, wide)).collect();
    let near = |start: usize, at: usize| start.abs_diff(at) <= 1;
    let at = |place: usize| {
        let split = move |splits: &'_ Vec<Split>| splits.iter().position(|split| near(split.start, place));
        splits.iter().map(split).collect::<Vec<_>>()
    };
    let mut places: Vec<usize> = splits.iter().flatten().map(|split| split.start).collect();
    places.sort_unstable();
    places.dedup();
    let place = places.into_iter().rev().max_by_key(|place| at(*place).iter().flatten().count())?;
    let found = at(place);
    let (first, last) = (found.iter().position(Option::is_some)?, found.iter().rposition(Option::is_some)?);
    let halves: Vec<&Split> = splits.iter().zip(&found).filter_map(|(row, i)| row.get((*i)?)).collect();
    // A line over the full width, such as a row of a table with other columns.
    let crosses = |i: &usize| {
        let text = page[*i].row.text;
        let before = width(&text[..text.len() - text.trim_start().len()], wide);
        found[*i].is_none() && before + 1 < place && width(text.trim_end(), wide) > place + 1
    };
    let crossing = (first..=last).filter(crosses).count();
    let is_text =
        |side: fn(&Split) -> String| is_column(&halves.iter().map(|split| side(split)).collect::<Vec<_>>());
    (halves.len() >= LINES
        && crossing * 4 <= halves.len()
        && is_text(|split| split.left.to_owned())
        && is_text(|split| split.right.to_owned()))
    .then(|| page.iter().zip(&found).filter(|(_, i)| i.is_some()).map(|(row, _)| row.row.paragraph).collect())
}

/// Every gap of a line with text on both sides.
fn splits(text: &str, wide: usize) -> Vec<Split<'_>> {
    // No line of a page is this long. A pasted text can hold one.
    if text.len() > 2000 || re!(r"[\t|]").test(text) {
        return vec![];
    }
    let gaps = re!(r"(?<=\S) {2,}(?=\S)").match_all(text);
    let split = |gap: &crate::js::Caps<'_>| Split {
        start: width(&text[..gap.end()], wide),
        left: trim(&text[..gap.start()]),
        right: trim(&text[gap.end()..]),
    };
    gaps.iter().map(split).collect()
}

fn width(text: &str, wide: usize) -> usize {
    text.chars().map(|letter| if letter >= '\u{1100}' { wide } else { 1 }).sum()
}

/// Whether the lines are running text: they are long, they fill their column, they have no
/// columns of their own and sentences end in them. The cells of a table fail one of these.
fn is_column(lines: &[String]) -> bool {
    let widths: Vec<usize> = lines.iter().map(|line| line.chars().count()).collect();
    let mut sorted = widths.clone();
    sorted.sort_unstable();
    let usual = sorted[sorted.len() / 2];
    let most = |count: usize| count * 4 >= lines.len() * 3;
    let count = |test: &dyn Fn(&str) -> bool| lines.iter().filter(|line| test(line)).count();
    usual >= WIDTH
        && most(widths.iter().filter(|width| **width * 4 >= usual * 3).count())
        && most(count(&|line| !re!(r"\S {3,}\S").test(line)))
        && most(count(&|line| re!(r"\p{L}{2,}").match_all(line).len() > 1))
        && most(count(&|line| !re!(r"[.!?。]$").test(line)))
        && count(&|line| re!(r"\p{L}[.!?。](?:\s|$)").test(line)) > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: [&str; 7] = [
        "새별군의회는 11월 14일 본회의를 열어 농어촌",
        "버스 지원 조례안을 처리했다. 재적의원 9명",
        "가운데 8명이 출석했고 6명이 찬성했다. 조례",
        "안은 버스 한 대에 연간 4천만원까지 운영비를",
        "지원하도록 했다. 의회 사무과는 내년 1월부터",
        "조례를 시행한다고 밝혔다. 군은 예산 12억원",
        "을 본예산에 반영했으며 노선은 21개로 늘린다",
    ];
    const RIGHT: [&str; 7] = [
        "푸른군의회는 같은 날 임시회를 열고 마을회관",
        "수리비 지원안을 심사했다. 재적의원 7명이 모두",
        "참석해 6명이 찬성했다. 지원안은 회관마다 최대",
        "2천만원을 지급하는 내용이다. 군은 올해 34곳을",
        "고쳤고 내년에는 41곳을 고칠 계획이다. 일부",
        "의원은 준공 20년이 넘은 회관부터 지원해야",
        "한다고 주장했다. 담당 부서는 신청 순서를 본다",
    ];

    /// Both columns with the second one at one place.
    fn beside(left: &[&str], right: &[&str], wide: usize) -> String {
        let place = left.iter().map(|text| width(text, wide)).max().unwrap() + 3;
        let line =
            |(left, right): (&&str, &&str)| format!("{left}{}{right}", " ".repeat(place - width(left, wide)));
        left.iter().zip(right).map(line).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn two_columns_of_text_are_found_page_by_page() {
        for wide in [1, 2] {
            let two = beside(&LEFT, &RIGHT, wide);
            let document = format!("군의회 소식\n{two}\n마지막 줄\n\u{c}\n{}", LEFT.join("\n"));
            assert_eq!(joined_columns(&document), [2, 3, 4, 5, 6, 7, 8], "{wide}");
        }
        // Too few lines to tell a layout from chance.
        assert!(joined_columns(&beside(&LEFT[..5], &RIGHT[..5], 1)).is_empty());
    }

    #[test]
    fn a_table_is_no_pair_of_columns() {
        let regions = ["서울", "부산", "대구", "인천", "광주", "대전", "울산", "세종"];
        let numbers: Vec<_> =
            (0..8).map(|i| format!("{},{}04     {}.{}     1,0{i}3", i + 1, i, i * 3, i)).collect();
        let numbers: Vec<&str> = numbers.iter().map(String::as_str).collect();
        assert!(joined_columns(&beside(&regions, &numbers, 1)).is_empty());
        // Long names beside numbers, and names beside sentences.
        let names: Vec<_> = regions.iter().map(|name| format!("{name} 지역의 청년 지원 사업 예산")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        assert!(joined_columns(&beside(&names, &numbers, 1)).is_empty());
        assert!(joined_columns(&beside(&names, &RIGHT, 1)).is_empty());
        let cells = [
            "지원 대상은 만 19세부터 34세까지다.",
            "신청은 주민센터에서 연중 받는다.",
            "예산은 구청과 시청이 절반씩 낸다.",
        ];
        assert!(joined_columns(&beside(&names[..6], &cells.repeat(2), 1)).is_empty());
        assert!(joined_columns(&format!("{}\n\n", LEFT.join("  \n"))).is_empty());
        assert!(joined_columns("").is_empty());
        assert!(joined_columns(&"가나  다라  ".repeat(100_000)).is_empty());
    }

    #[test]
    fn a_table_with_two_groups_of_columns_stays_unmarked() {
        let row = |i: usize| {
            format!(
                "가람동 주민센터 신축 공사  1,{i}20   3{i}.5   나래동 주민센터 신축 공사  2,{i}10   4{i}.1"
            )
        };
        assert!(joined_columns(&(0..9).map(row).collect::<Vec<_>>().join("\n")).is_empty());
    }
}

//! Reserve fund tables: spending by purpose, and the yearly execution table.

use super::*;
use std::borrow::Cow;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReserveRow {
    pub row_label: String,
    pub caption: String,
    pub reserve_group: bool,
}

/// An expenditure row of a reserve fund breakdown by use.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReserveUse {
    pub row_label: String,
    pub caption: String,
    pub purpose: String,
    /// False when the row is the annual total instead of the requested use.
    pub matched_purpose: bool,
    pub spent: String,
    pub decided: String,
    pub unit: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub example_uses: Option<Vec<ExampleUse>>,
    /// The part of a longer sentence that was compared.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clause: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExampleUse {
    pub label: String,
    pub spent: String,
}

/// Rows found in a reserve fund table.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReserveFinding<'t> {
    pub notice: String,
    /// The expenditure clause to compare, when the editor has to choose it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reserve_use_choice: Option<String>,
    pub passages: Vec<Passage<'t>>,
}

/// The answer of [`printed_reserve_rows`].
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum ReserveRows<'t> {
    Unresolved(Lookup<'t>),
    Found(ReserveFinding<'t>),
}

/// Find the expenditure for one purpose in a printed breakdown of reserve fund uses.
///
/// A report may print the same annual amount under several headings. Only a
/// breakdown by use can distinguish an individual purpose from the full year.
pub fn printed_reserve_uses<'t>(text: &'t str, query: &str) -> Option<ReserveFinding<'t>> {
    if !query.contains("예비비") || !re!(r"사용\s*명세별\s*집행\s*현황").test(text) {
        return None;
    }
    // A sentence may cite an earlier expenditure as an example for a separate policy position.
    let example = re!(
        r"^(.{1,180}?(?:썼던|사용했던|집행했던|지출했던))\s+(?:사례|전례|경험)\s*(?:등을|를|을)\s+(?:들어|들며|들면서)\s+(.+)$"
    )
    .exec(trim(query));
    let clause = example.as_ref().and_then(|found| found.get(1)).unwrap_or(trim(query));
    let (year, purpose) = reserve_claim(clause)?;

    let pages = physical_rows(text);
    let title = format!("[{year}회계연도예비비사용명세별집행현황]");
    let mut captions = pages.rows.iter().filter(|row| compact(row.text) == title);
    let (Some(caption), None) = (captions.next(), captions.next()) else {
        return None;
    };
    let table = read_use_table(&pages, *caption)?;
    let total = table.entries.last()?;
    let mut by_purpose =
        table.entries.iter().filter(|entry| entry.line_item && compact(entry.fields[0]) == compact(purpose));
    let named = by_purpose.next();
    if by_purpose.next().is_some() {
        return None;
    }
    let selected = named.unwrap_or(total);
    let is_total = selected.row == total.row;

    if let Some(example) = &example {
        // Select a single past claim automatically only when the rest is qualitative policy commentary.
        let rest = example.get(2)?;
        if re!(r"[\d０-９]|예비비|예산|금액|지원금|지출|집행|썼|반박|부인|아니|없|않").test(rest)
            || !re!(r"(?:강조|설명|주장|당부)(?:한다|했다|하였다)[.!?。]?$").test(rest)
        {
            return Some(ReserveFinding {
                notice: "문장에 다른 판단이나 조건이 함께 있습니다. 대조할 지출 구절을 선택하세요."
                    .to_owned(),
                reserve_use_choice: Some(clause.to_owned()),
                passages: vec![],
            });
        }
    }
    let example_uses = || {
        let items = table.entries.iter().filter(|entry| entry.line_item).take(2);
        let example = |entry: &UseEntry| ExampleUse {
            label: entry.fields[0].to_owned(),
            spent: entry.fields[table.spent].to_owned(),
        };
        items.map(example).collect()
    };
    let reserve_use = ReserveUse {
        row_label: if is_total { "합계" } else { selected.fields[0] }.to_owned(),
        caption: trim(caption.text).to_owned(),
        purpose: purpose.to_owned(),
        matched_purpose: named.is_some(),
        spent: selected.fields[table.spent].to_owned(),
        decided: selected.fields[table.decided].to_owned(),
        unit: table.unit,
        example_uses: named.is_none().then(example_uses),
        clause: example.is_some().then(|| clause.to_owned()),
    };
    let notice = if named.is_some() {
        "같은 이름의 용도 행을 찾았습니다. 지출결정액과 실제 지출액을 구분하세요."
    } else {
        "요청한 용도와 이름이 같은 행을 찾지 못했습니다. 연간 합계가 그 용도에 쓰였는지는 결산 세부 내역에서 확인하세요."
    };
    Some(ReserveFinding {
        notice: notice.to_owned(),
        reserve_use_choice: None,
        passages: vec![Passage {
            row: selected.row,
            matched: vec![],
            context: table.context.into_iter().filter(|row| *row != selected.row).collect(),
            finding: Finding::ReserveUse(reserve_use),
        }],
    })
}

/// The year and purpose of a claim such as '2023년 홍보에 예비비 3억 원을 썼다'.
fn reserve_claim(clause: &str) -> Option<(&str, &str)> {
    const USE: &str = "([가-힣A-Za-z0-9·][가-힣A-Za-z0-9· ]{1,44}?)에(?:서)?";
    let claim = re!(format!(
        r"^((?:19|20)\d{{2}})\s*(?:회계연도|년도|년)\s+(?:{USE}\s+예비비(?:로)?|예비비\s+(?:중\s+)?{USE})\s*(?:{NUMBER}\s*[조억만]\s*)?{NUMBER}\s*[십백천만억조]?\s*원(?:을|를)?\s*(?:썼|쓰였|사용했|사용하였|집행했|집행하였|지출했|지출하였)[가-힣]*[.!?。]?$"
    ))
    .exec(clause)?;
    let purpose = trim(claim.get(2).or(claim.get(3))?);
    let qualified = re!(r"(?:[0-9]{4}년|회계|제외|이외|외에|이월|불용|결정액)").test(purpose);
    if qualified { None } else { Some((claim.get(1)?, purpose)) }
}

struct UseEntry<'t> {
    row: Row<'t>,
    /// The label and the amounts, as many as there are columns.
    fields: Vec<&'t str>,
    line_item: bool,
}

struct UseTable<'t> {
    unit: String,
    /// Column of the amount spent.
    spent: usize,
    /// Column of the amount decided.
    decided: usize,
    /// Ends with the only total. There is at least one line item.
    entries: Vec<UseEntry<'t>>,
    context: Vec<Row<'t>>,
}

fn read_use_table<'t>(pages: &PhysicalRows<'t>, caption: Row<'t>) -> Option<UseTable<'t>> {
    let gap = re!(r"\s{2,}|\t");
    let unit_row = pages.below(caption)?;
    let header = pages.below(unit_row)?;
    let unit = currency_legend(unit_row.text)?;
    let columns: Vec<_> = gap.split(trim(header.text)).into_iter().map(compact).collect();
    let position = |label: &str| columns.iter().position(|column| column == label);
    if columns.len() != 5 || columns[0] != "사용명세" {
        return None;
    }
    let (decided, spent) = (position("지출결정액")?, position("지출액")?);
    position("이월액").and(position("잔액"))?;

    let amount = re!(format!(r"^(?:{NUMBER}|\({NUMBER}\)|[-–—])$"));
    let (mut entries, mut context, mut ended) = (vec![], vec![caption, unit_row, header], false);
    for row in pages.rows[header.paragraph..].iter().take(70) {
        if pages.starts_page(row) {
            break;
        }
        let line = trim(row.text);
        if re!(r"^자료\s*[:：]").test(line) {
            ended = true;
            break;
        }
        context.push(*row);
        // In a vertically merged account label pdftotext may insert one standalone syllable.
        if matches!(line, "일" | "반" | "회" | "계") {
            continue;
        }
        let item = re!(r"^(?:[일반회계]\s{2,})?[-–]\s+").exec(line);
        let fields = gap.split(item.as_ref().map_or(line, Caps::rest));
        if fields.len() != columns.len() || !fields[1..].iter().all(|cell| amount.test(cell)) {
            return None;
        }
        entries.push(UseEntry { row: *row, fields, line_item: item.is_some() });
    }
    let is_total = |entry: &UseEntry| compact(entry.fields[0]) == "합계";
    let closed = entries.iter().position(is_total)? + 1 == entries.len();
    (ended && closed && entries.iter().any(|entry| entry.line_item)).then_some(UseTable {
        unit,
        spent,
        decided,
        entries,
        context,
    })
}

/// Find the decided or spent row of one year in a reserve fund execution table.
///
/// In an execution table the year can be centered vertically, even on a
/// continuation of another column. Use the complete printed group for navigation.
pub fn printed_reserve_rows<'t>(text: &'t str, query: &str) -> Option<ReserveRows<'t>> {
    match locate_reserve_row(text, query) {
        Ok(found) => found.map(ReserveRows::Found),
        Err(gap) => Some(ReserveRows::Unresolved(gap.into())),
    }
}

fn locate_reserve_row<'t>(text: &'t str, query: &str) -> Result<Option<ReserveFinding<'t>>, Gap> {
    if !query.contains("예비비") || !re!(r"예비비\s*집행\s*실적\s*\]").test(text) {
        return Ok(None);
    }
    let Some(scope) = re!(r"(?:일반|특별)\s*회계\s*예비비").exec(query) else {
        return Ok(None);
    };
    let scope = scope.all();
    let metrics = re!(r"지출\s*결정액|지출액").match_all(query);
    let (metric, query) = match metrics.as_slice() {
        [] => return Ok(None),
        [metric] => (metric.all(), Cow::Borrowed(query)),
        [first, next]
            if compact(first.all()) != compact(next.all())
                && re!(r"^에서\s*(?:실제\s*)?$").test(&query[first.end()..next.start()]) =>
        {
            // '지출결정액에서 실제 지출액은 얼마인가' asks for the latter measure.
            (next.all(), Cow::Owned(format!("{}{}", &query[..first.start()], &query[next.start()..])))
        }
        _ => return Err(Gap::QueryMeasure),
    };
    let Some(ask) = row_question(&reserve_grammar(&query, metric)).filter(|ask| ask.matches(scope, false))
    else {
        return if metrics.len() > 1 { Err(Gap::QueryMeasure) } else { Ok(None) };
    };

    let pages = physical_rows(text);
    let title = re!(r"^\[\s*(?:최근\s*\d+\s*년\s*간\s*)?(?:일반|특별)\s*회계\s*예비비\s*집행\s*실적\s*\]$");
    let captions: Vec<_> = pages.rows.iter().filter(|row| title.test(trim(row.text))).collect();
    if captions.is_empty() {
        return Ok(None);
    }
    let scope_name = compact(scope);
    let mut matching = captions.into_iter().filter(|row| compact(row.text).contains(&scope_name));
    let caption = *matching.next().ok_or(Gap::Scope)?;
    if matching.next().is_some() {
        return Err(Gap::DuplicateRow);
    }
    let unit_row = pages.below(caption).ok_or(Gap::Notes)?;
    let unit = currency_legend(unit_row.text).ok_or(Gap::Notes)?;
    let table = read_reserve_table(&pages, unit_row)?;
    let heading = compact(&table.header.iter().map(|row| row.text).collect::<Vec<_>>().join(" "));
    if !heading.contains("구분")
        || !heading.contains(&scope_name.replacen("예비비", "", 1))
        || !heading.contains("예비비")
    {
        return Err(Gap::Layout);
    }
    let year = ask.year();
    let mut found = table.groups.iter().filter(|group| group.years.contains(&year));
    let group = found.next().ok_or(Gap::Year)?;
    if found.next().is_some() {
        return Err(Gap::DuplicateRow);
    }
    let names = group.labels.iter().map(|(name, _)| *name);
    if group.years.len() != 1 || !names.eq(["예산", "지출결정액", "지출액"]) {
        return Err(Gap::Layout);
    }
    let name = compact(metric);
    let (_, selected) = *group.labels.iter().find(|(label, _)| *label == name).ok_or(Gap::Layout)?;
    let siblings = group.rows.iter().filter(|row| **row != selected);
    let notes = table.notes.iter().filter(|note| note_applies(note.text, year));
    let header = [caption, unit_row].into_iter().chain(table.header.iter().copied());
    Ok(Some(ReserveFinding {
        notice: format!(
            "{scope} 집행 실적표에서 {year}년 ‘{name}’ 행을 찾았습니다. 이 표의 단위는 {unit}입니다. 금액은 원표에서 해당 열과 주석을 대조하세요."
        ),
        reserve_use_choice: None,
        passages: vec![Passage {
            row: selected,
            context: header.chain(siblings.copied()).chain(notes.copied()).collect(),
            finding: Finding::ReserveRow(ReserveRow {
                row_label: format!("{year}년 {name}"),
                caption: trim(caption.text).to_owned(),
                reserve_group: true,
            }),
            matched: vec![name],
        }],
    }))
}

/// The query as [`row_question`] can read it.
///
/// Only check the question's scope. A compound monetary amount occupies one
/// place in its grammar; its value must never select the row.
fn reserve_grammar(query: &str, metric: &str) -> String {
    let query = query.replacen(metric, "지출액", 1);
    let query = re!(r"\d[\d,]*\s*조\s*(?=\d[\d,]*\s*억\s*원)").replace_all(&query, |_| String::new());
    // An opening total ('예비비 …원 중 실제 지출액') is separate from the requested row.
    re!(r"(예비비)\s+(?:예산(?:액)?\s+)?\d[\d,.]*\s*[천만억조]?\s*원\s*중(?:에서)?\s+(?=(?:실제\s*)?지출액)")
        .replace_first(&query, |_| "예비비 ".to_owned())
}

/// The rows printed for one year.
struct ReserveGroup<'t> {
    rows: Vec<Row<'t>>,
    years: Vec<&'t str>,
    labels: Vec<(&'t str, Row<'t>)>,
    /// Where the row labels start, in UTF-16 units as in the original.
    label_column: usize,
}

struct ReserveTable<'t> {
    /// The rows between the unit legend and the first group.
    header: Vec<Row<'t>>,
    groups: Vec<ReserveGroup<'t>>,
    notes: Vec<Row<'t>>,
}

fn read_reserve_table<'t>(pages: &PhysicalRows<'t>, unit_row: Row<'t>) -> Result<ReserveTable<'t>, Gap> {
    let mut table = ReserveTable { header: vec![], groups: vec![], notes: vec![] };
    let digits = re!(r"^(?:\(?\d[\d,.]*\)?|[-–—])(?:\s+(?:\(?\d[\d,.]*\)?|[-–—]))*$");
    for row in &pages.rows[unit_row.paragraph..] {
        let line = trim(row.text);
        if pages.starts_page(row) {
            break;
        }
        if re!(r"^주\s*\d*\s*[:：]").test(line) {
            table.notes.push(*row);
            continue;
        }
        if !table.notes.is_empty() || re!(r"^(?:자료\s*[:：]|출처\s*[:：]|\[)").test(line) {
            break;
        }
        let dated = re!(r"^((?:19|20)\d{2})(?:년)?(?:\s+|$)").exec(line);
        let year = dated.as_ref().and_then(|found| found.get(1));
        let remainder = dated.as_ref().map_or(line, Caps::rest);
        let labeled = re!(r"^(예산|지출결정액|지출액)\s+").exec(remainder);
        let label = labeled.as_ref().and_then(|found| found.get(1));
        if label == Some("예산") {
            table.groups.push(ReserveGroup {
                rows: vec![],
                years: vec![],
                labels: vec![],
                label_column: column_of(row.text, "예산"),
            });
        }
        let Some(group) = table.groups.last_mut() else {
            // The caption and the unit row count toward the ten header rows.
            if table.header.len() >= 8 || year.is_some() || !re!(r"[가-힣]").test(line) {
                return Err(Gap::Layout);
            }
            table.header.push(*row);
            continue;
        };
        let values = labeled.as_ref().map_or(remainder, Caps::rest);
        if !digits.test(values) && !(year.is_some() && values.is_empty()) {
            return Err(Gap::Layout);
        }
        group
            .years
            .extend(year.filter(|year| label.is_some() || column_of(row.text, year) < group.label_column));
        group.labels.extend(label.map(|label| (label, *row)));
        group.rows.push(*row);
    }
    Ok(table)
}

/// `line.indexOf(word)` for a word that the line contains.
fn column_of(line: &str, word: &str) -> usize {
    line.find(word).map_or(0, |at| length(&line[..at]))
}

/// Whether a note covers the year. A note may start with the only years it covers.
fn note_applies(note: &str, year: &str) -> bool {
    re!(r"^\s*주\s*\d*\s*[:：]\s*((?:(?:19|20)\d{2}년?\s*[·ㆍ,]\s*)*(?:19|20)\d{2}년)\s+(?:괄호|수치|금액)")
        .exec(note)
        .and_then(|found| found.get(1))
        .is_none_or(|years| years.contains(year))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reserve_fund_purpose_is_not_replaced_by_the_annual_total() {
        let table = "[2019회계연도 예비비 사용명세별 집행현황]\n(단위: 억원)\n사용 명세    지출결정액    지출액    이월액    잔액\n- 재해대책비    6,692    6,654    37    1\n반\n- 보육료지원    712    712    -    -\n합 계    27,230    26,901    77    251\n자료: 정부";
        let used = |query| match printed_reserve_uses(table, query)?.passages.pop()?.finding {
            Finding::ReserveUse(used) => Some(used),
            _ => None,
        };
        let named = used("2019년 재해대책비에 예비비 6,692억 원을 썼다.").unwrap();
        assert!(named.matched_purpose);
        assert_eq!((named.spent.as_str(), named.decided.as_str()), ("6,654", "6,692"));
        let total =
            used("2019년 수출 규제에 예비비 2조7,000억 원을 썼던 사례를 들어 대응이 필요하다고 강조했다.")
                .unwrap();
        assert!(!total.matched_purpose);
        assert_eq!((total.row_label.as_str(), total.spent.as_str()), ("합계", "26,901"));
        assert_eq!(total.example_uses.unwrap().len(), 2);
        let choice = "2019년 수출 규제에 예비비 2조 원을 썼던 전례를 들며 당시 지출이 없었다고 반박했다.";
        assert!(printed_reserve_uses(table, choice).unwrap().reserve_use_choice.is_some());
    }

    #[test]
    fn a_reserve_fund_year_can_be_printed_beside_any_row_of_its_group() {
        let table = "[최근 2년간 일반회계 예비비 집행 실적]\n(단위: 억원)\n구분  일반회계 예비비\n예산     80\n2023   지출결정액     70\n지출액    60";
        let answer = printed_reserve_rows(table, "2023년 일반회계 예비비 지출액은 70억 원이었다.");
        let Some(ReserveRows::Found(found)) = answer else { panic!("{answer:?}") };
        assert_eq!(found.passages[0].row, Row { text: "지출액    60", paragraph: 6 });
        assert_eq!(found.passages[0].context.len(), 5);
        let other = printed_reserve_rows(table, "2022년 일반회계 예비비 지출액은 70억 원이었다.");
        assert_eq!(other, Some(ReserveRows::Unresolved(Gap::Year.into())));
    }
}

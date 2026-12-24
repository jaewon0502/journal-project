//! Budget amounts in prose and in the tables of a PDF layout.

use super::answer::{
    Answer, CellPassage, ContextNavigation, FiscalNavigation, Gap, Marked, NavigationPassage,
    NavigationReason, Passage, PrintedNavigation, Reader, ReservePassage,
};
use super::{WITH_CONTEXT, plain};
use crate::finder::{FiscalTarget, SourceRow, find, source_rows};
use crate::fiscal::{self, Clause, Stage};
use crate::fiscal_table::{self, Finding, ReserveRows};
use crate::js::{Re, trim, unique};
use crate::names::Name;
use crate::re;
use crate::source::Row;
use std::collections::HashMap;

/// The budget clauses of a text, by paragraph.
pub(super) struct FiscalProse {
    pub(super) targets: HashMap<usize, FiscalTarget>,
    pub(super) gap: Option<String>,
}

pub(super) fn fiscal_prose(text: &str, query: &str) -> Option<FiscalProse> {
    let stage = fiscal::request(query)?;
    // Preserve the table readers and ordinary navigation for layouts that may
    // express the stage in a header rather than beside each printed amount.
    if re!(r"[\t|｜\f]|\S {2,}\S|^[ 　]*[（(]?단\s*위\s*[:：]", "mu").test(text) {
        return None;
    }
    let projects = fiscal::project_forms(query, |word| Name::asked(word, &[query]));
    let asked = Asked { stage, years: fiscal::years(query), projects };
    let target = |source: SourceRow| Some((source.row.paragraph, asked.target(source.row.text)?));
    let targets: HashMap<_, _> = source_rows(text).into_iter().filter_map(target).collect();
    let is_covered = targets.values().any(|target| target.stage.is_some());
    Some(FiscalProse { targets, gap: (!is_covered).then(|| fiscal::gap(stage)) })
}

/// The stage of a budget, with the years and project that a question names.
struct Asked {
    stage: Stage,
    years: Vec<String>,
    /// The forms of one name, or nothing when the question names no project.
    projects: Vec<String>,
}

impl Asked {
    /// The clauses of a paragraph that cover the most of the question.
    fn target(&self, text: &str) -> Option<FiscalTarget> {
        // As printed: an amount in full-width digits does not count.
        if !states_amount(text) {
            return None;
        }
        let mut clauses = fiscal::clauses(text);
        clauses.retain(|clause| self.allows(clause));
        // Clauses that name the project say nothing about the scope of others.
        let names_project =
            |clause: &Clause| clause.project.as_ref().is_some_and(|name| self.projects.contains(name));
        let target = |named: bool| {
            let clauses: Vec<_> = clauses.iter().filter(|clause| names_project(clause) == named).collect();
            let years = clauses.iter().flat_map(|clause| &clause.years);
            let covered = unique(years.filter(|year| self.years.contains(year))).len();
            let is_covered = (self.projects.is_empty() || named) && covered == self.years.len();
            FiscalTarget {
                rank: 1 + usize::from(named) + covered,
                text: clauses.iter().map(|clause| clause.text.as_str()).collect::<Vec<_>>().join(" "),
                stage: is_covered.then_some(self.stage),
            }
        };
        let targets = unique(clauses.iter().map(names_project)).into_iter().map(target);
        targets.reduce(|best, next| if next.rank > best.rank { next } else { best })
    }

    /// Whether a clause states an amount of this stage and no other scope.
    fn allows(&self, clause: &Clause) -> bool {
        clause.stage == Some(self.stage)
            && states_amount(&clause.text)
            && (self.projects.is_empty()
                || clause.project.as_ref().is_none_or(|name| self.projects.contains(name)))
            && (self.years.is_empty()
                || clause.years.is_empty()
                || clause.years.iter().any(|year| self.years.contains(year)))
    }
}

fn states_amount(text: &str) -> bool {
    re!(r"\d[,.]*\s*(?:[십백천만억조]+\s*)?원").test(text)
}

/// The answer of a fiscal table reader.
struct FiscalAnswer<'t> {
    passages: Vec<Passage<'t>>,
    gap: Gap,
    notice: Option<String>,
}

impl<'t> From<fiscal_table::Lookup<'t>> for FiscalAnswer<'t> {
    fn from(lookup: fiscal_table::Lookup<'t>) -> Self {
        Self {
            passages: lookup.passages.into_iter().map(fiscal_passage).collect(),
            gap: lookup.gap.map(str::to_owned).into(),
            notice: None,
        }
    }
}

impl<'t> From<ReserveRows<'t>> for FiscalAnswer<'t> {
    fn from(rows: ReserveRows<'t>) -> Self {
        match rows {
            ReserveRows::Unresolved(lookup) => lookup.into(),
            ReserveRows::Found(found) => Self {
                passages: found.passages.into_iter().map(fiscal_passage).collect(),
                gap: Gap::Unchecked,
                notice: Some(found.notice),
            },
        }
    }
}

fn fiscal_passage(passage: fiscal_table::Passage) -> Passage {
    let fiscal_table::Passage { row, matched, context, finding } = passage;
    let fiscal_navigation = match finding {
        Finding::FiscalCell(fiscal_cell) => {
            return Passage::Cell(CellPassage { row, matched, context, fiscal_cell });
        }
        Finding::ReserveUse(reserve_use) => {
            return Passage::Reserve(ReservePassage { row, matched, context, reserve_use });
        }
        Finding::FiscalNavigation(cell) => FiscalNavigation::Cell(cell),
        Finding::ReserveRow(found) => FiscalNavigation::Reserve(found),
    };
    Passage::Fiscal(NavigationPassage { row, matched, context, fiscal_navigation })
}

/// Keep the place of a row and drop the cell that was read from it.
fn context_only(passage: Passage) -> Passage {
    let (row, context, row_label, caption, reserve_group) = match passage {
        Passage::Cell(p) => (p.row, p.context, p.fiscal_cell.position.row_label, None, false),
        Passage::Fiscal(p) => {
            let (label, caption, group) = match p.fiscal_navigation {
                FiscalNavigation::Cell(cell) => (cell.row_label, None, false),
                FiscalNavigation::Reserve(found) => {
                    (found.row_label, Some(found.caption), found.reserve_group)
                }
                FiscalNavigation::Printed(found) => (found.row_label, Some(found.caption), false),
                FiscalNavigation::Context(found) => {
                    (found.row_label, found.caption, found.reserve_group.is_some())
                }
            };
            (p.row, p.context, label, caption, group)
        }
        other => return other,
    };
    Passage::Fiscal(NavigationPassage {
        row,
        matched: vec![],
        context,
        fiscal_navigation: FiscalNavigation::Context(ContextNavigation {
            row_label,
            caption,
            reason: NavigationReason::Context,
            reserve_group: reserve_group.then_some(Marked),
        }),
    })
}

fn stage_heading(stage: Stage) -> Option<&'static Re> {
    Some(match stage {
        Stage::Request => re!(r"요구|요청"),
        Stage::Proposal => re!(r"예산안|정부안"),
        Stage::Approved => re!(r"확정|본예산|의결"),
        Stage::Spent => re!(r"결산|집행|실제\s*지출"),
        Stage::Budget => re!(r"예산"),
        Stage::Difference => re!(r"증감|대비"),
        Stage::ExecutionRate => return None,
    })
}

/// The rows below a line that declares the unit of a table.
struct Block<'t> {
    caption: &'t str,
    unit: Row<'t>,
    header: Vec<Row<'t>>,
    rows: Vec<(Row<'t>, &'t str)>,
}

fn printed_blocks(text: &str) -> Vec<Block<'_>> {
    let caption = re!(r"^\s*(?:[\[〈<【]|표\s*\d)");
    let note = re!(r"\f|^\s*(?:주(?:석)?\s*\d*[:：]|자료\s*[:：]|출처\s*[:：])");
    let amount = re!(r"^(?:[+−△▲▼-]?(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?|[-—…])$");
    let mut blocks: Vec<Block> = vec![];
    let mut open = false;
    let mut above = None;
    for SourceRow { row, .. } in source_rows(text) {
        let previous = above.replace(row.text);
        if caption.test(row.text) || note.test(row.text) {
            open = false;
        }
        if re!(r"^\s*[(（]?단위\s*[:：].*원").test(row.text) {
            let caption = previous.filter(|line| caption.test(line)).map(trim).unwrap_or_default();
            blocks.push(Block { caption, unit: row, header: vec![], rows: vec![] });
            open = true;
            continue;
        }
        let Some(block) = blocks.last_mut().filter(|_| open) else {
            continue;
        };
        let cells = re!(r"\s{2,}").split(trim(row.text));
        let is_label = re!(r"[가-힣]").test(cells[0]);
        if cells.len() >= 3 && is_label && cells[1..].iter().all(|cell| amount.test(cell)) {
            block.rows.push((row, cells[0]));
        } else if block.rows.is_empty() && row.paragraph - block.unit.paragraph <= 12 {
            block.header.push(row);
        } else {
            open = false;
        }
    }
    blocks
}

// PDF layout text can split a year and its subordinate headings over
// several lines. Preserve its source row, without inferring a cell from spacing.
fn printed_fiscal_table<'t>(text: &'t str, query: &str) -> Option<FiscalAnswer<'t>> {
    if text.contains(['\t', '|', '｜']) || !re!(r"단위\s*[:：]").test(text) {
        return None;
    }
    let asked = fiscal_table::row_question(query)?;
    let blocks = printed_blocks(text);
    let mut candidates = vec![];
    for block in &blocks {
        let heading = block.header.iter().map(|row| row.text).collect::<Vec<_>>().join(" ");
        if !re!(r"구\s*분|항\s*목|사업명").test(&heading) || !re!(r"예산|결산|집행").test(&heading)
        {
            continue;
        }
        let has_column = heading.contains(asked.year())
            && stage_heading(asked.stage()).is_some_and(|stage| stage.test(&heading));
        let rows = block.rows.iter().filter(|(_, label)| asked.matches(label, false));
        candidates.extend(rows.map(|(row, label)| (block, row, *label, has_column)));
    }
    let (block, row, label) = match candidates.as_slice() {
        [] => return None,
        [(block, row, label, true)] => (block, row, label),
        _ => {
            return Some(FiscalAnswer {
                passages: vec![],
                gap: Gap::Found("붙여넣은 표에서 질문의 행과 회계연도·예산 단계를 함께 특정하기 어렵습니다. 원표 머리글을 확인하세요.".into()),
                notice: None,
            });
        }
    };
    let navigation = PrintedNavigation {
        row_label: (*label).to_owned(),
        caption: block.caption.to_owned(),
        heading_paragraph: block.header[0].paragraph,
    };
    Some(FiscalAnswer {
        passages: vec![Passage::Fiscal(NavigationPassage {
            row: **row,
            matched: vec![(*label).to_owned()],
            context: [block.unit].into_iter().chain(block.header.iter().copied()).collect(),
            fiscal_navigation: FiscalNavigation::Printed(navigation),
        })],
        gap: Gap::Found("해당 행을 찾았습니다. 여러 줄 머리글에서 질문의 연도와 예산 단계가 겹치는 열을 특정하기 어렵습니다. 원표 머리글과 단위를 대조하세요.".into()),
        notice: None,
    })
}

pub(super) fn fiscal_table_answer<'t>(
    document: &'t str,
    query: &str,
    context: &str,
    separate: bool,
) -> Option<Answer<'t>> {
    let stated_year = re!(r"^((?:19|20)\d{2})\s*(?:회계\s*연도|년도|년)$").exec(context).filter(|_| separate);
    let stated_year = stated_year.as_ref().and_then(|year| year.get(1));
    let years = if stated_year.is_some() { fiscal::years(query) } else { vec![] };
    // The added context only names the fiscal year.
    let year_only = stated_year.filter(|stated| years.is_empty() || years == [*stated]);
    let asked =
        if year_only.is_some() && years.is_empty() { format!("{context} {query}") } else { query.to_owned() };
    if (!separate || year_only.is_some())
        && let Some(uses) = fiscal_table::printed_reserve_uses(document, &asked)
    {
        let mut answer = Answer::new(uses.passages.into_iter().map(fiscal_passage).collect());
        answer.notice = Some(uses.notice);
        answer.reader = uses.reserve_use_choice.map(Reader::ReserveUseChoice);
        answer.used_article_context = year_only.is_some();
        return Some(answer);
    }
    let FiscalAnswer { mut passages, mut gap, mut notice } = fiscal_table::lookup(document, &asked)
        .map(FiscalAnswer::from)
        .or_else(|| fiscal_table::printed_reserve_rows(document, &asked).map(FiscalAnswer::from))
        .or_else(|| printed_fiscal_table(document, &asked))?;
    if let Some(year) = year_only {
        notice = Some(format!("추가한 기사 문맥의 회계연도 {year}년을 함께 사용했습니다."));
    } else if separate {
        // The registered row may match the short query while the surrounding
        // article asks about only one region or program. Offer its location.
        passages = passages.into_iter().map(context_only).collect();
        let check = "추가한 기사 문맥의 조건이 이 표에 적용되는지 원표에서 확인하세요.";
        gap = Gap::Found(gap.message().into_iter().chain([check]).collect::<Vec<_>>().join(" "));
    }
    let fiscal_navigation = passages.iter().any(|passage| matches!(passage, Passage::Fiscal(_)));
    if passages.is_empty() && gap.message().is_some() {
        passages = plain(find(document, query, WITH_CONTEXT));
    }
    let mut answer = Answer::new(passages);
    answer.gap = gap;
    answer.notice = notice;
    answer.used_article_context = year_only.is_some();
    answer.reader = Some(Reader::FiscalTable { fiscal_table: Marked, fiscal_navigation });
    Some(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clause_counts_for_its_stage_project_and_year() {
        let text = "도서관 사업의 2023년 결산액은 20억 원이다.\n도서관 사업의 2024년 본예산은 30억 원이다.\n박물관 사업의 2024년 본예산은 40억 원이다.";
        let prose = fiscal_prose(text, "도서관 사업의 2024년 본예산은 얼마인가?").unwrap();
        assert_eq!(prose.targets.keys().collect::<Vec<_>>(), [&2]);
        assert_eq!((prose.targets[&2].rank, prose.targets[&2].stage), (3, Some(Stage::Approved)));
        assert_eq!(prose.gap, None);
        let other_year = fiscal_prose(text, "도서관 사업의 2022년 본예산은 얼마인가?").unwrap();
        assert!(other_year.targets.is_empty() && other_year.gap.is_some());
        assert!(fiscal_prose(&format!("{text}\n(단위: 억원)"), "도서관 사업의 2024년 본예산은?").is_none());
    }

    #[test]
    fn a_project_has_the_forms_of_the_names_in_it() {
        for (asked, printed) in [
            ("복지부", "보건복지부"),
            ("보건복지부", "복지부"),
            ("서울시", "서울특별시"),
            ("전북", "전북특별자치도"),
            ("개인정보위", "개인정보 보호위원회"),
        ] {
            let text = format!(
                "{printed} 돌봄 사업의 2024년 본예산은 30억 원이다.\n교육부 돌봄 사업의 2024년 본예산은 40억 원이다."
            );
            let prose =
                fiscal_prose(&text, &format!("{asked} 돌봄 사업의 2024년 본예산은 얼마인가?")).unwrap();
            assert_eq!((prose.targets.keys().collect::<Vec<_>>(), prose.gap), (vec![&1], None), "{asked}");
        }
    }

    #[test]
    fn an_amount_counts_only_as_printed_in_plain_digits() {
        let query = "도서관 사업의 2024년 본예산은 얼마인가?";
        let wide = fiscal_prose("도서관 사업의 ２０２４년 본예산은 ３０억 원이다.", query).unwrap();
        assert!(wide.targets.is_empty() && wide.gap.is_some());
        let plain = fiscal_prose("도서관 사업의 ２０２４년 본예산은 30억 원이다.", query).unwrap();
        assert_eq!(plain.targets.len(), 1);
    }

    #[test]
    fn a_split_heading_locates_only_the_row() {
        let text = "[표 1] 세출 현황\n(단위: 억원)\n구분   2023년   2024년\n       결산    예산\n도서관 운영   20   30\n박물관 운영   40   50";
        let answer = printed_fiscal_table(text, "2024년 도서관 운영 예산은 얼마인가?").unwrap();
        let [Passage::Fiscal(row)] = answer.passages.as_slice() else { panic!() };
        let FiscalNavigation::Printed(found) = &row.fiscal_navigation else { panic!() };
        assert_eq!((row.row.paragraph, found.row_label.as_str()), (5, "도서관 운영"));
        assert_eq!((found.caption.as_str(), found.heading_paragraph), ("[표 1] 세출 현황", 3));
        assert!(answer.gap.message().is_some());
    }
}

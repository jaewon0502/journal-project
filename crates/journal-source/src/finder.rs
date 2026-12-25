//! Port of `tools/rust_parity/reference/evidence-finder.js`: locate candidate
//! passages in a local document. Word overlap gives no verdict.

use crate::columns::{MatrixCell, MatrixRowMatch};
use crate::fiscal::Stage;
use crate::js::{length, ln, nfkc, trim, unique};
use crate::names::{Form as NameForm, Name};
use crate::period::matches_table_period;
use crate::re;
use crate::source::Row;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

mod amounts;
mod captions;
mod joined;
mod merged;
mod opening;
mod publisher;
mod qualifiers;
mod question;
mod table;
mod target;
mod units;
mod words;

pub use captions::{HeadingKind, TableAmbiguity, TableHeading, table_ambiguities};
pub use joined::joined_columns;
pub use merged::{MergedLabel, MergedLabels, TableRows};
pub use publisher::passage_query;
pub(crate) use publisher::phrase_without_publisher_tag;
pub use qualifiers::{Qualifier, Qualifiers, qualifying_lines};
pub use table::{SourceRow, source_rows};
pub(crate) use words::terms;

use amounts::{AmountMatch, prose_amount_match};
use merged::MergedCells;
use opening::wrapped_rate_opening;
use question::Question;
use table::{Line, Table, contents_entry, mark_tables, read_lines, unit_heading};
use target::{Target, TargetRow, locate};
use words::{STATISTICAL_LABELS, Term, joined_labels};

/// A clause that states the budget stage a query asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FiscalTarget {
    pub rank: usize,
    pub text: String,
    /// `None` when the clause does not cover the project and years asked for.
    pub stage: Option<Stage>,
}

/// What the caller knows beyond the query.
#[derive(Clone, Copy, Default)]
pub struct Options<'a> {
    pub include_context: bool,
    pub matrix_cell: Option<&'a MatrixCell>,
    pub matrix_navigation: Option<&'a MatrixRowMatch>,
    /// Budget clauses by paragraph.
    pub fiscal_targets: Option<&'a HashMap<usize, FiscalTarget>>,
    pub industry_context: &'a str,
    pub passage_filter: Option<&'a dyn Fn(&str) -> bool>,
    /// Keys of which a passage must have at least one.
    pub require_any_term: Option<&'a [String]>,
    /// The query as the editor wrote it and the texts around it. They say which names it means.
    pub names_in: &'a [&'a str],
}

/// A name of the query that a passage prints in another form.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtherName {
    pub asked: String,
    pub found: String,
}

/// A candidate passage.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit<'t> {
    #[serde(flatten, borrow)]
    pub row: Row<'t>,
    pub matched: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<OtherName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fiscal_stage: Option<Stage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matrix_cell: Option<MatrixCell>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matrix_navigation: Option<MatrixRowMatch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrapped_opening: Option<Row<'t>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_labels: Option<MergedLabels<'t>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<Vec<Row<'t>>>,
}

impl Hit<'_> {
    /// Whether the hit shows only words that match.
    pub(crate) fn is_plain(&self) -> bool {
        self.fiscal_stage.is_none()
            && self.matrix_cell.is_none()
            && self.matrix_navigation.is_none()
            && self.wrapped_opening.is_none()
    }
}

/// The three passages that share the rarest words with a query, best first.
/// A row that a table identifies as the one asked for comes before them.
pub fn find<'t>(document: &'t str, raw_query: &str, options: Options) -> Vec<Hit<'t>> {
    let query = passage_query(raw_query);
    let wanted = terms(query);
    if wanted.is_empty() {
        return vec![];
    }
    let mut rows = read_lines(document);
    let tables = mark_tables(&mut rows);
    let mut question = Question::new(query, &wanted);
    let mut target = locate(&rows, &question, &options);
    if matches!(target, Target::Unavailable) {
        return vec![];
    }
    let texts = if options.names_in.is_empty() { &[query][..] } else { options.names_in };
    let weights = match_words(&mut rows, &tables, &wanted, texts);
    // A table headed 서울특별시 has the measure of a question about 서울. It can locate the
    // row, but it cannot rule out a document that the words of the query leave open.
    question.measures.extend(other_measures(&rows, &wanted, &question));
    if matches!(target, Target::Open)
        && let row @ Target::Row(_) = locate(&rows, &question, &options)
    {
        target = row;
    }
    let merged = MergedCells::read(&rows, &wanted);
    let search = Search { wanted: &wanted, rows, tables, merged, question, target, weights, options };
    let mut scored: Vec<_> = (0..search.rows.len()).filter_map(|row| search.score(row)).collect();
    scored.sort_by(Scored::order);
    // The row of another region is no first answer, even if it holds the figure of the claim.
    let is_other = |found: &Scored| search.merged.is_other(&search.rows, &wanted, found.row);
    let own = scored.iter().position(|found| !is_other(found));
    if let Some(own) = own.filter(|own| *own > 0) {
        scored[..=own].rotate_right(1);
    }
    scored.iter().take(3).map(|found| search.hit(found)).collect()
}

/// Record which words each row contains. The result is the weight of each
/// word: the fewer rows contain it, the more it counts.
fn match_words(rows: &mut [Line], tables: &[Table], wanted: &[Term], texts: &[&str]) -> Vec<Weight> {
    // The rows with the word itself, and those with another form of the name.
    let mut frequencies = vec![[0_u32; 2]; wanted.len()];
    let texts: Vec<String> = texts.iter().map(|text| nfkc(text).to_lowercase()).collect();
    let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
    // The word as written comes last. It still has the 도 that the key may have lost.
    let name = |term: &Term| term.forms.iter().rev().find_map(|form| Name::asked(form, &texts));
    let names: Vec<_> = wanted.iter().map(name).collect();
    for row in &mut *rows {
        let text = format!("{} {}", row.row.text, joined_labels(row.row.text));
        let mut forms: HashSet<String> = terms(&text).into_iter().flat_map(|term| term.forms).collect();
        // The same numeric value can be written with its scale in a sentence and
        // without a suffix in a table that declares one monetary unit for all cells.
        if let Some(scale) = row.table.and_then(|table| tables[table].money_scale.as_ref()) {
            let row_year = re!(r"^\s*((?:19|20)\d{2})(?:년)?\s").exec(row.row.text);
            let row_year = row_year.and_then(|year| year.get(1));
            let scaled: Vec<String> = forms
                .iter()
                .filter(|form| Some(form.as_str()) != row_year && re!(r"^-?\d+(?:\.\d+)?$").test(form))
                .map(|form| format!("{form}{scale}"))
                .collect();
            forms.extend(scaled);
        }
        for (term, wanted) in wanted.iter().enumerate() {
            if let Some(form) = wanted.forms.iter().position(|form| forms.contains(form)) {
                row.words.push(Word { term, form: Form::Own(form) });
                frequencies[term][0] += 1;
            }
        }
        for (term, name) in names.iter().enumerate() {
            let Some(name) = name else { continue };
            // 과학기술정보통신부(과기정통부) in a query names one institution, which counts once.
            let is_counted =
                |word: &Word| word.term == term || names[word.term].is_some_and(|known| known.is_same(name));
            if !row.words.iter().any(is_counted)
                && let Some(found) = name.printed_in(row.row.text, |form| forms.contains(form))
            {
                row.words.push(Word { term, form: Form::Other { asked: name.form, found } });
                frequencies[term][1] += 1;
            }
        }
        row.words.sort_by_key(|word| word.term);
    }
    let count = rows.len() as f64;
    let weight = |rows: u32| 1.0 + ln(count / f64::from(rows.max(1)));
    frequencies
        .into_iter()
        .map(|[own, other]| Weight { own: weight(own), other: weight(own + other) })
        .collect()
}

/// The other forms that the rows print for the measures of a question.
fn other_measures(rows: &[Line], wanted: &[Term], question: &Question) -> Vec<&'static str> {
    let is_measure = |word: &&Word| question.measures.contains(&wanted[word.term].key.as_str());
    let other = |word: &Word| match word.form {
        Form::Other { found, .. } => Some(found.text()),
        Form::Own(_) => None,
    };
    unique(rows.iter().flat_map(|row| &row.words).filter(is_measure).filter_map(other))
}

/// What a wanted word counts in a row that prints it, and in one that prints
/// another form of the name. The second is never more, so an equal row with
/// the word itself comes first, and rows without other forms keep their score.
struct Weight {
    own: f64,
    other: f64,
}

/// The index of a wanted term and its form in a row.
#[derive(Clone, Copy)]
struct Word {
    term: usize,
    form: Form,
}

#[derive(Clone, Copy)]
enum Form {
    /// An index into the forms of the term.
    Own(usize),
    /// Another form of the same name.
    Other { asked: NameForm, found: NameForm },
}

impl Word {
    fn is_own(&self) -> bool {
        matches!(self.form, Form::Own(_))
    }
}

/// How sure a table is about a row.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Locator {
    /// Shared words alone.
    Words,
    /// The date, unit, formula or group of the query in a table with its measure.
    Heading,
    /// The one row asked for.
    Target,
}

struct Scored<'a> {
    row: usize,
    locator: Locator,
    fiscal: Option<&'a FiscalTarget>,
    amount: Option<AmountMatch>,
    score: f64,
}

impl Scored<'_> {
    // A cited value can be the very error under investigation. A named metric
    // in its requested date row is a stronger locator than that number elsewhere.
    fn order(a: &Self, b: &Self) -> Ordering {
        let rank = |hit: &Self| hit.fiscal.map_or(0, |fiscal| fiscal.rank);
        (b.locator.cmp(&a.locator))
            .then(rank(b).cmp(&rank(a)))
            .then(b.amount.cmp(&a.amount))
            .then(b.score.total_cmp(&a.score))
            .then(a.row.cmp(&b.row))
    }
}

struct Search<'a, 't> {
    wanted: &'a [Term],
    rows: Vec<Line<'t>>,
    tables: Vec<Table>,
    merged: MergedCells,
    question: Question<'a>,
    target: Target,
    /// By term.
    weights: Vec<Weight>,
    options: Options<'a>,
}

impl<'t> Search<'_, 't> {
    fn score(&self, i: usize) -> Option<Scored<'_>> {
        let row = &self.rows[i];
        let keys = |keys: &[String]| row.words.iter().any(|word| keys.contains(&self.wanted[word.term].key));
        if self.options.passage_filter.is_some_and(|filter| !filter(row.row.text))
            || self.options.require_any_term.is_some_and(|required| !keys(required))
        {
            return None;
        }
        let names_measure = self.names_measure(row);
        let locator = self.locator(i, names_measure);
        let targets = self.options.fiscal_targets;
        let fiscal = targets.and_then(|targets| targets.get(&row.row.paragraph));
        let only_targets = targets.is_some_and(|targets| !targets.is_empty());
        if fiscal.is_none() && locator == Locator::Words && (only_targets || row.words.is_empty()) {
            return None;
        }
        let year = self.question.period.as_ref().map(|period| period.year.as_str());
        let amount = |text| prose_amount_match(text, self.question.amount.as_ref()?, year);
        let amount = match fiscal {
            Some(fiscal) => amount(&fiscal.text),
            None if row.table.is_some() => None,
            None => amount(row.row.text),
        };
        let score = self.word_score(i, names_measure);
        Some(Scored { row: i, locator, fiscal, amount, score })
    }

    /// Whether a column of the table of the row is a measure of the query.
    /// `None` for a row without named columns.
    fn names_measure(&self, row: &Line) -> Option<bool> {
        let columns = self.tables[row.table?].metric_terms.as_ref()?;
        Some(columns.iter().any(|column| {
            let measures = &self.question.measures;
            measures
                .iter()
                .any(|key| key == column || (length(column) >= 2 && key.ends_with(column.as_str())))
        }))
    }

    /// Whether the row contains a measure of the query.
    fn has_measure(&self, row: &Line) -> bool {
        row.words.iter().any(|word| self.question.measures.contains(&self.wanted[word.term].key.as_str()))
    }

    fn locator(&self, i: usize, names_measure: Option<bool>) -> Locator {
        let row = &self.rows[i];
        if matches!(&self.target, Target::Row(target) if target.row == i) {
            return Locator::Target;
        }
        let dated = || {
            let period = self.question.period.as_ref();
            names_measure == Some(true)
                && period.is_some_and(|asked| matches_table_period(asked, row.row.text))
        };
        if dated() || self.is_unit_row(i) || self.is_formula(row) || self.is_group_row(row) {
            Locator::Heading
        } else {
            Locator::Words
        }
    }

    /// A line of units below the measure whose unit is asked for.
    fn is_unit_row(&self, i: usize) -> bool {
        let row = &self.rows[i];
        let unit =
            re!(r"[(（]\s*(?:[%㎏㎡㎥]|[백천만억조]?(?:건|명|원|톤|개|가구|시간|일|km|kg|mm))\s*[)）]", "iu");
        let above = i.checked_sub(1).map(|i| &self.rows[i]);
        self.question.asks_units
            && (unit_heading().test(trim(row.row.text)) || unit.test(row.row.text))
            && above.is_some_and(|above| above.page == row.page && self.has_measure(above))
            && !re!(r"\d[\d,.]*\s*[%원명건]").test(row.row.text)
    }

    fn is_formula(&self, row: &Line) -> bool {
        self.question.asks_ratio && re!(r"[=＝].*[÷/／]").test(row.row.text) && self.has_measure(row)
    }

    /// A row of men or women in a table of a measure of the query.
    fn is_group_row(&self, row: &Line) -> bool {
        let Some(table) = row.table.map(|table| &self.tables[table]) else {
            return false;
        };
        let measures = &self.question.measures;
        STATISTICAL_LABELS.iter().any(|(term, label)| {
            (measures.contains(term) || measures.contains(label))
                && re!(r"\t+| {2,}|\s*\|\s*")
                    .split(row.row.text)
                    .into_iter()
                    .take(2)
                    .any(|cell| [*term, *label].contains(&trim(cell)))
        }) && table.headings.iter().any(|heading| self.has_measure(&self.rows[*heading]))
    }

    fn weight(&self, word: Word) -> f64 {
        let weight = &self.weights[word.term];
        if word.is_own() { weight.own } else { weight.other }
    }

    fn sum(&self, words: impl IntoIterator<Item = Word>) -> f64 {
        words.into_iter().fold(0.0, |sum, word| sum + self.weight(word))
    }

    fn word_score(&self, i: usize, names_measure: Option<bool>) -> f64 {
        let row = &self.rows[i];
        let own = || row.words.iter().copied();
        let mut score = self.sum(own());
        if let Some(table) = row.table {
            score += self.sum(self.nearby(i, table)) * 0.5;
        }
        // The label of a merged cell belongs to every row that it spans.
        let label = self.merged.words(&self.rows, self.wanted, i);
        score += self.sum(label.into_iter().filter(|word| !own().any(|own| own.term == word.term)));
        if names_measure == Some(false)
            && !self.question.measures.is_empty()
            && !row.words.is_empty()
            && own().all(|word| self.question.is_date_part(&self.wanted[word.term].key))
        {
            // Year, month and day identify one date. On the wrong metric's table
            // these are not three independent reasons to prefer it over topical text.
            score = own().map(|word| self.weight(word)).fold(f64::NEG_INFINITY, f64::max);
        }
        if contents_entry().test(trim(row.row.text)) { score * 0.5 } else { score }
    }

    /// The other wanted terms in the headings of the table around a row.
    fn nearby(&self, i: usize, table: usize) -> Vec<Word> {
        let words = |row: usize| self.rows[row].words.iter().copied();
        let headings = self.tables[table].headings.iter().flat_map(|heading| words(*heading));
        // Merged years often print on an adjacent row. This provides a ranking
        // cue only; the exact source lines are always displayed separately.
        let adjacent = [i.checked_sub(1), Some(i + 1)].into_iter().flatten();
        let years = adjacent
            .filter(|row| self.rows.get(*row).is_some_and(|row| row.table == Some(table)))
            .flat_map(words)
            .filter(|word| re!(r"^(?:19|20)\d{2}$").test(&self.wanted[word.term].key));
        let mut nearby: Vec<Word> = vec![];
        for word in headings.chain(years).filter(|word| !words(i).any(|own| own.term == word.term)) {
            match nearby.iter_mut().find(|known| known.term == word.term) {
                Some(known) if word.is_own() => *known = word,
                Some(_) => {}
                None => nearby.push(word),
            }
        }
        nearby
    }

    fn hit(&self, found: &Scored) -> Hit<'t> {
        let row = &self.rows[found.row];
        let paragraph = row.row.paragraph;
        let form = |word: &Word| match word.form {
            Form::Own(form) => self.wanted[word.term].forms[form].clone(),
            Form::Other { found, .. } => found.to_string().to_lowercase(),
        };
        let mut matched: Vec<String> = row.words.iter().map(form).collect();
        // A table can point to a row by a name that only its heading prints.
        let table = row.table.filter(|_| found.locator != Locator::Words);
        let headings = table.map_or(vec![], |table| self.nearby(found.row, table));
        let other = |word: &Word| match word.form {
            Form::Own(_) => None,
            Form::Other { asked, found } => {
                Some(OtherName { asked: asked.to_string(), found: found.to_string() })
            }
        };
        if let Some(fiscal) = found.fiscal {
            // The row can print the amounts of other years and stages too.
            let scoped = terms(&fiscal.text);
            matched.retain(|form| {
                !form.starts_with(|c: char| c.is_ascii_digit()) || scoped.iter().any(|term| term.key == *form)
            });
        }
        let matrix_cell = self.options.matrix_cell.filter(|cell| cell.row_paragraph == paragraph).cloned();
        let matrix_navigation = self
            .options
            .matrix_navigation
            .filter(|row| row.row_paragraph == paragraph && matrix_cell.is_none())
            .cloned();
        let above = found.row.checked_sub(1).map(|i| &self.rows[i]);
        let with_context = self.options.include_context;
        Hit {
            row: row.row,
            matched,
            names: row.words.iter().chain(&headings).filter_map(other).collect(),
            fiscal_stage: found.fiscal.and_then(|fiscal| fiscal.stage),
            matrix_cell,
            matrix_navigation,
            wrapped_opening: above
                .filter(|_| with_context)
                .and_then(|above| wrapped_rate_opening(self.question.text, row, above)),
            merged_labels: self.merged.show(&self.rows, found.row),
            context: with_context.then(|| self.context(found.row)),
        }
    }

    /// The headings of a row and the two rows on each side, on the same page.
    fn context(&self, i: usize) -> Vec<Row<'t>> {
        let headings = match &self.target {
            Target::Row(TargetRow { row, headings: Some(headings) }) if *row == i => headings.as_slice(),
            _ => self.rows[i].table.map_or(&[][..], |table| &self.tables[table].headings),
        };
        let adjacent = i.saturating_sub(2)..(i + 3).min(self.rows.len());
        let mut context: Vec<usize> = headings.iter().copied().chain(adjacent).collect();
        context.sort_unstable();
        context.dedup();
        context.retain(|other| *other != i && self.rows[*other].page == self.rows[i].page);
        context.into_iter().map(|i| self.rows[i].row).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VISITS: &str =
        "도서관 이용 현황\n도서관 이용자는 27만 명이다.\n시민 27억 원 지원\n박물관 이용자는 12만 명이다.";

    fn paragraphs(document: &str, query: &str) -> Vec<usize> {
        find(document, query, Options::default()).iter().map(|hit| hit.row.paragraph).collect()
    }

    #[test]
    fn rare_words_come_first_and_equal_rows_keep_their_order() {
        assert_eq!(paragraphs(VISITS, "박물관 이용자"), [4, 2]);
        assert_eq!(paragraphs("가격 표\n가격 표\n가격 표\n가격 표", "가격"), [1, 2, 3]);
        assert_eq!(paragraphs(VISITS, "그리고 하지만"), [0; 0]);
        assert_eq!(paragraphs("", "이용자"), [0; 0]);
    }

    #[test]
    fn a_number_keeps_its_magnitude() {
        let hits = find(VISITS, "27만 명", Options::default());
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].row.paragraph, hits[0].matched.as_slice()), (2, &["27만".to_owned()][..]));
    }

    #[test]
    fn an_amount_counts_with_its_subject_and_unit() {
        let document = "이용 시설 5곳, 사망 사고 12건\n사망자는 12명이다. 이용 시설 사고\n사고 사망자 12건";
        assert_eq!(paragraphs(document, "사고 사망자는 12명"), [2, 3, 1]);
    }

    #[test]
    fn context_stays_on_the_page() {
        let document = "가\n나\n도서관\n다\n\u{c}라\n마";
        let hits = find(document, "도서관", Options { include_context: true, ..Options::default() });
        let context: Vec<_> = hits[0].context.iter().flatten().map(|row| row.paragraph).collect();
        assert_eq!(context, [1, 2, 4]);
    }

    #[test]
    fn a_filter_and_a_required_word_limit_the_passages() {
        let only = |text: &str| text.contains("박물관");
        let filtered = Options { passage_filter: Some(&only), ..Options::default() };
        assert_eq!(find(VISITS, "이용자", filtered)[0].row.paragraph, 4);
        let required = ["지원".to_owned()];
        let required = Options { require_any_term: Some(&required), ..Options::default() };
        assert_eq!(find(VISITS, "이용자 지원", required)[0].row.paragraph, 3);
    }

    #[test]
    fn a_budget_clause_limits_the_passages_and_the_numbers_shown() {
        let target =
            FiscalTarget { rank: 2, text: "2024년 예산 30억 원".into(), stage: Some(Stage::Budget) };
        let targets = HashMap::from([(1, target)]);
        let options = Options { fiscal_targets: Some(&targets), ..Options::default() };
        let document = "2023년 결산 20억 원, 2024년 예산 30억 원\n2023년 결산";
        let hits = find(document, "2023년 결산 20억 2024년 30억", options);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].matched, ["결산", "2024", "30억"]);
        assert_eq!(hits[0].fiscal_stage, Some(Stage::Budget));
    }

    #[test]
    fn a_dated_row_of_the_named_measure_comes_first() {
        let document = "연도 | 생산량\n2022 | 100\n2023 | 140\n\n생산량 생산량 2023년 전망";
        assert_eq!(paragraphs(document, "2023년 생산량은 100톤이다")[0], 3);
    }

    /// The other names of each hit: asked, found.
    fn names(document: &str, query: &str) -> Vec<Vec<[String; 2]>> {
        let names = |hit: Hit| hit.names.into_iter().map(|name| [name.asked, name.found]).collect();
        find(document, query, Options::default()).into_iter().map(names).collect()
    }

    fn matched(document: &str, query: &str) -> Vec<String> {
        find(document, query, Options::default()).remove(0).matched
    }

    fn scores(document: &str, query: &str) -> Vec<f64> {
        let wanted = terms(query);
        let mut rows = read_lines(document);
        let tables = mark_tables(&mut rows);
        let weights = match_words(&mut rows, &tables, &wanted, &[query]);
        let (question, options) = (Question::new(query, &wanted), Options::default());
        let merged = MergedCells::read(&rows, &wanted);
        let target = Target::Open;
        let search = Search { wanted: &wanted, rows, tables, merged, question, target, weights, options };
        (0..search.rows.len()).map(|row| search.word_score(row, None)).collect()
    }

    #[test]
    fn another_form_of_a_name_matches_and_is_reported() {
        for (document, query, asked, found) in [
            ("서울특별시 | 412", "서울의 시설", "서울", "서울특별시"),
            ("부산직할시 | 3,887", "부산시 인구", "부산시", "부산직할시"),
            ("전북특별자치도 | 109", "전라북도에서", "전라북도", "전북특별자치도"),
            ("전라남도 | 121", "전남도는", "전남도", "전라남도"),
            ("한국은행은 금리를 내렸다", "한은이", "한은", "한국은행"),
            ("LH 매입임대", "한국토지주택공사는", "한국토지주택공사", "LH"),
            ("대전직할시 | 1,136", "대전 인구", "대전", "대전직할시"),
            // A province without its last syllable, as the phrase search asks for it.
            ("전북특별자치도 | 109", "전라북", "전라북도", "전북특별자치도"),
        ] {
            assert_eq!(names(document, query), [[[asked, found]]], "{query}");
            assert_eq!(matched(document, query), [found.to_lowercase()], "{query}");
        }
    }

    #[test]
    fn an_equal_row_with_the_word_itself_comes_first() {
        assert_eq!(paragraphs("서울특별시 인구\n서울시 인구\n서울 인구", "서울 인구"), [3, 1, 2]);
        assert_eq!(paragraphs("부산 인구\n서울 인구\n서울특별시 인구", "서울특별시 인구"), [3, 2, 1]);
        // A row that prints both forms has the word itself.
        assert!(names("서울특별시(서울) 인구", "서울")[0].is_empty());
    }

    #[test]
    fn a_name_in_two_forms_counts_once() {
        let document = "과학기술정보통신부 조직\n과기정통부 조직\n기초연구 투자";
        let score = scores(document, "과학기술정보통신부(과기정통부) 기초연구");
        assert!(score[0] == score[1] && score[0] < score[2] + 0.01, "{score:?}");
        assert_eq!(matched("서울 인구", "서울특별시(서울시)"), ["서울"]);
    }

    #[test]
    fn other_rows_keep_their_score() {
        // The same rows, once with a word in the place of the name that is in no table.
        let document = "가상군 인구 12\n서울 인구 13\n서울 청년\n인구 14";
        let other = scores(&document.replace("가상군", "서울특별시"), "서울 인구");
        let plain = scores(document, "서울 인구");
        assert_eq!(plain[1..], other[1..]);
        assert!(plain[0] < other[0] && other[0] < other[1]);
    }

    #[test]
    fn a_name_that_means_other_things_matches_only_as_written() {
        for (document, query) in [
            ("광주광역시 등록 자동차", "경기 광주시 등록"),
            ("광주광역시 시내버스", "경기 광주의 버스"),
            ("대전광역시 전투 기록", "제2차 세계 대전"),
            ("광주 지하철", "광주광역시"),
            ("대전 지하철", "대전광역시"),
            ("고성군 산불", "고성"),
            ("공주시 야간 관람", "공주"),
            ("이천시 도자기", "이천"),
            ("진주시 수입액", "진주"),
            ("중구청 공실률", "중구"),
            ("세종특별자치시", "세종"),
            ("산업통상자원부 수출 대책", "산업통상부"),
            ("재정경제부 예산", "기획재정부"),
            ("강남대로 공사", "강남구"),
            ("남양주시 도로", "양주시"),
        ] {
            assert!(names(document, query).iter().all(Vec::is_empty), "{query}");
        }
        assert_eq!(names("산업통상부 대책\n산업통상자원부 대책", "산업부").concat().len(), 2);
    }

    #[test]
    fn a_table_is_read_the_same_with_another_form_in_its_heading() {
        let years = "2021 | 951 | 331\n2022 | 945 | 330\n2023 | 939 | 329\n2024 | 933 | 328";
        for extra in ["", "\n서울 인구 이동 2023년", "\n서울 인구 2023년\n인구 서울 2023년 전망"]
        {
            let table = |form: &str| format!("인구(만 명)\n연도 | {form} | 부산\n{years}{extra}");
            let query = "2023년 서울 인구는 939만 명이다";
            let (own, other) = (paragraphs(&table("서울"), query), paragraphs(&table("서울특별시"), query));
            assert_eq!(own[0], 5, "{extra}");
            assert_eq!(own, other, "{extra}");
            assert_eq!(names(&table("서울특별시"), query)[0], names("서울특별시", "서울")[0], "{extra}");
        }
    }

    #[test]
    fn another_form_hides_no_row() {
        // The table has no 2025, and the words of the question alone leave the document open.
        let document = "연도 | 서울특별시 | 부산\n2022 | 945 | 330\n2023 | 939 | 329\n\n서울의 2025년 인구";
        assert!(paragraphs(document, "2025년 서울 인구").contains(&4));
    }

    #[test]
    fn a_name_in_two_words_is_found() {
        assert_eq!(
            names("개인정보 보호위원회 처분 12건", "개인정보위 처분"),
            [[["개인정보위", "개인정보 보호위원회"]]]
        );
        assert_eq!(
            names("개인정보위 처분 12건", "개인정보 보호위원회 처분"),
            [[["개인정보 보호위원회", "개인정보위"]]]
        );
        assert_eq!(names("인권위 권고", "국가인권위 권고"), [[["국가인권위", "인권위"]]]);
    }

    #[test]
    fn the_answer_has_names_only_where_one_was_used() {
        let json = |query| serde_json::to_value(find("서울특별시 인구", query, Options::default())).unwrap();
        assert_eq!(json("서울")[0]["names"], serde_json::json!([{"asked": "서울", "found": "서울특별시"}]));
        assert!(json("서울특별시")[0].get("names").is_none());
    }
}

//! Passages that state a sum of public money at one stage of a budget.

use super::index::IndexedSource;
use super::says_when_or_which;
use crate::period::Period;
use crate::segments::subjects_of;
use crate::source::Source;
use crate::study;
use crate::terms::{Terms, Wanted, has_digit, terms};
use crate::wording::{PAST, is_office, keeps_records};
use journal_source::fiscal::{self, Clause, Stage};
use journal_source::js::{is_space, trim, unique};
use journal_source::names::Name;
use journal_source::re;

/// A clause of a source with its budget stage.
pub(super) struct BudgetPassage {
    clause: Clause,
    pub words: Terms,
    has_amount: bool,
}

/// Whether a clause states an amount, or a bare number under a heading that names the unit.
fn states_amount(text: &str, heading: &str) -> bool {
    let amount = re!(
        r"\d[\d,.]*\s*(?:[십백천만억조]+\s*)?(?:원|%|퍼센트)|\d[\d,.]*\s*[억조](?=\s|[.,]|$)|(?:전액\s*삭감|전액\s*불용|영\s*원)"
    );
    let date = re!(r"\d+\s*(?:회계연도|년도|년|분기|월|일|쪽)");
    let unit_in_heading = re!(r"(?:단위\s*[:：]?\s*[(（]?\s*|[(（]\s*)(?:[십백천만억조]+\s*)?원");
    let final_number = re!(r"\d[\d,.]*\s*$");
    amount.test(text)
        || (unit_in_heading.test(heading)
            && final_number.test(trim(&date.replace_all(text, |_| String::new()))))
}

/// Whether a text gives an execution rate beside its name: 집행률 88.2%. In a table the figure stands
/// in another cell, which only `fiscal_table` can find.
fn states_rate(text: &str) -> bool {
    re!(r"집행\s*[률율][^\t|\r\n\d]{0,20}\d[\d.,]*\s*(?:[%％]|퍼센트)").test(text)
}

/// Whether a text gives a rate that is not reached yet: 집행률 목표 90%, 집행률은 90%로 예상된다. Not
/// 집행률은 88.2%로 목표치를 밑돌았다 or 집행률은 당초 계획을 웃도는 91.3%다.
fn plans(text: &str) -> bool {
    const PLAN: &str = "(?:목표|계획|예정|예상|전망)";
    const COMPARED: &str = "치?(?:[을를에]|보다)";
    re!(format!(
        r"{PLAN}\s*집행\s*[률율]|집행\s*[률율]\s*{PLAN}|집행\s*[률율][^\d]{{0,20}}{PLAN}(?!{COMPARED})|[%％][를로에]?\s*(?:(?:이를|달할|될)\s+)?(?:목표로|(?:계획|예정|예상|전망)(?!{COMPARED}))"
    ))
    .test(text)
}

/// When an execution rate was reached, as a claim or a source names it.
struct RateTime {
    years: Vec<String>,
    half: Option<String>,
}

impl RateTime {
    /// '23년, 23년 and FY2023 are 2023. In 전년보다 높다 the year only tells what the rate is compared with.
    fn read(text: &str) -> Self {
        let text = re!(
            r"FY\s?(?:20)?(\d{2})(?!\d)|(?<!\d)['‘’]?(\d{2})\s*(?:회계\s*연도|년)(?!\s*(?:만|간|째|동안))"
        )
        .replace_all(text, |year| format!("20{}년 ", year.get(1).or(year.get(2)).unwrap_or_default()));
        let text = re!(r"(?:전년도?|지난해|작년)(?:\s*같은\s*기간)?\s*(?:보다|대비|에\s*비해|수준)")
            .replace_all(&text, |_| String::new());
        let half = re!(r"[상하]반기").exec(&text).map(|half| half.all().to_owned());
        Self { years: fiscal::years(&text), half }
    }

    /// Whether the years of a source can be those of this claim. 지난해 in an article can be any
    /// year with a number. In a source it is not the year that the claim names.
    fn fits(&self, years: &[String]) -> bool {
        let numbers =
            |years: &[String]| years.iter().all(|year| year.starts_with(|ch: char| ch.is_ascii_digit()));
        self.years.is_empty()
            || self.years.iter().any(|year| years.contains(year))
            || !numbers(&self.years) && numbers(years)
    }
}

fn budget_passages(source: &Source) -> Vec<BudgetPassage> {
    let heading = source.heading();
    let mut passages: Vec<_> = fiscal::clauses(&source.excerpt)
        .into_iter()
        .map(|clause| BudgetPassage {
            words: terms(&clause.text, true),
            has_amount: states_amount(&clause.text, &heading),
            clause,
        })
        .collect();
    if passages.iter().any(|passage| passage.clause.stage.is_some()) {
        return passages;
    }
    let header_stage = fiscal::request(&source.locator).or_else(|| fiscal::request(source.title()));
    let other_stage = re!(
        r"예정|계획|전망|미정|미공개|아직|보류|부결|예상|요구|요청|제출안|정부안|본예산|의결|승인|확정|가결|집행|지출|지급|결산|공개되지|않|못했|아니|아닌|취소|무산"
    );
    // A labeled table can omit its measure in an individual amount cell.
    // A cover title alone also appears on forecasts and withheld figures.
    for passage in &mut passages {
        let text = &passage.clause.text;
        let other_measure = header_stage == Some(Stage::Spent)
            && (fiscal::other_execution_measure(text) || fiscal::other_execution_measure(&source.locator));
        if passage.has_amount && !other_measure && !other_stage.test(text) {
            passage.clause.stage = header_stage;
        }
    }
    passages
}

/// The amount that a claim asks about.
pub(super) struct BudgetQuestion<'c> {
    pub stage: Stage,
    /// Whether the claim states or asks for an amount. 의회가 예산안을 의결했다 only tells of the vote,
    /// and the minutes without any amount show it.
    pub wants_amount: bool,
    period: Period,
    rate_time: RateTime,
    /// Whether the claim is about a rate that is only planned.
    planned: bool,
    /// The forms of one name, or nothing when the claim names no project.
    projects: Vec<String>,
    /// The words that identify the amount when the claim names no project.
    subject: Vec<Wanted<'c>>,
}

/// The words of a claim that say what the money is for.
fn subject_words(claim: &Terms) -> Vec<Wanted<'_>> {
    let budget_vocabulary = re!(
        r"^(?:사업|항목|규모|금액|총액|부처|국회|정부|의회|요구|신청|제출|의결|배정|편성|확정|예산|본예산|결산|집행|지출|실적|실제|당초|년도|회계연도|전년|작년|금년|지난해|올해|내년|대비|얼마|원(?:이다|이었다|이었다고|인가|입니까)|늘었다|줄었다|사업비)(?:안|서|액|본|액수|된|한|도|비|량)?$"
    );
    claim
        .wanted()
        .into_iter()
        .filter(|Wanted { word, .. }| {
            !says_when_or_which(word)
                && !has_digit(word)
                && !budget_vocabulary.test(word)
                && fiscal::stages(word).is_empty()
        })
        .collect()
}

fn without_dots(text: &str) -> String {
    text.replace(['·', 'ㆍ', '・'], "")
}

/// Whether a text without spaces and dots has every word of one form of a project name.
fn names_project(compact: &str, projects: &[String]) -> bool {
    projects.iter().any(|project| project.split(' ').all(|part| compact.contains(part)))
}

/// How a claim names the budget of its execution rate.
struct RateNames {
    /// The part of the text that can hold the name of a project.
    naming: String,
    /// The words before 집행률.
    before: Terms,
    /// The words after 집행률 that name the budget: 91.3%로 하늬시가 가장 높았다. There are none when a name
    /// stands before it. Then they tell of the rate (전년보다 오른 91.3%, 91.3%로 도내 1위를 차지했다) or of
    /// something else (불용액은 312억원이었다).
    after: Vec<String>,
    time: RateTime,
}

impl RateNames {
    fn read(text: &str) -> Option<Self> {
        let rate = re!(r"집행\s*[률율](?:은|는|이|가|도|의)?").exec(text)?;
        let (opening, tail) = (&text[..rate.start()], rate.rest());
        let is_name =
            |word: &str| is_office(word) || keeps_records(word) || Name::of(word, &[text]).is_some();
        let figure = re!(r"\d\s*(?:[%％]|퍼센트)(?!\s*(?:포인트|p))").exec(tail);
        let (describing, behind) = tail.split_at(figure.map_or(0, |figure| figure.end()));
        // Not the next clause: 91.3%였고 불용액은 312억원이었다.
        let next =
            re!(format!(r"^[,，]|(?:[{}](?:고|으며|지만|으나)|이고|이며)[,，]?\s", *PAST)).exec(behind);
        let behind = &behind[..next.map_or(behind.len(), |next| next.start())];
        // The rate of one among others: 정부 예산 집행률은 91.3%로 하늬부가 가장 높았다, 정부 예산 집행률이 가장
        // 높은 곳은 하늬부로 91.3%였다.
        let best = re!(r"([가-힣]+)[이가]\s+(?:가장|제일|최고|최저|1위)").exec(behind);
        let one_of_them = best.and_then(|best| best.get(1)).is_some_and(is_name)
            || re!(r"^\s*(?:가장|제일)\s+[가-힣]+은\s+[가-힣]+[은이]\s").test(tail);
        // The time of the rate stands before it, too: 2025년 집행률은 지난해 88%에서 91.3%로 올랐다.
        let (own, whole) = (RateTime::read(opening), RateTime::read(text));
        let years = if own.years.is_empty() { whole.years } else { own.years };
        let time = RateTime { years, half: own.half.or(whole.half) };
        if let Some(before) = named_before(opening, is_name).filter(|_| !one_of_them) {
            return Some(Self { before: terms(&before, false), naming: before, after: vec![], time });
        }
        // Without a subject the words behind the figure tell of the rate, but an office is a name:
        // 91.3%로 하늬시에서 가장 높았다.
        let mut after = terms(&subjects_of(describing).join(" "), false).ordered;
        after.extend(terms(describing, false).ordered.into_iter().filter(|word| is_office(word)));
        let all = !subjects_of(behind).is_empty();
        after.extend(terms(behind, false).ordered.into_iter().filter(|word| all || is_office(word)));
        if after.iter().any(|word| is_office(word)) {
            after.retain(|word| !["곳은", "곳이"].contains(&word.as_str()));
        }
        Some(Self { before: terms(opening, false), naming: text.to_owned(), after, time })
    }

    fn asks_for(&self, word: &str) -> bool {
        const OTHERS: [&str; 7] = ["전체", "평균", "퍼센트", "가장", "말까지", "보면", "결과"];
        !word.ends_with('다')
            && !OTHERS.contains(&word)
            && (self.before.has(word) || self.after.iter().any(|named| named == word))
    }
}

/// The words before 집행률 that name an office or a project, from the first name on: 하늬시의 예산 in
/// 9월 말까지 하늬시의 예산 집행률. A lead such as 시의회 자료를 보면 or 감사원 감사 결과 leaves only its places.
fn named_before(opening: &str, is_name: impl Fn(&str) -> bool) -> Option<String> {
    let lead = re!(r"^.*\s(?:(?:살펴)?보면|따르면|의하면|결과)[,，]?\s").exec(opening);
    let (lead, rest) = opening.split_at(lead.map_or(0, |lead| lead.end()));
    let lead = terms(lead, false).ordered;
    let is_place = |word: &str| is_office(word) && word.ends_with(['시', '군', '구', '도']);
    let places = lead.iter().map(String::as_str).filter(|word| is_place(word));
    let rest: Vec<_> = rest.split_whitespace().collect();
    let first = if fiscal::project_forms(&rest.join(" "), |_| None).is_empty() {
        rest.iter().position(|word| terms(word, false).ordered.iter().any(|word| is_name(word)))
    } else {
        Some(0)
    };
    let first = first.map(|first| {
        // The books of 여수시 do not name its province, so 전남 여수시 asks for 여수시 alone. These three
        // names are each that of two places.
        let next = rest.get(first + 1).map(|word| terms(word, false).ordered).unwrap_or_default();
        let clear =
            |word: &String| is_place(word) && !["고성군", "강서구", "광주시"].contains(&word.as_str());
        if next.first().is_some_and(clear) && is_name(rest[first]) {
            return first + 1;
        }
        // 경기 광주시, but not 경기 침체로 하늬시의.
        first - usize::from(first > 0 && rest[first - 1] == "경기")
    });
    let named: Vec<_> = places.chain(rest[first.unwrap_or(0)..].iter().copied()).collect();
    (first.is_some() || lead.iter().any(|word| is_place(word))).then(|| named.join(" "))
}

impl<'c> BudgetQuestion<'c> {
    /// `None` when the text does not ask about a budget stage.
    pub fn read(text: &str, claim: &'c Terms) -> Option<Self> {
        let rate = if study::is_measured() { None } else { RateNames::read(text) };
        let stage = if rate.is_some() { Stage::ExecutionRate } else { fiscal::request(text)? };
        let named = rate.as_ref().map_or(text, |rate| rate.naming.as_str());
        let projects = fiscal::project_forms(named, |word| Name::of(word, &[text]));
        let mut subject = if projects.is_empty() { subject_words(claim) } else { vec![] };
        if let Some(rate) = &rate {
            subject.retain(|wanted| rate.asks_for(wanted.word));
        }
        let wants_amount =
            study::is_measured() || states_amount(text, "") || re!(r"얼마|금액|규모").test(text);
        Some(Self {
            stage,
            wants_amount,
            period: Period::fiscal(text),
            rate_time: rate.map_or_else(|| RateTime::read(text), |rate| rate.time),
            planned: plans(text),
            projects,
            subject,
        })
    }

    /// Whether a source states the execution rate of the claim. The time beside the rate counts first,
    /// then that in the excerpt, the locator and the title. A source without any time fits.
    pub fn finds_rate(&self, source: &Source) -> bool {
        let whole = [source.excerpt.as_str(), &source.locator, source.title()].map(RateTime::read);
        fiscal::clauses(&source.excerpt).iter().any(|clause| {
            let own = RateTime::read(&clause.text);
            let times = || std::iter::once(&own).chain(&whole);
            let years = times().map(|time| &time.years).find(|years| !years.is_empty());
            let half = times().find_map(|time| time.half.as_ref());
            states_rate(&clause.text)
                && plans(&clause.text) == self.planned
                && years.is_none_or(|years| self.rate_time.fits(years))
                && self.rate_time.half.as_ref().zip(half).is_none_or(|(own, other)| own == other)
        })
    }

    /// Whether the source is about the same project or subject.
    pub fn same_subject(&self, candidate: &IndexedSource) -> bool {
        if self.projects.is_empty() {
            return self.subject.iter().all(|wanted| candidate.words.finds(wanted));
        }
        names_project(&without_dots(&candidate.compact), &self.projects)
    }

    fn matches(&self, passage: &BudgetPassage, candidate: &IndexedSource, heading: &str) -> bool {
        if passage.clause.stage != Some(self.stage) || (self.wants_amount && !passage.has_amount) {
            return false;
        }
        if self.projects.is_empty() {
            let mut subject = self.subject.iter();
            return subject.all(|wanted| candidate.heading.finds(wanted) || passage.words.finds(wanted));
        }
        let own = passage.clause.project.as_deref().unwrap_or_default();
        let parts = self.projects.iter().flat_map(|project| project.split(' '));
        let part_of_project = |part: &str| part.is_empty() || parts.clone().any(|p| p == part);
        let compact = without_dots(&format!("{heading} {} {own}", passage.clause.text)).replace(is_space, "");
        own.split(' ').all(part_of_project) && names_project(&compact, &self.projects)
    }

    /// The passages that state the wanted amount for the wanted period.
    ///
    /// A document can cite last year's approved sum next to this year's request, so
    /// dates belong to the passage that actually names each measure.
    pub fn passages<'s>(&self, candidate: &'s IndexedSource) -> Vec<&'s BudgetPassage> {
        let source = candidate.source;
        let heading = source.heading();
        let all = candidate.budget_passages.get_or_init(|| budget_passages(source));
        let passages: Vec<_> =
            all.iter().filter(|passage| self.matches(passage, candidate, &heading)).collect();
        if passages.is_empty() {
            return vec![];
        }
        let texts: Vec<_> = passages.iter().map(|passage| passage.clause.text.as_str()).collect();
        let named = Period {
            years: unique(passages.iter().flat_map(|passage| passage.clause.years.iter().cloned())),
            ..Period::fiscal(&texts.join(" "))
        };
        let (locator, title) = (Period::fiscal(&source.locator), Period::fiscal(source.title()));
        let wanted = self.period.parts();
        let covers_period = wanted.iter().enumerate().all(|(i, wanted)| {
            let available = [&named, &locator].map(|period| period.parts()[i]);
            let available = available.into_iter().find(|part| !part.is_empty()).unwrap_or(title.parts()[i]);
            wanted.iter().all(|value| available.contains(value))
        });
        if !covers_period {
            return vec![];
        }
        // A multi-year source can answer the question while its other figures are irrelevant.
        let in_period = |passage: &&BudgetPassage| {
            let own = Period { years: passage.clause.years.clone(), ..Period::fiscal(&passage.clause.text) };
            wanted.iter().enumerate().all(|(i, wanted)| {
                wanted.is_empty()
                    || named.parts()[i].is_empty()
                    || wanted.iter().any(|value| own.parts()[i].contains(value))
            })
        };
        passages.into_iter().filter(in_period).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::index::Index;
    use super::*;

    fn found(claim: &str, locator: &str, excerpt: &str) -> Option<usize> {
        let words = terms(claim, false);
        let sources = [Source { locator: locator.into(), excerpt: excerpt.into(), ..Source::default() }];
        let index = Index::new(&sources);
        Some(BudgetQuestion::read(claim, &words)?.passages(&index.sources[0]).len())
    }

    #[test]
    fn a_bare_number_needs_a_unit_in_the_heading() {
        assert!(states_amount("결산액 7억 원", "") && states_amount("결산액 700", "단위: 백만원"));
        assert!(!states_amount("결산액 700", "") && !states_amount("결산 2024년", "단위: 원"));
    }

    #[test]
    fn the_stage_and_the_year_must_match() {
        let claim = "2024년 도서관 결산액은 7억 원이다.";
        assert_eq!(found(claim, "결산서", "2024년 도서관 결산액 7억 원"), Some(1));
        assert_eq!(found(claim, "결산서", "2023년 도서관 결산액 7억 원"), Some(0));
        assert_eq!(found(claim, "예산서", "2024년 도서관 요구액 7억 원"), Some(0));
        assert_eq!(found("도서관이 문을 열었다.", "", ""), None);
    }

    #[test]
    fn a_claim_without_an_amount_needs_none_in_the_source() {
        let minutes = "2027년도 예산안은 원안대로 가결되었음을 선포합니다";
        assert_eq!(found("시의회는 2일 예산안을 의결했다.", "시의회 회의록", minutes), Some(1));
        assert_eq!(found("시의회는 예산안 300억 원을 의결했다.", "시의회 회의록", minutes), Some(0));
        assert_eq!(found("시의회는 2일 예산안을 의결했다.", "시의회 자료", "예산안을 제출했다"), Some(0));
    }

    #[test]
    fn a_project_is_known_by_the_other_forms_of_its_names() {
        let claim = "2024년 복지부 돌봄 사업의 결산액은 7억 원이다.";
        assert_eq!(found(claim, "", "2024년 복지부 돌봄 사업의 결산액은 7억 원이다"), Some(1));
        assert_eq!(found(claim, "", "2024년 보건복지부 돌봄 사업의 결산액은 7억 원이다"), Some(1));
        assert_eq!(found(claim, "", "2024년 교육부 돌봄 사업의 결산액은 7억 원이다"), Some(0));
    }
}

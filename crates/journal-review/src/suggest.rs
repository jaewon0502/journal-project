//! Finds registered sources worth comparing with a passage.

mod budget;
mod caution;
mod index;

use crate::json::compare;
use crate::period::Period;
use crate::phase::{Phase, agreement, budget_phase, claim_phase, revision_phase};
use crate::source::Source;
use crate::study;
use crate::terms::{Terms, Wanted, has_digit, terms};
use crate::triage::reports_speech;
use budget::BudgetQuestion;
pub(crate) use index::Index;
use index::IndexedSource;
use journal_source::fiscal::{self, Stage};
use journal_source::fiscal_table::{self, AmountMatch, RateMatch};
use journal_source::js::{length, unique};
use journal_source::re;
use serde::{Deserialize, Serialize};

/// The most sources that a passage shows.
const SHOWN: usize = 4;

/// Words that say when or which, and never what a text is about.
fn says_when_or_which(word: &str) -> bool {
    ["올해", "지난해", "내년", "최종", "확정", "자료", "기준", "공개", "현재", "대상", "해당", "실제"]
        .contains(&word)
}

/// A registered source worth comparing with a passage, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceMatch {
    pub id: String,
    pub reason: String,
}

pub(crate) struct Suggestion {
    pub candidates: Vec<SourceMatch>,
    pub caution: Option<String>,
}

/// How well a source answers a question about a sum of public money. Later is better.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum BudgetFit {
    None,
    SameSubject,
    /// A passage states the wanted amount, or the vote when the claim has no amount.
    Passage,
    /// A stored table has the wanted cell.
    Cell,
}

struct Match<'s> {
    id: &'s str,
    reason: String,
    score: f64,
    /// The source names another period or another title.
    conflict: bool,
    fit: BudgetFit,
}

fn table(source: &Source) -> fiscal_table::Source<'_> {
    fiscal_table::Source { locator: &source.locator, excerpt: &source.excerpt }
}

/// Suggest sources for a passage and say what is missing.
pub(crate) fn suggest(text: &str, index: &Index) -> Suggestion {
    let mut suggestion = suggest_sources(text, index);
    if !suggestion.candidates.is_empty() {
        let own = caution::source_caution(text, &index.sources);
        suggestion.caution = own.or(suggestion.caution);
    }
    suggestion
}

fn suggest_sources(text: &str, index: &Index) -> Suggestion {
    if reports_speech(text) {
        return suggest_by_words(text, index, true);
    }
    match fiscal_table::registered_rate_question(text) {
        Some(ask) => suggest_rate(text, &ask, index),
        None => suggest_by_words(text, index, false),
    }
}

/// Suggest tables with the execution rate that a passage asks about, or else a source that states
/// the rate of the same project and year in a sentence.
fn suggest_rate(text: &str, ask: &fiscal_table::RateQuestion, index: &Index) -> Suggestion {
    let (mut candidates, mut bases) = (vec![], vec![]);
    for IndexedSource { source, .. } in &index.sources {
        let RateMatch::Compatible { value, unit, basis } = ask.compare(table(source)) else { continue };
        bases.push(basis.unwrap_or_default());
        let reason = format!("원표의 집행률 · {value} (단위 {unit}) · {}", source.locator);
        candidates.push(SourceMatch { id: source.id.clone(), reason });
    }
    let bases = unique(bases);
    let none = |caution: &str| Suggestion { candidates: vec![], caution: Some(caution.to_owned()) };
    if bases.len() > 1 {
        return none(
            "등록 자료들의 집행률 분모가 서로 다르거나 일부 표에 빠져 있습니다. 기사에서 어느 예산을 기준으로 삼았는지 확인하세요.",
        );
    }
    if candidates.is_empty() && !index.sources.is_empty() {
        let by_words = (!study::is_measured()).then(|| suggest_by_words(text, index, false));
        if let Some(stated) = by_words.filter(|found| !found.candidates.is_empty() && found.caution.is_none())
        {
            return stated;
        }
        return none(
            "등록 자료에서 이 사업의 회계연도와 집행률 기준이 일치하는 셀을 특정하지 못했습니다. 원자료의 행과 분모를 확인하세요.",
        );
    }
    let no_basis = "선택한 집행률 열에 분모가 적혀 있지 않습니다. 원표 주석에서 기준 예산을 확인하세요.";
    candidates.truncate(SHOWN);
    Suggestion { candidates, caution: bases.contains(&String::new()).then(|| no_basis.to_owned()) }
}

/// The first few words, as a list. A name that the source prints in another form has both.
fn listed(words: &[&Wanted], source: &Terms) -> String {
    let shown = |wanted: &&Wanted| match wanted.name.zip(source.other_form(wanted)) {
        Some((name, found)) => format!("{}(자료에는 {found})", name.form),
        None => wanted.word.to_owned(),
    };
    words.iter().take(4).map(shown).collect::<Vec<_>>().join(", ")
}

/// What a passage says, for comparing it with each source.
struct Claim<'c> {
    text: &'c str,
    words: Vec<Wanted<'c>>,
    phase: Option<Phase>,
    revision: Option<Phase>,
    budget: Option<Phase>,
    /// `None` when the passage names an interval.
    period: Option<Period>,
    /// The word that the passage names in each title slot of the index.
    title_words: Vec<Option<Wanted<'c>>>,
    /// The longer quotations of a passage that reports speech.
    quotes: Vec<&'c str>,
    question: Option<BudgetQuestion<'c>>,
}

impl<'c> Claim<'c> {
    fn read(text: &'c str, words: &'c Terms, index: &'c Index, speech: bool) -> Self {
        let quoted = if speech { re!(r#"“([^”]+)”|"([^"]+)""#).match_all(text) } else { vec![] };
        let quotes = quoted.iter().filter_map(|m| m.get(1).or(m.get(2))).filter(|quote| length(quote) >= 6);
        Self {
            text,
            words: words.wanted(),
            phase: claim_phase(text),
            revision: revision_phase(text),
            budget: budget_phase(text),
            period: Period::read(text),
            title_words: index.asked(words),
            quotes: quotes.collect(),
            question: if speech { None } else { BudgetQuestion::read(text, words) },
        }
    }

    /// `None` when the source shares nothing but figures and dates.
    fn compare<'s>(&self, candidate: &'s IndexedSource) -> Option<Match<'s>> {
        let source = candidate.source;
        let telling =
            |word: &&str| re!(r"\p{L}").test(word) && !re!(r"^\d").test(word) && !says_when_or_which(word);
        let exact = source.excerpt.contains(self.text)
            || (length(&source.excerpt) >= 6 && self.text.contains(source.excerpt.as_str()));
        let common = self.common(candidate);
        if !exact && !common.iter().any(|wanted| telling(&wanted.word)) {
            return None;
        }
        let mut found = Match {
            id: &source.id,
            reason: if exact {
                "입력 문장과 같은 구절".to_owned()
            } else {
                format!("함께 나온 표현 · {}", listed(&common, &candidate.words))
            },
            score: self.score(candidate, &common, exact),
            conflict: self.conflicts(candidate),
            fit: BudgetFit::None,
        };
        let question = self.question.as_ref().filter(|ask| !found.conflict && ask.same_subject(candidate));
        let Some(ask) = question else { return Some(found) };
        if ask.stage == Stage::ExecutionRate {
            found.fit = if ask.finds_rate(source) { BudgetFit::Passage } else { found.fit };
            return Some(found);
        }
        let passages = ask.passages(candidate);
        found.fit = if passages.is_empty() { BudgetFit::SameSubject } else { BudgetFit::Passage };
        if found.fit == BudgetFit::Passage {
            let in_passage = |wanted: &&Wanted| passages.iter().any(|passage| passage.words.finds(wanted));
            let common: Vec<_> = common.into_iter().filter(in_passage).collect();
            found.reason = format!("예산 단계 · {}", fiscal::label(ask.stage));
            if !common.is_empty() {
                found.reason += &format!(" / 해당 구절과 겹친 표현 · {}", listed(&common, &candidate.words));
            }
        }
        Some(found)
    }

    /// The words that the source has too, or names in another form.
    fn common(&self, candidate: &IndexedSource) -> Vec<&Wanted<'c>> {
        let (own, others): (Vec<_>, Vec<_>) =
            self.words.iter().enumerate().partition(|(_, wanted)| candidate.words.has(wanted.word));
        let mut common = own;
        // 과학기술정보통신부(과기정통부) in a passage names one institution, which counts once.
        for (place, wanted) in others {
            let is_new = || !common.iter().any(|(_, known)| known.is_same(wanted));
            if candidate.words.other_form(wanted).is_some() && is_new() {
                common.push((place, wanted));
            }
        }
        common.sort_by_key(|(place, _)| *place);
        common.into_iter().map(|(_, wanted)| wanted).collect()
    }

    fn score(&self, candidate: &IndexedSource, common: &[&Wanted], exact: bool) -> f64 {
        let IndexedSource { source, heading, .. } = candidate;
        // Absolute figure agreement is weak evidence. A conflicting figure can answer the same question.
        let weight = |wanted: &&Wanted| {
            let weight = (if has_digit(wanted.word) { 0.5 } else { 1.0 })
                + (if heading.finds(wanted) { 0.75 } else { 0.0 });
            // The same words as written come before another form of a name.
            if candidate.words.has(wanted.word) { weight } else { weight * 0.9 }
        };
        let speech_record = re!(r"발언|속기|녹취|회의록|연설|회견|인터뷰|성명|입장문|답변서");
        let quoted_speech = self.quotes.iter().any(|quote| source.excerpt.contains(quote))
            && speech_record.test(&source.heading());
        let several = common.len() >= 2;
        let mut agreed = 0;
        if several {
            agreed += 3 * agreement(self.phase, candidate.phase);
            agreed += 2 * agreement(self.revision, candidate.revision);
        }
        if several || common.iter().any(|wanted| heading.finds(wanted)) {
            agreed += 3 * agreement(self.budget, candidate.budget);
        }
        common.iter().map(weight).sum::<f64>()
            + f64::from(agreed)
            + if exact || quoted_speech { 4.0 } else { 0.0 }
    }

    /// Whether the source is about another period, or about what another title names.
    fn conflicts(&self, candidate: &IndexedSource) -> bool {
        let mut named = candidate.title_slots.iter().filter_map(|slot| self.title_words[*slot]);
        let periods = self.period.as_ref().zip(candidate.period.as_ref());
        periods.is_some_and(|(own, other)| own.conflicts(other))
            || named.any(|wanted| !candidate.words.finds(&wanted))
    }
}

/// Whether the sources show that a budget was rejected, put off or only tabled, and none that it was
/// passed. A passage that itself tells of such an end agrees with them.
fn no_vote(text: &str, index: &Index, matches: &[Match]) -> bool {
    let open = re!("부결|보류|상정");
    let passed = re!("가결|의결|통과|확정");
    let matched = |found: &&IndexedSource| matches.iter().any(|other| other.id == found.source.id);
    let excerpts = || index.sources.iter().filter(matched).map(|found| found.source.excerpt.as_str());
    !open.test(text)
        && excerpts().any(|excerpt| open.test(excerpt))
        && !excerpts().any(|excerpt| passed.test(excerpt))
}

/// Suggest sources that share words with a passage.
fn suggest_by_words(text: &str, index: &Index, speech: bool) -> Suggestion {
    let words = terms(text, false);
    let claim = Claim::read(text, &words, index, speech);
    let cell_question = if speech { None } else { fiscal_table::registered_amount_question(text) };
    let (mut matches, mut excluded_cell) = (Vec::<Match>::new(), false);
    for candidate in &index.sources {
        let source = candidate.source;
        match cell_question.as_ref().and_then(|ask| ask.compare(table(source))) {
            Some(AmountMatch::Compatible { cell }) => {
                let position = &cell.position;
                let reason = format!(
                    "저장한 표의 {} · 원문 표기 {} (단위 {}) · {}",
                    position.heading, position.value, cell.unit, source.locator
                );
                matches.push(Match {
                    id: &source.id,
                    reason,
                    score: 0.0,
                    conflict: false,
                    fit: BudgetFit::Cell,
                });
            }
            Some(AmountMatch::Incompatible) => excluded_cell = true,
            None => matches.extend(claim.compare(candidate)),
        }
    }
    matches.sort_by(|a, b| {
        (a.conflict.cmp(&b.conflict))
            .then(b.fit.cmp(&a.fit))
            .then(b.score.total_cmp(&a.score))
            .then_with(|| compare(a.id, b.id))
    });
    let caution = match &claim.question {
        Some(ask)
            if (ask.wants_amount || ask.stage == Stage::Approved && no_vote(text, index, &matches))
                && !matches.is_empty()
                && matches.iter().all(|m| m.fit < BudgetFit::Passage) =>
        {
            Some(fiscal::gap(ask.stage))
        }
        _ if matches.is_empty() && excluded_cell => Some(
            "등록한 표의 원문에서 이 연도·항목·예산 단계의 셀을 특정할 수 없습니다. 원표에서 열을 확인하세요.".into(),
        ),
        _ => None,
    };
    let shown = matches.into_iter().take(SHOWN);
    Suggestion {
        candidates: shown.map(|m| SourceMatch { id: m.id.to_owned(), reason: m.reason }).collect(),
        caution,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(id: &str, title: &str, excerpt: &str) -> Source {
        Source {
            id: id.into(),
            title: Some(title.into()),
            locator: "1쪽".into(),
            excerpt: excerpt.into(),
            ..Source::default()
        }
    }

    fn ids(text: &str, sources: &[Source]) -> Vec<String> {
        suggest(text, &Index::new(sources)).candidates.into_iter().map(|m| m.id).collect()
    }

    #[test]
    fn the_source_with_the_same_words_comes_first() {
        let sources = [
            source("a", "도로 현황", "도로 정비"),
            source("b", "도서관 현황", "도서관 이용자는 50명이다"),
            source("c", "도서관 현황", "도서관 휴관"),
        ];
        assert_eq!(ids("도서관 이용자는 50명이다.", &sources), ["b", "c"]);
    }

    #[test]
    fn a_source_for_another_year_or_place_comes_last() {
        let sources = [
            source("a", "2023년 북구 도서관 이용자", "이용자 50명"),
            source("b", "2024년 남구 도서관", "이용자"),
        ];
        assert_eq!(ids("2024년 도서관 이용자는 50명이다.", &sources), ["b", "a"]);
    }

    #[test]
    fn a_budget_question_without_an_answer_has_a_caution() {
        let sources = [source("a", "도서관 사업", "도서관 요구액 7억 원")];
        let suggestion = suggest("도서관 결산액은 7억 원이다.", &Index::new(&sources));
        assert_eq!(suggestion.candidates.len(), 1);
        assert_eq!(suggestion.caution, Some(fiscal::gap(fiscal::Stage::Spent)));
    }

    #[test]
    fn a_vote_without_an_amount_has_no_caution() {
        let sources = [source("a", "시의회 회의록", "예산안은 원안대로 가결되었음을 선포합니다")];
        let suggestion = suggest("시의회는 2일 예산안을 의결했다.", &Index::new(&sources));
        assert_eq!((suggestion.candidates.len(), suggestion.caution), (1, None));
        let suggestion = suggest("시의회는 예산안 300억 원을 의결했다.", &Index::new(&sources));
        assert_eq!(suggestion.caution, Some(fiscal::gap(Stage::Approved)));
    }

    #[test]
    fn minutes_that_reject_or_only_table_a_budget_do_not_show_the_vote() {
        let caution = |text: &str, excerpts: &[&str]| {
            let sources: Vec<_> = excerpts.iter().map(|excerpt| source(excerpt, "회의록", excerpt)).collect();
            suggest(text, &Index::new(&sources)).caution.is_some()
        };
        let (text, tabled) =
            ("시의회는 15일 내년도 예산안을 가결했다.", "제3항 2027년도 예산안을 상정합니다.");
        let (rejected, passed) = ("2027년도 예산안은 부결되었습니다.", "2027년도 예산안은 가결되었습니다.");
        assert!(caution(text, &[tabled]) && caution(text, &[rejected]) && caution(text, &[tabled, rejected]));
        assert!(!caution(text, &[passed]) && !caution(text, &[tabled, passed]));
        assert!(!caution(text, &["수정안은 부결되고 예산안은 원안대로 가결되었습니다."]));
        assert!(!caution("시의회는 예산안을 부결했다.", &[rejected]));
        assert!(!caution(text, &["2027년도 예산안 심사 자료"]));
    }

    #[test]
    fn a_stated_rate_comes_first_unless_it_is_of_another_year_or_project() {
        let sources = [
            source("a", "2026년 도서관 사업 만족도", "2026년 도서관 사업 이용자 3만 명"),
            source("b", "결산 자료", "2026년 도서관 사업 집행률 88.2%"),
        ];
        let text = "2026년 도서관 사업의 집행률은 88.2%였다.";
        let suggestion = suggest(text, &Index::new(&sources));
        assert_eq!((ids(text, &sources), suggestion.caution), (vec!["b".into(), "a".into()], None));
        let plain = [source("a", "결산 자료", "집행률은 평균 88.2%")];
        assert_eq!(suggest("지난해 집행률은 88.2%였다.", &Index::new(&plain)).caution, None);
        for excerpt in [
            "2026회계연도 도서관 사업 집행률 88.2%",
            "’26년 도서관 사업 집행률 88.2%",
            "2026년 도서관 사업 집행률은 88.2%로 목표치를 밑돌았다",
            "2026년 도서관 사업 결산. 집행률은 88.2%로 전년보다 2%포인트 높다",
        ] {
            assert_eq!(suggest(text, &Index::new(&[source("a", "", excerpt)])).caution, None, "{excerpt}");
        }
        for excerpt in [
            "2025년 도서관 사업 집행률 88.2%",
            "2026년 체육관 사업 집행률 88.2%",
            "2026년 도서관 사업 집행률(%)\t예산",
            "2025회계연도 도서관 사업 집행률 88.2%",
            "'25년 도서관 사업 집행률 88.2%",
            "전년도 도서관 사업 집행률 88.2%",
            "2026년 도서관 사업 집행률 목표는 88.2%",
            "2026년 도서관 사업 집행률은 88.2%에 이를 전망이다",
        ] {
            let suggestion = suggest(text, &Index::new(&[source("a", "결산 자료", excerpt)]));
            assert!(suggestion.candidates.is_empty() && suggestion.caution.is_some(), "{excerpt}");
        }
    }

    #[test]
    fn the_words_after_a_rate_name_no_budget() {
        let caution = |text: &str, excerpt: &str| {
            suggest(text, &Index::new(&[source("a", "결산 자료", excerpt)])).caution.is_some()
        };
        let own = "2025회계연도 하늬시 예산 집행률 91.3%";
        for end in [
            "였다",
            "로 집계됐다",
            "를 기록했다",
            "에 불과했다",
            "로 저조했다",
            "로 해솔시(88%)보다 높았다",
            "로 도내 1위를 차지했다",
            "로, 도내 평균 88.2%를 웃돌았다",
        ] {
            let text = format!("2025년 하늬시의 예산 집행률은 91.3%{end}.");
            assert!(!caution(&text, own), "{text}");
            assert!(caution(&text, "2025회계연도 해솔시 예산 집행률 91.3%"), "{text}");
            assert!(caution(&text, "2024회계연도 하늬시 예산 집행률 91.3%"), "{text}");
        }
        assert!(!caution("2025년 하늬시의 예산 집행률은 91.3퍼센트로 집계됐다.", own));
        // Here the budget is named after the figure.
        for text in [
            "2025년 집행률은 91.3%로 해솔시가 가장 높았다.",
            "2025년 집행률은 91.3%로 해솔시에서 가장 높았다.",
            "2025년 집행률이 가장 높은 곳은 해솔시로 91.3%였다.",
        ] {
            assert!(caution(text, own), "{text}");
            assert!(!caution(&text.replace("해솔", "하늬"), own), "{text}");
        }
    }

    #[test]
    fn the_words_that_describe_a_rate_are_not_asked_of_the_source() {
        let caution = |text: &str, excerpt: &str| {
            suggest(text, &Index::new(&[source("a", "결산 자료", excerpt)])).caution.is_some()
        };
        let own = "2025회계연도 하늬시 예산 집행률 91.3%, 불용액 312억원";
        for text in [
            "2025년 하늬시의 예산 집행률은 전년보다 2.1%포인트 오른 91.3%였다.",
            "2025년 하늬시의 예산 집행률은 전국 평균보다 높은 91.3%였다.",
            "2025년 하늬시의 예산 집행률은 역대 최고인 91.3%를 기록했다.",
            "2025년 하늬시의 예산 집행률은 목표치를 웃도는 91.3%였다.",
            "2025년 하늬시의 예산 집행률은 당초 계획을 밑도는 91.3%였다.",
            "2025년 하늬시의 예산 집행률은 91.3%로 예상보다 낮았다.",
            "결산서를 보면 2025년 하늬시의 예산 집행률은 91.3%였다.",
            "감사 결과 2025년 하늬시의 예산 집행률은 91.3%였다.",
            "시의회 자료를 보면 2025년 하늬시의 예산 집행률은 91.3%였다.",
            "경기 침체 여파로 2025년 하늬시의 예산 집행률은 91.3%였다.",
            "2025년 9월 말까지 하늬시의 예산 집행률은 91.3%였다.",
            "2025년 도내 시군 가운데 하늬시의 예산 집행률은 91.3%였다.",
            "하늬시 결산 현황을 보면 2025년 예산 집행률은 91.3%였다.",
            "2025년 하늬시의 예산 집행률은 전년(93.4%)보다 떨어진 91.3%였다.",
            "2025년 하늬시의 예산 집행률은 지난해 93.4%에서 떨어진 91.3%였다.",
            "2025년 하늬시의 예산 집행률은 91.3%였고 불용액은 312억원이었다.",
            "2025년 하늬시의 예산 집행률은 91.3%, 해솔시는 88.2%였다.",
        ] {
            assert!(!caution(text, own), "{text}");
            assert!(caution(text, &own.replace("하늬", "솔빛")), "{text}");
            assert!(caution(text, &own.replace("2025", "2023")), "{text}");
        }
        let library = "2025년 도서관 건립 예산 집행률은 38%에 그쳤고 이월액은 12억원이었다.";
        assert!(!caution(library, "2025회계연도 도서관 건립 예산 집행률 38%"));
        assert!(caution(library, "2025회계연도 체육관 건립 예산 집행률 38%"));
        // The books of a city do not name its province, but two provinces have a county of one name.
        let city = "2025년 전남 여수시의 예산 집행률은 91.3%였다.";
        assert!(!caution(city, "2025회계연도 여수시 예산 집행률 91.3%"));
        assert!(caution(city, "2025회계연도 전남 순천시 예산 집행률 91.3%"));
        let county = "2025년 경남 고성군의 예산 집행률은 91.3%였다.";
        assert!(!caution(county, "2025회계연도 경남 고성군 예산 집행률 91.3%"));
        assert!(caution(county, "2025회계연도 강원 고성군 예산 집행률 91.3%"));
        let best = "2025년 정부 예산 집행률은 97.3%로 환경부가 가장 높았다.";
        assert!(!caution(best, "2025회계연도 정부 예산 집행률 환경부 97.3%"));
        assert!(caution(best, "2025회계연도 정부 예산 집행률 국방부 92.1%"));
        let best = "2025년 전남에서 예산 집행률이 가장 높은 곳은 신안군으로 94.8%였다.";
        assert!(!caution(best, "2025회계연도 전남 신안군 예산 집행률 94.8%"));
        assert!(caution(best, "2025회계연도 전남 완도군 예산 집행률 94.8%"));
        // A project stands before the rate, too.
        let project = "2025년 하늬시 도로 정비 사업의 집행률은 전국 평균보다 높은 91.3%였다.";
        assert!(!caution(project, "2025회계연도 하늬시 도로 정비 사업 집행률 91.3%"));
        assert!(caution(project, "2025회계연도 하늬시 하천 정비 사업 집행률 91.3%"));
        for planned in ["집행률 목표는 91.3%다", "집행률 목표를 91.3%로 잡았다", "집행률은 91.3%로 예상된다"]
        {
            assert!(caution(&format!("2025년 하늬시의 예산 {planned}."), own), "{planned}");
        }
    }

    #[test]
    fn a_figure_alone_is_not_a_shared_subject() {
        assert!(ids("참여자는 50명이다.", &[source("a", "", "50 기준")]).is_empty());
    }

    fn reasons(text: &str, sources: &[Source]) -> Vec<String> {
        suggest(text, &Index::new(sources)).candidates.into_iter().map(|m| m.reason).collect()
    }

    #[test]
    fn a_reason_shows_both_forms_of_a_name() {
        let sources = [source("a", "고령자 통계", "서울특별시 고령인구 비율 19.4%")];
        let shown = "함께 나온 표현 · 서울(자료에는 서울특별시), 고령인구, 비율, 19.4%";
        assert_eq!(reasons("서울의 고령인구 비율은 19.4%다.", &sources), [shown]);
        let sources = [source("a", "주택 통계", "LH 매입임대")];
        assert_eq!(
            reasons("한국토지주택공사가 매입임대를 늘렸다.", &sources),
            ["함께 나온 표현 · 한국토지주택공사(자료에는 LH), 매입임대"]
        );
    }

    #[test]
    fn the_source_with_the_name_as_written_comes_first() {
        let sources = [
            source("a", "통계", "서울특별시 고령인구"),
            source("b", "통계", "서울 고령인구"),
            source("c", "통계", "부산 고령인구"),
        ];
        assert_eq!(ids("서울의 고령인구가 늘었다.", &sources), ["b", "a", "c"]);
        assert_eq!(ids("서울특별시의 고령인구가 늘었다.", &sources), ["a", "b", "c"]);
    }

    #[test]
    fn a_name_in_two_forms_counts_once() {
        let sources = [
            source("a", "통계", "과기정통부 조직"),
            source("b", "통계", "기초연구 투자"),
            source("c", "통계", "과학기술정보통신부 조직"),
        ];
        let found = reasons("과학기술정보통신부(과기정통부)가 기초연구를 늘렸다.", &sources);
        // Sources with one common word each stand in the order of their ids.
        assert_eq!(
            found,
            ["과기정통부", "기초연구", "과학기술정보통신부"].map(|word| format!("함께 나온 표현 · {word}"))
        );
        let one = [source("a", "통계", "서울 인구")];
        assert_eq!(
            reasons("서울특별시(서울시)가 답했다.", &one),
            ["함께 나온 표현 · 서울특별시(자료에는 서울)"]
        );
        // The source has the second form itself.
        let own = [source("a", "통계", "서울시 인구")];
        assert_eq!(reasons("서울(서울시)의 인구가 늘었다.", &own), ["함께 나온 표현 · 서울시, 인구"]);
        assert_eq!(reasons("서울시(서울)의 인구가 늘었다.", &own), ["함께 나온 표현 · 서울시, 인구"]);
    }

    #[test]
    fn an_institution_of_others_is_not_suggested() {
        let sources =
            [source("a", "통계", "고용노동부 발표"), source("b", "통계", "중앙선거관리위원회 공고")];
        assert_eq!(ids("노동부가 밝혔다.", &sources), ["a"]);
        assert!(ids("미국 노동부가 밝혔다.", &sources).is_empty());
        assert_eq!(ids("선관위가 밝혔다.", &sources), ["b"]);
        assert!(ids("국민의힘 선관위가 밝혔다.", &sources).is_empty());
    }

    #[test]
    fn a_name_in_two_words_is_shown_as_printed() {
        let sources = [source("a", "통계", "개인정보 보호위원회 처분")];
        assert_eq!(
            reasons("개인정보위가 처분을 늘렸다.", &sources),
            ["함께 나온 표현 · 개인정보위(자료에는 개인정보 보호위원회), 처분"]
        );
    }

    #[test]
    fn titles_with_other_forms_are_no_conflict() {
        let sources = [
            source("a", "부산광역시 도서관 이용자", "이용자 50명, 도서관 이용자는 늘었다"),
            source("b", "서울특별시 도서관 이용자", "이용자"),
        ];
        assert_eq!(ids("서울 도서관 이용자는 50명이다.", &sources), ["b", "a"]);
        // The other city has more words in common, and still comes last.
        let sources = [
            source("a", "부산 도서관 이용자", "이용자 50명, 대출 실적"),
            source("b", "서울특별시 도서관 이용자", "휴관"),
            source("c", "서울 도서관 이용자", "휴관"),
        ];
        assert_eq!(ids("서울 도서관 이용자는 50명, 대출 실적은 90권이다.", &sources), ["c", "b", "a"]);
    }

    #[test]
    fn the_other_form_answers_a_budget_question() {
        let sources = [source("a", "결산서", "2024년 보건복지부 돌봄 결산액 7억 원")];
        let suggestion = suggest("2024년 복지부의 돌봄 결산액은 7억 원이다.", &Index::new(&sources));
        assert_eq!(suggestion.caution, None);
        assert_eq!(
            suggestion.candidates[0].reason,
            "예산 단계 · 결산·실제 집행액 / 해당 구절과 겹친 표현 · 2024년, 복지부(자료에는 보건복지부), 돌봄, 결산액"
        );
    }
}

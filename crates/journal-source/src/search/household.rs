//! Figures for households of one size.

use super::answer::{Answer, Gap, Marked, Reader};
use super::{WITH_CONTEXT, plain};
use crate::finder::{Options, find};
use crate::js::{Re, is_space, nfkc, trim, unique};
use crate::re;

pub(super) fn household_scope_rows<'t>(text: &'t str, query: &str, context: &str) -> Option<Answer<'t>> {
    let request = [query, context].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
    let request = nfkc(&request);
    let scope = Scope::read(&request)?;
    let group = scope.name();
    // Only surface direct candidates when the population, metric and a figure
    // appear in the same clause. A split table can still be inspected by hand.
    let filter = |line: &str| {
        let clauses = re!(r"[;；。!?]|\.(?=\s|$)|,\s*(?=[가-힣])|(?:반면|그러나|하지만)\s*");
        clauses.split(&nfkc(line)).into_iter().any(|clause| scope.states_figure(clause))
    };
    let direct = if scope.is_single() {
        find(text, query, Options { passage_filter: Some(&filter), ..WITH_CONTEXT })
    } else {
        vec![]
    };
    let mut answer;
    if direct.is_empty() {
        answer = Answer::new(plain(find(text, query, WITH_CONTEXT)));
        answer.gap = Gap::Found(format!(
            "‘{group}’의 수치를 같은 원문 구절에서 확인하지 못했습니다. 전체 가구의 1인당 평균과 구분해 해당 집단을 따로 집계한 표와 주석을 확인하세요."
        ));
    } else {
        answer = Answer::new(plain(direct));
        answer.notice = Some(format!(
            "‘{group}’ 표기와 수치가 함께 있는 원문 후보입니다. 기간·단위와 어떤 집단의 수치인지 대조하세요."
        ));
    }
    answer.reader = Some(Reader::HouseholdScope(Marked));
    answer.used_article_context = !context.is_empty() && context != trim(query);
    Some(answer)
}

/// The households that a question is about.
struct Scope<'q> {
    sizes: Vec<String>,
    areas: Vec<String>,
    topics: Vec<&'q str>,
    years: Vec<&'q str>,
}

impl<'q> Scope<'q> {
    fn read(request: &'q str) -> Option<Self> {
        let sizes = unique(household_sizes(request));
        let asks_figure = re!(
            r"소비|지출|소득|가구\s*수|세대\s*수|평균|1인당|비율|비중|증감|얼마|몇|\d\s*(?:%|원|kg|명|톤)",
            "iu"
        );
        if sizes.is_empty() || !asks_figure.test(request) {
            return None;
        }
        let topics = ["쌀", "지출", "소득", "소비량", "비율", "비중"];
        let years = re!(r"(?:19|20)\d{2}(?=\s*년)").match_all(request);
        Some(Self {
            sizes,
            areas: area_names(request),
            topics: topics.into_iter().filter(|topic| request.contains(topic)).collect(),
            years: unique(years.iter().map(|year| year.all())),
        })
    }

    /// Whether the question is about one group in at most one year.
    fn is_single(&self) -> bool {
        self.sizes.len() == 1 && self.areas.len() <= 1 && self.years.len() <= 1
    }

    fn name(&self) -> String {
        let spaced =
            |size: &String| size.strip_suffix("가구").map_or(size.clone(), |people| format!("{people} 가구"));
        self.areas.iter().cloned().chain(self.sizes.iter().map(spaced)).collect::<Vec<_>>().join(" ")
    }

    /// Whether a clause states a figure for this group and no other.
    fn states_figure(&self, clause: &str) -> bool {
        let sizes = household_sizes(clause);
        let areas = area_names(clause);
        let years = re!(r"((?:19|20)\d{2})\s*년").match_all(clause);
        let years: Vec<&str> = years.iter().filter_map(|year| year.get(1)).collect();
        let no_figure = re!(
            r"전체\s*가구|전국\s*평균|제외|미집계|미제공|수록하지|제공하지|제공되지|집계되지|집계하지|별도\s*(?:통계|집계).{0,12}(?:없|않)"
        );
        if sizes.is_empty()
            || sizes.iter().any(|size| *size != self.sizes[0])
            || self.areas.iter().any(|area| !areas.contains(area))
            || areas.iter().any(|area| !self.areas.contains(area))
            || self.topics.iter().any(|topic| !clause.contains(topic))
            || self.years.iter().any(|year| !years.contains(year))
            || (!self.years.is_empty() && years.iter().any(|year| !self.years.contains(year)))
            || no_figure.test(clause)
        {
            return false;
        }
        let rest = household_size().replace_all(clause, |_| " ".into());
        let rest = re!(r"\d+\s*(?:년|월|일|인당)").replace_all(&rest, |_| " ".into());
        re!(r"\d+(?:[.,]\d+)*\s*(?:%|kg|g|톤|[천만억]*\s*원|가구|세대|명|건)", "iu").test(&rest)
    }
}

/// A per-person average does not identify a household-size subgroup.
fn household_size() -> &'static Re {
    re!(r"(?<![\d.])\d+(?:\s*(?:인\s*)?[~∼–-]\s*\d+)?\s*인\s*(?:(?:이상|이하|미만|초과)\s*)?(?:가구|세대)")
}

/// The household sizes of a text in one spelling, such as 1~2인가구.
fn household_sizes(text: &str) -> Vec<String> {
    let spelling = |size: &str| {
        let size = re!(r"인?[∼~–-]").replace_first(&size.replace(is_space, ""), |_| "~".into());
        size.strip_suffix("세대").map(|size| format!("{size}가구")).unwrap_or(size)
    };
    household_size().match_all(text).iter().map(|size| spelling(size.all())).collect()
}

fn area_names(text: &str) -> Vec<String> {
    let province = re!(r"충청[남북]도|전라[남북]도|경상[남북]도|전북특별자치도");
    let short = province.replace_all(text, |name| {
        match name.all() {
            "충청북도" => "충북",
            "충청남도" => "충남",
            "전라북도" | "전북특별자치도" => "전북",
            "전라남도" => "전남",
            "경상북도" => "경북",
            _ => "경남",
        }
        .into()
    });
    let metro = re!(
        r"(?<![가-힣])(서울|부산|대구|인천|광주|대전|울산|세종|경기|강원|충북|충남|전북|전남|경북|경남|제주)(?:특별자치[도시]|특별시|광역시|도|시)?(?:에서는|에서|의|은|는)?(?![가-힣])"
    );
    let local = re!(r"(?<![가-힣])([가-힣]{1,7}(?:시|군|구))(?:에서는|에서|의|은|는)?(?![가-힣])");
    let mut names: Vec<String> =
        metro.match_all(&short).iter().filter_map(|name| name.get(1)).map(str::to_owned).collect();
    for name in local.match_all(&short).iter().filter_map(|name| name.get(1)) {
        let is_known = names.iter().any(|known| name.starts_with(known.as_str()));
        if !is_known && !re!(r"가구|인구|평균|도시|연구|시군구").test(name) {
            names.push(name.to_owned());
        }
    }
    unique(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::Passage;

    const REPORT: &str = "전체 가구의 1인당 쌀 소비량은 56.4kg이다.\n1인 가구의 쌀 소비량은 월 5.1kg이다.\n2인 가구의 쌀 소비량은 월 4.2kg이다.";

    #[test]
    fn a_figure_of_another_group_is_not_an_answer() {
        let answer = |query| household_scope_rows(REPORT, query, "").unwrap();
        let single = answer("1인 가구의 쌀 소비량은 얼마인가?");
        let [Passage::Hit(hit)] = single.passages.as_slice() else { panic!() };
        assert_eq!((hit.row.paragraph, single.gap), (2, Gap::Unchecked));
        assert!(single.notice.unwrap().contains("‘1인 가구’"));
        let missing = answer("3인 가구의 쌀 소비량은 얼마인가?");
        assert!(missing.gap.message().unwrap().contains("‘3인 가구’"));
        assert!(!missing.passages.is_empty());
        assert!(answer("서울 1인 가구의 쌀 소비량은 얼마인가?").gap.message().is_some());
        assert_eq!(household_scope_rows(REPORT, "1인당 쌀 소비량은 얼마인가?", ""), None);
    }

    #[test]
    fn names_have_one_spelling() {
        assert_eq!(household_sizes("1 ∼ 2인 세대와 3인 이상 가구"), ["1~2인가구", "3인이상가구"]);
        assert_eq!(
            area_names("충청북도 청주시의 충북, 서울특별시의 종로구"),
            ["충북", "서울", "청주시", "종로구"]
        );
    }
}

//! Official names and the other forms that name the same place or institution.
//!
//! The table is closed. A form that is also an ordinary word or names several
//! places is left out, so it matches only as written. A reorganisation of the
//! government changes the table: the ministries stand as of February 2026.

use crate::js::{before, compact, trim_end};
use crate::re;
use std::collections::HashMap;
use std::fmt;
use std::sync::LazyLock;

/// The forms of one name, the fullest first. A short form that outlived a change of
/// the full name is in two groups, so that the two full names never stand for each other.
type Groups = &'static [&'static [&'static str]];

#[rustfmt::skip]
const PLACES: Groups = &[
    // 지방자치법 제2조·제3조 and the acts that set up each special city and province.
    // 전남도 and the like are how a report names the government of a province.
    &["서울특별시", "서울시", "서울"], &["부산광역시", "부산직할시", "부산시", "부산"],
    &["대구광역시", "대구직할시", "대구시", "대구"], &["인천광역시", "인천직할시", "인천시", "인천"],
    &["광주광역시", "광주직할시"], &["대전광역시", "대전직할시", "대전시"], &["울산광역시", "울산시", "울산"],
    &["세종특별자치시", "세종시"], &["강원특별자치도", "강원도", "강원"], &["충청북도", "충북도", "충북"],
    &["충청남도", "충남도", "충남"], &["전북특별자치도", "전라북도", "전북도", "전북"], &["전라남도", "전남도", "전남"],
    &["경상북도", "경북도", "경북"], &["경상남도", "경남도", "경남"], &["제주특별자치도", "제주도", "제주"],
    &["전남광주통합특별시", "광주특별시"],
    // Their councils and education offices. 광주시의회 is also that of the city in 경기도.
    &["서울특별시의회", "서울시의회"], &["부산광역시의회", "부산시의회"], &["대구광역시의회", "대구시의회"],
    &["인천광역시의회", "인천시의회"], &["대전광역시의회", "대전시의회"], &["울산광역시의회", "울산시의회"],
    &["세종특별자치시의회", "세종시의회"], &["강원특별자치도의회", "강원도의회"], &["충청북도의회", "충북도의회"],
    &["충청남도의회", "충남도의회"], &["전북특별자치도의회", "전라북도의회", "전북도의회"], &["전라남도의회", "전남도의회"],
    &["경상북도의회", "경북도의회"], &["경상남도의회", "경남도의회"], &["제주특별자치도의회", "제주도의회"],
    &["서울특별시교육청", "서울시교육청", "서울교육청"], &["부산광역시교육청", "부산시교육청", "부산교육청"],
    &["대구광역시교육청", "대구시교육청", "대구교육청"], &["인천광역시교육청", "인천시교육청", "인천교육청"],
    &["광주광역시교육청", "광주시교육청"], &["대전광역시교육청", "대전시교육청", "대전교육청"],
    &["울산광역시교육청", "울산시교육청", "울산교육청"], &["세종특별자치시교육청", "세종시교육청", "세종교육청"],
    &["경기도교육청", "경기교육청"], &["강원특별자치도교육청", "강원도교육청", "강원교육청"],
    &["충청북도교육청", "충북도교육청", "충북교육청"], &["충청남도교육청", "충남도교육청", "충남교육청"],
    &["전북특별자치도교육청", "전라북도교육청", "전북도교육청", "전북교육청"],
    &["전라남도교육청", "전남도교육청", "전남교육청"], &["경상북도교육청", "경북도교육청", "경북교육청"],
    &["경상남도교육청", "경남도교육청", "경남교육청"], &["제주특별자치도교육청", "제주도교육청", "제주교육청"],
    // 시.
    &["수원시", "수원"], &["성남시", "성남"], &["부천시", "부천"], &["남양주시", "남양주"], &["안산시", "안산"],
    &["평택시", "평택"], &["안양시", "안양"], &["시흥시", "시흥"], &["파주시", "파주"], &["김포시", "김포"],
    &["의정부시", "의정부"], &["군포시", "군포"], &["의왕시", "의왕"], &["포천시", "포천"], &["동두천시", "동두천"],
    &["과천시", "과천"], &["춘천시", "춘천"], &["강릉시", "강릉"], &["속초시", "속초"], &["삼척시", "삼척"],
    &["충주시", "충주"], &["제천시", "제천"], &["천안시", "천안"], &["아산시", "아산"], &["서산시", "서산"],
    &["논산시", "논산"], &["당진시", "당진"], &["군산시", "군산"], &["익산시", "익산"], &["정읍시", "정읍"],
    &["김제시", "김제"], &["목포시", "목포"], &["여수시", "여수"], &["순천시", "순천"], &["나주시", "나주"],
    &["광양시", "광양"], &["포항시", "포항"], &["김천시", "김천"], &["안동시", "안동"], &["영천시", "영천"],
    &["문경시", "문경"], &["경산시", "경산"], &["창원시", "창원"], &["통영시", "통영"], &["김해시", "김해"],
    &["밀양시", "밀양"], &["거제시", "거제"], &["서귀포시", "서귀포"],
    // 군.
    &["울주군", "울주"], &["연천군", "연천"], &["가평군", "가평"], &["양평군", "양평"], &["홍천군", "홍천"],
    &["횡성군", "횡성"], &["영월군", "영월"], &["평창군", "평창"], &["철원군", "철원"], &["화천군", "화천"],
    &["증평군", "증평"], &["괴산군", "괴산"], &["단양군", "단양"], &["홍성군", "홍성"], &["태안군", "태안"],
    &["무주군", "무주"], &["임실군", "임실"], &["순창군", "순창"], &["고창군", "고창"], &["부안군", "부안"],
    &["담양군", "담양"], &["구례군", "구례"], &["고흥군", "고흥"], &["화순군", "화순"], &["해남군", "해남"],
    &["영암군", "영암"], &["함평군", "함평"], &["완도군", "완도"], &["신안군", "신안"], &["청송군", "청송"],
    &["영덕군", "영덕"], &["예천군", "예천"], &["울진군", "울진"], &["울릉군", "울릉"], &["의령군", "의령"],
    &["함안군", "함안"], &["창녕군", "창녕"], &["합천군", "합천"],
    // 구.
    &["강남구", "강남"], &["서초구", "서초"], &["송파구", "송파"], &["마포구", "마포"], &["노원구", "노원"],
    &["은평구", "은평"], &["영등포구", "영등포"], &["성북구", "성북"], &["도봉구", "도봉"], &["해운대구", "해운대"],
];

#[rustfmt::skip]
const INSTITUTIONS: Groups = &[
    // 정부조직 약칭과 영어 명칭에 관한 규칙, 별표. 과기부, 고용부 and 권익위 are common use.
    &["재정경제부", "재경부"], &["과학기술정보통신부", "과기정통부", "과기부"], &["행정안전부", "행안부"],
    &["국가보훈부", "보훈부"], &["문화체육관광부", "문체부"], &["농림축산식품부", "농식품부"],
    &["산업통상부", "산업부"], &["보건복지부", "복지부"], &["기후에너지환경부", "기후부"],
    &["고용노동부", "노동부", "고용부"], &["성평등가족부", "성평등부"], &["국토교통부", "국토부"],
    &["해양수산부", "해수부"], &["중소벤처기업부", "중기부"], &["인사혁신처", "인사처"],
    &["식품의약품안전처", "식약처"], &["국가데이터처", "데이터처"], &["지식재산처", "지재처"],
    &["우주항공청", "우주청"], &["재외동포청", "동포청"], &["방위사업청", "방사청"], &["농촌진흥청", "농진청"],
    &["질병관리청", "질병청"], &["행정중심복합도시건설청", "행복청"], &["새만금개발청", "새만금청"],
    &["해양경찰청", "해경청"], &["방송미디어통신위원회", "방미통위"], &["공정거래위원회", "공정위"],
    &["국민권익위원회", "국민권익위", "권익위"], &["금융위원회", "금융위"], &["개인정보보호위원회", "개인정보위"],
    &["원자력안전위원회", "원안위"], &["국가정보원", "국정원"], &["국무조정실", "국조실"],
    &["고위공직자범죄수사처", "공수처"], &["국가교육위원회", "국교위"], &["국가인권위원회", "국가인권위", "인권위"],
    // Names that older documents print. Their successors have other duties and figures.
    &["기획재정부", "기재부"], &["산업통상자원부", "산업부"], &["여성가족부", "여가부"],
    &["방송통신위원회", "방통위"],
    // Institutions outside the table of the rule. Their short forms are common use.
    &["한국은행", "한은"], &["금융통화위원회", "금통위"], &["금융감독원", "금감원"], &["중앙선거관리위원회", "중앙선관위", "선관위"],
    &["헌법재판소", "헌재"], &["국민건강보험공단", "건강보험공단", "건보공단"], &["건강보험심사평가원", "심평원"],
    &["한국토지주택공사", "lh"], &["한국전력공사", "한국전력", "한전"], &["한국철도공사", "코레일"],
    &["한국개발연구원", "kdi"], &["국회예산정책처", "예산정책처", "예정처"],
];

struct Entry {
    form: &'static str,
    others: Vec<&'static str>,
    is_place: bool,
}

static BY_WORD: LazyLock<HashMap<&str, Entry>> = LazyLock::new(|| {
    let mut by_word = HashMap::<_, Entry>::new();
    let places = PLACES.iter().map(|group| (*group, true));
    for (group, is_place) in places.chain(INSTITUTIONS.iter().map(|group| (*group, false))) {
        for form in group {
            let others = group.iter().filter(|other| *other != form);
            let entry = by_word.entry(*form).or_insert(Entry { form, others: vec![], is_place });
            entry.others.extend(others);
        }
    }
    by_word
});

fn entry(word: &str) -> Option<&'static Entry> {
    // The word lists take the 도 of 전라북도 for a particle.
    BY_WORD.get(word).or_else(|| BY_WORD.get(format!("{word}도").as_str()))
}

/// A form of the table as a text prints it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Form {
    text: &'static str,
    /// Where the text breaks it in two, 개인정보 보호위원회, or 0.
    space: usize,
}

impl Form {
    /// The form as one word of the table.
    pub fn text(&self) -> &'static str {
        self.text
    }
}

/// As people write it. The word lists are in lower case, and every Latin form is an acronym.
impl fmt::Display for Form {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (head, tail) = self.text.split_at(self.space);
        let space = if head.is_empty() { "" } else { " " };
        write!(f, "{head}{space}{}", tail.to_uppercase())
    }
}

/// A name that a word of a question asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Name {
    pub form: Form,
    others: &'static [&'static str],
}

impl Name {
    /// The name of a word in the first text. The other texts surround it. Each of them can
    /// show that the word means something else.
    pub fn of(word: &str, texts: &[&str]) -> Option<Self> {
        let whole = |entry: &'static Entry| (Form { text: entry.form, space: 0 }, entry);
        let (form, entry) = entry(word).map(whole).or_else(|| in_two_words(word, texts.first()?))?;
        let elsewhere = texts.iter().any(|text| is_elsewhere(form.text, text));
        (!elsewhere).then_some(Self { form, others: &entry.others })
    }

    /// The same for a question to a document, where 광주 and 대전 are the metropolitan cities
    /// unless a text points elsewhere. The way back stays closed: 광주 in a source can be the
    /// city in 경기도, and 대전 a war.
    pub fn asked(word: &str, texts: &[&str]) -> Option<Self> {
        let city = |text, others| Some(Self { form: Form { text, space: 0 }, others });
        match word {
            "광주" if !texts.iter().any(|text| is_in_gyeonggi(text)) => {
                city("광주", &["광주광역시", "광주직할시"])
            }
            "대전" if !texts.iter().any(|text| is_contest(text)) => {
                city("대전", &["대전광역시", "대전직할시", "대전시"])
            }
            _ => Self::of(word, texts),
        }
    }

    /// The other forms in the table.
    pub fn others(&self) -> &'static [&'static str] {
        self.others
    }

    /// The other form that a text prints. `has` tells whether it is a word of the text.
    pub fn printed_in(&self, text: &str, has: impl Fn(&str) -> bool) -> Option<Form> {
        let own = [self.form.text];
        let one_word = own.iter().filter(|_| self.form.space > 0).chain(self.others);
        let one_word = one_word.filter(|form| has(form)).map(|form| Form { text: form, space: 0 });
        let broken = own.iter().chain(self.others);
        let broken = broken.filter_map(|form| Some(Form { text: form, space: space_in(form, text, &has)? }));
        one_word.chain(broken).find(|form| !is_elsewhere(form.text, text))
    }

    /// Whether both are forms of one name.
    pub fn is_same(&self, other: &Self) -> bool {
        let (a, b) = (self.form.text, other.form.text);
        a == b || self.others.contains(&b) || other.others.contains(&a)
    }
}

/// Whether two words name the same place or institution.
pub fn is_same(a: &str, b: &str) -> bool {
    let name = |word: &str| {
        // The word lists of the figures leave the particle on an acronym: LH의.
        let acronym = re!(r"^[a-z]+(?=(?:에서|으로|[은는이가을를의에로와과도])$)", "iu").exec(word);
        Name::of(&acronym.map_or(word, |acronym| acronym.all()).to_lowercase(), &[])
    };
    a == b || name(a).zip(name(b)).is_some_and(|(a, b)| a.is_same(&b))
}

/// Whether the second word of a pair says too little: 한국 은행 are all banks, and 한국 전력
/// is what the country consumes.
fn is_ordinary(tail: &str) -> bool {
    tail.chars().count() < 2 || ["은행", "전력"].contains(&tail)
}

/// Where a text breaks a form in two words.
fn space_in(form: &str, text: &str, has: impl Fn(&str) -> bool) -> Option<usize> {
    let mut places = form.char_indices().map(|(at, _)| at).skip(2);
    let is_pair = |at: &usize| {
        let (head, tail) = form.split_at(*at);
        !is_ordinary(tail) && has(tail) && has(head)
    };
    places.find(is_pair).filter(|_| compact(text).to_lowercase().contains(form))
}

/// The name that a text ends with this word: 개인정보 보호위원회, 서울시 교육청.
fn in_two_words(word: &str, text: &str) -> Option<(Form, &'static Entry)> {
    if is_ordinary(word) {
        return None;
    }
    text.match_indices(word).find_map(|(at, _)| {
        let above = before(text, at, 16);
        let head = trim_end(above);
        let head = head.rsplit(|c: char| !c.is_alphabetic()).next().unwrap_or_default();
        let entry = BY_WORD.get(format!("{head}{word}").as_str())?;
        let is_broken = trim_end(above).len() < above.len() && head.chars().count() >= 2;
        is_broken.then_some((Form { text: entry.form, space: head.len() }, entry))
    })
}

/// Whether a text gives an institution to others only: 미국 노동부, 국민의힘 선관위, 서울시 선관위.
fn is_elsewhere(form: &str, text: &str) -> bool {
    if BY_WORD.get(form).is_none_or(|entry| entry.is_place) {
        return false;
    }
    let abroad =
        re!(format!(r"(?:(?<!\p{{L}})(?:미|{COUNTRIES})|[美日英中獨佛露])(?:의|\s|연방|정부|행정부|현지)*$"));
    let party = re!(
        r"(?:당|국민의힘|연합|전당대회|전대|경선|학생회|노조|조합|협회|아파트|대학|대학교|학교)(?:의|\s|중앙당)*$"
    );
    // The commission of 서울시 is not the national one.
    let district =
        re!(r"^(?:경기|경기도|세종|세종시|광주|광주시|대전|시도|지역|지방|각급|[가-힣]{2,}[군구])$");
    let is_local = |owner: &str| {
        let words = trim_end(owner).trim_end_matches('의');
        let place = words.rsplit(|c: char| !c.is_alphabetic()).next().unwrap_or_default();
        district.test(place) || entry(place).is_some_and(|entry| entry.is_place)
    };
    let is_theirs = |at: usize| {
        let owner = before(text, at, 20);
        let runs_elections = form.ends_with("선관위") || form.ends_with("선거관리위원회");
        abroad.test(owner) || runs_elections && (party.test(owner) || is_local(owner))
    };
    let starts_word = |at: &usize| !text[..*at].ends_with(char::is_alphabetic);
    let mut places = text.match_indices(form).map(|(at, _)| at).filter(starts_word).peekable();
    places.peek().is_some() && places.all(is_theirs)
}

const COUNTRIES: &str = "해외|외국|현지|국제|유엔|UN|un|유럽연합|유럽|EU|eu|미국|영국|일본|중국|독일|프랑스|러시아|이탈리아|스페인|\
포르투갈|네덜란드|벨기에|룩셈부르크|스위스|오스트리아|스웨덴|노르웨이|핀란드|덴마크|아이슬란드|아일랜드|폴란드|\
체코|슬로바키아|헝가리|루마니아|불가리아|그리스|우크라이나|벨라루스|튀르키예|터키|캐나다|멕시코|브라질|\
아르헨티나|칠레|페루|콜롬비아|베네수엘라|호주|뉴질랜드|인도네시아|인도|파키스탄|방글라데시|스리랑카|네팔|몽골|\
베트남|태국|라오스|캄보디아|미얀마|말레이시아|싱가포르|필리핀|대만|홍콩|북한|카자흐스탄|우즈베키스탄|이란|\
이라크|이스라엘|팔레스타인|사우디아라비아|사우디|아랍에미리트|카타르|쿠웨이트|요르단|이집트|모로코|\
나이지리아|케냐|에티오피아|남아프리카공화국|남아공";

/// Whether 광주 can be the city in 경기도. 경기 is also a match and the state of the economy.
fn is_in_gyeonggi(text: &str) -> bool {
    re!(r"경기도|경기[\s(]*(?:(?:지역|남부|동부)\s*|[가-힣]{2,4}\s*[·ㆍ・,/]\s*){0,6}광주").test(text)
}

/// Whether 대전 is a war, a contest or an exhibition. Those follow the noun that says which
/// one: 제2차 대전, 할인 대전, 반도체 대전. The city follows a particle, a time or another place.
fn is_contest(text: &str) -> bool {
    let named = re!(
        r"(?:차|세계|\d\s?대\s?\d)\s*대전|대전\s*(?:상대|게임|방식|모드|수상작|출품작)|대전을\s*(?:벌|펼|치르|치러|치렀|앞두)|대전[이의]\s*(?:막|벌어|펼쳐)"
    );
    let city = re!(r"(?<!\p{L})대전(?:[은는이가을를의에과도]|에서|에는|까지|부터|보다|으로)?(?!\p{L})");
    named.test(text) || city.match_all(text).iter().any(|city| follows_noun(text, city.start()))
}

fn follows_noun(text: &str, at: usize) -> bool {
    let above = before(text, at, 20);
    let head = trim_end(above);
    let word = head.rsplit(|c: char| !c.is_alphanumeric()).next().unwrap_or_default();
    // The letters that end a particle or a verb, without the nouns 특가, 물가, 어린이 and 창의.
    let ending = re!(
        r"(?:[은는을를와과도로며에]|(?<![특국물주])가|(?<!린)이|(?<!창)의|에서|보다|부터|까지|[한된던난든른]|[하되이했였었렸]고|[으하되]면|\d.{0,3})$"
    );
    let apart = re!(
        r"^(?:올해|지난해|작년|내년|지난달|이달|현재|당시|최근|이번|오전|오후|오늘|어제|내일|매년|해마다|다시|특히|또|또한|및|등|대비|중|가운데|반면|다만|한편|역시|이후|이전|전국|지역|광역시|도시|충청|충청권|수도권|비수도권|광주|세종|경기)$"
    );
    let is_place = || entry(word).is_some_and(|entry| entry.is_place);
    head.len() < above.len() && !word.is_empty() && !ending.test(word) && !apart.test(word) && !is_place()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, HashSet};

    fn groups() -> impl Iterator<Item = &'static [&'static str]> {
        PLACES.iter().chain(INSTITUTIONS).copied()
    }
    /// The word of the name as it is printed, and its other forms.
    fn known(name: Option<Name>) -> Option<(String, &'static [&'static str])> {
        name.map(|name| (name.form.to_string(), name.others()))
    }
    fn other_forms(word: &str) -> Option<(String, &'static [&'static str])> {
        known(Name::of(word, &[word]))
    }

    #[test]
    fn a_group_has_two_or_more_different_words() {
        for group in groups() {
            assert!(
                group.len() >= 2 && group.iter().collect::<HashSet<_>>().len() == group.len(),
                "{group:?}"
            );
            // The word lists hold one run of small letters.
            let is_word = |form: &&str| form.chars().all(|c| c.is_alphabetic() && !c.is_uppercase());
            assert!(group.iter().all(is_word), "{group:?}");
            assert!(group.iter().all(|form| form.chars().count() >= 2), "{group:?}");
            assert!(group.iter().skip(1).all(|form| form.chars().count() <= group[0].chars().count()));
        }
    }

    #[test]
    fn only_these_forms_stand_for_two_names() {
        let (mut seen, mut twice) = (HashSet::new(), BTreeSet::new());
        for form in groups().flatten() {
            if !seen.insert(form) {
                twice.insert(*form);
            }
        }
        assert_eq!(twice.into_iter().collect::<Vec<_>>(), ["산업부"]);
    }

    /// Each of them names several places, is an ordinary word, or has another common meaning.
    #[test]
    fn ambiguous_short_forms_stay_out() {
        let left_out = "광주 광주시 광주시의회 대전 세종 경기 경기도 고양 화성 하남 광명 양주 오산 이천 안성 구리 \
            여주 용인 원주 동해 태백 청주 공주 보령 계룡 전주 남원 경주 구미 영주 상주 진주 사천 양산 고성 강화 장수 \
            진도 의성 청도 남해 하동 산청 칠곡 기장 달성 예산 청양 부여 금산 서천 옥천 보은 영동 음성 진천 진안 곡성 \
            보성 장흥 강진 무안 영광 장성 고령 성주 봉화 영양 거창 함양 양구 인제 정선 양양 중구 동구 서구 남구 북구 \
            강서구 종로 용산 구로 동작 강동 강북 광진 금천 관악 양천 기획처 경호처 총리비서실";
        for word in left_out.split_whitespace() {
            assert_eq!(other_forms(word), None, "{word}");
        }
    }

    #[test]
    fn a_province_is_known_without_its_last_syllable() {
        assert_eq!(other_forms("전라북").unwrap().0, "전라북도");
        assert_eq!(other_forms("전라북"), other_forms("전라북도"));
        assert_eq!(other_forms("제주").unwrap(), ("제주".into(), &["제주특별자치도", "제주도"][..]));
        assert_eq!(other_forms("전남도").unwrap(), ("전남도".into(), &["전라남도", "전남"][..]));
        assert_eq!((other_forms("도서관"), other_forms("도")), (None, None));
    }

    #[test]
    fn a_name_with_a_successor_stays_apart_from_it() {
        assert!(is_same("산업부", "산업통상부") && is_same("산업통상자원부", "산업부"));
        assert!(!is_same("산업통상부", "산업통상자원부"));
        for (former, present) in [
            ("기획재정부", "재정경제부"),
            ("여성가족부", "성평등가족부"),
            ("방송통신위원회", "방송미디어통신위원회"),
            ("전라남도", "전남광주통합특별시"),
            ("광주광역시", "광주특별시"),
        ] {
            assert!(!is_same(former, present), "{former}");
        }
        assert!(is_same("도서관", "도서관") && !is_same("도서관", "박물관"));
        assert!(is_same("LH", "한국토지주택공사") && is_same("LH의", "한국토지주택공사"));
    }

    #[test]
    fn two_cities_are_metropolitan_in_a_question_only() {
        let asked = |word: &str, text: &str| known(Name::asked(word, &[text]));
        assert_eq!(asked("광주", "광주 지하철 이용객").unwrap().1, ["광주광역시", "광주직할시"]);
        assert!(asked("대전", "대전의 상가 공실률").unwrap().1.contains(&"대전광역시"));
        assert_eq!(asked("서울", "서울").unwrap().0, "서울");
        assert!(!is_same("광주광역시", "광주") && !is_same("대전광역시", "대전"));
        // The text around the question counts too.
        assert_eq!(Name::asked("대전", &["대전 참전국", "제2차 세계 대전 참전국"]), None);
        assert_eq!(Name::asked("광주", &["광주 인구", "경기도 광주시 인구"]), None);
    }

    #[test]
    fn gwangju_is_in_gyeonggi_only_where_the_text_says_so() {
        for text in ["광주 프로야구 경기 관중", "광주에서 열린 경기", "경기 침체에 광주 상가", "광주 경기장"]
        {
            assert!(Name::asked("광주", &[text]).is_some(), "{text}");
        }
        for text in
            ["경기 광주에 등록된 자동차", "경기도의 광주", "경기 지역 광주", "경기 하남·광주", "경기(광주)"]
        {
            assert_eq!(Name::asked("광주", &[text]), None, "{text}");
        }
    }

    #[test]
    fn daejeon_after_a_noun_is_a_war_or_an_event() {
        for text in [
            "제2차 세계 대전",
            "세계대전과 대전",
            "1차 대전",
            "대전 상대가 정해졌다",
            "여야의 총선 대전",
            "백화점 할인 대전이 열렸다",
            "대한민국 한국건축 대전 수상작",
            "반도체 대전 관람객",
            "온라인 대전 게임",
        ] {
            assert_eq!(Name::asked("대전", &[text]), None, "{text}");
        }
        for text in [
            "대전 인구",
            "지난해 대전의 상가",
            "2024년 대전 인구",
            "서울과 대전의 인구",
            "부산 대전 인구",
            "서울, 대전, 대구",
            "전국 17개 시도 중 대전이",
            "인구가 줄어든 대전은",
            "특히 대전에서",
        ] {
            assert!(Name::asked("대전", &[text]).is_some(), "{text}");
        }
    }

    #[test]
    fn an_institution_of_others_is_no_korean_one() {
        for (word, text) in [
            ("노동부", "미국 노동부 장관"),
            ("노동부", "영국의 노동부 통계"),
            ("노동부", "미 노동부는"),
            ("노동부", "美 노동부"),
            ("산업통상부", "베트남 산업통상부"),
            ("선관위", "국민의힘 선관위"),
            ("선관위", "민주당 중앙당 선관위"),
            ("선관위", "서울시 선관위"),
            ("선관위", "경기도 선관위"),
            ("선관위", "강남구 선관위"),
            ("인권위", "유엔 인권위"),
        ] {
            assert_eq!(Name::of(word, &[text]), None, "{text}");
        }
        for (word, text) in [
            ("노동부", "고용 통계를 낸 노동부"),
            ("노동부", "5개 부처 중 노동부"),
            // One of the two is the Korean ministry.
            ("노동부", "미국 노동부와 달리 노동부는"),
            ("선관위", "선관위가 정당에"),
            ("선관위", "당시 선관위는"),
            ("선관위", "서울에서 선관위는"),
            // A place abroad has no Korean name in the table.
            ("서울", "일본 서울"),
        ] {
            assert!(Name::of(word, &[text]).is_some(), "{text}");
        }
    }

    /// The other form that a text prints for a word.
    fn printed(word: &str, text: &str) -> Option<String> {
        let words: HashSet<&str> = text.split(' ').collect();
        Name::of(word, &[word])
            .unwrap()
            .printed_in(text, |form| words.contains(form))
            .map(|form| form.to_string())
    }

    #[test]
    fn a_name_can_be_printed_as_two_words() {
        assert_eq!(printed("개인정보위", "개인정보 보호위원회 처분").unwrap(), "개인정보 보호위원회");
        assert_eq!(printed("개인정보보호위원회", "개인정보 보호위원회 처분").unwrap(), "개인정보 보호위원회");
        assert_eq!(printed("공수처", "고위공직자 범죄수사처 처장").unwrap(), "고위공직자 범죄수사처");
        // The two words stand apart.
        assert_eq!(printed("개인정보위", "보호위원회 의 개인정보 처리"), None);
        // Any bank of the country.
        assert_eq!(printed("한은", "한국 은행 의 대출"), None);
        assert_eq!(printed("노동부", "미국 고용노동부 장관"), None);
        let asked = Name::of("보호위원회", &["개인정보 보호위원회 처분"]).unwrap();
        assert_eq!(
            (asked.form.to_string().as_str(), asked.others()),
            ("개인정보 보호위원회", &["개인정보위"][..])
        );
        assert_eq!(Name::of("은행", &["한국 은행"]), None);
        assert!(is_same("국가인권위", "인권위") && is_same("국가인권위원회", "국가인권위"));
    }

    #[test]
    fn an_acronym_is_printed_in_capitals() {
        let form = |word: &str| Name::of(word, &[]).unwrap().form.to_string();
        assert_eq!((form("lh"), form("한국은행")), ("LH".to_owned(), "한국은행".to_owned()));
    }
}

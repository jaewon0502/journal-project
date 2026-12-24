//! The year that 지난해 or 올해 means, counted from the date of the article.
//!
//! A sentence can use these words in more ways than a pattern can tell apart. Every doubt
//! ends in `None`, and then the figure gets the same answer as without a date.

use super::dates::Part;
use super::parse::Figure;
use super::source::counts;
use journal_source::js::before;
use journal_source::re;

/// The year of the date at the start of the field. The editor may write more after it.
pub(super) fn article_year(date: &str) -> Option<u32> {
    let date =
        re!(r"^\s*((?:19|20)\d\d)\s?(?:[-./]|년)\s?(\d{1,2})\s?(?:[-./]|월)\s?(\d{1,2})(?!\d)").exec(date)?;
    let part = |group| date.get(group).and_then(|n: &str| n.parse::<u32>().ok());
    let (year, month, day) = (part(1)?, part(2)?, part(3)?);
    let days = match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    (1..=days).contains(&day).then_some(year)
}

/// Words that count from the year of the article: two years back, one back, this year, one
/// ahead and two ahead.
const COUNTED: &str = "(재작년|지지난해)|(지난\\s?해|작년|지난\\s한\\s해)|\
    (올해|금년|올\\s?(?:봄|여름|가을)|올\\s(?:초|상반기|하반기|[1-4]분기|\\d{1,2}월(?!\\s?~)|들어|한\\s해))|(내년)|(내후년)";
const YEARS: [i32; 5] = [-2, -1, 0, 1, 2];
/// Words of another time. After one of them the figure is no longer one of 지난해. 올 and 지난
/// before any other word, 올 시즌 or 지난주, belong here too.
const OTHER: &str = "전년|전전년|(?:19|20)\\d\\d년|\\d+년\\s?(?:전|뒤|후)|[한두세네]\\s해\\s전|지난(?!\\s?해)|올\\s?겨울|올\\s(?=[가-힣\\d])|\
    [전앞](?:전)?해(?=[\\s에의보엔는,]|$)|새해|신년|연초|(?:이|전|당)날|당일|어제|오늘|그제|내달|오는\\s|이번|\
    이전|기존|종전|직전|당초|애초|예년|과거|앞서|지금|(?<![말월일]\\s)현재|이제|최근|요즘|이달|다음\\s?(?:달|해)";

/// How far before a figure a word can give its year, in UTF-16 units. At the end of a long list
/// 지난해 is no more than a guess.
const REACH: usize = 120;

/// The year of an amount of the sentence, when 지난해, 올해 or such a word before it settles it.
/// `known` tells whether the excerpts have a word as the name of an amount or in a title.
pub(super) fn meant_year(
    text: &str,
    figures: &[Figure],
    place: usize,
    article: u32,
    known: &dyn Fn(&str) -> bool,
) -> Option<u32> {
    // These count from a year that the sentence tells or from no calendar year, and 각각 deals
    // out several years.
    if re!(r"당시|그해|그때|이듬해|회계연도|학년도|각각|차례로").test(text) {
        return None;
    }
    let figure = &figures[place].range;
    let tail = &text[figure.end..];
    let told = without_brackets(&text[..figure.start]) + &text[figure.clone()];
    let lead = &told[..figure.start];
    let near = lead.len() - before(lead, lead.len(), REACH).len();
    let words = re!(format!("(?<![가-힣])(?:{COUNTED}|{OTHER})")).match_all(&lead[near..]);
    // 올해는 지난해보다 5억 원 늘었다: what the figure is compared with does not say its year.
    let mut next = lead.len();
    let mut compared = vec![];
    let word = words.iter().rev().find(|word| {
        let end = near + word.end();
        // 지난해의 두 배: the figure can be the word that compares.
        let skipped = is_compared(&told[end..if next == lead.len() { told.len() } else { next }]);
        if skipped {
            compared.push(offset(word));
            next = near + word.start();
        }
        !skipped
    })?;
    let years = offset(word)?;
    let (start, end) = (near + word.start(), near + word.end());
    let (before, own, between) = (&lead[..start], &lead[end..next], &lead[end..]);
    // 지난해 예산은 올해보다 9억 원 적었다: the difference is one of 올해 as well.
    let later = compared.iter().flatten().any(|other| *other > years);
    // 재작년과 지난해 45만 명, 52만 명
    let joined = re!(format!("(?:{COUNTED}|\\d년)(?:[와과·/,]|\\s및)\\s?$")).test(before);
    let year = article.checked_add_signed(years)?;
    // 지난해(2023년) in an older text.
    let printed = re!(r"^\((?:19|20)\d\d(?=년?\))").exec(&text[end..]);
    let printed = printed.is_some_and(|printed| printed.all()[1..] != year.to_string());
    let earlier: Vec<&Figure> =
        figures[..place].iter().filter(|figure| figure.range.start >= end && is_told(lead, figure)).collect();
    let doubt = later
        || joined
        || printed
        // 올해의 책 is a name.
        || years == 0 && re!(r"^의\s").test(between)
        || re!(COMPARISON).test(own)
        || is_told_apart(&without_counting(between, known))
        || is_finished(between, end, &earlier)
        || re!(r"^로(?![가-힣])|[가-힣](?:에|의)\s이어\s").test(between)
        || is_caused(&lead[end..earlier.first().map_or(lead.len(), |figure| figure.range.start)])
        || leaves(&told, &earlier, end)
        || is_base(tail)
        || re!(r"에서\s?$").test(between) && re!(ADDED).test(tail)
        || is_plan(between, tail, years)
        || years < 0 && is_present(tail)
        || is_speech_of_another_time(text, before, between)
        || !names_an_item(lead, &earlier, end..next, known);
    if doubt { None } else { Some(year) }
}

fn offset(word: &journal_source::js::Caps) -> Option<i32> {
    (1..=YEARS.len()).find(|group| word.get(*group).is_some()).map(|group| YEARS[group - 1])
}

/// The text with its closed brackets struck out, each byte by one letter that belongs to no
/// word: 올해 예산은 61억 원(지난해 52억 원), 관광객은 200만 명 goes on with 올해.
fn without_brackets(text: &str) -> String {
    let strike = |found: &journal_source::js::Caps| "_".repeat(found.all().len());
    re!(r"\([^()\n]*\)").replace_all(text, strike)
}

/// Whether a figure is an amount outside the brackets that were struck out.
fn is_told(lead: &str, figure: &Figure) -> bool {
    counts(figure) && !lead[figure.range.clone()].starts_with('_')
}

const COMPARISON: &str = "보다|대비|비해|견줘|견주|비교|수준|처럼|만큼|못지않|달리|비슷";

/// Whether the words after 지난해 make it the base of a comparison: 지난해 같은 기간보다,
/// 지난해에 이어, 지난해의 두 배. A word with its own subject between them does not:
/// 지난해 판매는 전국 평균보다 많은 5만 대.
fn is_compared(words: &str) -> bool {
    re!(format!(
        r"^(?:에도?|와|도|의)?\s?(?:(?!\S*(?:는|[^같많적높낮]은|이|가)\s)\S+\s){{0,3}}\S*?(?:{COMPARISON})"
    ))
    .test(words)
        || re!(r"^(?:에도?|에는)?\s이어|^와\s?(?:같|마찬가지)").test(words)
        || re!(format!("^의?\\s?{MULTIPLE}|^의\\s?(?:약\\s)?[\\d.,]+\\s?(?:%|퍼센트)")).test(words)
}

/// 두 배, 1.17배, 절반.
const MULTIPLE: &str = "(?:약\\s)?(?:(?:[\\d.,]+|[두세네])\\s?(?:배|곱절)|절반|갑절|곱절)";
/// 9억 원 늘린 61억 원, 85명을 더한 900명.
const ADDED: &str = r"^\s?[을를이가]?\s?(?:늘린|늘려|줄인|줄여|깎은|깎아|올린|올려|내린|내려|더한|더해|보탠|보태|합친|합쳐|뺀|빼)";

/// What can stand before a counted noun and say no more than that it is counted: 지난해 발생한
/// 화재, 지난해 시를 찾은 관광객.
const COUNTING: &str = "(?:[가-힣]+[을를]\\s)?(?:찾은|낸|(?:발생|등록|접수|집계|판매|기록|신고|신청|이용|방문|지급|발급|수출|생산|보급|공급|대출|처리|적발)(?:한|된))\\s";

/// Whether a predicate stands between a year and an amount, so that the year can belong to it
/// alone: 지난해 의회를 통과한 예산은 61억 원. The excerpts are read with this too.
pub(super) fn is_told_apart(between: &str) -> bool {
    // The forms of a predicate before a noun, those before another clause, and its object.
    let clause = re!(concat!(
        r"[가-힣][을를]\s|[가-힣](?:한|된|받은|던|돼|되어|할|될)\s|[어아커려져혀해여]진\s|숨진\s",
        // 나온, 늘어난, 돌아선, and no 기온, 재난, 국제선.
        r"|(?:(?<![기체수보])온|(?<![일대표자기견])본|(?<!어)린|긴|(?<![재가비피])난|킨|친|낸|(?<!모)든|(?<=[아나앞어라뒤맞])선|(?<![어다])른|(?<!청)춘|뀐|힌)\s",
        r"|[맞넘겪잃남입얻]은\s|(?:[다라]|있|없)는\s|[와해돼려져어아여라워]서\s|(?:지만|으나|는데|면서|더니)\s|고\s(?:나서|난)",
        // 지난해 작황이 좋아 사과값은: a second subject has a predicate before it.
        r"|[가-힣][이가]\s(?:[^\s,]+\s){1,4}?[^\s,]*[가-힣][은는도이가]\s",
        r"|(?:어지|커지|하|되|오르|내리|늘|줄)자\s|(?:탓에|때문에|덕에|덕분에|여파로|영향으로|끝에)\s",
        // 노후 수도관 has no 후 of its own.
        r"|부터|까지|이래|\d\s?~|(?:에\s?따르면|에\s?의하면|[다라]며|[다라]면)\s",
        r"|\s?(?:이후|뒤|(?<![노오전])후|때|따라|뒤로)(?:에|에는|엔|로|의)?[\s,]"
    ));
    clause.test(&re!(COUNTING).replace_all(between, |_| " ".into()))
        // 2023. 5. is a date.
        || re!(r#"(?<!\d)[.!?]["”’']?\s|[;\n]"#).test(between)
        || is_open(between)
}

/// 지난해 입양된 유기동물 counts what the excerpts call 입양.
fn without_counting(between: &str, known: &dyn Fn(&str) -> bool) -> String {
    // 지난해 의회를 통과한 예산 is for a later year.
    let event = re!(format!("^(?:{EVENTS}|통과|의결|확정|편성|결정|합의|승인|계획|약속|예상)"));
    re!(r"(?:[가-힣]+[을를]\s)?(?<![가-힣])([가-힣]{2,})(?:한|된)\s").replace_all(between, |verb| match verb
        .get(1)
    {
        Some(noun) if known(noun) && !event.test(noun) => " ".into(),
        _ => verb.all().to_owned(),
    })
}

/// Things that happen once, so that 지난해 before them dates the event and not a count.
const EVENTS: &str = "(?:준|재)?우승|챔피언|수상|당선|신임|출범|개관|개장|개점|개소|개원|개교|개통|개업|준공|완공|\
    창립|창단|창업|설립|상장|취임|부임|도입|신설|개편|통합|합병|통폐합|개정|인상안|폐지";

/// Whether the word ends with an event of its own, before the amounts: 지난해 개관했고 회원은
/// 900명, 지난해 문 연 도서관. In 지난해 1926건 났고 사망자는 14명 the year goes on.
fn is_finished(between: &str, from: usize, earlier: &[&Figure]) -> bool {
    let first = earlier.first().map_or(between.len(), |figure| figure.range.start - from);
    re!(concat!(
        r"[았었했렸졌쳤섰났갔왔겼꼈됐랐켰셨](?:고|으며)[\s,]",
        r"|(?<![가-힣])(?:연|닫은|짠|탄|지은|세운|꾸린|차린|만든|뽑은|맺은|치른|키운|바꾼|고친|옮긴|정한|이룬)\s"
    ))
    .test(&between[..first])
}

/// Whether an event of 지난해 is the cause of the amount or describes who has it: 지난해 조직
/// 개편으로 직원은 372명, 지난해 상장 회사의 직원, 지난해 산불 피해 복구 예산. 지난해 화재로
/// 8명이 숨졌다 counts within the year.
fn is_caused(between: &str) -> bool {
    let cause = re!(r"[가-힣]{2}으?로\s(\S.*)$").exec(between);
    let item = cause.as_ref().and_then(|cause| cause.get(1));
    item.is_some_and(|item| re!(r"[가-힣]+").match_all(item).iter().any(|word| !is_plain(word.all())))
        || re!(format!(r"^\s(?:[가-힣]+\s)?(?:{EVENTS})(?!\s?(?:건수|횟수|수는))")).test(between)
        || re!(r"^\s(?:[가-힣]+\s)?(?:산불|폭우|호우|수해|태풍|지진|참사|홍수|폭설|가뭄|사고|화재)(?:로|의)?\s(?:피해(?!\s?(?:액|금액|면적|규모|건수))|복구|이재민|유족|희생자|보상)")
            .test(between)
}

/// Whether a quotation starts and does not end.
fn is_open(text: &str) -> bool {
    let count = |marks: &[char]| text.matches(marks).count();
    count(&['“', '‘']) != count(&['”', '’']) || count(&['"']) % 2 == 1 || count(&['\'']) % 2 == 1
}

/// Whether an amount between the word and the figure moves the sentence on to another time:
/// 지난해 48억 원에서 61억 원으로, 지난해 48억 원이던 예산은 61억 원, 지난해 815명, 4월 900명.
fn leaves(told: &str, earlier: &[&Figure], from: usize) -> bool {
    let left = re!(format!(
        r"^(?:에서|보다|에\s이어|[가-힣]{{0,2}}(?:지만|으나|는데|다가)|(?:[을를에로]|으로|까지)?\s?[가-힣]{{0,4}}[한된던친난든진긴선]\s|의\s?{MULTIPLE}|의\s?(?:약\s)?[\d.,]+\s?(?:%|퍼센트))"
    ));
    let own_time = |figure: &&&Figure| {
        !re!(format!("(?<![가-힣])(?:{COUNTED}|{OTHER})")).test(&told[from..figure.range.start])
            || !told[figure.range.end..].starts_with("보다")
    };
    let after = |figure: &Figure| &told[figure.range.end..];
    earlier.iter().filter(own_time).any(|figure| left.test(after(figure)) || re!(ADDED).test(after(figure)))
        || earlier.first().is_some_and(|figure| {
            re!(r"(?:^|[^\d.~])\d{1,2}\s?(?:월|분기)|[상하]반기|(?:^|[\s,])(?:봄|여름|가을|겨울|연말)")
                .test(after(figure))
        })
}

/// Whether the words after a figure make it the start of a change or the base of a comparison:
/// 올해 52억 원에서 61억 원으로. Or they have a time of their own: 200만 명이 올해 찾는다.
fn is_base(tail: &str) -> bool {
    re!(concat!(
        r"^\s?(?:에서|보다|에\s?(?:비해|견줘)|대비|→|⇒|->)|^[가-힣]{0,2}던(?![가-힣])|^에\s(?:그쳤|머물|불과했)던",
        r"|^(?:여\s?명)?[이가을를은는]\s(?:지난해|작년|재작년|올해|금년|내년)(?!보다|에\s?비해|와|\s(?:대비|같은|수준))",
        // 200만 명에 19만 명 모자랐다
        r"|^[이가은는]?\s?(?:모자|부족)"
    ))
    .test(tail)
}

/// Whether the figure is one that was decided or foreseen, so that it can be for a later year:
/// 지난해 12월 14억 원을 의결했다, 지난해 12월 61억 원 규모의 예산안, 지난해 61억 원으로 올해 예산안을 짰다.
fn is_plan(between: &str, tail: &str, years: i32) -> bool {
    let set = re!(concat!(
        r"^[을를]\s?(?:[^\s,]+\s){0,2}(?:의결|편성|확정|통과|처리|가결|승인|요구|요청|신청|책정|배정|확보|반영",
        r"|제출|마련|약속|짰|잡[았아]|세[웠워])"
    ));
    let budget = re!(
        r"^(?:의|\s?규모의?|\s?상당의?)?\s?(?:[^\s,.\d]+\s){0,2}(?:올해|새해|신년|내년|20\d\d년)도?\s?(?:[^\s,.\d]+\s)?[^\s,.\d]*(?:예산|추경|살림|계획)"
    );
    // In July the wage of the next year is set. 올해 예산은 61억 원으로 확정됐다 is of this year.
    let past = years < 0
        || years == 0 && re!(r"^\s?(?:초|말|연말|\d{1,2}월|[상하]반기)(?!\s?(?:기준|현재))").test(between);
    let decided = re!(concat!(
        r"^(?:[이가은는을를도에]|으로|로|까지)?\s?(?:[^\s,.\d]+\s){0,3}[^\s,.\d]*(?:의결|편성|확정|통과|가결|승인|결정|합의",
        r"|정했|정하|정해|예상|전망|예측|내다|공약|목표|책정|배정|제출|제안|요구|요청|짰|내걸|예산안|추경|조례)"
    ));
    let whole = re!(r"^(?:의|\s?규모의?|\s?상당의?)\s(?:[^\s,.\d]+\s){0,2}[^\s,.\d]*(?:예산|추경|살림)");
    set.test(tail)
        || budget.test(tail)
        || years <= 0 && re!(r"^[^\d]{0,12}(?:목표|예상|전망|추계)").test(between)
        || past && (decided.test(tail) || whole.test(tail))
        || years < 0
            && (re!(r"^[^,.]{0,40}(?:기로|겠다고|려고|계획)").test(tail)
                || re!(r"목표|계획|예상|전망|확정|추계|결정|의결|합의|협상|협약").test(between))
}

/// Whether the figure holds today: 지난해 산불 이재민 73명은 아직 임시주택에 산다.
fn is_present(tail: &str) -> bool {
    re!(r"^[^,.!?]{0,30}(?<![가-힣])(?:아직|여전히|지금|현재)").test(tail)
}

/// Whether the word is told by somebody at another time, or dates what was said.
fn is_speech_of_another_time(text: &str, before: &str, between: &str) -> bool {
    const SAID: &str = "(?:말|밝|설명|강조|주장|전|발표|전망)(?:했|혔|하)";
    // 올해 초 정부는 7916가구라고 밝혔다
    let dates_the_report = re!(r"^\s?(?:초|말|\d{1,2}월)(?!\s?(?:기준|현재))").test(between)
        && re!(format!(r"고\s?{SAID}")).test(text);
    let old = re!(r"(?:19|20)\d\d년").test(before) && re!(SAID).test(text);
    dates_the_report || old || is_open(before)
}

/// Whether the words after the time name only what is counted. A word that the excerpts do not
/// have can be anything, 지난해 조직 개편으로 직원은 372명, and then the year may be its own. Beside
/// a word that they have it is part of the same name: 복지 예산은 where the table says 복지.
fn names_an_item(
    lead: &str,
    earlier: &[&Figure],
    own: std::ops::Range<usize>,
    known: &dyn Fn(&str) -> bool,
) -> bool {
    // The base of a comparison is no item of the figure: 올해 예산은 지난해 본예산 52억 원보다 9억 원.
    let compared = re!(format!("(?:{COMPARISON})[가-힣]*")).match_all(&lead[own.end..]);
    let rest = compared.last().map_or(lead.len(), |found| own.end + found.end());
    [own, rest..lead.len()].into_iter().all(|part| {
        let mut words = String::new();
        let mut at = part.start;
        for figure in earlier.iter().filter(|figure| part.contains(&figure.range.start)) {
            words.push_str(&lead[at..figure.range.start]);
            words.push('_');
            at = figure.range.end;
        }
        words.push_str(&lead[at..part.end]);
        let words = re!(COUNTING).replace_all(&words, |_| " ".into());
        // Words with nothing but spaces between them, up to the first particle.
        let mut phrase = Phrase::default();
        let mut end = 0;
        let mut all_named = true;
        for word in re!(r"[가-힣A-Za-z]+").match_all(&words) {
            if !words[end..word.start()].trim().is_empty() {
                all_named &= std::mem::take(&mut phrase).is_a_name("");
            }
            end = word.end();
            let word = word.all();
            let bare = re!(
                r"(?<=[가-힣A-Za-z])(?:에서[는도]?|에게|에[는도만]|엔|으로[는도]?|이며|이고|[은는이가을를의에로와과도만])$"
            )
            .remove_first(word);
            if known(word) || known(&bare) {
                phrase.known = true;
            } else if !is_plain(word) && !is_plain(&bare) {
                phrase.strange = true;
                phrase.event |= re!(format!("^(?:{EVENTS}|{ONCE})")).test(word);
            }
            if bare.len() < word.len() {
                all_named &= std::mem::take(&mut phrase).is_a_name(&word[bare.len()..]);
            }
        }
        all_named && phrase.is_a_name("")
    })
}

/// What the excerpts know of the words of one name.
#[derive(Default)]
struct Phrase {
    known: bool,
    strange: bool,
    event: bool,
}

impl Phrase {
    fn is_a_name(&self, particle: &str) -> bool {
        let is_told = matches!(particle, "" | "은" | "는" | "이" | "가" | "도" | "을" | "를");
        !self.strange || self.known && !self.event && is_told
    }
}

/// More that 지난해 can date before a name: 지난해 착공 도로, 올해 발표 기준 실업자, 지난해 사고
/// 현장인 공장.
const ONCE: &str = "발표|공표|공개|보도|조사|집계|통계|결산|감사|신규|착공|입주|입학|졸업|합격|채용|가입|매입|구입|조성|확정|지정|선정|당첨|이전|취항|출시|발매|개봉|데뷔|퇴직|이적|입단|귀국|출소|승진|\
    [가-힣]*(?<!외국|장애|직장|노|군|법|상|개|성|여|타|연예|정치|경제|언론|체육|문화|종교|미국|일본|중국)인$";

/// Words that go with any count: 말, 모두, 평균, 건수, 사람.
fn is_plain(word: &str) -> bool {
    const PARTICLE: &str = r"[은는이가을를의에로와과도만나인여월일]|에[는도만서]|에서[는도]|엔|으로|이고|이며|이?었고|이?었으며|였고|였으며|까지|가량|정도|안팎|씩|꼴";
    const TIME: &str = "말|초|초반|중반|후반|한|해|한해|동안|내내|사이|기준|현재|같은|기간|동기|상반기|하반기|분기|연말|봄|여름|가을|겨울|하루|매달|연간|연평균|월평균";
    const MEASURE: &str = "전체|모두|모든|총|약|합쳐|통틀어|평균|최대|최소|최고|최저|최다|역대|사상|처음|가장|많은|적은|높은|낮은|겨우|무려|불과|고작|실제|크게|조금|더|또|수|건수|개수|횟수|숫자|인원|규모|금액|액수|비율|비중|가운데|중|시간당";
    const PEOPLE: &str = "전국|국내|도내|시내|관내|시|도|구|군|회사|업체|사람|시민|주민|국민|도민|환자|이용자|숨지|숨지고|다치고|숨졌고|다쳤고";
    re!(format!("^(?:{PARTICLE}|{TIME}|{MEASURE}|{PEOPLE})$")).test(word)
}

/// Whether a name of the excerpts and a word of the sentence can be the same thing: 사과 도매가격
/// and 사과값, 전기승용차 and 전기차.
pub(super) fn is_like(name: &str, word: &str) -> bool {
    let long = |text: &str| text.chars().count() > 2;
    let start = |text: &str| text.chars().take(2).collect::<String>();
    name.contains(word) || word.contains(name) || long(name) && long(word) && start(name) == start(word)
}

/// 150만 명을 넘었다 is true of 181만 명 too, and 넘을 전망 says nothing about the year.
pub(super) fn is_limit(tail: &str, limit: f64, value: f64) -> bool {
    // 150만 명 선을 넘었다, 200만 명에 조금 못 미쳤다
    const NEAR: &str = "^(?:\\s?(?:선|고지|벽|문턱)[을를도]?|[이가은는을를도]|에도?|에는)?\\s?(?:(?:훌쩍|크게|처음(?:으로)?|한참|채|조금|약간|살짝|다소|아깝게|끝내|결국|가뿐히)\\s){0,2}";
    let over = re!(format!("{NEAR}(?:넘|뛰어넘|웃돌|돌파|이상|깼|깬|깨|뚫)"));
    let under = re!(format!(
        "{NEAR}(?:못\\s?(?:미|채|넘)|(?:미치|채우|달성하|이르|닿|넘|넘기|도달하)지\\s?못|밑돌|미만|이하|아래|모자|안\\s?되)|^에\\s(?:약\\s)?\\d[^\\s,.]*(?:\\s[^\\s,.]{{1,3}})?\\s?(?:이|가)?\\s?(?:모자|부족|못\\s?미)"
    ));
    let foreseen =
        re!(format!("{NEAR}(?:뛰어넘을|넘을|넘어설|넘길|웃돌|밑돌|깰)\\s?(?:수|것|전망|가능성|지)"));
    foreseen.test(tail)
        || value <= limit && under.test(tail)
        || value >= limit && over.test(tail) && !under.test(tail)
}

/// A year that is one of the whole line or clause: 2024년: 대출 6만 권, 방문자 14만 명, or
/// 2024년 한 해 동안 불은 1,926건 났다, where 한 해 is an amount of its own, or one of the whole
/// series of quarters or months.
pub(super) fn whole_year(lead: &str) -> Option<u32> {
    let clause = re!(r"(?<!\d)((?:19|20)\d\d)년\s한\s해[^\d.!?;\n]*$").exec(lead);
    let line = re!(r"(?:^|\n)[ \t]*(?:[-·•○ㆍ*]\s*)?((?:19|20)\d\d)년?\s?:((?:(?!(?:19|20)\d\d년)[^\n])*)$");
    // 2024년 1분기 71조원, 2분기 74조원, 3분기
    let series = re!(
        r"(?<!\d)((?:19|20)\d\d)년\s?(?:(?:[1-4]분기|1?\d월|[상하]반기)\s?[\d.,]+\s?(?:[조억만천]\s?[\d.,]*\s?)*[가-힣%]{0,3}\s?[,·]\s?)+(?:[1-4]분기|1?\d월|[상하]반기)\s?$"
    );
    clause.or_else(|| line.exec(lead)).or_else(|| series.exec(lead))?.get(1)?.parse().ok()
}

/// The words between the year of an excerpt and an amount at `at`, which follows these figures.
pub(super) fn words_after_year<'t>(text: &'t str, figures: &[Figure], at: usize, year: u32) -> &'t str {
    let is_year = |figure: &&Figure| {
        figure.date().is_some_and(|(date, part)| part == Part::Year && date.get(part) == Some(year))
    };
    // The names of an amount are near it.
    let last = figures.iter().rev().take(40).find(is_year);
    last.map_or("", |figure| &text[figure.range.end..at])
}

/// Whether the year before an amount can be the one of a report: 2026년 2월 발표한 출생아 수,
/// 2026년 경찰청 집계.
pub(super) fn is_report(between: &str) -> bool {
    re!(r"발표|공개|공표|보도|배포|발간|연보|백서|보고|자료|회의|집계|공시|공고|고시|통계|조사|결산|감사|심의|의견서|총회|의안|잠정|연설|신년사|브리핑|^년?\s?판").test(between)
}

/// Whether the header of a table says that its years are those of reports or of a count at the
/// start of a year: 발표 연도, 기준일.
pub(super) fn dates_reports(header: &str) -> bool {
    re!(r"기준\s?(?:일|시점)|(?:발표|공표|발간|공시|고시|공고|보고|작성|조사)\s?(?:연도|년도|일|시점|시기)")
        .test(header)
}

/// Whether an excerpt counts years that do not start in January: 2026학년도, 2026 수능.
pub(super) fn has_school_years(text: &str) -> bool {
    re!(r"학년도|회계연도|사업연도|(?<![A-Za-z])FY|수능|수학능력시험").test(text)
}

#[cfg(test)]
mod tests {
    use super::super::parse::{fold, read};
    use super::*;

    #[test]
    fn a_date_starts_the_field() {
        for (date, year) in [
            ("2026-05-04", 2026),
            ("2026.5.4.", 2026),
            ("2026. 5. 4.", 2026),
            ("2026/5/4", 2026),
            ("2026년 5월 4일", 2026),
            (" 2026-05-04 지면 12면", 2026),
            ("2026-05-04T09:00", 2026),
            ("2026-01-01", 2026),
            ("2025-12-31", 2025),
            ("2024-02-29", 2024),
            ("2000-02-29", 2000),
            ("1999-11-30", 1999),
        ] {
            assert_eq!(article_year(date), Some(year), "{date}");
        }
        let none = "2026|2026-05|5월 4일|20260504|26-05-04|2026-02-30|2025-02-29|1900-02-29|2026-13-01|2026-00-10\
            |2026-04-31|2026-05-00|2026-05-041|어제|지면 2026-05-04|1826-05-04||２０２６-05-04";
        for date in none.split('|') {
            assert_eq!(article_year(date), None, "{date}");
        }
    }

    /// The year of the last amount of a sentence in an article of 2026, when the excerpts have
    /// every word that `known` lets pass.
    fn year_beside(sentence: &str, known: &dyn Fn(&str) -> bool) -> Option<u32> {
        let text = fold(sentence);
        let figures = read(&text);
        meant_year(&text, &figures, figures.iter().rposition(counts).expect(sentence), 2026, known)
    }
    fn year(sentence: &str) -> Option<u32> {
        year_beside(sentence, &|_| true)
    }

    #[test]
    fn a_word_before_the_figure_gives_its_year() {
        for (sentence, expected) in [
            ("재작년 예산은 47억 원이다.", 2024),
            ("지지난해 예산은 47억 원이다.", 2024),
            ("지난해 예산은 52억 원이다.", 2025),
            ("지난 해 예산은 52억 원이다.", 2025),
            ("작년에는 52억 원을 썼다.", 2025),
            ("지난 한 해 52억 원을 썼다.", 2025),
            ("지난해 말 기준 회원은 900명이다.", 2025),
            ("예산은 지난해 12월 기준 52억 원이다.", 2025),
            ("올해 예산은 61억 원이다.", 2026),
            ("금년 예산은 61억 원이다.", 2026),
            ("올봄 축제에는 5만 명이 왔다.", 2026),
            ("올여름 축제에는 5만 명이 왔다.", 2026),
            ("올가을 축제에는 5만 명이 왔다.", 2026),
            ("올 상반기 매출은 61억 원이다.", 2026),
            ("올 3분기 매출은 61억 원이다.", 2026),
            ("올 6월 매출은 61억 원이다.", 2026),
            ("올 들어 매출은 61억 원이다.", 2026),
            ("시는 올해 61억 원을 쓰기로 했다.", 2026),
            ("내년 예산은 70억 원이다.", 2027),
            ("내후년 예산은 80억 원이다.", 2028),
            // The nearest word counts, and the base of a comparison does not.
            ("예산은 작년 52억 원, 올해 61억 원이다.", 2026),
            ("올해 예산은 지난해보다 9억 원 늘었다.", 2026),
            ("올해 예산은 지난해 같은 기간보다 9억 원 늘었다.", 2026),
            ("올해 예산은 지난해 본예산 52억 원보다 9억 원 늘었다.", 2026),
            ("올해 예산은 지난해의 두 배인 104억 원이다.", 2026),
            ("지난해 예산은 전년보다 5억 원 늘었다.", 2025),
            ("시는 지난해에 이어 올해도 61억 원을 쓴다.", 2026),
            ("지난해 발생한 화재는 1926건이다.", 2025),
            ("지난해 시를 찾은 관광객은 181만 명이다.", 2025),
            ("지난해 ‘빛 축제’ 방문객은 52만 명이다.", 2025),
        ] {
            assert_eq!(year(sentence), Some(expected), "{sentence}");
        }
    }

    #[test]
    fn a_doubt_gives_no_year() {
        for sentence in [
            "예산은 61억 원이다.",
            "예산 61억 원은 지난해보다 많다.",
            // Years that the sentence counts from another one, or no calendar years.
            "당시 지난해 예산은 52억 원이었다.",
            "지난해 회계연도 예산은 52억 원이다.",
            "올해 학년도 신입생은 512명이다.",
            "재작년에 이어 이듬해에도 52억 원을 썼다.",
            "지난해 말 그해 예산은 52억 원이었다.",
            // Another time is nearer.
            "지난해 전년 예산은 47억 원이었다.",
            "작년이 아니라 2024년 예산이 47억 원이다.",
            "지난해 예산은 줄어 2년 전 47억 원으로 돌아갔다.",
            "지난해 화재는 한 해 전 95건으로 돌아갔다.",
            "지난해 센터는 지난달 이용자 500명이 됐다.",
            "지난해 문이 열려 지금은 회원이 900명이다.",
            // Several years at once.
            "재작년과 지난해 방문객은 45만 명이다.",
            "지난해와 올해 각각 52억 원을 썼다.",
            "지난해 5월부터 올해 4월까지 200만 명이 왔다.",
            "올해는 9월까지 298만 건이다.",
            // An amount moves on to a later time, or is where a change starts.
            "예산은 지난해 52억 원에서 61억 원으로 늘었다.",
            "예산은 지난해 52억 원이었지만 61억 원으로 늘었다.",
            "지난해 52억 원이던 예산은 61억 원이다.",
            "올해 예산은 52억 원에서 늘었다.",
            "올해 예산은 52억 원보다 많다.",
            "지난해 예산은 올해보다 9억 원 적었다.",
            // A predicate of its own takes the word.
            "지난해 의회를 통과한 예산은 61억 원이다.",
            "지난해 개관한 도서관의 예산은 61억 원이다.",
            "지난해 의무가 생기고 나서 사고는 51건이다.",
            "지난해 화재 사고 이후 충전기는 4만5300대다.",
            "올해 정부 자료에 따르면 체납액은 61억 원이다.",
            "지난해 비가 와서 취소됐다. 예산은 61억 원이다.",
            "지난해 작황이 좋아 사과값은 6만3900원이다.",
            "지난해 12월 예산 61억 원을 의결했다.",
            "지난해 12월 본회의에서 예산 61억 원을 원안대로 처리했다.",
            "시는 지난해 61억 원을 쓰기로 했다.",
            // Told at another time.
            "시장은 “지난해 관광객이 150만 명이었다”고 말했다.",
            "2025년 시장은 지난해 관광객이 150만 명이라고 밝혔다.",
            "올해 초 정부는 귀농 가구가 7916가구라고 밝혔다.",
            "지난해 판매는 전국 평균보다 많은 5만 대였다.",
            "지난겨울 모금액은 47억 원이다.",
        ] {
            assert_eq!(year(sentence), None, "{sentence}");
        }
    }

    #[test]
    fn the_year_counts_from_the_date() {
        let text = fold("지난해 예산은 52억 원이다.");
        let figures = read(&text);
        let place = figures.iter().position(counts).unwrap();
        for (date, expected) in [("2026-01-01", 2025), ("2026-12-31", 2025), ("2027-01-01", 2026)] {
            let article = article_year(date).unwrap();
            assert_eq!(meant_year(&text, &figures, place, article, &|_| true), Some(expected));
        }
    }

    #[test]
    fn a_word_that_the_excerpts_do_not_have_is_a_doubt() {
        let budget = |word: &str| is_like("예산", word);
        for sentence in [
            "지난해 예산은 모두 52억 원이다.",
            "지난해 12월 말 기준 예산은 52억 원이다.",
            "작년에는 예산 가운데 52억 원을 썼다.",
        ] {
            assert_eq!(year_beside(sentence, &budget), Some(2025), "{sentence}");
        }
        assert_eq!(year_beside("지난해 복지 예산은 52억 원이다.", &budget), Some(2025));
        for sentence in [
            "지난해 우승팀의 예산은 52억 원이다.",
            "지난해 규정에 맞춘 예산은 52억 원이다.",
            "지난해 착공 도로 예산은 52억 원이다.",
            "지난해 예산 삭감으로 적자는 52억 원이다.",
        ] {
            assert_eq!(year_beside(sentence, &budget), None, "{sentence}");
        }
        // The base of a comparison is no item.
        assert_eq!(year_beside("올해 예산은 지난해 결산액보다 9억 원 많다.", &budget), Some(2026));
        for (name, word) in
            [("급식", "급식비"), ("사과 도매가격", "사과"), ("전기승용차", "전기차"), ("이용자", "이용객")]
        {
            assert!(is_like(name, word), "{name} {word}");
        }
        assert!(!is_like("예산", "직원"));
    }

    #[test]
    fn a_word_too_far_away_is_a_guess() {
        let list = "해솔읍 63명, ".repeat(30);
        assert_eq!(year(&format!("지난해 신청은 {list}누리읍 41명이다.")), None);
        assert_eq!(year("지난해 신청은 해솔읍 63명, 누리읍 41명이다."), Some(2025));
    }

    #[test]
    fn a_year_in_brackets_must_be_the_same() {
        assert_eq!(year("지난해(2025년) 예산은 52억 원이다."), Some(2025));
        assert_eq!(year("지난해(2023년) 예산은 43억 원이다."), None);
    }

    #[test]
    fn a_limit_holds_for_more_than_one_value() {
        assert!(is_limit("을 넘었다.", 150.0, 181.0));
        assert!(!is_limit("을 넘었다.", 150.0, 120.0));
        assert!(is_limit("에 못 미쳤다.", 200.0, 181.0));
        assert!(!is_limit("이었다.", 150.0, 181.0));
        for tail in [
            "에 미치지 못했다.",
            "을 채우지 못했다.",
            "은 달성하지 못했다.",
            "에 19만 명 모자랐다.",
            "을 밑돌았다.",
        ] {
            assert!(is_limit(tail, 200.0, 181.0), "{tail}");
            assert!(!is_limit(tail, 150.0, 181.0), "{tail}");
        }
        for tail in [" 선을 넘었다.", " 벽을 깼다.", " 고지를 넘어섰다.", "을 처음 돌파했다."]
        {
            assert!(is_limit(tail, 150.0, 181.0), "{tail}");
            assert!(!is_limit(tail, 200.0, 181.0), "{tail}");
        }
        assert!(is_limit("을 넘을 전망이다.", 181.0, 150.0));
    }
}

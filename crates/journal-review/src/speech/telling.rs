//! Divides a passage that reports speech into the statement and the words of the article around it.
//!
//! The words around a statement may only name the speaker, the time, the place or occasion of the
//! speech and the verb of saying. This is a positive match: whatever it does not know, such as
//! 국장을 해임했다 or 창고가 불에 타자, counts as the article's own words, which the speech does
//! not cover. Known limits: an act in a noun (해임 현장에서) is not seen, and without quotation
//! marks an act between the speaker and the statement counts as a part of the statement.

use crate::reading::{Place, read};
use crate::wording::PAST;
use journal_source::js::{Caps, trim};
use journal_source::re;
use std::ops::Range;
use std::sync::LazyLock;

/// Nouns that take 했다 to say something.
const SAYING: &str = "(?:말|말씀|전|답|대답|답변|주장|강조|설명|발표|발언|공개|언급|반박|지적|비판|비난|해명|보고|소개|증언|진술|토로|호소|역설|단언|확인|시인|인정|고백|회고|회상|통보|공지|안내|보도|우려|평가|일갈|질타|촉구|요구|당부|요청|제안|항변|항의|논평)";
/// Nouns for what was said.
pub(super) const SAID: &str =
    "(?:말|말씀|설명|주장|발언|해명|답변|전언|진술|증언|언급|얘기|이야기|입장|코멘트)";
/// How words are attached to the statement before them: “…”이라고, 늘었다|며.
pub(super) const ATTACHED: &str = "(?:이?라고도?|고도?|하고|이?라며|며|이?라면서|면서)";
const DONE: &str =
    r"(?:했다|했습니다|하였다|한다|합니다|하고\s있다|한\s?(?:바|적)(?:이|가|도)?\s?있다|해\s?왔다)";
/// The verbs that end a report and affirm it: 말했다, 강조한 바 있다, 밝혔다.
static VERB: LazyLock<String> = LazyLock::new(|| {
    format!(
        r"(?:{SAYING}(?:을|를)?\s?{DONE}|(?:밝혔|밝힌\s?(?:바|적)(?:이|가|도)?\s?있|밝히고\s있|알렸|알려\s?왔|덧붙였|적었|썼|꼬집었|외쳤|털어놨|털어놓았)(?:다|습니다)|밝힌다|알린다|덧붙인다)"
    )
});

/// A passage that reports speech, in byte ranges.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Telling {
    /// The words of the speaker, or the whole passage when it holds no statement (참여 의사를 밝혔다).
    pub said: Vec<Range<usize>>,
    /// The article's own words around the statement that say more than who spoke, when and where.
    pub beside: Vec<Range<usize>>,
    /// The words after the statement, with the verb of saying. Empty when there are none.
    pub ending: Range<usize>,
    /// The verb takes the statement as a question or a demand: 420명이냐고, 늘리자고, 늘리라고.
    pub asks: bool,
}

impl Telling {
    pub fn read(text: &str) -> Self {
        let clauses = read(text).clauses;
        let quotes: Vec<_> =
            clauses.into_iter().filter(|c| c.place == Place::Quote).map(|c| c.range).collect();
        if quotes.is_empty() { Self::without_marks(text) } else { Self::with_marks(text, quotes) }
    }

    fn with_marks(text: &str, said: Vec<Range<usize>>) -> Self {
        let starts = said.iter().map(|quote| quote.start).chain([text.len()]);
        let ends = [0].into_iter().chain(said.iter().map(|quote| quote.end));
        let around = ends.zip(starts).map(|(start, end)| bare(text, start..end));
        let ending = bare(text, said.last().map_or(0, |quote| quote.end)..text.len());
        let is_plain = |words: &Range<usize>| {
            let (first, last) = (words.start < said[0].start, words.end > ending.start);
            let words = &text[words.clone()];
            if last { reports(words) } else { (first && names_the_speech(words)) || links(words) }
        };
        let beside = around.filter(|words| !words.is_empty() && !is_plain(words)).collect();
        Self { said, beside, ending, asks: false }
    }

    /// 대변인은 | 신청자가 420명이었다 | 고 말했다.
    fn without_marks(text: &str) -> Self {
        // -는 also ends a statement before a noun for it: 420명이라 | 는 게 대변인의 설명이다.
        let attached = re!(format!(
            r"(?<=[가-힣][다라냐자])(?:(?:고도?|며|면서)[,\s]|는\s+(?:(?:게|것이|것은)\s|(?:\S+\s+)?(?:{SAID}|취지|뜻|의견|견해)))"
        ));
        let source = re!(r"^([^,]*?\S)에\s*(?:따르면|의하면)[,\s]\s*").exec(text);
        let end = attached.match_all(text).last().map(|end| end.start());
        // 자료에 따르면 “가”라는 단체는 …: only a verb of saying ends the statement.
        let end = end.filter(|end| source.is_none() || reports(trim_marks(&text[*end..])));
        let mut start = source.as_ref().map_or(0, |source| source.end());
        let mut beside: Vec<_> = source
            .iter()
            .filter(|source| {
                source.get(1).is_some_and(|words| !names_the_speech(words) || subjects(words) > 0)
            })
            .map(|source| bare(text, 0..source.end()))
            .collect();
        let Some(end) = end else {
            return Self { said: vec![bare(text, start..text.len())], beside, ..Self::default() };
        };
        let ending = bare(text, end..text.len());
        // 420명이라 | 고 대변인은 말했다: the speaker stands behind.
        if source.is_none()
            && subjects(&text[ending.clone()]) == 0
            && let Some(head) = speaker_before(&text[..end])
        {
            start = head;
            beside.extend((!names_the_speech(&text[..head])).then(|| bare(text, 0..head)));
        }
        if !reports(&text[ending.clone()]) {
            beside.push(ending.clone());
        }
        let asks = re!(r"(?:냐|자|(?:하|으|시키|늘리|줄이|올리|내리|높이|낮추|막으)라)$").test(&text[..end]);
        Self { said: vec![bare(text, start..end)], beside, ending, asks }
    }
}

fn trim_marks(words: &str) -> &str {
    words.trim_matches(|c: char| c.is_whitespace() || "“”\"‘’'「」『』.,!?。…".contains(c))
}

/// The range without spaces and marks at its ends.
fn bare(text: &str, range: Range<usize>) -> Range<usize> {
    let words = &text[range.clone()];
    let kept = trim_marks(words);
    let start = range.start + (kept.as_ptr() as usize - words.as_ptr() as usize);
    start..start + kept.len()
}

/// Where the speaker ends in a sentence without quotation marks: the first topic, or else the
/// first subject. `None` when the sentence leaves the speaker out (신청자 420명이 왔다고 밝혔다).
fn speaker_before(words: &str) -> Option<usize> {
    let marked: Vec<_> =
        re!(r"\S+").match_all(words).into_iter().filter(|word| subject(word.all())).collect();
    let topic = marked.iter().find(|word| re!(r"[은는][,，]?$").test(word.all()));
    // 국장이 신청자는 …라고: 국장 speaks. 창고가 불에 타자 시장은 …라고: 시장 speaks.
    let first = marked.first()?;
    let between = topic.map_or("", |topic| words[first.end()..topic.start().max(first.end())].trim());
    let end =
        if between.split_whitespace().all(is_plain) { first.end() } else { topic.unwrap_or(first).end() };
    let counted = re!(r"\d[\d,.]*\s*(?!\d*[년월일시분])[가-힣]+[이가]$").test(&words[..end]);
    (!counted).then_some(end)
}

/// Whether the word is marked as a subject or a topic.
fn subject(word: &str) -> bool {
    let word = trim_marks(word);
    // Nouns such as 작가 and 어린이, and 3일은, 이날은, 회견에서는, 때는.
    let other = re!(
        r"(?:작|국|평|문|업|동|활동|정치|소설|건축|투자|음악|미술|만화|상|물|휴|허|인|증|추)가$|(?:어린|젊은|늙은|높|길|나|아|사|차)이$|(?:에|에서|으?로|때|까지|부터)[은는]$|^(?:이날|그날|당시|최근|올해|지난해|앞서|\d+[년월일])[은는]$"
    );
    re!(r"[가-힣A-Za-z\d)](?:은|는|이|가|께서|께서는)$").test(word) && !other.test(word)
}

fn subjects(words: &str) -> usize {
    let words: Vec<_> = words.split_whitespace().collect();
    // 김가은 대변인은: a name that ends like a subject.
    let name = |word: &str| {
        re!(r"^[김이박최정강조윤장임한오서신권황안송류유전홍고문양손배백허남심노하곽성차주우구민진지엄채원천방공현][가-힣][은이가]$").test(word)
    };
    let is_name = |at: usize| name(words[at]) && words[at + 1..].iter().take(3).any(|next| subject(next));
    (0..words.len()).filter(|&at| subject(words[at]) && !is_name(at)).count()
}

/// Whether the words only name the speaker, the time, and the place or occasion of the speech.
pub(super) fn names_the_speech(words: &str) -> bool {
    // (가온=새봄뉴스), 의원(45). A note in brackets can hold an event, so it has no space or past tense.
    let note = re!(format!(r"\((?:(?![{}])[^()\s])*\)", *PAST));
    let occasion = re!(
        r"(?:기자회견|회견|브리핑|간담회|설명회|보도자료|자료|성명|성명서|입장문|논평|담화|담화문|글)[을를]\s+(?:열고|열어|갖고|내고|내어|내|올리고|올려|배포하고|배포해)(?!\S)|[을를]\s+통(?:해|하여)(?:서|서는)?(?!\S)|(?<=[과와]\s)만나(?!\S)|(?<=[과와]\s)만난(?=\s+자리에서)|(?:방송|라디오|유튜브|인터뷰|프로그램)에\s+(?:나와|나와서|출연해|출연해서)(?!\S)|(?:이에|(?:질문|질의|물음)에)\s+(?:대해|대해서|대해서는|대한)(?!\S)|이와\s+관련(?:해|해서|하여)(?!\S)|(?:열린|가진)(?=\s+(?:\S+\s+){0,3}?\S*(?:회견|브리핑|간담회|설명회|회의|총회|토론회|인터뷰|행사|집회)(?:에서|에서는)(?!\S))"
    );
    let words = note.remove_all(words);
    let words = occasion.remove_all(&words);
    subjects(&words) <= 1 && words.split_whitespace().map(trim_marks).all(is_plain)
}

/// Whether a word beside a statement is a noun, an adverb or a time, and no act.
fn is_plain(word: &str) -> bool {
    let place = re!(r"(?:에서|에게|한테|께|의|과|와)(?:는|도|만)?$");
    let moment = re!(
        r"^(?:\d{1,4}(?:년|월|일|시|분)|(?:오전|오후|이날|그날|당일|전날|어제|오늘|최근|지난달|이달|지난해|올해|이|그|이후|[월화수목금토일]요일))(?:에|에는|에도)?$|^제?\d+(?:차|회|호|층|대|기|과|팀|선)\p{L}*$"
    );
    let addressed = re!(
        r"(?:질문|물음|질의|취재|취재진|기자단|본지|페이스북|SNS|소셜미디어|블로그|홈페이지|누리집|엑스|트위터|유튜브|방송|라디오)에(?:는|도)?$|^(?:서면|전화|문자|이메일|영상|화상|공식|공개적으)으?로$"
    );
    if word.is_empty() || moment.test(word) || addressed.test(word) || subject(word) {
        return true;
    }
    if re!(r"\d|[을를에로]$|보다$|처럼$|때문$").test(word)
        && !re!(r"^(?:서로|바로|새로|별도로|마을)$|(?:목소리로|적으로)$").test(word)
    {
        return false;
    }
    place.test(word) && !re!(r"(?:나|가|오|아|어|려)와$").test(word) || !is_verb(word)
}

/// Whether a word without a particle is a verb that joins or modifies, or puts one event after another.
fn is_verb(word: &str) -> bool {
    let time_of_an_event = re!(
        r"^(?:뒤|후|직후|직전|가운데|도중|동안|대신|채|끝|중|따라|따른|관련|관련해|위해|위한|대해|대한|관해)$"
    );
    let past = re!(format!(r"[{}]", *PAST));
    let joining = re!(
        r"(?:며|면서|지만|는데|은데|던데|다가|도록|자마자|려고|고서|거나|든지|듯이|기만)$|(?<!사|보|광|창|신|최|재|금|경|권|원|피|상|항|선|충|기|부|차|중)고$|(?:[하되르치키늘줄타]|(?<!관|대|분|수|처)리|(?<!지|소)지|끝나|일어나|드러나)자$|(?:[돼져겨켜혀쳐춰줘둬]|[맞받찾앉모쫓잡막살몰놓남쌓깎닦]아|(?<!배|우|격|고|반|염|독|심)려|(?<!피|이|올|난|남|동|서|김|진|저|재|침|오|방|공|손|상|살|자|항)해|[들돌찾]어|나와|나가)$|(?:해|져|어|아|와|려|돼|나|켜|겨|여|춰|쳐|가)서$|(?:[하되보]|으)[니면]$"
    );
    let modifying = re!(
        r"(?:[된던둔킨]|(?<!북|남|대|권|제|기|상|하|무|최대|^)한|(?:너|러|려|커|아|어|라|해|겨|빠|숨|번|던|터)진|[내열떨올풀쓰]린|(?<!부|모|양)친|(?:떠|물러|일어|드러|태어|끝|달아|만)난|[남숨넘빼앗]긴|(?:나|들어|돌아|올라|끌려)간|(?:나|들어|돌아|다녀)온|(?<!역|분)할|만든|지켜본|앞장선|[늘줄]어든|[내보])$|^(?:탄|난|낸|연|준|선|온|간|본|쓴|산)$"
    );
    [time_of_an_event, past, joining, modifying].iter().any(|re| re.test(word))
}

/// Whether the words after a statement only report it: 고 대변인은 24일 말했다, 라는 입장을 밝혔다.
pub(super) fn reports(words: &str) -> bool {
    let told = re!(format!(r"^{ATTACHED}?\s*(?:(.*?)\s+)?{}$", *VERB));
    let noun = re!(format!(
        r"^(?:이?라)?는\s+(?:(?:게|것이|것은|내용의)\s+)?(?:(.*?)\s+)?(?:취지로\s+{}|(?:{SAID}|뜻|의견|견해)(?:(?:이|입니|이었)?다|[을를]\s+(?:\S+에\s+)?(?:밝혔|전했|했|냈|내놨|내놓았|나타냈|남겼|되풀이했)(?:다|습니다)))$",
        *VERB
    ));
    let said = re!(format!(r"^{ATTACHED}\s*(?:(.*)\s+)?{DONE}$"));
    // Before the verb stands no bare noun: 국장 해임 발표했다, 되묻기만 했다.
    let before_a_verb = |word: &str| {
        let manner = re!(
            r"^(?:이날|거듭|재차|다시|또|직접|공식|모두|함께|이같이|이처럼|이렇게|그대로|잇따라|연신|바로|즉각|잘라|힘줘|\d+일|(?:오전|오후))$|(?:히|하게|스럽게|목소리로|적으로)$|(?:에서|에게|에|의)$"
        );
        subject(word) || manner.test(word)
    };
    let lead = |found: Option<Caps>, verb: bool| {
        found.is_some_and(|found| {
            let lead = found.get(1).unwrap_or_default();
            names_the_speech(lead) && (!verb || lead.split_whitespace().last().is_none_or(before_a_verb))
        })
    };
    lead(told.exec(words), true) || lead(said.exec(words), true) || lead(noun.exec(words), false)
}

/// Whether the words between two quotations only lead from one to the next: 이라며, 고 말한 뒤.
fn links(words: &str) -> bool {
    let attached = re!(format!(r"^{ATTACHED}(?!\S)"));
    let saying = re!(format!(
        r"(?:^|\s)(?:{SAYING}?(?:했고|했으며|했지만|하며|하고|하면서|했다|한\s(?:뒤|후|데\s이어))|밝(?:혔고|혔으며|히며|히고|히면서|혔다|힌\s(?:뒤|후|데\s이어))|덧붙(?:였고|였으며|이며|였다))(?!\S)"
    ));
    let words = attached.remove_first(words);
    trim(&words).is_empty() || saying.split(&words).into_iter().all(names_the_speech)
}

/// Whether the words after the last statement only say how the speaker judged, promised or asked it:
/// 고 진단했다, 고 거듭 약속했다, 고 따져 물었다. Such a verb speaks of the statement before it and
/// not of a fact in an earlier one.
pub(crate) fn closes_a_judgment(ending: &str) -> bool {
    re!(format!(
        r"^{ATTACHED}?\s*(?:(?:거듭|재차|다시|또|함께|이날|직접)\s+)*(?:(?:진단|분석|전망|예상|예측|기대|관측|약속|다짐|질문|반문|질의){DONE}|(?:내다[봤보았]+|(?:되|따져\s?)?물었|따졌)(?:다|습니다))$"
    ))
    .test(trim_marks(ending))
}

/// Whether the article's own words only tell that the speaker asked for something: 며 정부에 대책
/// 마련을 촉구했다. Another act beside it (며 문을 닫고 도움을 요청했다) is more than that.
pub(crate) fn asks_for_a_thing(words: &str) -> bool {
    let request = re!(format!(
        r"^{ATTACHED}?\s*((?:[가-힣A-Za-z\d·]+\s+){{0,5}}[가-힣A-Za-z\d·]+[을를])\s+(?:거듭\s+|재차\s+|함께\s+)?(?:요청|촉구|요구|당부|호소|제안|건의|주문){DONE}$"
    ));
    // Only nouns and their particles: no 닫고, 만나, 부순 뒤, 하면서.
    let noun = re!(r"(?:[을를의]|에|에게|에도|께|과|와|등|및)$");
    let joined = re!(r"(?:고|며|면서|해|하여|아|어|여|자|뒤|후|[은는던된한])$");
    request
        .exec(trim_marks(words))
        .and_then(|found| found.get(1).map(str::to_owned))
        .is_some_and(|thing| thing.split_whitespace().all(|word| noun.test(word) || !joined.test(word)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The statement, and the words of the article that the speech does not cover.
    fn parts(text: &str) -> (Vec<&str>, Vec<&str>) {
        let telling = Telling::read(text);
        let words = |ranges: Vec<Range<usize>>| ranges.into_iter().map(|range| &text[range]).collect();
        (words(telling.said), words(telling.beside))
    }

    #[test]
    fn the_speaker_the_time_the_place_and_the_verb_are_no_statement() {
        let said = "신청자가 420명이었다";
        for (before, after) in [
            ("시장은", "고 말했다."),
            ("시장은 3일", "고 밝혔다."),
            ("시장은 이날 오전 시청 회의실에서", "라고 설명했다."),
            ("김가은 도서관 대변인은 본지와의 통화에서", "고 했다."),
            ("(해솔=가상뉴스) 김하나 기자 = 해솔구는", "고 24일 밝혔다."),
            ("구청장은 3일 기자회견을 열고", "며 이같이 말했다."),
            ("구청장은 보도자료를 통해", "는 입장을 밝혔다."),
            ("구청 관계자는 기자들과 만나", "면서 거듭 강조했다."),
            ("", "고 한 관계자는 전했다."),
            ("", "고 대변인은 강조한 바 있다."),
        ] {
            let text = format!("{before} “{said}”{after}");
            assert_eq!(parts(&text), (vec![said], vec![]), "{text}");
            // The same frame without quotation marks.
            let text = trim(&format!("{before} {said}{after}")).to_owned();
            assert_eq!(parts(&text).1, [""; 0], "{text}");
        }
        for text in [
            "신청자가 420명이었다는 게 대변인의 설명이다.",
            "통계에 따르면 신청자는 420명이었다.",
            "시장은 “신청자가 420명이었다”며 “예산은 3억 원이었다”고 말했다.",
            "시장은 “신청자가 420명이었다”고 말한 뒤 “예산은 3억 원이었다”고 덧붙였다.",
            "신청자 420명이 서류를 냈다고 밝혔다.",
            "24개 대학이 참여 의사를 밝혔다.",
        ] {
            assert_eq!(parts(text).1, [""; 0], "{text}");
        }
    }

    #[test]
    fn an_act_that_the_article_tells_itself_is_found() {
        for (text, own) in [
            ("시장은 “가가 나다”고 말하고 국장을 해임했다.", "고 말하고 국장을 해임했다"),
            ("시장은 “가가 나다”며 국장을 해임했다.", "며 국장을 해임했다"),
            ("시장은 “가가 나다”고 말한 뒤 사퇴했다.", "고 말한 뒤 사퇴했다"),
            ("시장은 “가가 나다”고 말했다. 이어 국장이 사퇴했다.", "고 말했다. 이어 국장이 사퇴했다"),
            ("시장은 “가가 나다”라며 되묻기만 했다.", "라며 되묻기만 했다"),
            ("창고가 불에 타자 시장은 “가가 나다”고 말했다.", "창고가 불에 타자 시장은"),
            ("시장은 창고가 무너진 자리에서 “가가 나다”고 말했다.", "시장은 창고가 무너진 자리에서"),
            ("사퇴한 국장은 “가가 나다”고 말했다.", "사퇴한 국장은"),
            ("해임된 국장은 “가가 나다”고 말했다.", "해임된 국장은"),
            ("시장은 국장을 해임하며 “가가 나다”고 말했다.", "시장은 국장을 해임하며"),
            ("시장은 국장 해임에 대해 “가가 나다”고 말했다.", "시장은 국장 해임에 대해"),
            ("시장은 “가가 나다”며 국장을 해임하고 “다가 라다”고 말했다.", "며 국장을 해임하고"),
            ("시장은 가가 나였다고 말하고 국장을 해임했다.", "고 말하고 국장을 해임했다"),
            ("사퇴한 국장은 가가 나였다고 말했다.", "사퇴한 국장은"),
            ("의회가 표결에 대해 다투자 시장은 “가가 나다”고 말했다.", "의회가 표결에 대해 다투자 시장은"),
            ("창고가 불에 타자 시장은 가가 나였다고 말했다.", "창고가 불에 타자 시장은"),
            ("시장은 “가가 나다”고 국장 해임 발표했다.", "고 국장 해임 발표했다"),
            ("시장은 “가가 나다”고 말했고 국장은 이를 전했다.", "고 말했고 국장은 이를 전했다"),
            ("창고가 무너진 뒤 통계에 따르면 가는 나였다.", "창고가 무너진 뒤 통계에 따르면"),
        ] {
            assert_eq!(parts(text).1, [own], "{text}");
        }
    }

    #[test]
    fn the_statement_stands_between_the_speaker_and_the_verb() {
        let text = "대변인은 신청자가 지난달 420명이었다고 말했다.";
        assert_eq!(parts(text).0, ["신청자가 지난달 420명이었다"]);
        let text = "국장이 신청자는 420명이라고 분명히 말했다.";
        assert_eq!(parts(text), (vec!["신청자는 420명이라"], vec![]));
        let text = "지난달 신청자는 420명이라고 대변인은 덧붙였다.";
        assert_eq!(parts(text).0, ["지난달 신청자는 420명이라"]);
        for (text, asks) in [
            ("시장은 신청자가 420명이냐고 말했다.", true),
            ("시장은 직원을 420명으로 늘리자고 말했다.", true),
            ("시장은 직원을 420명으로 늘리라고 말했다.", true),
            ("시장은 신청자가 420명이라고 말했다.", false),
        ] {
            assert_eq!(Telling::read(text).asks, asks, "{text}");
        }
    }
}

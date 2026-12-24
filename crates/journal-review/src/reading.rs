//! Reads a passage clause by clause: who speaks, and whether a record can confirm the clause.
//!
//! The end of a clause decides what it states: a past event, an expectation, a demand, a
//! question or a judgment. Known limits:
//!
//! * Without quotation marks the first of two subjects is taken for the speaker. In
//!   이번 사업은 시장이 주도했다고 전했다 it is not, and 이번 사업은 becomes a `Frame`.
//! * A present state without a figure (비상구가 막혀 있다) is `Unclear`.
//! * Irony, and a judgment in words that `wording::judges` does not list, are not seen.
//! * `tells_on_others` sorts by the subject and the verb, so a harmless act of another person
//!   (김 의원이 회의에 참석했다) holds a row back as an accusation does.

use crate::segments::subjects_of;
use crate::speech::SpeechScope;
use crate::triage::{makes_a_thing_known, quoted_names, reports_speech};
use crate::wording::{
    FUTURE, PAST, PRESENT, accuses, amount, came_about, duty, ends_in_an_official_act,
    ends_in_value_judgment, event_fact, forecast, has_assessment, is_office, judges, last_word,
    names_somebody, quantitative,
};
use journal_source::js::{Caps, Re, trim, trim_start};
use journal_source::re;
use std::ops::Range;

/// What a clause states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An event, a record or a figure that a source can confirm.
    Factual,
    /// Only a judgment, an expectation, a demand or a question.
    Nonfactual,
    /// Neither is certain: an allegation, a denial, a condition, an estimate, a plan (문을 열
    /// 예정이다), or a judgment that holds a fact.
    /// Every `Frame` is unclear.
    Unclear,
}

/// Whose words a clause holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The words of the article itself, also a fact beside a quotation.
    Narrator,
    /// Inside quotation marks of any kind. Quoted names are not quotes.
    Quote,
    /// Speech without quotation marks.
    Reported,
    /// The speaker, the date or place of the speech, and the reporting verb.
    Frame,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clause {
    /// Byte offsets into the passage, without spaces or quotation marks at the ends.
    pub range: Range<usize>,
    pub kind: Kind,
    pub place: Place,
}

/// The clauses of a passage in their order. They do not overlap, and no letter or digit
/// stays outside them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    /// The answer of `triage::reports_speech`, which is frozen. New reporting frames change
    /// the clauses and not this field. For an excerpt ask `retells_speech`.
    pub speech: bool,
    pub clauses: Vec<Clause>,
}

pub fn read(text: &str) -> Reading {
    let speech = reports_speech(text);
    let mut reading = Reading { speech, clauses: vec![] };
    let quotes = if speech { quotations(text) } else { vec![] };
    if quotes.is_empty() {
        if let Some(said) = reported_words(text).filter(|_| speech) {
            reading.add_frame(text, 0..said.start);
            reading.add_clauses(text, said.clone(), Place::Reported);
            reading.add_frame(text, said.end..text.len());
        } else if wants_a_thing(text) && !takes_for_granted(text) {
            let place = if speech { Place::Reported } else { Place::Narrator };
            reading.add(text, 0..text.len(), Kind::Nonfactual, place);
        } else {
            // Without a statement these are the words of the article.
            reading.add_clauses(text, 0..text.len(), Place::Narrator);
            // 결백을 주장했다: only the saying, and not a word of what was said.
            if speech
                && !makes_a_thing_known(text)
                && let Some(last) = reading.clauses.last_mut().filter(|last| says(&text[last.range.clone()]))
            {
                (last.kind, last.place) = (Kind::Unclear, Place::Frame);
            }
        }
        return reading;
    }
    let mut at = 0;
    for quote in &quotes {
        reading.add_frame(text, at..quote.start());
        let words = (1..=3).find_map(|group| quote.range(group)).unwrap_or_default();
        reading.add_clauses(text, words, Place::Quote);
        at = quote.end();
    }
    reading.add_frame(text, at..text.len());
    reading
}

impl Reading {
    /// The clauses that state something: all but the frames.
    fn stated(&self) -> impl Iterator<Item = &Clause> {
        self.clauses.iter().filter(|clause| clause.place != Place::Frame)
    }
    pub(crate) fn has(&self, kind: Kind) -> bool {
        self.stated().any(|clause| clause.kind == kind)
    }
}

/// Whether the words end in a verb of saying: 결백을 주장했다, 문제점을 지적하고 있다.
fn says(words: &str) -> bool {
    re!(
        r"(?:말|밝[혔히힌]|전[했하한]|주장|강조|설명|지적|비판|평가|덧붙|발표|발언|언급|반박|해명|호소|촉구|비난)[^\s.]*(?:\s+(?:있|왔|바)\S*)?[\s\p{P}]*$"
    )
    .test(words)
}

/// The speaker in the words after a statement: “…”라고 | 구청장은 | 말했다, …했다|고 | 검찰은 | 밝혔다.
fn speaker_behind(rest: &str) -> Option<&str> {
    let behind = re!(
        r#"^[”"’'」』]?(?:이?라고|고|이?라며|며|이?라면서|면서)[,，]?\s+((?:[^\s“”"]+\s+){0,3}?[^\s“”"]+)[은는이가]\s+(?:[^\s“”"]+\s+){0,3}?\S*(?:말|밝|전|주장|비판|강조|지적|설명|반박|촉구|발표|덧붙|평가|해명|호소|답)(?:했|혔|였)"#
    );
    // 늘었다고 관계자가 …: what follows is another statement when an ending such as 다고 is in it.
    let nested = re!(r"[다라냐자]고\s");
    let found = behind.exec(rest)?;
    let words = found.all().split_once(' ').map_or("", |(_, words)| words);
    // 이같이 밝혔다 names nobody.
    let speaker = found.get(1).filter(|speaker| !speaker.ends_with('같'));
    if nested.test(words) { None } else { speaker }
}

/// Whether the speech says what somebody other than the speaker did: 사장이 임금을 떼먹었다.
///
/// That can always be an accusation, whatever its words, and one record does not settle it. So
/// such a row keeps only the verdict on the speech. Three kinds of statement are free of it: what
/// came about (이용자가 늘었다), what an office decided (의회가 예산을 삭감했다) and what the speaker
/// did. Where nobody can tell whose act it is, it counts as another person's.
pub(crate) fn tells_on_others(text: &str) -> bool {
    let reading = read(text);
    let mut speech = Speech::default();
    for (at, clause) in reading.clauses.iter().enumerate() {
        let words = &text[clause.range.clone()];
        if matches!(clause.place, Place::Frame | Place::Narrator) {
            // 노조는 사장이 임금을 떼먹었다며 | “…”: a statement without marks beside a quotation.
            let said = statement_in_a_frame(words);
            if said.is_some_and(|said| occurred(said) && !Speech::default().allows(said, Place::Reported)) {
                return true;
            }
            if clause.place == Place::Frame {
                speech = Speech { speaker: words, verb: "", own: None };
            }
            continue;
        }
        let next = reading.clauses[at + 1..].iter().find(|next| next.place == Place::Frame);
        speech.verb = next.map_or("", |next| &text[next.range.clone()]);
        speech.speaker = speaker_behind(speech.verb).unwrap_or(speech.speaker);
        let told = match clause.kind {
            Kind::Factual => true,
            Kind::Unclear => subject(words).is_some() && re!(r"[을를]\s").test(words),
            Kind::Nonfactual => false,
        };
        if told && !speech.allows(words, clause.place) {
            return true;
        }
    }
    false
}

/// Whether the article's own words only judge a matter, demand something or ask, so that they can
/// be an opinion although they hold a figure or an event. What the lists do not know is no opinion.
pub(crate) fn weighs_a_matter(text: &str) -> bool {
    // 대통령(오른쪽)이, 위원장 측이
    let text = &re!(r"\([^()]*\)|\s?측(?=[은이도])").remove_all(text);
    let clauses = read(text).clauses;
    let Some((last, before)) = clauses.split_last() else { return false };
    let words = |clause: &Clause| {
        text[clause.range.clone()].trim_end_matches(|c: char| !c.is_alphanumeric()).to_owned()
    };
    before.iter().all(|clause| clause.kind != Kind::Factual)
        && ends_in_an_opinion(&words(last))
        && !clauses.iter().any(|clause| tells_on_somebody(&words(clause)))
}

fn ends_in_an_opinion(words: &str) -> bool {
    let asks = re!(format!(r"(?:느냐|는가|[{}]가|[일할될]까|나요|습니까|[는했]냐|[{}]나)$", *PRESENT, *PAST));
    let adjective =
        re!(r"(?:[하프크늦작많적높낮깊얕짧길]|지\s?않)다$|(?:컸|늦었|낡았|높았|낮았|많았|짧았|길었)다$");
    // 22명 많다 and 평균보다 높다 are records.
    let measured = re!(
        r"\d\S*(?<![은는이가])(?:\s\S+(?<![은는이가]))?\s+(?:더\s+)?\S+다$|보다(?:\s\S+)?\s+(?:더\s+)?\S+다$"
    );
    // 사망자 3명은 병원의 잘못이다 blames somebody, so `gives_a_verdict` does not know these.
    let blame = re!(
        r"(?:^|\s)(?:실수|잘못|착각|오판|실패|꼼수|자업자득|봉|큰돈|핵심|본질|관건|위기|시작|출발점|해법|정답)(?:이|이었|였)?다$"
    );
    // The same idioms are statements where they name somebody: 돈은 시장의 것이 아니다.
    let idiom = re!(
        r"수\s없다$|(?:게|것)(?:[은이]|은\s)?\s아니다$|(?:중요|필요|시급|아쉬|안타까|부끄러)[가-힣]*\s(?:것|건|점|일)[은는이]\s(?:\S+\s){0,6}\S+(?<![있없]|는|한)다$"
    );
    gives_a_verdict(words)
        || asks.test(words)
        || blame.test(words)
        || idiom.test(words)
        || re!(format!(r"{WEIGHED}\s\S+다$")).test(words)
        || adjective.test(words) && !measured.test(words) && !guesses(words)
}

/// Whether a clause names a person, a firm or money and is no plain judgment, or tells an act beside
/// its judgment: 김 씨는 상습범이다, 공금 3억 원은 어디로 갔나, 조카를 채용한 이사장은 뻔뻔하다.
fn tells_on_somebody(words: &str) -> bool {
    let particle = re!(r"(?:에게서?|한테서?|에서?|으?로|[의께과와이가은는을를도만])$");
    let person = |word: &str| {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric());
        let noun = particle.exec(word).map_or(word, |end| &word[..end.start()]);
        // 남의 일 and 5억 원 name nobody, and 참여자 are counted.
        let names = |noun: &str| {
            // 체포된 김 씨는, 그는, 노조 집행부는
            let alone = re!(r"^(?:씨|그|그녀|누|누구)$|(?:집행부|지도부)$").test(noun);
            (alone || noun.chars().count() > 1 && names_somebody(noun))
                && !is_office(noun)
                // 인상적인 연설 and 줄인 예산
                && !re!(r"적인$|^줄인$").test(noun)
                && !counted_people().test(noun)
                && !re!(r"[\d천만억조]원$").test(noun)
        };
        names(word) || names(noun)
    };
    let money = re!(
        r"(?<![가-힣])(?:돈|공금|기금|자금|혈세|세금|봉투|통장|계좌)(?:[이가은는을를의도로에으]|\s|$)|[\d천만억조]\s?원[이은]\s"
    );
    let parts: Vec<&str> = words.split_whitespace().collect();
    // 3억 원이 사라졌다, but not 3억 원은 너무 크다
    let happens = re!(format!(r"[{}]|[{}]다$|[있없]다$", *PAST, *PRESENT)).test(last_word(words));
    let named = parts.iter().any(|word| person(word)) || happens && money.test(words);
    named && !gives_a_verdict(words) || holds_an_act(&parts, person)
}

/// Whether somebody acts in the words before a judgment: 조카를 채용한 이사장, 봉투를 돌린 선거, 점주는 시급을
/// 떼고도, 시장은 표결에 불참한 이유를.
fn holds_an_act(parts: &[&str], person: impl Fn(&str) -> bool) -> bool {
    let object = re!(r"(?:[을를]|에게서?|한테서?|로부터|[돈원]으로)$");
    let money = re!(r"^(?:돈|공금|기금|자금|혈세|세금|봉투|통장|계좌)(?:[을를]|으로)$");
    let modifies = |word: &str| {
        let other = re!(format!(
            r"^(?:(?:위|대|관|향|통|비롯)한|[이그저]런|어떤|다른|같은|새로운|오랜|모든|{WEIGHED}|(?:많|적|작|높|낮)은)$|\d|[년원]$"
        ));
        re!(format!(r"[{}]$", *PRESENT)).test(word) && subjects_of(word).is_empty() && !other.test(word)
    };
    let joins =
        re!(r"(?:[아어와워려져혀겨켜녀쳐춰줘타돼]|(?<![위통대관향롯더])해|(?<![선보신사광경])고도?)$");
    // The list of persons cannot hold every trade, so only a word for a matter is none.
    let thing = re!(
        r"(?:[%％원년월일]|법|법안|조례|조항|정책|제도|사업|계획|행정|정치|경제|물가|세금|요금|예산|시간|세월|말|발언|태도|결과|현실|사태|논란|위기|소식|이유|것|게|시대|민심|여론|공약|대책)$"
    );
    let subject_at = |test: &dyn Fn(&str) -> bool| {
        parts.iter().position(|word| {
            re!(r"(?:[은는이가]|께서)$").exec(word).is_some_and(|end| test(&word[..end.start()]))
        })
    };
    let then = |at: Option<usize>, verb: &dyn Fn(&str) -> bool| {
        at.is_some_and(|at| parts[at + 1..parts.len().max(at + 2) - 1].iter().any(|word| verb(word)))
    };
    // 의회가 통과시킨 조례 is the act of an office, and 구청은 3년간 숨겨 온 사실을 is one that it hides.
    if then(subject_at(&|noun| person(noun)), &|word| modifies(word) || joins.test(word))
        || then(subject_at(&|noun| is_office(noun)), &|word| joins.test(word))
    {
        return true;
    }
    (0..parts.len()).filter(|at| object.test(parts[*at])).any(|at| {
        let before = parts[..at].join(" ");
        let actor = subject(&before).map(|subject| subject.noun);
        let known = actor.is_some_and(|noun| person(noun) || is_office(noun));
        let possible = known || actor.is_some_and(|noun| !thing.test(noun) && !event_fact().test(noun));
        (at + 1..parts.len().min(at + 3)).any(|verb| {
            let whose = parts[verb + 1..].iter().take(2).any(|word| person(word));
            modifies(parts[verb])
                && (whose || known || money.test(parts[at]) || possible && parts[at].contains('원'))
                || possible && joins.test(parts[verb])
        })
    })
}

/// An adjective that judges the noun behind it: 부끄러운 성적표다.
const WEIGHED: &str = r"(?:[스로]운|러운|[려까거가쉬벼]운|깊은|낡은|늦은|옳은|좋은|나쁜|어리석은|지나친|잘못된|지\s못하는|지\s않는|(?:당연|부당|정당|성급|경솔|무모|무리|과도|황당|한심|답답|비겁|가혹|참담|초라|엉성|안일|졸렬|중요|심각|적절|현명|훌륭|불필요|염치없)한|염치없는|인상적인|긴|큰)";

/// Whether a clause ends in a guess about a fact: 받은 게 분명하다, 돈이 수상하다.
fn guesses(words: &str) -> bool {
    re!(r"(?:분명|확실|명백|유력|농후|뻔|듯|수상|의심스럽|의심스러)").test(last_word(words))
}

/// Whether a clause ends in a plain judgment or a demand, also where it names somebody: 경솔했다,
/// 허술하다, 어리석은 선택이다, 멈춰야 한다.
fn gives_a_verdict(words: &str) -> bool {
    let adjective = re!(
        r"(?:[럽렵답겁갑둡볍쉽쁘싫좋옳]|(?<!가)깝|지나치|눈부시)다$|(?:[스러로려거가나벼쉬]|(?<!가)까)웠다$|(?:눈부셨|나빴|섣불렀|지나쳤|모자랐|좋았)다$|(?:성급|경솔|오만|허술|비겁|무능|무책임|부당|정당|과도|미흡|졸속|안일|뻔뻔|민망|참담|초라|답답|한심|황당|엉성|부실|적절|치졸|옹졸|비열|무리|무모|현명|훌륭|탁월|당연|가혹|궁색|편협|야박|타당|온당|합당|마땅|공정|냉정|시급|절실|심각|중요|한가|지루|딱|인색|조급|안이|무례|졸렬|유치|진부|공허|허망|암담|빈약|구차)(?:하|했)다$|거칠(?:었)?다$|(?:근시안|일방|형식|소극|비현실|퇴행|즉흥)적이(?:었)?다$"
    );
    const NOUN: &str = "(?:누더기|반쪽짜리|흉물|사필귀정|억지|궤변|망언|모독|미봉책|땜질|자충수|무리수|헛발질|헛수고|뒷전|뜬구름|허상|시늉|구호|무리|퇴행|후퇴|비극|재앙|다행|유감|망신|소치|문제|숙제|과제|순서|도리|먼저|우선|때)";
    let noun =
        re!(format!(r"(?:^|\s){NOUN}(?:(?:이|이었|였)?다|[이가]\s(?:됐|되었|된)다|에\s(?:그쳤|불과했)다)$"));
    // 부끄러운 투기다 is a charge, so only a word for the matter itself stands behind the adjective.
    let weighed = re!(format!(
        r"{WEIGHED}\s(?:선택|처사|발상|짓|수준|결정|판단|조치|결과|태도|발언|정책|요구|제안|반응|대응|주장|논리|시간|일)(?:이|이었|였)?다$"
    ));
    let idiom = re!(
        r"(?:여길|볼|넘길|받아들일|인정할|용납할|이해할|납득할|동의할|미룰|참을|기대할)\s수\s없다$|(?:이유|까닭|명분|여지|염치)(?:[가은는도]|이)?\s없다$|(?:바뀐|달라진|나아진)\s(?:것|게|건)[은이도]?\s없다$|(?:답|정답|능사|전부|끝|때)(?:[은는]|이|가)?\s아니다$|안\s된다$|귀를\s닫았다$|(?:상식을\s뒤집었|흐름을\s거스른)다$|(?:지쳤|분노한)다$"
    );
    // A rule is no demand: 부칙 제2조에 따라 3월까지 등록해야 한다.
    let rule = re!(r"에\s?(?:따라|의해|근거해)\s|까지\s|이내에?\s|의무적으로");
    let bare = words.trim_end_matches(|c: char| !c.is_alphanumeric());
    duty(bare) && !rule.test(bare)
        || ends_in_value_judgment(bare)
        || idiom.test(bare)
        || !guesses(bare) && [adjective, noun, weighed].iter().any(|pattern| pattern.test(bare))
}

/// People who are counted and do nothing on their own: 이용자, 관객.
fn counted_people() -> &'static Re {
    re!(
        r"(?:이용|신청|사망|확진|감염|참가|참여|참석|방문|가입|실업|응시|지원|입장|수상|합격|입주|부상|실종|이재|구독|접속|투표|당첨|대기|탑승|구직|취업|귀농|수급|청취|시청)자$|관객|관중|손님|승객|회원|환자|관광객|방문객"
    )
}

/// The statement in words such as 노조는 사장이 임금을 떼먹었다며, with its subjects.
fn statement_in_a_frame(words: &str) -> Option<&str> {
    let attached = re!(r"^(?:이?라?고|이?라며|며|이?라면서|면서)[,，]?\s+");
    let words = attached.exec(words).map_or(words, |found| found.rest());
    let end = re!(r"[가-힣][다라냐자](?=(?:고|며|면서|는)(?:[\s,，]|$))").match_all(words).last()?.end();
    let said = &words[..end];
    // Before a second subject the first one is the speaker.
    let first = re!(r"(?<!\S)\S+[은는]\s+").exec(said).filter(|word| !subjects_of(word.all()).is_empty());
    let rest = first.map(|word| word.rest()).filter(|rest| !subjects_of(rest).is_empty());
    Some(rest.unwrap_or(said))
}

/// What is known about one speech while its clauses are read in their order.
#[derive(Default)]
struct Speech<'t> {
    /// The frame that names the speaker, or empty.
    speaker: &'t str,
    /// The frame with the verb of saying.
    verb: &'t str,
    /// Whether the clause before told an act of the speaker. A clause without a subject goes on
    /// with it: 구는 도로를 막았고 | 인도를 넓혔다.
    own: Option<bool>,
}

impl Speech<'_> {
    /// Whether the clause accuses nobody of anything.
    fn allows(&mut self, words: &str, place: Place) -> bool {
        let subject = subject(words);
        let named = subject.as_ref().map_or(self.speaker, |subject| subject.noun);
        let own = match &subject {
            Some(subject) => self.is_the_speaker(subject, place),
            None => self.own.unwrap_or(speaks_for_a_body(self.speaker) && !accuser(self.speaker)),
        };
        self.own = Some(own);
        !suffered(words) && (own || (is_office(named) && decides(words)) || is_a_happening(words))
    }
    fn is_the_speaker(&self, subject: &Subject, place: Place) -> bool {
        let Subject { noun, topic, before } = *subject;
        if re!(r"^(?:우리|저희|저|제|나|내|자신|본인)$").test(noun) {
            return true;
        }
        if re!(r"^(?:우리|저희)$").test(before) {
            let body = re!(r"(?:회사|기업|업체|병원|학교|단체|조합|협회)$").test(noun);
            return speaks_for_a_body(self.speaker) && (body || !names_somebody(noun));
        }
        // 구는 도로를 막았다|고 밝혔다: without a frame the topic is the speaker.
        if self.speaker.is_empty() {
            let claims = re!(r"주장|비판|폭로|비난|지적|반박|규탄|고발");
            return place == Place::Reported && topic && !accuser(noun) && !claims.test(self.verb);
        }
        // 시장 is not 전임 시장.
        let words: Vec<_> = self.speaker.split_whitespace().collect();
        let is = |word: &str, noun: &str| {
            word.strip_prefix(noun).is_some_and(|end| re!(r"^(?:측?[은는이가도에]?)$").test(end))
        };
        let former = |word: &str| re!(r"^(?:전임?|후임|차기|옛)$").test(word);
        let same = |at: usize| {
            let same_name = !modifies(before) || at > 0 && is(words[at - 1], before);
            is(words[at], noun) && same_name && (at == 0 || !former(words[at - 1]) || former(before))
        };
        (0..words.len()).any(same)
    }
}

/// The subject of a clause.
#[derive(Clone, Copy)]
struct Subject<'t> {
    noun: &'t str,
    /// Whether it has the particle 은 or 는.
    topic: bool,
    /// The word before it, or empty.
    before: &'t str,
}

impl Subject<'_> {
    /// 상황, 문제, 이번 결정: a word for the matter itself.
    fn is_general(&self) -> bool {
        re!(r"^(?:이|이것|그것|이는|상황|문제|사태|결정|현실|상태|정도|결과|태도|주장|발언|처분|계획|정책|제도|여론|일|것|점|책임|피해|나|내|저|제|우리|저희|마음|심정)$")
            .test(self.noun)
    }
}

fn subject(words: &str) -> Option<Subject<'_>> {
    // 올해는, 광장에는 and 때는 are no subjects.
    let adverbial = re!(
        r"(?:에|에서|으?로|때|서|까지|부터)[은는]$|^(?:올해|지난해|작년|재작년|내년|어제|오늘|최근|당시|지난달|이번|이날|그날|현재|처음|\d+[년월일시])[은는이가]$"
    );
    let marked = |word: &str| !subjects_of(word).is_empty() && !adverbial.test(word);
    // 시장도, 시장 측에서: somebody with another particle.
    let other = re!(r"(?:도|만|까지|마저|조차|께서|에서)$");
    let somebody = |word: &str| {
        let noun = other.exec(word).map(|end| &word[..end.start()]);
        noun.is_some_and(|noun| names_somebody(noun) || is_office(noun))
    };
    let trimmed = |word: &'_ str| -> usize { word.trim_end_matches([',', '，']).len() };
    let words: Vec<&str> = words.split_whitespace().map(|word| &word[..trimmed(word)]).collect();
    let at = words
        .iter()
        .position(|word| marked(word))
        .or_else(|| words.iter().position(|word| somebody(word)))?;
    let word = words[at].trim_start_matches(|c: char| !c.is_alphanumeric());
    let noun = match other.exec(word) {
        Some(end) if !marked(word) => &word[..end.start()],
        _ => word.strip_suffix(['은', '는', '이', '가']).unwrap_or(word),
    };
    let before = if at > 0 { words[at - 1] } else { "" };
    Some(Subject {
        noun: noun.strip_suffix('측').unwrap_or(noun),
        topic: word.ends_with(['은', '는']),
        before,
    })
}

/// Whether the word before a subject belongs to it: 전임 시장, 옆집 남자. Not: 어제 시장, 이날 구.
fn modifies(word: &str) -> bool {
    let free = re!(
        r"^$|[을를은는이가에서로도고며면다]$|\d|^(?:어제|오늘|올해|지난해|작년|최근|당시|이날|그날|이미|이후|결국|또|또한|다시|현재|지난달|먼저|모두|함께)$|[^가-힣A-Za-z]$"
    );
    !free.test(word)
}

/// Whether the speaker talks for a body or a team, so that “도서관을 고쳤다” is their own act. A
/// victim or a witness who names nobody speaks of another person.
fn speaks_for_a_body(speaker: &str) -> bool {
    let last = speaker.split_whitespace().rev().find(|word| re!(r"[은는이가]$|에$").test(word));
    let noun = last.unwrap_or(speaker).trim_end_matches(['은', '는', '이', '가', '에']);
    is_office(noun)
        || re!(
            r"(?:시장|군수|구청장|지사|장관|차관|대통령|총리|대표|회장|사장|이사장|위원장|의장|총장|학장|교장|원장|관장|소장|센터장|본부장|단장|국장|과장|감독|선수|대변인|회사|기업|공사|공단|재단|구단|협회|조합|은행|병원|학교|대학|대학교|센터|연구소|연구원|박물관|도서관|미술관|작가|배우|가수)$"
        )
        .test(noun)
}

/// Whether the speaker usually tells what others did: a victim, a witness, a party, a union, the
/// police. 유족은 기록을 지웠다고 말했다 is not about the family.
fn accuser(speaker: &str) -> bool {
    re!(
        r"(?:유족|유가족|피해자|목격자|이웃|주민|시민|노조|노동조합|단체|연대|모임|[가-힣]당|고소인|고발인|제보자|직원|학부모|관계자|상인|검찰|경찰|검사|특검|공수처|감사원|금감원|공정위|소식통|언론|외신|통신|신문|방송|보고서|측)(?:들)?(?:[은는이가에도]|에서)?$"
    )
    .test(speaker)
}

/// Whether somebody suffered an act: 직원이 사장에게 맞았다, 아이가 떠밀려 다쳤다.
fn suffered(words: &str) -> bool {
    let by = re!(r"(?:에게|한테|로부터)\s").exec(words);
    let suffers = re!(
        r"맞[아았]|당[해했하한]|뜯[겨겼]|속[아았]|차[여였]|밀[려렸]|물[려렸]|찔[려렸]|끌[려렸]|빼앗[겨겼]|쫓[겨겼]|시달"
    );
    let alone = re!(r"(?<![법률칙정약례결])에\s*의해\s|(?<!\S)(?:맞아|당해|찔려|떠밀려|끌려|쫓겨)\s");
    by.is_some_and(|by| suffers.test(by.rest())) || alone.test(words)
}

/// Whether an office states its decision or another formal act: 의회가 예산을 삭감했다.
fn decides(words: &str) -> bool {
    let act = re!(
        r"(?:삭감|증액|감액|편성|인상|인하|의결|통과|폐지|도입|승인|허가|불허|발급|지급|개정|제정|공포|시행|지정|해제|선포|발령|임명|위촉|부과|공고|고시|통제|투입|대피)(?:했|시켰|하였)(?:다|습니다|고도?|으며|지만|으나|는데도?|으니)?$"
    );
    let bare = words.trim_end_matches(|c: char| !c.is_alphanumeric());
    (act.test(bare) || ends_in_an_official_act(bare)) && !holds_an_event(words)
}

/// Whether the clause tells what came about, how much there is, or what the weather did, so that
/// nobody is said to have acted.
fn is_a_happening(words: &str) -> bool {
    // 이용자가 3만 명을 넘었다, 전시관이 문을 열었다 and 조례안이 본회의를 통과했다 have an object, and
    // still nobody acts.
    let measure = re!(
        r"(?:\d\S*|[십백천만억])(?:\s?\S+)?[을를]\s+(?=(?:훌쩍\s|크게\s)?(?:넘|웃돌|밑돌|기록|돌파|차지|초과|달성|채웠))|(?:절반|기준|목표|평균|정원|예상)\S*[을를]\s+(?=(?:넘|웃돌|밑돌|채웠))|모습을\s+(?=(?:드러|갖췄))|(?:안|법|조례|예산)[이가은는]\s(?:\S+\s+){0,3}?\S+[을를]\s+(?=통과했)"
    );
    let opened = re!(r"(?:문|막)을\s+(?=(?:열|닫|올|내)[렸았었])|(?:문|막)을\s+(?=[열닫내올])");
    let subject = subject(words);
    let noun = subject.map_or("", |subject| subject.noun);
    let mut rest = measure.replace_all(words, |_| String::new());
    if !names_somebody(noun) {
        rest = opened.replace_all(&rest, |_| "문 ".into());
    }
    let nature = re!(
        r"^(?:비|눈|폭우|폭설|호우|태풍|홍수|화재|불|불길|산불|지진|산사태|한파|가뭄|바람|강풍|파도|해일|낙뢰|안개|우박)$"
    );
    if nature.test(noun) {
        return true;
    }
    if re!(r"[을를]\s").test(&rest) || somebody_acts_before(words) {
        return false;
    }
    let bare = words.trim_end_matches(|c: char| !c.is_alphanumeric());
    const END: &str = r"(?:다|습니다|고도?|으며|지만|으나|는데도?|으니)?$";
    let measured = re!(format!(
        r"(?:기록|돌파|차지|초과|달성|달|통과)했{END}|(?:채웠|넘겼){END}|(?:\d\S{{0,3}}였|이었){END}|문\s(?:열었|닫았){END}|문\s(?:올렸|내렸){END}|드러냈{END}|갖췄{END}|(?:줄|늘|되|나|지|오르|넘)자$"
    ));
    let crowd = re!(format!(
        r"\d\S*\s?명이\s(?:\S+\s+){{0,6}}?\S*(?:(?:참여|참가|신청|지원|방문|관람|이용|투표|가입|등록)했|왔|모였|다녀갔){END}"
    ));
    came_about(bare)
        || measured.test(&rest)
        || measured.test(bare)
        || crowd.test(bare)
        || (figure(words) && counts(bare))
}

/// Whether a person or an office does something before the last verb: 시장이 눈감아 다리가 무너졌다,
/// 사장이 떼먹은 임금이 3억 원이었다.
fn somebody_acts_before(words: &str) -> bool {
    let predicate = re!(r"(?:[아어와워려져혀겨켜타해돼고며]|(?<!에)서|[한된은린른진난킨친긴준간산])$");
    let other_words = re!(
        r"^(?:올해|새해|\S*피해|\S*[사신보광경]고|창고|최고|재고|많은|작은|같은|젊은|늦은|높은|낮은|모든|어린|지난|이런|그런|다른|큰|약|또는|한|매우)$"
    );
    let actor = |word: &&str| {
        let noun = word.strip_suffix(['은', '는', '이', '가']);
        noun.is_some_and(|noun| (names_somebody(noun) || is_office(noun)) && !counted_people().test(noun))
    };
    let mut words = words.split_whitespace().peekable();
    if !words.any(|word| actor(&word)) {
        return false;
    }
    while let Some(word) = words.next() {
        if words.peek().is_some() && predicate.test(word) && !other_words.test(word) {
            return true;
        }
    }
    false
}

/// Whether everything that the speech states is a judgment, an expectation, a demand or a
/// question, so that its content can be closed as an opinion.
///
/// | clauses of the speech            | answer                                   |
/// |----------------------------------|------------------------------------------|
/// | one is `Factual`                 | no                                       |
/// | all are `Nonfactual`             | yes                                      |
/// | some are `Unclear`, none a fact  | as before: `SpeechScope::all_nonfactual` |
pub fn only_opinion(text: &str) -> bool {
    only_nonfactual(text) || (!read(text).has(Kind::Factual) && SpeechScope::read(text).all_nonfactual)
}

/// Whether every clause that states something is `Nonfactual`.
pub(crate) fn only_nonfactual(text: &str) -> bool {
    let reading = read(text);
    reading.has(Kind::Nonfactual) && !reading.has(Kind::Factual) && !reading.has(Kind::Unclear)
}

/// Whether a record other than the speech can confirm the whole speech as a fact. It asks at
/// least what `decision::decide` asks of a content that is recorded as supported.
pub(crate) fn states_a_fact(text: &str) -> bool {
    // He said it. He did not deny it, ask it or promise it.
    let open =
        re!(r"(?:적|사실)(?:이|은)?\s*없|지\s*않|(?:부인|질문|약속|반문)했|물었|아니[라었냐]|사실이\s*아니");
    let verb = text.rfind(['”', '"', '’', '」', '』']).map_or(text, |at| &text[at..]);
    let of_a_thing = makes_a_thing_known(text);
    let affirmed = |clause: &Clause| {
        let words = &text[clause.range.clone()];
        clause.kind == Kind::Factual
            && (clause.place != Place::Narrator || of_a_thing)
            && !ends_in_value_judgment(words)
    };
    let reading = read(text);
    let mut stated = reading.stated().peekable();
    stated.peek().is_some() && stated.all(affirmed) && !open.test(verb) && !SpeechScope::read(text).frame_fact
}

/// Whether an excerpt itself tells what somebody said: in a reporting sentence, in a credit
/// such as (대변인 설명), or as a labelled turn. It then shows that the words were said, and
/// cannot show alone that they are true.
pub fn retells_speech(excerpt: &str) -> bool {
    // An editor may put the whole excerpt in quotation marks.
    let whole = re!(r#"^\s*[“"]([^“”"]+)[”"]\s*$"#).exec(excerpt);
    let excerpt = whole.as_ref().and_then(|quote| quote.get(1)).unwrap_or(excerpt);
    let credit = re!(r"[(（][^()（）]*(?:설명|주장|발언|해명|답변|전언)[)）]");
    // "합계: 420명" is a table row, and "주: 잠정치이다." is a note below it.
    let turn = re!(
        r"(?:^|[\r\n])[ \t]*(?!(?:주\d*|비고|자료|출처|단위|참고|기준|제목)[ \t]*[:：])\p{L}[\p{L}\p{N}]*(?:[ \t]+[\p{L}\p{N}]+){0,2}[ \t]*[:：][^\r\n]*[다요죠네][.!?。！？]?[ \t]*(?:$|[\r\n])"
    );
    reports_speech(excerpt) || credit.test(excerpt) || turn.test(excerpt)
}

/// The quotations that hold speech. Single marks often only set off a name, so they need a
/// reporting ending after them.
fn quotations(text: &str) -> Vec<Caps<'_>> {
    const ENDING: &str = r"(?=(?:이?라고|고|하고|이?라며|며|이?라면서|면서)[\s,])";
    let quotation = re!(format!(
        r#"[“"]([^“”"]+)[”"]|[‘「『]([^‘’「」『』\n]+)[’」』]{ENDING}|(?<![A-Za-z])'([^'\n]+)'{ENDING}"#
    ));
    // “청년수당” 예산을: the name stands before a noun, without a particle.
    let name = re!(r"^[^\s.!?]+(?:\s[^\s.!?]+)?(?<![다라요까죠자])$");
    let before_a_noun = re!(
        r"^\s+(?!이?라[고며는]|하[고며]|등|촉구|호소|주장|비판|반발|발언|지적|요구|강조|해명|반박)[가-힣]+(?:[을를이가은는의]|에|에서|으로)?\s"
    );
    let is_name = |quote: &Caps| {
        quote.get(1).is_some_and(|words| name.test(words) && kind(words) == Kind::Unclear)
            && before_a_noun.test(quote.rest())
    };
    let names = quoted_names(text);
    let found = quotation.match_all(text).into_iter();
    found.filter(|quote| !names.contains(&(quote.start()..quote.end())) && !is_name(quote)).collect()
}

/// The words that somebody states without quotation marks, without the speaker and the verb.
fn reported_words(text: &str) -> Option<Range<usize>> {
    let source = re!(r"^(?:\S+\s+){0,4}?\S*에\s*(?:따르면|의하면)[,，]?\s+").exec(text);
    // 50명이었다|고 말했다, 늘리겠다|는 뜻을 밝혔다, 늘리자|며 요구했다.
    let endings = re!(
        r"(?<=[가-힣][다라냐자까])(?:고|며|면서|는)\s+(?=.*(?:말|밝|전[했하한]|주장|비판|강조|지적|설명|반박|촉구|발표|덧붙|평가|해명|비난|제안|요구|호소|답했|물었|했다|한다))"
    );
    let end = endings.match_all(text).last().map(|ending| ending.start());
    if source.is_none() && end.is_none() {
        return None;
    }
    let end = end.unwrap_or(text.len());
    let start = source.map_or(0, |source| source.end()).min(end);
    let words = &text[start..end];
    // 이사는 서류를 고쳤고 직원은 이를 도왔다|고 검찰은 밝혔다: all subjects before belong to the statement.
    if speaker_behind(&text[end..]).is_some() {
        return Some(start..end);
    }
    // The speaker is the first subject, if the statement has a subject of its own.
    let first = re!(r"(?<!\S)\S+[은는이가]\s+")
        .match_all(words)
        .into_iter()
        .find(|word| !subjects_of(word.all()).is_empty());
    let speaker =
        first.filter(|word| start == 0 && !subjects_of(word.rest()).is_empty()).map_or(0, |word| word.end());
    let date = re!(
        r"^(?:지난\s*)?(?:\d{4}년\s*)?(?:\d{1,2}월\s*)?\d{1,2}일(?!\s*(?:만|넘게|째|간|동안|이상|연속|가량|여|사이|내내|남짓|이내|안|뒤|후))\s+"
    );
    let date = if speaker > 0 { date.exec(&words[speaker..]).map_or(0, |date| date.end()) } else { 0 };
    Some(start + speaker + date..end)
}

/// 끝나자, 줄이자: one event follows another. 투자, 기자 and 지지자 are nouns.
const EVENT_BEFORE: &str = r"(?<=[가-힣])(?:[하나르리치키이]|(?<!지)지)자|[되줄늘]자";

/// Where the clauses of a statement end.
fn clause_ends(words: &str) -> Vec<usize> {
    const SENTENCE: &str = r"(?<=[가-힣])[.!?。！？]+\s+|[;；]\s*";
    // 이며, 하지만 not at the start of a word, 오르고 but not 보고 있다.
    const PRESENT: &str = r"(?<=[가-힣])[하되이있없않]지만|[하되이있없않]며|[하는인한]데|[하되이있없않르오가나넘받주줄늘크높낮많적]고(?!,?\s*(?:있|계|싶|말[았겠]))";
    // 기록해 내년에도, 끝나자 시장은: a new time or a new subject begins the next clause.
    const NEW_START: &str =
        r"(?=(?:올해|내년|앞으로|다음|향후|이달|이번|\d+\s*(?:년|월|분기)|[가-힣]+[은는이가]\s))";
    // 통해 and 피해 are no verbs.
    const NO_VERB: &str = r"(?<!(?<![가-힣])(?:통|위|대|관|의|비|인|향|더|지난)해|[재피침손상방이오공저]해)";
    let end = re!(format!(
        r"{SENTENCE}|(?:[{past}](?:고도?|으며|지만|으나|는데도?|으니|다며|다면서)|{PRESENT})[,，]?\s+|(?:(?<=[가-힣]{{2}})[해돼져려혀]{NO_VERB}|{EVENT_BEFORE})[,，]?\s+{NEW_START}",
        past = *PAST
    ));
    end.match_all(words).iter().map(|end| end.end()).chain([words.len()]).collect()
}

impl Reading {
    /// Add the words before, between or after quotations. The narrator can state a fact there.
    fn add_frame(&mut self, text: &str, range: Range<usize>) {
        // 회의가 끝나자 | 시장은, 위원회는 심사를 마쳤고 | “…”: an event with a subject. What the
        // speaker said before (그는 사과했다고 말했고 | “…”) is none.
        let end = re!(format!(
            r"(?:[{}](?:고|으며|지만|으나|는데도?)|{EVENT_BEFORE}|\s(?:뒤|후|가운데|상황에서))[,，]?\s+",
            *PAST
        ));
        let words = &text[range.clone()];
        let cut = end.match_all(words).last().map_or(0, |end| end.end());
        let (event, frame) = (&words[..cut], &words[cut..]);
        let said = re!(
            r"(?:말|말씀|답|강조|주장|설명|지적|비판|평가|덧붙|밝|전|발언|언급|반박|해명|호소|촉구)\S+\s*$"
        );
        let subjects = [event, frame].map(|part| subjects_of(part).len());
        let own = subjects[0] > 0 && (subjects[0] + subjects[1] > 1 || !said.test(event));
        if range.end < text.len() && own {
            let kind = if kind(event) == Kind::Factual { Kind::Factual } else { Kind::Unclear };
            self.add(text, range.start..range.start + cut, kind, Place::Narrator);
            self.add_plain_frame(text, range.start + cut..range.end);
        } else {
            self.add_plain_frame(text, range);
        }
    }
    fn add_plain_frame(&mut self, text: &str, range: Range<usize>) {
        let words = &text[range.clone()];
        // `SpeechScope` finds the speaker and the reporting verb by the quotation beside them.
        let quote = |beside: bool| if beside { "“.”" } else { "" };
        let alone = format!("{}{words}{}", quote(range.start > 0), quote(range.end < text.len()));
        if SpeechScope::read(&alone).frame_fact {
            let fact = quantitative().test(words) || event_fact().test(words);
            let doubt = accuses(words) || judges(words) || forecast().test(words);
            self.add(
                text,
                range,
                if fact && !doubt { Kind::Factual } else { Kind::Unclear },
                Place::Narrator,
            );
        } else if range.start > 0 && wants_a_thing(words) && !takes_for_granted(words) {
            self.add(text, range, Kind::Nonfactual, Place::Reported);
        } else {
            self.add(text, range, Kind::Unclear, Place::Frame);
        }
    }
    fn add_clauses(&mut self, text: &str, range: Range<usize>, place: Place) {
        let rest = &text[range.end..];
        let demanded = place != Place::Narrator
            && re!(r"^[^“”]*?(?:촉구|요구|제안|호소|당부|요청|건의)(?:했|한다|하고|하며)").test(rest);
        // ‘졸속’이라고 비판했다: a judging word without a verb, under a verb that judges. ‘살인 기업’
        // and ‘무허가 공사’ hold a charge.
        let named = place == Place::Quote
            && (judges(&text[range.clone()]) || has_assessment(&text[range.clone()]))
            && re!(r"^\S?이?라(?:고|며)\s+(?:\S+\s+){0,3}?(?:비판|비난|규탄|질타|혹평|호평|평가|꼬집|칭찬)")
                .test(rest)
            && !re!(r"[다요까라자]$").test(trim(&text[range.clone()]));
        let mut at = range.start;
        let mut found: Vec<(Range<usize>, Kind)> = vec![];
        for end in clause_ends(&text[range.clone()]) {
            let (words, end) = (&text[at..range.start + end], range.start + end);
            let kind = match kind(words) {
                Kind::Unclear if (demanded || named) && !takes_for_granted(words) && !accuses(words) => {
                    Kind::Nonfactual
                }
                kind => kind,
            };
            found.push((at..end, kind));
            at = end;
        }
        // 성실하게 임하며 | 판단을 구한다, 인력을 줄이고 | 예산을 늘렸다: a clause without a tense of
        // its own shares that of the next one.
        let tenseless = re!(format!(r"(?<![{}])[고며][,，]?\s+$", *PAST));
        for at in (1..found.len()).rev() {
            let words = &text[found[at - 1].0.clone()];
            let open = found[at - 1].1 == Kind::Unclear && tenseless.test(words);
            if open && !accuses(words) && !judges(words) && !doubtful(words) {
                found[at - 1].1 = found[at].1;
            }
        }
        for (range, kind) in found {
            self.add(text, range, kind, place);
        }
    }
    fn add(&mut self, text: &str, range: Range<usize>, kind: Kind, place: Place) {
        let words = &text[range.clone()];
        if re!(r"[\p{L}\p{N}]").test(words) {
            let start = range.end - trim_start(words).len();
            self.clauses.push(Clause { range: start..start + trim(words).len(), kind, place });
        }
    }
}

/// Whether a sentence reports a demand, a stance or a forecast about a thing and not a
/// statement: 사과를 요구했다, 결정을 환영했다, 성장률을 2.1%로 전망했다.
fn wants_a_thing(words: &str) -> bool {
    re!(
        r"(?:[을를]|입장|뜻|의견)\s*(?:\S+\s+){0,3}?(?:요구|요청|촉구|제안|건의|호소|비판|비난|규탄|지지|환영|전망|예측|예상)(?:했|한)다[.!]?$|(?:환영|반대|찬성|지지|유감|우려)(?:한다는|의)?\s*(?:입장|뜻|의견|성명|논평)[을를]\s*(?:냈|내놨|밝혔|표했|전했|발표했)다[.!]?$"
    )
    .test(words)
}

/// Whether the words hold a measure (하루 12kg씩). A date, a number of an article and an ordinal
/// are none.
fn figure(words: &str) -> bool {
    let measure = re!(
        r"(?<![A-Za-z\d.,])\d[\d,.]*\s*(?![년월일시분초차심대기부호항조])(?:[가-힣]|[a-zA-Z%％℃㎏㎝㎞㎡㎥])"
    );
    amount(words) || measure.test(words)
}

/// Whether the words state something as given, whatever their last verb expects or demands.
fn holds_a_record(words: &str) -> bool {
    let figure = figure(words);
    let past = re!(format!(
        r"(?![있겠])[{}](?!(?:다|나|느냐|습니까|습니다)[\s\p{{P}}]*$)|지난|작년|이미|어제|그동안|지금까지",
        *PAST
    ));
    let past_attribute = re!(r"[한된은린른진난킨친긴]\s");
    past.test(words) || (past_attribute.test(words) && (figure || event_fact().test(words)))
}

/// An estimate, a condition, a denial, a coming event, or words about an act and not of it
/// (그렇게 푸는 것은 억지다). No record can confirm it as it stands.
fn doubtful(words: &str) -> bool {
    let unsure = re!(format!(
        r"추정|추산|추측|짐작|예상|예측|예견|관측|전망(?!대)|내다[보봤본]|것으로\s*(?:보|봤|알려|전해|기대|판단)|[으]?로\s*(?:보[인였]|의심)|것\s*같|듯|라면|다면|[하되으이오가늘줄르리]면[\s,]|경우|때에?만|[{PAST}]어(?:도|야)[\s,]|더라도|는\s*대로[\s,]|지\s*않|(?<![가-힣])[안못]\s+(?!\d)|지\s*못|없|아니|[?？]|겠|사실무근|사실과\s*(?:다르|달[라랐])|오보|오해|헛소문|낭설|다느니|모[르른를]|몰[라랐]|뻔했|려고?\s*했|려던|는\s*(?:것|게)[은는이]?\s|[{FUTURE}]\s*(?:수(?:도|가|는)?\s*있|거[라로]|지\s*모)|목표(?:[가는은]|이?[다라]|로\s*[하한삼])|셈이",
        PAST = *PAST,
        FUTURE = *FUTURE
    ));
    // A past event can also stand beside such a word (올해 3월까지 고쳤다), so only a time to come counts.
    let coming =
        re!(r"내년|내일|다음\s*(?:달|해|분기|주)|(?<![가-힣])(?:오는|앞으로|향후|조만간)\s|예정|계획|방침");
    let decided = re!(r"(?:확정|의결|가결|승인|편성|기재|기록)(?:됐|되었|했|하였)(?:다|습니다)?[.!]?$");
    unsure.test(words) || forecast().test(words) || (coming.test(words) && !decided.test(trim(words)))
}

/// Whether the clause ends in a past event (개통했다, 넘었는데, 줄이자).
fn occurred(words: &str) -> bool {
    // 여섯 번째였다 describes. 줄였다 and 보였다 are events, and 31도였다 is a record.
    const VERB: &str = r"(?<=[하보줄높모직붙먹울들쌓섞놓쓰덮묶죽늘벌]|\d\S{0,3})였";
    let past = re!(format!(
        r"(?:(?![있겠였])(?<!이)[{}]|이었(?=[다고으])|{VERB})(?:다|습니다|어요|고도?|으며|지만|으나|는데도?|으니|다며|다면서)?[\s\p{{P}}]*$|(?:{EVENT_BEFORE})[,，]?\s*$|[한된은린른진난킨친긴간]\s(?:뒤|후|가운데|상황에서)[,，]?\s*$",
        *PAST
    ));
    let nested = re!(r"[다라자냐]고\s*\S*$");
    past.test(words) && !nested.test(trim(words)) && !doubtful(words)
}

fn kind(words: &str) -> Kind {
    let bare = words.trim_end_matches(|c: char| !c.is_alphanumeric());
    let asks = re!(r"[?？]\s*$").test(words)
        || re!(format!(r"(?:느냐|는가|[은던인]가|[일할될]까|나요|습니까|[는했]냐)$|[{}]나$", *PAST))
            .test(bare);
    let follows = re!(r"자[,，]?\s+$").test(words);
    let demands = duty(words)
        || !follows
            && re!(r"(?<![이더니]|우리나|(?<![가-힣])나)라$|야\s*할\s*(?:때|일|시점)$|[서면]는?\s*안\s*(?:된다|됩니다)$|(?:[하되가보]자|바란다|바랍니다|십시오|[하주]세요|합시다|읍시다|해야|돼야|필요가?\s*있다)$").test(bare);
    let expects = re!(format!(
        r"(?:[{0}]\s*(?:것(?!을)|거(?=[라야란니예]|$)|테|텐데|전망|가능성|우려|확률|공산|듯|수도\s*있|수밖에\s*없))(?!\S*\s*(?:추정|추산))\S*(?:\s+\S+){{0,2}}$|겠\S*$|(?:전망|예상|기대|우려)(?:된다|한다|이다|됩니다|합니다)$",
        *FUTURE
    ));
    // The speaker's own stance or feeling, and words that weigh a matter.
    let weighs = re!(
        r"(?:생각|판단|평가|확신|우려|기대|촉구|규탄|반대|찬성|지지|요구|환영|감사|사과|당부|호소|제안|강조|존중|동의|공감|약속|다짐|치하|통감|자부|희망)(?:한다|합니다|드린다|드립니다|하고\s*있다)$|(?:^|\s)(?:본다|믿는다|느낀다|구한다)$|고\s*싶\S*$|(?:^|\s)\S{0,3}?(?:옳|나쁘|나빴|좋[다았은]|아쉽|아쉬|안타[깝까]|심각|중요(?!성)|시급|필요하|필요했|마땅|당연|적절|합리적|합리하|공정하|지나치|지나쳤|과도|곤란|유감|잘했|잘못했|스럽|스러|기쁘|슬프|고맙|두렵|무섭|행복하|불안하|답답하|억울하|미안하|죄송하)\S*$|(?:애도|유감|경의|감사|존경|우려)[를을]?\s*(?:표한다|표합니다)$"
    );
    let last_two = re!(r"(?<!\S)\S+(?:\s+\S+)?$").exec(bare).map_or("", |m| m.all());
    // 상황이 심각하다 weighs, 임금 체불이 심각하다 and 수돗물이 녹물이라 불안하다 also say that there is one.
    let state = re!(r"(?:심각|지나치|지나쳤|과도|불안|답답|억울|무섭|두렵)\S*$").test(bare)
        && subject(words).is_some_and(|subject| !subject.is_general());
    let judged = weighs.test(bare) || judges(last_two);
    let (figure, event) = (figure(words), event_fact().test(words));
    if accuses(words) {
        return Kind::Unclear;
    }
    if asks || demands || expects.test(bare) {
        return if takes_for_granted(words) { Kind::Unclear } else { Kind::Nonfactual };
    }
    if judged || judges(words) {
        let more = figure || event || state || holds_a_record(words) || holds_an_event(words);
        return if more || !judged { Kind::Unclear } else { Kind::Nonfactual };
    }
    if doubtful(words) {
        return Kind::Unclear;
    }
    if occurred(words) || (figure && counts(bare)) { Kind::Factual } else { Kind::Unclear }
}

/// Whether a clause with a figure tells how much there is (이용자는 50명이다, 신청자 420명), or
/// how fast it goes on (하루 12kg씩 버려진다). A present verb beside a figure is often a plan
/// (주택 30만 가구를 공급한다), and an adjective a judgment (3억 원이 부족하다).
fn counts(bare: &str) -> bool {
    let copula = re!(
        r"(?:이다|이라|입니다|이고|이며|이지만|인데|이나)$|(?:이었|(?<![하보줄높모직붙먹울들쌓섞놓쓰덮묶죽늘벌속숙움기녹])였)(?:다|습니다|고|으며|지만|으나|는데|으니)?$|(?:\d|[만억조천백십여]\s?)\S{0,2}?(?:개|대|배|회|호|채|가구|가지|차례|자리|위|세|도|표|초|미터|리터|퍼센트)[다라]$|(?<![다고며만데서자면라니까요])$"
    );
    let rate = re!(
        r"씩\s+(?:\S+\s+){0,4}?\S*(?:(?:버려|늘어|떨어|사라|없어|무너|커|작아|줄어|빠)[진지]|늘어나|늘어난|일어나|일어난|들어오|들어온|나오|나온|쌓이|쌓인|팔리|팔린|죽|새|샌|늘|는|줄|준|오르|오른|내리|내린)(?:는?다|고\s*있다)$"
    );
    let scheduled = re!(r"(?:년|월|일|분기|부터|까지)(?:부터|까지)?\s+(?:\S+\s+){0,6}?\S*씩\s");
    copula.test(bare) || (rate.test(bare) && !scheduled.test(bare))
}

/// Whether another predicate stands before the last one: 창고가 불에 타 무책임하다.
fn holds_an_event(words: &str) -> bool {
    re!(
        r"[이가을를에]\s+(?:\S+\s+){0,2}?(?!(?:대|관|통|위|비|인)해\s)\S*[아어와워려져혀겨켜타나해돼서자]\s|\S(?:이라|이라서|라서|니까|[아어해돼]서|기\s*때문에?)[\s,，]|게\s*돼\s"
    )
    .test(words)
}

/// Whether a demand or a question rests on a record or on an act: 빼앗은 땅을 돌려줘라. 많은 예산을
/// 줘라 and 잘못된 결정을 거둬라 do not.
fn takes_for_granted(words: &str) -> bool {
    // Adjectives share these endings, so 한 needs a listed act before it: 훼손한, but not 강력한.
    let quality = re!(
        r"^(?:많|적|작|높|낮|좋|넓|좁|깊|짧|같|젊|늙|옳|밝|맑|굳|검|붉|얇|남|어린|긴|잘못된|된|안정된|오래된|참된|헛된|못된|통일된|일관된|미친|값진|멋진)"
    );
    // Lookahead, so that 시장은 does not hide 빼앗은 behind it.
    let acts = re!(
        r"(?<!\S)(\S*(?:[가-힣](?:은|된|킨|긴|친|쓴|낸|뺀)|[어러아라여려커너]진|(?:가져|빼|들어|날아|넘어|끌고\s?)간|(?:드러|일어|달아|떠|쫓겨)난|(?:훼손|파손|파괴|철거|폐쇄|중단|취소|삭감|해고|해임|발생|유출|징수|압수|점거|설치|매입|매각|지출|사용|체결|약속|은폐|오염)한))(?=\s+\S*[가-힣])"
    );
    let act = |word: &str| subjects_of(word).is_empty() && !quality.test(word);
    holds_a_record(words) || acts.match_all(words).iter().any(|found| act(found.get(1).unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use Kind::{Factual, Nonfactual, Unclear};
    use Place::{Frame, Narrator, Quote, Reported};

    fn clauses(text: &str) -> Vec<(&str, Kind, Place)> {
        read(text).clauses.into_iter().map(|c| (&text[c.range], c.kind, c.place)).collect()
    }

    #[test]
    fn each_clause_has_a_speaker_and_a_kind() {
        assert_eq!(
            clauses("예산은 3억 원이고 의회는 무책임하다."),
            [("예산은 3억 원이고", Factual, Narrator), ("의회는 무책임하다.", Nonfactual, Narrator)]
        );
        assert_eq!(
            clauses("시장은 3일 “이용자는 1,200명이었고 앞으로도 늘어날 것”이라고 말했다."),
            [
                ("시장은 3일", Unclear, Frame),
                ("이용자는 1,200명이었고", Factual, Quote),
                ("앞으로도 늘어날 것", Nonfactual, Quote),
                ("이라고 말했다.", Unclear, Frame),
            ]
        );
        // Without marks the speaker, the statement and the verb are apart as well.
        assert_eq!(
            clauses("시장은 이용자가 50명이었다고 말했다."),
            [
                ("시장은", Unclear, Frame),
                ("이용자가 50명이었다", Factual, Reported),
                ("고 말했다.", Unclear, Frame)
            ]
        );
        assert_eq!(
            clauses("구에 따르면 이용자는 50명이다."),
            [("구에 따르면", Unclear, Frame), ("이용자는 50명이다.", Factual, Reported)]
        );
        assert_eq!(
            clauses("시장의 횡령 의혹이 제기됐다."),
            [("시장의 횡령 의혹이 제기됐다.", Unclear, Narrator)]
        );
        // A quoted name before a noun is no speech.
        assert_eq!(
            clauses("의원들은 “청년수당” 처리를 놓고 다퉜다."),
            [("의원들은 “청년수당” 처리를 놓고 다퉜다.", Factual, Narrator)]
        );
    }

    #[test]
    fn a_fact_beside_a_quotation_is_never_a_frame() {
        for (event, speaker, kind) in [
            ("의회가 횡령 의혹으로 예산 3억 원을 삭감하자", "시장은", Unclear),
            ("의회가 졸속으로 예산 3억 원을 삭감하자", "시장은", Unclear),
            ("직원 절반이 떠난 뒤", "시장은", Factual),
            ("회사가 두 배로 커진 뒤", "대표는", Factual),
            ("예산이 3억 원으로 줄자", "시장은", Factual),
            ("의회가 예산을 줄이자", "시장은", Factual),
            ("간담회가 끝났고", "구청장은", Factual),
        ] {
            let text = format!("{event} {speaker} “부당하다”고 말했다.");
            let expected = [
                (event, kind, Narrator),
                (speaker, Unclear, Frame),
                ("부당하다", Nonfactual, Quote),
                ("고 말했다.", Unclear, Frame),
            ];
            assert_eq!(clauses(&text), expected);
        }
        assert_eq!(clauses("위원회는 심사를 마쳤고 “실망스럽다”고 했다.")[0].1, Factual);
        assert_eq!(clauses("시장은 사과한다고 말했고 “유감”이라고 했다.")[0].2, Frame);
        // Between and after quotations, and not in the words of the speaker's name.
        assert_eq!(
            clauses(
                "고발인은 “부당하다”고 말했다. 이용자가 50명 줄자 그는 “유감”이라며 예산을 3억 원 삭감했다."
            ),
            [
                ("고발인은", Unclear, Frame),
                ("부당하다", Nonfactual, Quote),
                ("고 말했다. 이용자가 50명 줄자", Factual, Narrator),
                ("그는", Unclear, Frame),
                ("유감", Nonfactual, Quote),
                ("이라며 예산을 3억 원 삭감했다.", Factual, Narrator),
            ]
        );
    }

    #[test]
    fn a_new_tense_begins_a_new_clause() {
        for (words, expected) in [
            ("방문객이 120만 명을 넘었는데 내년에도 늘어날 것", [Factual, Nonfactual]),
            ("방문객이 120만 명을 넘었다. 내년에도 늘어날 것", [Factual, Nonfactual]),
            ("방문객이 120만 명을 기록해 내년에도 늘어날 것", [Factual, Nonfactual]),
            ("공사가 두 달 늦어졌지만 결과는 훌륭하다", [Factual, Nonfactual]),
            ("예산을 삭감했는데 내년에도 늘어날 예정", [Factual, Unclear]),
            // A clause without a tense shares that of the next one.
            ("인력을 줄이고 예산을 늘렸다", [Factual, Factual]),
            ("성실하게 임하며 판단을 구한다", [Nonfactual, Nonfactual]),
        ] {
            let text = format!("시장은 “{words}”이라고 말했다.");
            let kinds: Vec<_> = clauses(&text).into_iter().filter(|c| c.2 == Quote).map(|c| c.1).collect();
            assert_eq!(kinds, expected, "{words}");
        }
        for words in ["사고 차량을 보고 있다", "이 일을 통해 이번 달 회원이 는다", "피해 주민은 떠난다"]
        {
            assert_eq!(clause_ends(words), [words.len()], "{words}");
        }
    }

    /// Factual, only nonfactual, and unclear speech: the three rows of the table of `only_opinion`.
    #[test]
    fn a_fact_in_the_speech_is_not_closed_as_an_opinion() {
        for text in [
            "구청장은 “방문객이 120만 명을 넘었다. 내년에도 늘어날 것”이라고 말했다.",
            "구청장은 “방문객이 120만 명을 넘었는데 내년에도 늘어날 것”이라고 말했다.",
            "구청장은 방문객이 120만 명을 넘었고 내년에도 늘어날 것이라고 말했다.",
            "의회가 예산을 줄이자 시장은 “무책임하다”고 했다.",
            "선수는 “첫 우승을 했다. 정말 기쁘다”고 말했다.",
            "연구소는 갯벌이 6헥타르 줄었고 해마다 더 좁아질 것으로 내다봤다고 밝혔다.",
            "구단은 새 감독과 2년 계약을 맺었다고 발표했다.",
            "노조는 “임금이 3년째 그대로였다. 회사는 책임을 져야 한다”고 말했다.",
            "이장은 다리가 무너졌다며 빨리 고쳐 달라고 말했다.",
            "농민은 “쌀값이 3년 내리 떨어졌다. 너무 억울하다”고 말했다.",
            // A charge in a label, a state that is taken for given, and an act in a demand.
            "모임은 공장을 ‘폐수 공장’이라고 비판했다.",
            "노조는 회사를 ‘수당 체불 회사’라고 비난했다.",
            "단체는 이번 채용을 ‘조카 채용’이라고 비판했다.",
            "단체는 새 건물을 ‘무허가 건물’이라고 비판했다.",
            "노조는 “수당 체불이 심각하다”고 말했다.",
            "학부모는 “급식이 찬밥이라 답답하다”고 말했다.",
            "단체는 “군수는 빼앗은 논을 돌려줘라”고 촉구했다.",
            "단체는 “회사는 훼손한 숲을 되살려라”고 촉구했다.",
        ] {
            assert!(!only_opinion(text), "{text}");
        }
        for text in [
            "단체는 “시장은 사과하라”고 촉구했다.",
            "의원은 “정부가 나서야 한다”고 말했다.",
            "대표는 “이번 결정을 환영한다”고 밝혔다.",
            "의장은 “함께 힘을 모읍시다”라고 말했다.",
            "시장은 “왜 이제야 묻느냐”고 되물었다.",
            "학부모들은 급식 개선을 촉구했다.",
            "환경단체는 “이 계획은 숲을 망칠 것”이라고 비판했다.",
            "야당은 이번 심사를 ‘졸속’이라고 비판했다.",
            "감독은 “다음 경기에서는 꼭 이기고 싶다”고 말했다.",
            "시의원은 “이 조례는 통과돼서는 안 된다”고 말했다.",
            "단체는 “구는 강력한 대책을 세워라”고 촉구했다.",
            "의원은 “이 문제는 심각하다”고 말했다.",
            "학회는 이번 심사를 ‘어리석은 결정’이라고 비판했다.",
        ] {
            assert!(only_opinion(text), "{text}");
        }
        for text in [
            "시장은 “돈을 받은 적이 없다”고 말했다.",
            "구는 피해액이 5억 원으로 추산된다고 밝혔다.",
            "시는 내년에 공원을 열 계획이라고 밝혔다.",
            "교수는 “금리가 내리면 집값이 오른다”고 말했다.",
            "야당은 시장이 기금 2억 원을 횡령했다고 주장했다.",
            "대변인은 “사실무근”이라고 말했다.",
            "구는 화재 원인을 조사하고 있다고 밝혔다.",
            "직원은 “관장이 장부를 숨겼다”고 말했다.",
        ] {
            assert!(!read(text).has(Factual) && !only_opinion(text), "{text}");
        }
        // Unclear, and closed as an opinion before: that stays possible.
        assert!(only_opinion("주민들은 “창고가 불에 타 무책임하다”고 말했다."));
        assert_eq!(clauses("창고가 불에 타 무책임하다.")[0].1, Unclear);
    }

    /// 결백을 주장했다 says nothing that a record can confirm, and what stands before it is the
    /// narrator's.
    #[test]
    fn a_verb_of_saying_without_a_statement_is_a_frame() {
        assert_eq!(clauses("이사는 결백을 주장했다."), [("이사는 결백을 주장했다.", Unclear, Frame)]);
        assert_eq!(
            clauses("예산이 3억 원 줄었고 군수는 유감을 밝혔다."),
            [("예산이 3억 원 줄었고", Factual, Narrator), ("군수는 유감을 밝혔다.", Unclear, Frame)]
        );
        assert_eq!(clauses("군은 새 청사의 위치를 밝혔다.")[0].1, Factual);
    }

    #[test]
    fn a_possible_a_denied_or_a_planned_event_is_no_fact() {
        for words in [
            "이재민이 최대 80명에 이를 수 있다",
            "최소 9명이 갇혔을 수 있다",
            "손님이 2만 명쯤으로 짐작된다",
            "작업자 5명이 다칠 뻔했다",
            "돈만 있었어도 다리 2개를 놓았다",
            "10분만 늦었더라도 작업자 5명이 다쳤다",
            "오류를 몰랐다",
            "협상이 끝났다는 기사는 오보였다",
            "9억 원은 오해",
            "도비가 들어오는 대로 9억 원을 푼다",
            "2031년까지 교실 4천 개를 짓는다",
            "하루 버스 40대씩 늘린다",
            "목표가 관객 5만 명이다",
            "예산 3억 원이 부족하다",
        ] {
            assert_ne!(kind(words), Factual, "{words}");
        }
        for words in [
            "이용자는 50명이다",
            "신청자 420명",
            "수출은 40억 달러였다",
            "학교는 모두 40개다",
            "물이 하루 9톤씩 새고 있다",
            "올해 3월까지 다리 2개를 고쳤다",
        ] {
            assert_eq!(kind(words), Factual, "{words}");
        }
    }

    #[test]
    fn every_kind_of_quotation_mark_holds_speech() {
        for (open, close) in [("“", "”"), ("\"", "\""), ("‘", "’"), ("'", "'"), ("「", "」"), ("『", "』")]
        {
            let text = format!("시장은 {open}신청자는 420명이다{close}라고 말했다.");
            let expected = [
                ("시장은", Unclear, Frame),
                ("신청자는 420명이다", Factual, Quote),
                ("라고 말했다.", Unclear, Frame),
            ];
            assert_eq!(clauses(&text), expected);
        }
        let nested = "시장은 “의원이 ‘악법’이라고 했다”고 말했다.";
        assert_eq!(clauses(nested)[1].2, Quote);
        // A name does not cut the speech around it.
        for (open, close) in [("“", "”"), ("\"", "\""), ("‘", "’"), ("'", "'"), ("「", "」")] {
            let said = format!("시장은 {open}청년수당{close}을 3억 원 늘렸다");
            let text = format!("{said}고 말했다.");
            assert_eq!(clauses(&text), [(&*said, Factual, Reported), ("고 말했다.", Unclear, Frame)]);
        }
    }

    #[test]
    fn an_excerpt_can_retell_the_speech() {
        for excerpt in [
            "대변인은 신청자가 지난달 420명이었다고 말했다.",
            "지난달 신청자는 420명이라고 대변인이 전했다.",
            "신청자 420명(대변인 설명)",
            "대변인에 따르면 신청자는 420명이다.",
            "회의록\n대변인: 신청자는 420명이다.\n위원장: 알겠습니다.",
        ] {
            assert!(retells_speech(excerpt), "{excerpt}");
        }
        for excerpt in [
            "신청자 420명",
            "“신청자 420명”",
            "지난달 신청자는 420명이다.",
            "신청 현황(3월 말)\n합계: 420명\n(단위: 명)\n주: 잠정치이다.",
        ] {
            assert!(!retells_speech(excerpt), "{excerpt}");
        }
    }

    #[test]
    fn no_word_stays_outside_the_clauses() {
        for text in [
            "",
            " \n",
            "…",
            "국회가 “노란봉투법”을 논의했다.",
            "“예산이 줄었다. 끝.",
            "😀 “가, 나”, \"다\" 라고 했다; 끝났고 ",
            "“부당하다.” 그는 이같이 말했다.",
            "시장은 ‘가, 나’라고 했고 '다'라며 「라」를 말했다.",
        ] {
            let Reading { speech, clauses } = read(text);
            assert_eq!(speech, reports_speech(text), "{text}");
            let mut at = 0;
            for end in clauses.iter().map(|clause| &clause.range).chain([&(text.len()..text.len())]) {
                assert!(!re!(r"[\p{L}\p{N}]").test(&text[at..end.start]), "{text}");
                at = end.end;
            }
        }
    }
}

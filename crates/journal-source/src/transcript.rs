//! Port of `tools/rust_parity/reference/evidence-transcript.js`: navigate quoted
//! claims to explicitly attributed turns in Korean minutes, and show the printed
//! speaker label above an English paragraph.

use crate::js::{self, Caps, Re};
use crate::re;
use crate::source::{Row, lines};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

const ROLE: &str = "[가-힣]{0,12}(?:위원장|위원|의원|장관|차관|국장|시장|도지사|군수|구청장|교육감|총리|청장|처장|실장|과장|본부장|단장|원장|정책관|담당관|감사관|대변인)";
const NAME: &str = "[가-힣]{2,4}";
/// Matches the full name of a person. 구속 and 한심한 before 기자 are no names.
pub const FULL_NAME: &str = r"(?:[김이박최정강조윤장임한오서신권황안송전홍유고문양손배백허남심노하곽성차주우구민류나진지엄채원천방공현함변염여추도소석선설마길연위표명기반왕금옥육인맹제모탁국어은편용][가-힣]{2}|(?:남궁|황보|제갈|선우|독고)[가-힣]{1,2})(?<![한된던는긴친킨의를적])";

/// How a passage is tied to the quoted speaker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SpeakerMatch {
    /// The words are in the speaker's own turn.
    SameTurn,
    /// The speaker answers the words of the turn before.
    AdjacentReply,
}

/// The speaker header of a passage and the text from it to the passage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeakerExcerpt<'t> {
    pub label: &'t str,
    #[serde(flatten, borrow)]
    pub header: Row<'t>,
    #[serde(rename = "match")]
    pub matched_by: SpeakerMatch,
    pub exact_quote: bool,
    pub excerpt: String,
}

/// A line to compare with the quotation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscriptPassage<'t> {
    #[serde(flatten, borrow)]
    pub row: Row<'t>,
    /// Always empty here: other finders list matched words in it.
    pub matched: Vec<String>,
    pub context: Vec<Row<'t>>,
    pub speaker: SpeakerExcerpt<'t>,
}

/// Passages for an attributed quotation, exact quotations first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TranscriptLookup<'t> {
    pub passages: Vec<TranscriptPassage<'t>>,
    pub notice: String,
}

/// A name and a job title in either order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Person<'t> {
    name: &'t str,
    role: &'t str,
}

/// Matches a [`Person`] in groups 1 to 4. See [`person`].
fn identity() -> String {
    format!(r"(?:({NAME})\s+({ROLE})|({ROLE})\s+({NAME}))")
}

/// The person in a match whose first groups come from [`identity`].
fn person<'t>(found: &Caps<'t>) -> Option<Person<'t>> {
    let name = found.get(1).or(found.get(4))?;
    let role = found.get(2).or(found.get(3))?;
    Some(Person { name, role })
}

fn turn_header() -> &'static Re {
    re!(format!(r"^\s*[◯○]\s*{}(?=\s|[:：]|$)\s*[:：]?\s*", identity()))
}

fn ends_in_role(text: &str) -> bool {
    re!(format!("{ROLE}$")).test(text)
}

/// The text without spaces and sentence punctuation, which can vary across PDF
/// lines. Digits, decimals and signs cannot, so numbers keep their boundaries.
fn compact(text: &str) -> String {
    let text = js::nfkc(text).replace('−', "-");
    let text =
        re!(r"(?<![\d,])(\d{1,3}(?:,\d{3})+)(?![\d,])").replace_all(&text, |m| m.all().replace(',', ""));
    re!(r"(?:[+±-]\s*)?\d+(?:\.\d+)?|[\p{L}%]+|[~∼–—…±+△▲▽▼/:<>≤≥-]")
        .match_all(&text)
        .iter()
        .map(|token| match token.all() {
            number if re!(r"\d").test(number) => format!("[{}]", number.replace(js::is_space, "")),
            other => other.to_owned(),
        })
        .collect()
}

/// Content words without a trailing particle.
fn words(text: &str) -> Vec<String> {
    let particle = re!("(?:으로|에서|에게|에는|까지|부터|하고|은|는|이|가|을|를|에|의)$");
    let filler =
        re!("^(?:전면|전체|모두|정말|사실|이번|당시|지금|우선|계속|적극|매우|해야|한다|있다|없다|것이다)$");
    re!("[가-힣A-Za-z0-9%]+")
        .match_all(&js::nfkc(text))
        .iter()
        .map(|word| particle.replace_first(word.all(), |_| String::new()))
        .filter(|word| js::length(word) >= 2 && !filler.test(word))
        .collect()
}

/// A claim that a named official said the quoted words.
#[derive(Clone)]
struct Attribution<'q> {
    speaker: Person<'q>,
    phrase: &'q str,
    framing: Vec<String>,
}

/// Read `<name> <role>은 [<topic>에 대해] “<phrase>”라고 말했다`, also with more quotations of the same
/// speaker: `“…”며 “…”고 말했다`. One claim for each quotation.
fn attributions(query: &str) -> Vec<Attribution<'_>> {
    let joined = re!(r"^(?:이?라며|며|이?라면서|면서)[,，]?\s*(?=[“‘\x22'])");
    let Some(parts) = quoted_parts(js::trim(query)) else { return vec![] };
    let (head, mut phrases, mut rest) = (parts.0, vec![parts.1], parts.2);
    while let Some(next) = joined.exec(js::trim(rest)) {
        let Some((_, phrase, after)) = quoted_parts(next.rest()) else { return vec![] };
        phrases.push(phrase);
        rest = after;
    }
    let claims = phrases.into_iter().map(|phrase| attribution(head, phrase, rest));
    claims.collect::<Option<_>>().unwrap_or_default()
}

/// Whether a query gives one speaker more than one quotation.
pub fn joins_quotations(query: &str) -> bool {
    attributions(&js::nfkc(query)).len() > 1
}

/// The words before the first quotation, the words in it and those after it.
fn quoted_parts(text: &str) -> Option<(&str, &str, &str)> {
    let quote = re!(r#"^(.*?)(?:“([^“”‘’"']+)”|‘([^“”‘’"']+)’|"([^“”‘’"']+)"|'([^“”‘’"']+)')(.*)$"#);
    let parts = quote.exec(text)?;
    Some((parts.get(1)?, js::trim((2..6).find_map(|i| parts.get(i))?), parts.get(6)?))
}

fn attribution<'q>(head: &'q str, phrase: &'q str, rest: &str) -> Option<Attribution<'q>> {
    let reports = re!(
        r"^(?:이?라고|고|라며|라면서)\s*(?:말했|말하였|밝혔|강조했|주장했|답했|설명했|전했|덧붙였|발언했|해명했)[다으며고][.。!?\s]*$"
    );
    if !reports.test(js::trim(rest)) {
        return None;
    }
    let who = re!(format!(r"^{}(?:은|는|이|가|께서는|께서)(?=\s|$)", identity())).exec(js::trim(head))?;
    let framing = match js::trim(who.rest()) {
        "" => vec![],
        rest => words(framing_topic(rest)?),
    };
    let content = re!(r"[^\p{L}\p{N}%]+").replace_all(phrase, |_| String::new());
    // Blanks such as 〇〇〇〇 leave nothing to search for.
    (js::length(&content) >= 4 && !compact(phrase).is_empty()).then_some(Attribution {
        speaker: person(&who)?,
        phrase,
        framing,
    })
}

/// The topic in `<topic>에 대해`, unless it could name another speaker.
fn framing_topic(text: &str) -> Option<&str> {
    let framing =
        re!(r"^((?:[가-힣A-Za-z0-9·]+\s+){0,3}[가-힣A-Za-z0-9·]+)에\s*(?:대해|관해|대하여|관하여)$")
            .exec(text)?;
    let topic = framing.get(1)?;
    let tokens = re!(r"\s+").split(topic);
    let (_, leading) = tokens.split_last()?;
    let names_speaker = tokens.iter().any(|t| ends_in_role(t) || re!("(?:은|는|께서|다는|라는)$").test(t))
        || leading.iter().any(|t| re!("[이가]$").test(t));
    (!names_speaker).then_some(topic)
}

/// A line inside a turn. `body` leaves out the speaker header.
struct Line<'t> {
    index: usize,
    row: Row<'t>,
    body: &'t str,
}

/// Everything one speaker says under one printed header.
struct Turn<'t> {
    speaker: Person<'t>,
    label: &'t str,
    header: Row<'t>,
    start: usize,
    /// Index of the turn before, when nothing interrupted the two.
    previous: Option<usize>,
    lines: Vec<Line<'t>>,
}

/// Whether the line leaves the current speaker's turn without a new header.
fn interrupts(text: &str) -> bool {
    let speaker = re!(format!(r"^\s*{}(?:\s*[:：]|[ \t]{{2,}}|\s*$)", identity()));
    let interruption = re!(
        r"^(?:\s*[(（\[●◎◇▶■□]|\s*[가-힣]{2,20}\s*[:：]|\s*(?:(?:다음|새)\s*안건|의사일정|안건\s*[:：]|제\s*\d+\s*(?:항|호\s*안건)|\d+[.)]\s|정회|속개|산회|개의|휴회|표결\s*결과|출석\s*(?:위원|의원)|부록|첨부|별첨))"
    );
    speaker.test(text) || interruption.test(text) || text.contains(['\t', '|'])
}

/// Whether a second speaker starts within the line. `body` is the text after
/// the header, if the line has one.
fn holds_another_turn(text: &str, body: &str) -> bool {
    let dashed = re!(format!(r"(?:^|\s)[―—–-]\s*{}(?=\s|[:：]|$)", identity()));
    body.contains(['◯', '○']) || dashed.test(text)
}

fn header_label(header: &str) -> &str {
    let label = js::trim(header);
    let label = label.strip_suffix([':', '：']).unwrap_or(label);
    js::trim(label.strip_prefix(['◯', '○']).unwrap_or(label))
}

/// `typed` lets a line that begins with `이름 직함:` start a turn, as in an excerpt that somebody typed.
fn read_turns<'t>(lines: &[&'t str], typed: bool) -> Vec<Turn<'t>> {
    let label = re!(format!(r"^\s*{}\s*[:：]\s*", identity()));
    let mut turns: Vec<Turn> = Vec::new();
    // The turn that owns the next line. It is always the last one read.
    let mut open = false;
    let mut paragraph = 0;
    for (index, &text) in lines.iter().enumerate() {
        if text.contains('\u{c}') {
            open = false;
        }
        if js::trim(text).is_empty() {
            continue;
        }
        paragraph += 1;
        // A form feed inside one extracted line leaves two pages in the same row.
        if text.trim_start_matches(js::is_space).contains('\u{c}') {
            continue;
        }
        let row = Row { paragraph, text };
        let header = turn_header().exec(text).or_else(|| label.exec(text).filter(|_| typed));
        // A physical line containing two turns cannot be safely copied as a single speaker's excerpt.
        if holds_another_turn(text, header.as_ref().map_or(text, Caps::rest)) {
            open = false;
        } else if let Some((header, speaker)) = header.and_then(|h| person(&h).map(|p| (h, p))) {
            let body = js::trim(header.rest());
            turns.push(Turn {
                speaker,
                label: header_label(header.all()),
                header: row,
                start: index,
                previous: turns.len().checked_sub(1).filter(|_| open),
                lines: if body.is_empty() { vec![] } else { vec![Line { index, row, body }] },
            });
            open = true;
        } else if interrupts(text) {
            open = false;
        } else if let Some(turn) = turns.last_mut().filter(|_| open) {
            turn.lines.push(Line { index, row, body: js::trim(text) });
        }
    }
    turns
}

/// Index of the line where the compact phrase ends, if the turn contains it.
fn end_of_quote(lines: &[Line], phrase: &str) -> Option<usize> {
    let pieces: Vec<String> = lines.iter().map(|line| compact(line.body)).collect();
    let end = pieces.concat().find(phrase)? + phrase.len();
    let mut position = 0;
    pieces.iter().position(|piece| {
        position += piece.len();
        position >= end
    })
}

/// Whether the turn quotes the phrase from a document or from another person.
fn repeats_another_source(turn: &Turn, phrase: &str) -> bool {
    let document = re!(
        r"(?:성명서?|보도자료|자료집|문서|보고서|회의록|공문)(?:에|에는|에서)\s*(?:적힌|실린|나온|기록된|기재된)\s*$"
    );
    let cited_before = re!(format!(
        r"(?:^|[^가-힣]){}(?:께서는|께서|은|는|이|가)\s*(?:(?:당시|앞서|어제|이렇게|다음과 같이)\s*)*(?:(?:말씀하셨습니다|말했습니다|밝혔습니다|주장했습니다)[.:：]?\s*)?$",
        identity()
    ));
    let cited_after = re!(format!(
        r"^\s*(?:이?라고|라며|고)\s*{}(?:께서는|께서|은|는|이|가)\s*(?:말씀|말했|말하|밝혔|주장했|답했)",
        identity()
    ));
    let quotations = re!(r#"“([^“”]*)”|‘([^‘’]*)’|"([^"]*)"|'([^']*)'|「([^「」]*)」"#);

    let body = turn.lines.iter().map(|line| line.body).collect::<Vec<_>>().join(" ");
    let by_another = |cited: Option<Caps>| {
        cited.and_then(|found| person(&found).map(|p| p.name != turn.speaker.name)).unwrap_or(false)
    };
    quotations.match_all(&body).iter().any(|span| {
        let quoted = (1..=5).find_map(|i| span.get(i)).unwrap_or_default();
        let before = js::before(&body, span.start(), 120);
        let after = js::after(&body, span.end(), 120);
        compact(quoted).contains(phrase)
            && (document.test(before)
                || by_another(cited_before.exec(before))
                || by_another(cited_after.exec(after)))
    })
}

/// What a turn of the quoted speaker offers.
enum Evidence<'t> {
    Exact(TranscriptPassage<'t>),
    Related(TranscriptPassage<'t>),
    /// The phrase is there, but as somebody else's words.
    Requoted,
}

/// A quotation prepared for comparison with the turns of one source.
struct Claim<'q> {
    target: Attribution<'q>,
    phrase: String,
    topic: Vec<String>,
    /// Only one person in the source holds the speaker's job title.
    unique_role: bool,
    short_role: Re,
    full_label: Re,
}

impl<'q> Claim<'q> {
    fn new(target: Attribution<'q>, turns: &[Turn]) -> Self {
        // The name and the title are Hangul syllables only, so they need no escaping.
        let Person { name, role } = target.speaker;
        Self {
            phrase: compact(target.phrase),
            topic: js::unique(words(target.phrase)),
            unique_role: !turns.iter().any(|t| t.speaker.role == role && t.speaker.name != name),
            short_role: Re::new(&format!("^{role}(?:님|께서|께서는|은|는|이|가|[,，:：])"), "u"),
            full_label: Re::new(
                &format!(
                    r"(?:^|[^가-힣])(?:{name}\s*{role}|{role}\s*{name})(?=님|께|은|는|이|가|[,，:：\s]|$)"
                ),
                "u",
            ),
            target,
        }
    }

    fn relevant(&self, body: &str) -> bool {
        if compact(body).contains(&self.phrase) {
            return true;
        }
        let present = words(body);
        match self.topic.as_slice() {
            [first, rest @ ..] => present.contains(first) && rest.iter().any(|word| present.contains(word)),
            [] => false,
        }
    }

    fn states_framing(&self, turn: &Turn, question: Option<&Line>) -> bool {
        // Most claims have no framing, and reading a whole turn is slow.
        if self.target.framing.is_empty() {
            return true;
        }
        let bodies: Vec<&str> = question.into_iter().chain(&turn.lines).map(|line| line.body).collect();
        let stated = words(&bodies.join(" "));
        self.target.framing.iter().all(|word| stated.contains(word))
    }

    /// Whether the text outside quotation marks addresses or names the speaker.
    /// A bare job title can identify the addressee only when unique.
    fn addressed_in(&self, outside: &str) -> bool {
        self.full_label.test(outside) || (self.unique_role && self.short_role.test(outside))
    }

    /// Whether the reply starts by denying a topic word of the quotation.
    fn denied_by(&self, reply: &str) -> bool {
        re!(r"^([가-힣]{2,14})(?:은|는|이|가)\s*(?:아니|아닙|아닌|아닐|맞습|없습)")
            .exec(reply)
            .and_then(|found| found.get(1))
            .is_some_and(|denied| self.topic.iter().any(|word| word == denied) && !ends_in_role(denied))
    }

    fn inspect<'t>(&self, turn: &Turn<'t>, turns: &[Turn<'t>], source: &[&'t str]) -> Option<Evidence<'t>> {
        let reply = turn.lines.first()?;
        let prior = turn.previous.map(|i| &turns[i]).filter(|prior| prior.speaker.name != turn.speaker.name);
        let last_line = prior.and_then(|prior| prior.lines.last());
        let question =
            last_line.filter(|line| re!(r"(?:[?？]|습니까|인가요|건가요|겁니까)\s*$").test(line.body));
        if !self.states_framing(turn, question) {
            return None;
        }

        let exact = end_of_quote(&turn.lines, &self.phrase);
        // Excerpts include everything from the speaker header through the matching row.
        // When that excerpt could attribute someone else's quoted words to this speaker, abstain.
        if exact.is_some() && repeats_another_source(turn, &self.phrase) {
            return Some(Evidence::Requoted);
        }
        let direct = exact.or_else(|| turn.lines.iter().position(|line| self.relevant(line.body)));

        // Only an address or attribution outside the quoted words connects another turn
        // to this speaker.
        let outside = last_line
            .filter(|line| self.relevant(line.body))
            .map(|line| re!(r#"“[^”]*”|‘[^’]*’|"[^"]*"|'[^']*'"#).replace_all(line.body, |_| " ".to_owned()));
        let outside = outside.as_deref().map(js::trim);
        let addressed = outside.is_some_and(|text| self.addressed_in(text));
        let answers_prior = outside.is_some_and(|text| {
            let names_addressee = re!(format!("{ROLE}(?:님|께서|,|，)")).test(text);
            (addressed && is_response(reply.body))
                || (question.is_some() && (addressed || !names_addressee) && self.denied_by(reply.body))
        });
        if direct.is_none() && !answers_prior {
            return None;
        }

        let at = direct.unwrap_or(0);
        let line = &turn.lines[at];
        let nearby = &turn.lines[at.saturating_sub(1)..turn.lines.len().min(at + 2)];
        let asked = if addressed || question.is_some() { prior.zip(last_line) } else { None };
        let context: BTreeMap<usize, Row> = asked
            .into_iter()
            .flat_map(|(prior, last)| [prior.header, last.row])
            .chain([turn.header])
            .chain(nearby.iter().map(|line| line.row))
            .filter(|row| row.paragraph != line.row.paragraph)
            .map(|row| (row.paragraph, row))
            .collect();
        let passage = TranscriptPassage {
            row: line.row,
            matched: vec![],
            context: context.into_values().collect(),
            speaker: SpeakerExcerpt {
                label: turn.label,
                header: turn.header,
                matched_by: if direct.is_some() {
                    SpeakerMatch::SameTurn
                } else {
                    SpeakerMatch::AdjacentReply
                },
                exact_quote: exact.is_some(),
                excerpt: source[turn.start..=line.index].join("\n"),
            },
        };
        Some(if exact.is_some() { Evidence::Exact(passage) } else { Evidence::Related(passage) })
    }
}

/// Whether a reply opens by confirming or rejecting what was just said.
fn is_response(reply: &str) -> bool {
    re!(
        r"^(?:아닙니다|아니[요오]|그렇습니다|그렇지\s*않|그(?:런|러한)\s*(?:뜻|취지|의미)|그\s*(?:말씀|부분|점|질문|문제)|(?:네|예)[,.!\s]|맞습니다|사실이\s*아닙니다)"
    )
    .test(reply)
}

/// Find the turns that say or answer an attributed quotation. `None` when the
/// query is no such quotation or the source is no transcript.
pub fn lookup<'t>(source: &'t str, query: &str) -> Option<TranscriptLookup<'t>> {
    let query = js::nfkc(query);
    let targets = attributions(&query);
    let speaker = targets.first()?.speaker;
    let lines = lines(source);
    let turns = read_turns(&lines, false);
    if turns.is_empty() && !lines.iter().any(|line| turn_header().test(line)) {
        return None;
    }

    let claims: Vec<_> = targets.into_iter().map(|target| Claim::new(target, &turns)).collect();
    let (mut passages, mut related, mut requoted) = (Vec::<TranscriptPassage>::new(), vec![], false);
    let mut placed = vec![false; claims.len()];
    for turn in turns.iter().filter(|turn| turn.speaker == speaker) {
        for (claim, placed) in claims.iter().zip(&mut placed) {
            let evidence = claim.inspect(turn, &turns, &lines);
            *placed |= matches!(evidence, Some(Evidence::Exact(_) | Evidence::Related(_)));
            match evidence {
                Some(Evidence::Exact(passage)) => passages.push(passage),
                Some(Evidence::Related(passage)) => related.push(passage),
                Some(Evidence::Requoted) => requoted = true,
                None => {}
            }
        }
    }
    passages.append(&mut related);
    // Two quotations can stand in one line.
    let mut seen = HashSet::new();
    passages.retain(|passage| seen.insert(passage.row.paragraph));

    let found = placed.iter().filter(|placed| **placed).count();
    let advice = if found > 0 && found < claims.len() {
        "의 발언에서 인용한 말 가운데 일부만 찾았습니다. 나머지 인용은 원문의 화자 표기를 확인하세요."
    } else if !passages.is_empty() {
        "의 발언 위치를 찾았습니다. 앞선 질의와 답변의 범위를 원문에서 대조하세요."
    } else if requoted {
        "의 발언 중 다른 사람이나 문서를 인용한 곳에서 같은 표현을 찾았습니다. 원 발언자를 확인하세요."
    } else {
        "의 발언과 인용 내용을 연결할 구간을 찾지 못했습니다. 원문의 화자 표기와 앞뒤 발언을 확인하세요."
    };
    Some(TranscriptLookup { passages, notice: format!("{} {}{advice}", speaker.name, speaker.role) })
}

/// The official whom an article names as the speaker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NamedSpeaker<'q> {
    /// The full name, or only the family name: 한서진 군수, 한 군수.
    name: &'q str,
    role: &'q str,
    /// The words as they stand, with the particle: 한서진 군수는.
    pub phrase: &'q str,
}

impl<'q> NamedSpeaker<'q> {
    /// The only official in the words around a quotation. 이 의원, 전 시장 and 구 의원 can be this
    /// member, a former mayor and a district councillor, so such a family name is none.
    pub fn read(words: &'q str) -> Option<Self> {
        const FAMILY: &str =
            "[김박최정강조윤장임오서신권황안송류유홍고문양손배백허남심노곽성차주우민나진지엄채원천방공]";
        let named = re!(format!(
            r"(?<![가-힣])(?:({NAME}|{FAMILY})\s+({ROLE})|({ROLE})\s+({NAME}))(?:께서는|께서|은|는|이|가)(?=[\s,，]|$)"
        ));
        let [only] = &named.match_all(words)[..] else { return None };
        person(only).map(|Person { name, role }| Self { name, role, phrase: only.all() })
    }

    /// Whether a turn names this official: 김민정 의원님, 김 의원님. One person is 의원 and 위원.
    fn is_named_in(&self, text: &str) -> bool {
        let Some(family) = self.name.chars().next() else { return false };
        let title = self.role.char_indices().nth_back(1).map_or(self.role, |(at, _)| &self.role[at..]);
        let titles: &[&str] =
            if ["위원", "의원"].contains(&title) { &["위원", "의원"] } else { &[title] };
        let short = |title: &&str| {
            text.contains(&format!("{family} {title}")) || text.contains(&format!("{family}{title}"))
        };
        js::length(self.name) > 1 && text.contains(self.name) || titles.iter().any(short)
    }

    /// Whether the words beside the speaker can mean the person of the turn, by the name, the office
    /// or only the title: 문화체육국의 보고대로, 과장의 말을 빌려. Not 위원회에서.
    fn names_beside(&self, turn: &Person, words: &str) -> bool {
        let others = words.replacen(self.phrase, "", 1);
        let title = turn.role.char_indices().nth_back(1).map_or(turn.role, |(at, _)| &turn.role[at..]);
        let office = turn.role.strip_suffix('장').filter(|office| js::length(office) > 2);
        words.contains(turn.name)
            || office.is_some_and(|office| others.contains(office))
            || if ["위원", "의원"].contains(&title) {
                re!("[위의]원(?!회)").test(&others)
            } else {
                others.contains(title)
            }
    }

    /// Whether the turn is certainly that of somebody else. Around the quotation the article may
    /// name the person of the turn in another way: 오민재 하늬군 기획실장. `known` tells that the
    /// named speaker has a turn, too.
    ///
    /// In 이날 군수는, 서울 시장은 and 최모 과장은 the word before the title is no name. With the title
    /// of the turn it is therefore one only when it is known, or when it looks like a full name and
    /// many people hold the title.
    fn differs(&self, turn: &Person, words: &str, known: bool) -> bool {
        if self.names_beside(turn, words) || turn.name.starts_with(self.name) {
            return false;
        }
        // 하지만, 민주당, 지역구, 소장파 and 전문가 look like full names.
        let full_name = re!(format!("^{FULL_NAME}$")).test(self.name)
            && !re!("[만시군구도읍면동리청부과국실원회당측계파가]$").test(self.name);
        let family_name = js::length(self.name) == 1;
        let same_title = self.role.ends_with(turn.role) || turn.role.ends_with(self.role);
        // One person is 의원, 위원 and 위원장.
        let council = re!("(?:의원|위원장?)$");
        if same_title || council.test(self.role) && council.test(turn.role) {
            return known
                || full_name && !self.role.ends_with('장') && council.test(self.role)
                || family_name && !same_title;
        }
        known || full_name || family_name
    }
}

/// Who says quoted words in a source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Voice<'t> {
    /// Only the turn of somebody else, with this label, holds the words.
    Other(&'t str),
    /// A turn of the named speaker holds them, or it is not certain whose words they are.
    Unclear,
    /// The source does not hold the words.
    Nobody,
}

/// A source with its turns, read once for all quotations of a passage.
pub struct Record<'t> {
    compact: String,
    turns: Vec<Told<'t>>,
}

/// The text of a turn, as it stands and [`compact`].
struct Told<'t> {
    speaker: Person<'t>,
    label: &'t str,
    text: String,
    compact: String,
    /// The first line with words and the lines that go on with its sentence. Only these are certainly
    /// those of the speaker: a line below can begin with a label that this reader does not know, such as
    /// 답) or 이상호(농정과장):.
    first: String,
}

impl<'t> Record<'t> {
    pub fn read(source: &'t str) -> Self {
        let told = |turn: Turn<'t>| {
            let text = turn.lines.iter().map(|line| line.body).collect::<Vec<_>>().join(" ");
            let mut first = String::new();
            let mut goes_on = true;
            for line in &turn.lines {
                let label = re!(r"^.{0,30}[:：)）=]|^(?:문|답|[QA])[\s.]|^[→⇒☞▲△▶▷•·-]").test(line.body);
                if !goes_on || !first.is_empty() && label {
                    break;
                }
                first += &compact(line.body);
                goes_on = !re!(r#"[.!?。…]["'”’)]?$"#).test(line.body);
            }
            Told { speaker: turn.speaker, label: turn.label, compact: compact(&text), first, text }
        };
        let turns = read_turns(&lines(source), true).into_iter().map(told).collect();
        Self { compact: compact(source), turns }
    }

    /// Look for the words that an article gives to `speaker`. `around` is the text around the
    /// quotation.
    ///
    /// Short words are left out, because two people can say them by chance. The ending of the last
    /// word may differ: 줄이지 않겠다, 줄이지 않겠습니다.
    pub fn voice(&self, speaker: &NamedSpeaker, around: &str, phrase: &str) -> Voice<'t> {
        let phrase = without_ending(&compact(phrase));
        let mut found = Voice::Nobody;
        if js::length(&phrase) < 8 {
            return found;
        }
        let times = |text: &str| text.matches(&phrase).count();
        let mut unread = times(&self.compact);
        let known = self.turns.iter().any(|turn| turn.speaker.name == speaker.name);
        for turn in &self.turns {
            let here = times(&turn.compact);
            unread = unread.saturating_sub(here);
            if here == 0 {
                continue;
            }
            // 김민정 의원님께서 …고 이렇게 말씀하셨는데: the turn passes on the words of the named speaker.
            if here > times(&turn.first) || speaker.is_named_in(&turn.text) {
                return Voice::Unclear;
            }
            match states(&turn.text, &phrase) {
                Some(true) if speaker.differs(&turn.speaker, around, known) => {
                    found = if found == Voice::Nobody { Voice::Other(turn.label) } else { found };
                }
                Some(false) => {}
                _ => return Voice::Unclear,
            }
        }
        // The words stand in a line whose speaker this reader does not know: ○군수(한서진). Or a
        // report without turns has them, which can be that of the named speaker.
        if unread > 0 { Voice::Unclear } else { found }
    }
}

/// The compact phrase without the ending that a report changes: 줄이지 않겠|다, 줄이지 않겠|습니다, 3억 원이면
/// |된다, 3억 원이면 |됩니다.
fn without_ending(phrase: &str) -> String {
    let stem = re!("(?:습니다|입니다|이다|니다|다|요|죠)$").replace_first(phrase, |_| String::new());
    // A syllable with a final ㄴ or ㅂ holds a part of the ending.
    let joined =
        |last: &char| ('가'..='힣').contains(last) && [4, 17].contains(&((*last as u32 - 0xac00) % 28));
    let cut = stem.chars().next_back().filter(joined).filter(|_| phrase.ends_with('다'));
    cut.and_then(|last| stem.strip_suffix(last)).unwrap_or(&stem).to_owned()
}

/// Whether a turn states the compact phrase itself. `Some(false)` when it only asks it, and `None` when it
/// quotes the words or passes them on: …고 하셨습니다.
fn states(text: &str, phrase: &str) -> Option<bool> {
    let marks = re!(r#"“[^”]*”|‘[^’]*’|"[^"]*"|'[^']*'|「[^」]*」"#);
    let words = marks.replace_all(text, |_| " ".to_owned());
    let words: Vec<_> = re!(r"\S+").match_all(&words).iter().map(|word| compact(word.all())).collect();
    let mut end = words.concat().find(phrase)? + phrase.len();
    let last = words.iter().find(|word| {
        let here = end <= word.len();
        end -= if here { 0 } else { word.len() };
        here
    })?;
    let ending = &last[end..];
    if re!("(?:[다라냐자까]고|[다라]는|[다라]며|[다라]면서)").test(ending) {
        return None;
    }
    Some(!re!("까|나요|는지|[을를]지").test(ending))
}

const ENGLISH_ROLE: &str = r"(?:(?:The )?(?:President|Vice President|Prime Minister|Speaker|Chair(?:man|woman|person)?|Moderator|Commissioner|Minister|Senator|Representative|Secretary|Governor|Mayor)|Mr\.|Ms\.|Mrs\.|Dr\.)";
const SURNAME: &str = "[A-Za-z][A-Za-z'’.-]*";
/// A label may preview at most this many source lines below it.
const LABEL_REACH: usize = 6;

/// An already ranked paragraph. `text` is `None` when the caller has only its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RankedPassage<'a> {
    pub paragraph: usize,
    pub text: Option<&'a str>,
}

/// The printed speaker label above an English paragraph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeakerContext<'t> {
    pub label: &'t str,
    pub start_paragraph: usize,
    pub paragraph: usize,
    pub text: String,
}

/// What a line of an English transcript does to the current speaker label.
enum EnglishLine<'t> {
    /// Nobody can be named for the lines that follow.
    Break,
    /// A formal turn label. `clear` is false when the rest of the line may hold another turn.
    Label {
        label: &'t str,
        clear: bool,
    },
    /// A question or answer without a name.
    Inquiry,
    Speech,
}

/// A page break, table cell, stage direction, page furniture or gap in the record.
fn is_aside(text: &str) -> bool {
    re!(
        r"[\f\t|\[\]]|^\s*[(\[<{#•*]|^\s*(?:[-—–]{2,}|(?:page|appendix|chapter|section|agenda|recess|applause|laughter|interruption|transcript|editor.?s note)\b)|\[(?:\.\.\.|…|inaudible|unintelligible)\]",
        "iu"
    )
    .test(text)
}

/// The chair passes the floor to somebody else.
fn is_handoff(text: &str) -> bool {
    re!(
        r"\b(?:give|yield|return|turn|hand)(?:ing|s|ed)? (?:the (?:floor|microphone)|(?:it|this) over)\b|\b(?:over to|next (?:speaker|question)|(?:I|we) (?:now )?(?:recognize|call on)|has the floor|the floor is yours|you may (?:begin|proceed)|please (?:welcome|proceed)|(?:session|meeting) (?:adjourned|suspended|resumed))\b",
        "iu"
    )
    .test(text)
}

/// A label this reader does not know, at the start or inside the line.
fn holds_unknown_turn(text: &str) -> bool {
    let unknown = re!(
        r"^(?:(?:[\p{L}.'’-]+ ){0,6}[\p{L}.'’-]+\s*:|[A-Z][A-Z\s.'’-]+$)|(?:^|\s)[—–-]\s*[A-Z][\p{L}.'’ -]{1,45}:|(?:^|[.!?]\s+)(?:(?:Mr|Ms|Mrs|Dr)\.\s+[A-Z]|THE (?:CHAIR|PRESIDENT):)"
    );
    let embedded =
        re!(format!(r"(?:[.!?;]\s+|\s+[—–-]\s+)(?:{ENGLISH_ROLE}(?: {SURNAME}){{0,3}}|Q|A)\s*:"), "iu");
    unknown.test(text) || embedded.test(text)
}

/// A sentence about a speaker, a bare name or a heading.
fn is_narration(line: &str) -> bool {
    re!(r"^[A-Z][A-Z .'’-]{1,50}\.\s+[A-Z]").test(line)
        || re!(
            r"\b(?:he|she|they|the (?:chair|speaker|president|moderator)|[A-Z][a-z]+ [A-Z][a-z]+) (?:said|says|asked|stated|noted|replied|announced|continued|writes?|wrote|declared|announced|explained|warned)\b",
            "iu"
        )
        .test(line)
        || re!(r"^(?:[A-Z][a-z'’-]+ ){2,4}[a-z]").test(line)
        || re!(r"^[A-Z][a-z'’-]+(?: [A-Z][a-z'’-]+){0,4}$").test(line)
}

/// Accept capitalized role and name labels only. Reject descriptive clauses,
/// including lines such as "President announced today: …".
fn is_role_label(label: &str) -> bool {
    let personal = re!(format!(r"^{ENGLISH_ROLE}\s*"), "iu").replace_first(label, |_| String::new());
    personal.is_empty() || personal.split(' ').all(|word| re!("^[A-Z][A-Za-z'’.-]*$").test(word))
}

/// `raw` is the printed line and `line` the same without outer spaces.
fn read_english_line<'t>(raw: &str, line: &'t str) -> EnglishLine<'t> {
    if is_aside(raw) || is_handoff(line) {
        return EnglishLine::Break;
    }
    let explicit = re!(r"^Speaker:\s+([A-Z][\p{L}'’-]+(?: [A-Z][\p{L}'’-]+){1,3})\s*$").exec(line);
    if let Some(label) = explicit.and_then(|found| found.get(1)) {
        return EnglishLine::Label { label, clear: true };
    }
    let role = re!(format!(r"^({ENGLISH_ROLE}(?: {SURNAME}){{0,3}}):(?:[ \t]+|$)"), "iu").exec(line);
    if let Some((label, body)) = role.and_then(|found| Some((found.get(1)?, found.rest()))) {
        if !re!("^[A-Z]").test(label) || !is_role_label(label) {
            return EnglishLine::Break;
        }
        let clear = !is_aside(body) && !is_handoff(body) && !holds_unknown_turn(body);
        return EnglishLine::Label { label, clear };
    }
    if re!(r"^(?:Q(?:uestion)?|A(?:nswer)?|Reporter|Press|Audience member)\s*:(?:\s|$)", "iu").test(line) {
        return EnglishLine::Inquiry;
    }
    if holds_unknown_turn(line) || is_narration(line) { EnglishLine::Break } else { EnglishLine::Speech }
}

/// Map ranked English paragraphs to the formal turn label printed above them.
///
/// A navigation aid only. Formal turn labels license a preview. A reference to a
/// person inside prose cannot, and a text needs two different labels to count as
/// a transcript.
pub fn english_speaker_contexts<'t>(
    text: &'t str,
    passages: &[RankedPassage],
) -> BTreeMap<usize, SpeakerContext<'t>> {
    let mut contexts = BTreeMap::new();
    let may_hold_labels = re!(
        r"(?:^|[\r\n\u2028\u2029])[ \t]*(?:the |president|chair|moderator|speaker|minister|senator|representative|secretary|governor|mayor|commissioner|vice |prime |m[rs][s]?\.|dr\.)",
        "iu"
    );
    if passages.is_empty() || !may_hold_labels.test(text) {
        return contexts;
    }
    let ranked: HashMap<usize, Option<&str>> = passages.iter().map(|p| (p.paragraph, p.text)).collect();
    let lines = lines(text);
    let mut labels = HashSet::new();
    // The label in force, with its line index and paragraph.
    let mut header: Option<(&str, usize, usize)> = None;
    let mut paragraph = 0;
    for (index, &raw) in lines.iter().enumerate() {
        let line = js::trim(raw);
        if line.is_empty() {
            header = None;
            continue;
        }
        paragraph += 1;
        match read_english_line(raw, line) {
            EnglishLine::Break => header = None,
            EnglishLine::Inquiry => {
                labels.insert("unattributed-question-or-answer".to_owned());
                header = None;
            }
            EnglishLine::Label { label, clear } => {
                labels.insert(label.to_lowercase());
                header = clear.then_some((label, index, paragraph));
            }
            EnglishLine::Speech => {
                let Some((label, start, start_paragraph)) = header else {
                    continue;
                };
                // A passage from another edition of the source has different text.
                let same_text =
                    ranked.get(&paragraph).is_some_and(|text| text.is_none_or(|text| text == raw));
                if same_text && index - start <= LABEL_REACH {
                    let text = lines[start..=index].join("\n");
                    contexts.insert(paragraph, SpeakerContext { label, start_paragraph, paragraph, text });
                }
            }
        }
    }
    if labels.len() < 2 {
        contexts.clear();
    }
    contexts
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLAIM: &str = "김도현 장관은 “청년수당을 전면 중단하겠다”고 말했다.";
    const QUESTION: &str = "◯박서윤 위원  김도현 장관님, “청년수당을 전면 중단하겠다”고 말씀하셨습니까?";
    const ANSWER: &str =
        "◯김도현 장관  그런 뜻이 아닙니다. 소득 기준을 초과한 신청자에 한해 지급을 보류합니다.";
    const NEXT: &str = "◯위원장 이정수  다음 질의를 받겠습니다.";

    fn passages<'t>(source: &'t str, query: &str) -> Vec<TranscriptPassage<'t>> {
        lookup(source, query).expect("a transcript and an attributed quotation").passages
    }

    fn paragraphs(source: &str, query: &str) -> Vec<usize> {
        passages(source, query).iter().map(|p| p.row.paragraph).collect()
    }

    #[test]
    fn finds_the_reply_when_the_question_repeats_the_quotation() {
        let source = [QUESTION, ANSWER, NEXT].join("\n");
        let found = lookup(&source, CLAIM).unwrap();
        let header = Row { paragraph: 2, text: ANSWER };
        assert_eq!(
            found.passages,
            [TranscriptPassage {
                row: header,
                matched: vec![],
                context: vec![Row { paragraph: 1, text: QUESTION }],
                speaker: SpeakerExcerpt {
                    label: "김도현 장관",
                    header,
                    matched_by: SpeakerMatch::AdjacentReply,
                    exact_quote: false,
                    excerpt: ANSWER.to_owned(),
                },
            }]
        );
        assert_eq!(
            found.notice,
            "김도현 장관의 발언 위치를 찾았습니다. 앞선 질의와 답변의 범위를 원문에서 대조하세요."
        );
    }

    #[test]
    fn does_not_link_a_reply_across_an_interruption() {
        let table = "부서\t담당자";
        for boundary in ["\u{c}", "(15시 10분 정회)", "2. 다른 안건", "◯조정자  정리하겠습니다.", NEXT, table]
        {
            let source = [QUESTION, boundary, ANSWER, NEXT].join("\n");
            assert!(paragraphs(&source, CLAIM).is_empty(), "{boundary}");
        }
    }

    #[test]
    fn a_bare_title_names_the_addressee_only_when_unique() {
        let question = QUESTION.replace("김도현 장관님", "장관님");
        assert_eq!(paragraphs(&[&question, ANSWER, NEXT].join("\n"), CLAIM), [2]);
        let other = "◯최수현 장관  다음 답변입니다.";
        assert!(paragraphs(&[&question, ANSWER, other].join("\n"), CLAIM).is_empty());
    }

    #[test]
    fn keeps_the_excerpt_from_the_header_to_the_end_of_a_quotation_split_over_lines() {
        let query = "윤지혜 시장은 “연령별 이용자 분포를 확인하고 표본을 별도로 보고해야 합니다”라고 답했다.";
        let lines = [
            "○고은정 의원  어떻게 확인합니까?",
            "○윤지혜 시장  네. 연령별 이용자 분포를",
            "",
            "   확인하고 표본을",
            "  별도로 보고해야 합니다.",
            "내일 자료를 보내겠습니다.",
        ];
        let source = lines.join("\r\n");
        let found = passages(&source, query);
        assert_eq!(found[0].row, Row { paragraph: 4, text: lines[4] });
        assert_eq!(found[0].speaker.excerpt, lines[1..5].join("\n"));
        assert!(found[0].speaker.exact_quote);
    }

    #[test]
    fn puts_exact_quotations_first_and_keeps_document_order_within_each_group() {
        let query = "김도현 장관은 “청년수당 지급 시점을 내달로 미루겠습니다”고 말했다.";
        let related = "◯김도현 장관  청년수당 지급 계획을 점검하겠습니다.";
        let exact = "◯김도현 장관  청년수당 지급 시점을 내달로 미루겠습니다.";
        assert_eq!(
            paragraphs(&[related, NEXT, exact, NEXT, related, NEXT, exact].join("\n"), query),
            [3, 7, 1, 5]
        );
    }

    #[test]
    fn a_number_with_another_sign_or_decimal_point_is_not_an_exact_quotation() {
        let line = |n: &str| format!("○교통국장 차예진  교통 지표를 {n}로 조정하기로 했습니다.");
        for (wrong, right) in [("15%", "1.5%"), ("+3.1%", "−3.1%"), ("1~5%", "15%"), ("1 5%", "15%")] {
            let query = format!("교통국장 차예진은 “교통 지표를 {right}로 조정하기로 했습니다”라고 밝혔다.");
            let source = [line(wrong), NEXT.to_owned(), line(right)].join("\n");
            let found: Vec<_> =
                passages(&source, &query).iter().map(|p| (p.row.paragraph, p.speaker.exact_quote)).collect();
            assert_eq!(found, [(3, true), (1, false)], "{right}");
        }
    }

    #[test]
    fn leaves_out_words_the_speaker_quotes_from_others() {
        for body in [
            "박서윤 위원이 “청년수당을 전면 중단하겠다”라고 말했습니다.",
            "“청년수당을 전면 중단하겠다”라고 박서윤 위원이 말했습니다.",
            "보도자료에 실린 「청년수당을\n전면 중단하겠다」라는 문구를 보셨습니까?",
        ] {
            let source = format!("○김도현 장관  {body}\n{NEXT}");
            let found = lookup(&source, CLAIM).unwrap();
            assert!(found.passages.is_empty(), "{body}");
            assert!(found.notice.contains("다른 사람이나 문서를 인용"), "{body}");
        }
        let own = "○김도현 장관  “청년수당을 전면 중단하겠다”라고 제가 말씀드렸습니다.";
        assert!(passages(own, CLAIM)[0].speaker.exact_quote);
    }

    #[test]
    fn an_article_topic_must_be_stated_and_must_not_name_a_speaker() {
        let source = "○김서연 위원  버스 요금을 계산합니까?\n○국장 정은영  시범 기간 동안 따로 계산합니다.";
        let query = |topic: &str| {
            format!("정은영 국장은 {topic}에 관해 “시범 기간 동안 따로 계산합니다”라고 답했다.")
        };
        assert_eq!(paragraphs(source, &query("버스 요금")), [2]);
        assert!(paragraphs(source, &query("항공 요금")).is_empty());
        for topic in ["시장이 버스 요금", "김영수 위원은 버스 요금"] {
            assert_eq!(lookup(source, &query(topic)), None, "{topic}");
        }
    }

    #[test]
    fn plain_prose_and_unattributed_claims_are_left_to_the_ordinary_search() {
        assert_eq!(lookup("김도현 장관의 기자회견.\n청년수당을 전면 중단하겠다.", CLAIM), None);
        assert_eq!(lookup(QUESTION, "청년수당을 전면 중단한다."), None);
        assert_eq!(lookup(QUESTION, "김도현 장관은 “중단”이라고 말했다."), None);
    }

    #[test]
    fn two_quotations_of_one_speaker_are_both_looked_up() {
        let query = "김도현 장관은 “지급을 보류합니다”라며 “소득 기준을 초과한 신청자”라고 말했다.";
        let source = [QUESTION, ANSWER, NEXT].join("\n");
        let found = lookup(&source, query).unwrap();
        assert_eq!(found.passages.len(), 1);
        assert!(found.passages[0].speaker.exact_quote && found.notice.contains("발언 위치를"));
        let query = "김도현 장관은 “지급을 보류합니다”라며 “예산은 충분히 남았습니다”고 말했다.";
        let found = lookup(&source, query).unwrap();
        assert!(found.passages.len() == 1 && found.notice.contains("가운데 일부만"));
        let query = "김도현 장관은 “내일 문을 엽니다”며 “예산은 충분히 남았습니다”고 말했다.";
        let found = lookup(&source, query).unwrap();
        assert!(found.passages.is_empty() && found.notice.contains("찾지 못했습니다"));
        for query in [
            "김도현 장관은 “지급을 보류합니다”라며 자리를 떴다.",
            "김도현 장관은 “지급을 보류합니다”며 “소득 기준”을 들었다.",
        ] {
            assert_eq!(lookup(&source, query), None, "{query}");
        }
    }

    #[test]
    fn the_words_of_somebody_else_are_told_apart() {
        let source = "○최가람 의원  내년 예산은 줄이지 않겠습니까?\n○기획실장 오민재  내년 예산은\n줄이지 않겠습니다. 고맙습니다.\n○군수 한서진  검토하겠습니다.";
        fn ask<'t>(source: &'t str, sentence: &str, phrase: &str) -> Option<Voice<'t>> {
            NamedSpeaker::read(sentence).map(|speaker| Record::read(source).voice(&speaker, sentence, phrase))
        }
        let phrase = "내년 예산은 줄이지 않겠다";
        for sentence in ["한서진 군수는", "군수 한서진은 5일 군의회에서", "한서진 군수가"]
        {
            assert_eq!(ask(source, sentence, phrase), Some(Voice::Other("기획실장 오민재")), "{sentence}");
        }
        // The same person in another form, or a word that may be no family name.
        for sentence in [
            "오민재 기획실장은",
            "오민재 하늬군 기획실장은",
            "하늬군 기획실장은",
            "오 실장은",
            "한서진 군수는 실장의 말을 빌려",
            "한서진 군수는 기획실 보고를 토대로",
        ] {
            assert!(!matches!(ask(source, sentence, phrase), Some(Voice::Other(_))), "{sentence}");
        }
        for sentence in ["전 군수는", "이 의원은", "군수는", "한서진 군수는 오민재 실장이"]
        {
            assert_eq!(ask(source, sentence, phrase), None, "{sentence}");
        }
        // With the title of the turn, a word before it may be no name.
        let chief = "○군수 한서진  내년 예산은 줄이지 않겠습니다.\n○부군수 강민호  네.";
        let member = "○박서준 의원  내년 예산은 줄이지 않겠습니다.\n○위원장 김가은  네.";
        for (source, who) in [
            (chief, "이날 군수는"),
            (chief, "하지만 군수는"),
            (chief, "남양주 군수는"),
            (chief, "한서준 군수는"),
            (member, "초선 의원은"),
            (member, "민주당 의원은"),
            (member, "소장파 의원은"),
            (member, "전문가 위원은"),
            (member, "이를 지적한 의원은"),
            (member, "이어서 위원장은"),
        ] {
            assert!(!matches!(ask(source, who, phrase), Some(Voice::Other(_))), "{who}");
        }
        assert_eq!(ask(chief, "강민호 군수는", phrase), Some(Voice::Other("군수 한서진")));
        for who in ["최가람 의원은", "이하나 위원은", "김가은 위원장은", "정 군수는"] {
            assert_eq!(ask(member, who, phrase), Some(Voice::Other("박서준 의원")), "{who}");
        }
        assert_eq!(ask(source, "한서진 군수는", "검토하겠습니다"), Some(Voice::Nobody));
        let money = "○기획실장 오민재  추가 예산은 3억 원이면 됩니다.";
        let told = ask(money, "한서진 군수는", "추가 예산은 3억 원이면 된다");
        assert_eq!(told, Some(Voice::Other("기획실장 오민재")));
        assert_eq!(ask(source, "한서진 군수는", "내년 예산은 두 배로 늘리겠다"), Some(Voice::Nobody));
        for own in [
            "○군수 한서진  내년 예산은 줄이지 않겠습니다.",
            "○최가람 의원  내년 예산은 줄이지 않겠다고 하셨습니다.",
            "○최가람 의원  “내년 예산은 줄이지 않겠습니다”가 군수님 말씀이었죠.",
            "○군수(한서진)  내년 예산은 줄이지 않겠습니다.",
            "군수: 내년 예산은 줄이지 않겠습니다.",
        ] {
            let source = format!("{source}\n{own}");
            assert_eq!(ask(&source, "한서진 군수는", phrase), Some(Voice::Unclear), "{own}");
        }
        // A line below with a label that nobody knows here is not that of the member above.
        let asked = "김민정 의원: 대책은 있습니까?\n";
        for answer in [
            "이 과장: 내년에 읍면별 전수조사를 하겠습니다.",
            "이상호(농정과장): 내년에 읍면별 전수조사를 하겠습니다.",
            "농정과 이상호 과장: 내년에 읍면별 전수조사를 하겠습니다.",
            "답) 내년에 읍면별 전수조사를 하겠습니다.",
            "A. 내년에 읍면별 전수조사를 하겠습니다.",
            "→ 내년에 읍면별 전수조사를 하겠습니다.",
            "내년에 읍면별 전수조사를 하겠습니다.",
        ] {
            let source = format!("{asked}{answer}");
            let told = ask(&source, "이상호 농정과장은", "내년에 읍면별 전수조사를 하겠다");
            assert_eq!(told, Some(Voice::Unclear), "{answer}");
        }
        // The turn says itself whose words it passes on.
        for passed_on in [
            "김민정 의원님께서 읍면별 전수조사가 필요하다 이렇게 말씀하셨는데 그 말씀에 공감합니다.",
            "김 의원님 의견은 읍면별 전수조사가 필요하다는 것입니다.",
        ] {
            let source = format!("○농정과장 이상호  {passed_on}");
            let told = ask(&source, "김민정 의원은", "읍면별 전수조사가 필요하다");
            assert_eq!(told, Some(Voice::Unclear), "{passed_on}");
        }
        // An excerpt that somebody typed, and one without turns.
        let typed = "기획실장 오민재: 내년 예산은 줄이지 않겠습니다.";
        assert_eq!(ask(typed, "한서진 군수는", phrase), Some(Voice::Other("기획실장 오민재")));
        assert_eq!(lookup(typed, "한서진 군수는 “내년 예산은 줄이지 않겠습니다”라고 말했다."), None);
        assert_eq!(ask("내년 예산은 줄이지 않겠습니다.", "한서진 군수는", phrase), Some(Voice::Unclear));
    }

    const STATEMENT: &str = "We will retain the entire archive.";

    fn numbered(paragraph: usize) -> [RankedPassage<'static>; 1] {
        [RankedPassage { paragraph, text: None }]
    }

    #[test]
    fn previews_the_formal_label_above_an_english_paragraph() {
        let lines =
            ["Moderator: Welcome.", "THE CHAIR: Thank you.", "I will address the amendments.", STATEMENT];
        let text = lines.join("\n");
        let contexts = english_speaker_contexts(&text, &numbered(4));
        let expected = SpeakerContext {
            label: "THE CHAIR",
            start_paragraph: 2,
            paragraph: 4,
            text: lines[1..].join("\n"),
        };
        assert_eq!(contexts, BTreeMap::from([(4, expected)]));
        let other_edition = [RankedPassage { paragraph: 4, text: Some("different source edition") }];
        assert!(english_speaker_contexts(&text, &other_edition).is_empty());
        assert!(english_speaker_contexts(&text, &numbered(2)).is_empty());
    }

    #[test]
    fn drops_the_english_label_after_a_break_or_a_possible_new_speaker() {
        for line in [
            "I now give the floor to the governor.",
            "Question: Could you clarify?",
            "Jane Rivers said the proposal was final.",
            "Page 12",
            "[Recess]",
            "",
            "\u{c}",
            "Budget\t20",
            "My statement. Senator Grey: The record is wrong.",
            "MISTER GREY. We must leave.",
        ] {
            let text = ["Moderator: Thank you.", "THE CHAIR: Welcome.", line, STATEMENT].join("\n");
            let last = if line.trim().is_empty() { 3 } else { 4 };
            assert!(english_speaker_contexts(&text, &numbered(last)).is_empty(), "{line:?}");
        }
    }

    #[test]
    fn an_english_label_needs_a_second_label_and_reaches_six_lines() {
        let single = format!("THE CHAIR: Welcome.\n{STATEMENT}");
        assert!(english_speaker_contexts(&single, &numbered(2)).is_empty());
        let after = |lines: usize| {
            let filler = "We continued the discussion.\n".repeat(lines);
            format!("Moderator: Welcome.\nTHE CHAIR: Welcome.\n{filler}{STATEMENT}")
        };
        assert_eq!(english_speaker_contexts(&after(5), &numbered(8)).len(), 1);
        assert!(english_speaker_contexts(&after(6), &numbered(9)).is_empty());
    }

    #[test]
    fn a_quotation_of_blanks_matches_nothing() {
        let source = [ANSWER, NEXT].join("\n");
        assert_eq!(lookup(&source, "김도현 장관은 “〇〇〇〇”라고 말했다."), None);
    }
}

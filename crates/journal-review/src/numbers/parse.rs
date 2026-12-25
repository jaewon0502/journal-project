//! Reads the figures of a text: amounts with their units, dates, clock times and labels.

use super::dates::{self, Date, Part};
use super::units::{Unit, ends_number, ends_word, unit_at};
use journal_source::js::{Caps, after, before, is_invisible, is_space, trim_end};
use journal_source::re;
use std::ops::Range;

/// A number and what it counts. `value` and `step` are in the base unit, and `value` is
/// negative after a minus sign.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Amount {
    pub value: f64,
    pub unit: Unit,
    /// The size of the printed unit: 1000 for 톤 beside 1 for kg, and 1,000,000 under (백만원).
    pub size: f64,
    /// The size of the last digit shown: 1000 for 1만2천.
    pub step: f64,
    /// A scale, a decimal or a percentage is often a rounded value.
    pub rounded: bool,
    pub bound: Bound,
    pub sign: Sign,
    /// The words for the editor, without the sign.
    pub text: String,
}

impl Amount {
    /// A whole number without a unit.
    pub fn whole(number: u32) -> Self {
        Self {
            value: f64::from(number),
            unit: Unit::Bare,
            size: 1.0,
            step: 1.0,
            rounded: false,
            bound: Bound::Exact,
            sign: Sign::None,
            text: number.to_string(),
        }
    }
}

/// The sign that is printed before an amount.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sign {
    None,
    /// +, 영상
    Plus,
    /// -, △, 영하, 마이너스
    Minus,
    /// ▲ is a minus in official tables, and a bullet or a plus elsewhere.
    Triangle,
}

/// How a word beside an amount loosens it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bound {
    Exact,
    /// 약, 가량, 안팎
    About,
    /// 여, 이상, 넘는, 대
    AtLeast,
    /// 가까이, 육박, 미만
    AtMost,
}

/// A number that names something: 제12조, 3쪽, 2호선. Only labels of one kind can differ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Label {
    pub kind: String,
    pub number: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Reading {
    Amount(Amount),
    /// One part of a date. The date also holds the parts beside it.
    Date(Date, Part),
    /// Minutes of the day, and whether the half of the day is certain.
    Clock(u32, bool),
    /// 3-1, 3:1 or 3대1 of a game or a vote. The other side writes it the other way round.
    Score([u32; 2]),
    Label(Label),
}

/// One figure of a text with every way to read it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Figure {
    /// Byte offsets into the folded text.
    pub range: Range<usize>,
    pub readings: Vec<Reading>,
}

impl Figure {
    pub fn amounts(&self) -> impl Iterator<Item = &Amount> {
        self.readings.iter().filter_map(|reading| match reading {
            Reading::Amount(amount) => Some(amount),
            _ => None,
        })
    }
    pub fn date(&self) -> Option<(&Date, Part)> {
        self.readings.iter().find_map(|reading| match reading {
            Reading::Date(date, part) => Some((date, *part)),
            _ => None,
        })
    }
    pub fn bare(&self) -> bool {
        self.amounts().any(|amount| amount.unit == Unit::Bare)
    }
}

/// Writes full-width digits, dashes, dots and spaces in one way and leaves out invisible characters.
/// Every other character stays one character, so that offsets can be counted back.
pub(super) fn fold(text: &str) -> String {
    let one = |c: char| match c {
        '∼' | '〜' | '～' | '–' | '—' => '~',
        '−' | '‐' | '‑' => '-',
        '‧' | '・' | '･' | '∙' | 'ㆍ' => '·',
        '’' | '‘' => '\'',
        '│' => '|',
        '\n' | '\t' => c,
        '\r' | '\u{2028}' | '\u{2029}' => '\n',
        '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        _ if is_space(c) => ' ',
        _ => c,
    };
    text.chars().filter(|c| !is_invisible(*c)).map(one).collect()
}

/// The figures of a folded text in their order.
pub(super) fn read(text: &str) -> Vec<Figure> {
    // Beside ▼ for a fall, ▲ is a rise.
    let rising = text.contains(['▼', '▽']);
    let mut reader = Reader { text, rising, figures: vec![] };
    // A number ends with its line: the next row of a table can begin with 만 or 천.
    for line in lines(text) {
        let mut row = Reader { text: &text[line.clone()], rising, figures: vec![] };
        let mut at = 0;
        while let Some(c) = row.text[at..].chars().next() {
            at = row.step(at, c).unwrap_or(at + c.len_utf8());
        }
        reader.figures.extend(row.figures.into_iter().map(|figure| {
            let Range { start, end } = figure.range;
            Figure { range: line.start + start..line.start + end, ..figure }
        }));
    }
    reader.share_units();
    reader.shares_of_a_group();
    dates::inherit(text, &mut reader.figures);
    reader.figures
}

pub(super) fn lines(text: &str) -> impl Iterator<Item = Range<usize>> {
    text.split('\n').scan(0, |at, line| {
        let start = *at;
        *at += line.len() + 1;
        Some(start..start + line.len())
    })
}

/// The places of the figures that start inside a range of the text.
pub(super) fn within(figures: &[Figure], range: &Range<usize>) -> Range<usize> {
    let before = |at: usize| figures.partition_point(|figure| figure.range.start < at);
    before(range.start)..before(range.end)
}

/// A printed number without its unit.
pub(super) struct Number {
    value: f64,
    step: f64,
    /// The last scale word, such as 만 in 3만.
    pub scale: f64,
    end: usize,
}

struct Reader<'t> {
    text: &'t str,
    rising: bool,
    figures: Vec<Figure>,
}

impl Reader<'_> {
    /// Read what starts at `at` and return its end.
    fn step(&mut self, at: usize, c: char) -> Option<usize> {
        let earlier = before(self.text, at, 1);
        if c.is_ascii_alphabetic() {
            // G20, F-35, CO2 and addresses of pages, but not L=12.4km.
            let more = |c: char| c.is_ascii_alphanumeric() || "._/:@-?&=%#".contains(c);
            let word = &self.text[at..];
            let word = &word[..word.find(|c| !more(c)).unwrap_or(word.len())];
            let value = word.find('=').filter(|_| !word.contains('/'));
            return Some(at + value.unwrap_or(word.len()));
        }
        if c.is_ascii_digit() {
            return self.digits(at);
        }
        if c == '\'' {
            return dates::read(self.text, at, &mut self.figures);
        }
        (('가'..='힣').contains(&c) && !earlier.contains(|c| ('가'..='힣').contains(&c)))
            .then(|| self.words(at))?
    }

    fn digits(&mut self, at: usize) -> Option<usize> {
        let (rest, earlier) = (after(self.text, at, 40), before(self.text, at, 8));
        if let Some(end) = self.score(at, rest) {
            return Some(end);
        }
        if let Some(name) = name_with_number(rest, earlier) {
            return Some(at + name);
        }
        self.label(at, rest, earlier)
            .or_else(|| dates::read(self.text, at, &mut self.figures))
            .or_else(|| self.clock(at, rest, earlier))
            .or_else(|| self.fraction(at, rest))
            .or_else(|| self.amount(at))
    }

    fn push(&mut self, range: Range<usize>, reading: Reading) -> Option<usize> {
        let end = range.end;
        self.figures.push(Figure { range, readings: vec![reading] });
        Some(end)
    }

    /// 3-1로 이겼다, 3:1 승리, 5대4로 가결. 3대1로 can also be odds.
    fn score(&mut self, at: usize, rest: &str) -> Option<usize> {
        const END: &str = r"(?:이[겼기긴]|졌|지[고며]|진\s|비[겼긴]|꺾|눌[렀러]|제압|완파|격파|대파|물리[쳤치친]|잡[았고은]|앞[섰서선]|뒤[졌진지]|끝[났내난]|마[쳤무]|무너|탈락|우승|진출|가결|부결|합헌|위헌|기각|인용)";
        const RESULT: &str =
            r"[가-힣]{0,3}(?:의견|승리|승부|패배|무승부|[승패](?=[을를이가은는으로]|[,.\s]|$))";
        let found = re!(format!(
            r"^(\d{{1,3}})\s?(?:([-:])|대)\s?(\d{{1,3}})(?=\s?으?로\s(?:[가-힣]+\s){{0,3}}?{END}|\s?으?로\s{RESULT}|\s?{RESULT})"
        ))
        .exec(rest)?;
        let goals = [value(&found, 1)?, value(&found, 3)?];
        self.push(at..at + found.end(), Reading::Score(goals));
        if found.get(2).is_none()
            && goals[1] == 1
            && let Some(odds) = self.fraction(at, rest).and_then(|_| self.figures.pop())
        {
            self.figures.last_mut()?.readings.extend(odds.readings);
        }
        Some(at + found.end())
    }

    /// 제12조의2, 표 3, 4인 가구.
    fn label(&mut self, at: usize, rest: &str, earlier: &str) -> Option<usize> {
        let ordinal = re!(
            r"^(\d{1,5})\s?(조|항|호|회|차(?![관장선로])|대(?=\s?(?:국회|대통령|총선|대선))|[가-힣]{1,3})(?:의\s?(\d+))?"
        );
        let numbered = re!(r"(?<![가-힣])(표|그림|별표|별지|붙임|부록|각주)\s?$");
        let household = re!(r"^(\d{1,2})(인\s?(?:가구|가족))");
        let article = re!(r"^(\d{1,4})(조)(?:의\s?(\d+))?(?=\s?(?:제?\s?\d+항|에\s?(?:따|의|근거|서)))");
        let after_law = re!(r"(?:법|령|조례|규칙|헌법|규정)\s?$").test(earlier);
        let found = if re!(r"제\s?$").test(earlier) {
            ordinal.exec(rest)
        } else if let Some(name) =
            numbered.exec(earlier).filter(|_| unit_at(self.text, at + digits(rest)).is_none())
        {
            // 표 3-2 is one label.
            let number = re!(r"^\d+(?:-\d+)*").exec(rest)?;
            let label = Label { kind: name.get(1)?.to_owned(), number: number.all().to_owned() };
            return self.push(at..at + number.end(), Reading::Label(label));
        } else if after_law {
            re!(r"^(\d{1,4})(조)(?:의\s?(\d+))?").exec(rest)
        } else {
            household.exec(rest).or_else(|| article.exec(rest))
        }?;
        let number = match found.get(3) {
            Some(branch) => format!("{}의{branch}", found.get(1)?),
            None => found.get(1)?.to_owned(),
        };
        let label = Label { kind: label_kind(found.get(2)?), number };
        self.push(at..at + found.end(), Reading::Label(label))
    }

    /// 오후 3시 30분, 15:30.
    fn clock(&mut self, at: usize, rest: &str, earlier: &str) -> Option<usize> {
        let found =
            re!(r"^(\d{1,2})\s?시(?![간즌군도민대])(?:\s?(\d{1,2})\s?분|\s?(반)(?!(?![에부까이])[가-힣]))?")
                .exec(rest);
        let found = found.or_else(|| re!(r"^(\d{1,2}):(\d{2})(?![\d:])").exec(rest))?;
        let minute = if found.get(3).is_some() { 30 } else { value(&found, 2).unwrap_or(0) };
        self.clock_at(at..at + found.end(), value(&found, 1)?, minute, earlier)
    }
    fn clock_at(&mut self, range: Range<usize>, hour: u32, minute: u32, earlier: &str) -> Option<usize> {
        let late = re!(r"(?:오후|저녁|밤|낮)\s?$").test(earlier);
        let early = re!(r"(?:오전|새벽|아침)\s?$").test(earlier);
        let half = if late && hour < 12 { 12 } else { 0 };
        let reading = Reading::Clock((hour + half) * 60 + minute, late || early || hour > 12);
        (hour <= 24 && minute < 60).then(|| self.push(range, reading))?
    }

    /// 5분의 2, 1/3 and 12대 1.
    fn fraction(&mut self, at: usize, rest: &str) -> Option<usize> {
        if let Some(odds) = re!(r"^(\d+(?:\.\d+)?)\s?(?:대|:)\s?1(?![\d.,:])").exec(rest)
            && unit_at(self.text, at + odds.end()).is_none()
        {
            let times = odds.get(1)?.parse().ok()?;
            return self.ratio(at..at + odds.end(), Unit::Times, times, 0.1);
        }
        let part =
            re!(r"^(\d{1,3})\s?분의\s?(\d{1,3})").exec(rest).map(|c| (value(&c, 2), value(&c, 1), c.end()));
        let slash = || {
            re!(r"^(\d{1,2})/(\d{1,2})(?![\d/])").exec(rest).map(|c| (value(&c, 1), value(&c, 2), c.end()))
        };
        let (part, whole, end) = part.or_else(slash)?;
        let share = 100.0 * f64::from(part?) / f64::from(whole.filter(|n| *n > 0)?);
        self.ratio(at..at + end, Unit::Percent, share, share / 10.0)
    }
    fn ratio(&mut self, range: Range<usize>, unit: Unit, value: f64, step: f64) -> Option<usize> {
        let end = range.end;
        self.push_amount(
            range,
            Amount {
                value,
                unit,
                size: 1.0,
                step,
                rounded: true,
                bound: Bound::Exact,
                sign: Sign::None,
                text: String::new(),
            },
        );
        Some(end)
    }

    /// 1조 2천억 원, 804만 5천여 명, 61.2%.
    fn amount(&mut self, at: usize) -> Option<usize> {
        let Some(number) = number_at(self.text, at) else {
            // An identifier, such as an account or a section 2.1.3.
            let run = self.text[at..].find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',');
            return Some(run.map_or(self.text.len(), |n| at + n));
        };
        let end = number.end;
        let plain = number.scale == 1.0;
        if let Some(end) = self.counted(at, &number) {
            return Some(end);
        }
        let glued = after(self.text, end, 12);
        // 0.7p and +12p are points of an index. 35p can be a page.
        if plain && re!(r"^p(?![A-Za-z\d])").test(glued) {
            let sign = self.sign(before(self.text, at, 8), Unit::Point);
            if number.step < 1.0 || sign != Sign::None {
                return Some(self.add(at, end + 1, &number, Unit::Point, 1.0));
            }
        }
        if plain && glued.starts_with(|c: char| c.is_ascii_alphabetic()) {
            return Some(end);
        }
        if plain && !ends_number(glued) {
            // Words that no list knows, such as 12량 or 3위, name something or count it.
            let word = &glued[..glued.find(|c| !('가'..='힣').contains(&c)).unwrap_or(glued.len())];
            if self.text[at..end].contains(',') {
                return Some(self.add(at, end, &number, Unit::Thing, 1.0));
            }
            // 18²학급: the note number is no part of the label.
            let digits = self.text[at..end].trim_end_matches(|c: char| !c.is_ascii_digit());
            let label = Label { kind: label_kind(word), number: digits.to_owned() };
            return self.push(at..end + word.len().min(label.kind.len()), Reading::Label(label));
        }
        let year = plain && self.text[at..end].len() == 4 && (1900.0..=2100.0).contains(&number.value);
        self.add(at, end, &number, Unit::Bare, 1.0);
        if year {
            let reading = Reading::Date(Date::year(number.value as u32), Part::Year);
            self.figures.last_mut()?.readings.insert(0, reading);
        }
        Some(end)
    }

    /// Read a number with its unit, and join 1년 6개월.
    fn counted(&mut self, at: usize, number: &Number) -> Option<usize> {
        let over = after(self.text, number.end, 2).trim_start_matches(' ').starts_with('여');
        let from = if over {
            number.end + self.text[number.end..].find('여')? + '여'.len_utf8()
        } else {
            number.end
        };
        let plain = number.scale == 1.0 && !self.text[at..number.end].contains(',');
        if plain
            && re!(r"^호(?![가-힣])|^호[를가는에로]").test(after(self.text, from, 3))
            && number.value < 1000.0
        {
            return None;
        }
        let home = || re!(r"^\s?호(?![가-힣])|^\s?호[를가는의에]").exec(after(self.text, from, 4));
        let (unit, size, mut end) = unit_at(self.text, from).or_else(|| {
            home()
                .filter(|_| !plain || number.value >= 1000.0)
                .map(|c| (Unit::Household, 1.0, from + c.all().trim_end_matches(|c| c != '호').len()))
        })?;
        let rest = after(self.text, end, 8);
        // 주 52시간제 and 4년제 are names. 1인당 and 1㎡당 say how the other figure is counted.
        if re!(r"^제(?![가-힣])|^제[를가는로도와의]").test(rest)
            || number.value == 1.0 && re!(r"^\s?(?:당|평균)").test(rest)
        {
            return Some(end);
        }
        // 3대 과제, 20대 국회.
        if self.text[from..end].ends_with('대')
            && re!(r"^\s(?:과제|사업|분야|전략|목표|국회|총선|대선|대통령|그룹|은행)").test(rest)
        {
            return Some(end);
        }
        let (mut value, mut step) = (number.value * size, number.step * size);
        if matches!(unit, Unit::Months | Unit::Minutes)
            && let Some(more) = number_at(self.text, end + usize::from(rest.starts_with(' ')))
            && let Some((same, smaller, more_end)) = unit_at(self.text, more.end)
            && same == unit
            && smaller < size
        {
            (value, step, end) = (value + more.value * smaller, smaller, more_end);
        }
        // 징역 2년 6월
        if let Some(months) =
            re!(r"^\s?(\d{1,2})월(?!\s?\d)").exec(rest).filter(|_| size == 12.0 && value < 120.0)
        {
            (value, step, end) = (value + f64::from(self::value(&months, 1)?), 1.0, end + months.end());
        }
        let whole = Number { value: value / size, step: step / size, scale: number.scale, end: number.end };
        let decade = plain
            && self.text[from..end].ends_with('대')
            && number.value % 10.0 == 0.0
            && number.value <= 90.0;
        let end = self.add(at, end, &whole, unit, size);
        let figure = self.figures.last_mut()?;
        if over && let Some(Reading::Amount(amount)) = figure.readings.first_mut() {
            amount.bound = Bound::AtLeast;
        }
        if self.text[from..figure.range.end].ends_with('대') && !plain && unit == Unit::Thing {
            // 1억대 연봉 names a range, and 3만대 판매 counts cars.
            let range = figure.amounts().next()?.clone();
            figure.readings.push(Reading::Amount(Amount {
                unit: Unit::Bare,
                bound: Bound::AtLeast,
                ..range
            }));
        }
        if decade {
            figure.readings.push(Reading::Label(age_group(number.value)));
        }
        Some(end)
    }

    /// Add an amount with the words around it that loosen it.
    fn add(&mut self, at: usize, end: usize, number: &Number, unit: Unit, size: f64) -> usize {
        let (earlier, rest) = (before(self.text, at, 8), after(self.text, end, 12));
        let band = re!(r"^대(?![가-힣])|^대[를의에로가는다였이]").exec(rest).filter(|_| unit != Unit::Thing);
        let bound = if band.is_some()
            || re!(r"^여(?![가-힣])|^\s?(?:[이가을를]?\s?(?:훌쩍\s)?(?:넘(?!지)|웃도|웃돌|초과|돌파|상회)|이상)")
                .test(rest)
        {
            Bound::AtLeast
        } else if re!(
            r"^\s?(?:가까(?:이|운)|에\s?(?:육박|가까|못\s?미)|미만|이하|이내|[을를]\s?밑|[을를]?\s?넘지\s?[않못]|아래|밑|선\s?(?:아래|밑)|선[이을]\s?(?:무너|깨|내))"
        )
        .test(rest)
        {
            Bound::AtMost
        } else if re!(r"(?<![가-힣])(?:약|대략|거의|얼추)\s?$").test(earlier)
            || re!(r"^\s?(?:가량|안팎|정도|쯤|남짓|내외|수준)").test(rest)
        {
            Bound::About
        } else {
            Bound::Exact
        };
        let end = end + band.map_or(0, |_| '대'.len_utf8());
        let unit = match unit {
            Unit::Bare if earlier.ends_with('$') => Unit::Dollar,
            unit => unit,
        };
        let rounded = number.scale > 1.0
            || number.step < 1.0
            || matches!(unit, Unit::Percent | Unit::Point | Unit::Times);
        let sign = self.sign(earlier, unit);
        let minus = matches!(sign, Sign::Minus | Sign::Triangle);
        self.push_amount(
            at..end,
            Amount {
                value: if minus { -number.value * size } else { number.value * size },
                unit,
                size,
                step: number.step * size,
                rounded,
                bound,
                sign,
                text: String::new(),
            },
        );
        end
    }
    /// The sign at the end of the words before an amount. A hyphen after a letter or a digit
    /// joins, and at the start of a line it can be a bullet.
    fn sign(&self, earlier: &str, unit: Unit) -> Sign {
        if earlier.ends_with('▲') {
            return if self.rising { Sign::Plus } else { Sign::Triangle };
        }
        if earlier.ends_with('△') && self.rising || re!(r"(?:\+|영상\s?|플러스\s?)$").test(earlier) {
            return Sign::Plus;
        }
        let hyphen = re!(r"(?:^|[\s(\[:|,/=~→])-$").test(earlier) && !(earlier == "-" && unit.counts());
        if hyphen || re!(r"(?:[△▽▼]\s?|영하\s?|마이너스\s?)$").test(earlier) {
            Sign::Minus
        } else {
            Sign::None
        }
    }
    fn push_amount(&mut self, range: Range<usize>, mut amount: Amount) {
        amount.text = re!(r"(?<=[\d천백십만억조])[⁰¹²³⁴-⁹⁽⁾]+").remove_all(&self.text[range.clone()]);
        self.figures.push(Figure { range, readings: vec![Reading::Amount(amount)] });
    }

    /// Numbers in words: 세 곳, 스물다섯 명, 천 명, 절반, 사흘.
    fn words(&mut self, at: usize) -> Option<usize> {
        const ONES: &str = "한|두|세|네|다섯|여섯|일곱|여덟|아홉";
        const TENS: &str = "열|스물|서른|마흔|쉰|예순|일흔|여든|아흔";
        const DAYS: &str = "이틀|사흘|나흘|닷새|엿새|이레|여드레|아흐레|열흘";
        let rest = after(self.text, at, 16);
        // 두세 명, 세종 and the heading (단위: 백만원) give no figure.
        let heading = re!(r"단위\s?:?[^)\n]*$|\($").test(before(self.text, at, 12));
        if heading
            || re!(r"^(?:한두|두세|두서너|서너|네댓|너댓|대여섯|예닐곱|일고여덟|세종(?!류))").test(rest)
        {
            return None;
        }
        let place =
            |names: &str, word: &str| names.split('|').position(|name| name == word).map_or(0, |n| n + 1);
        if let Some(half) = re!(r"^(?:절반|반토막)").exec(rest) {
            return self.half(at..at + half.end());
        }
        if let Some(twice) = re!(r"^(?:갑절|곱절)").exec(rest) {
            return self.ratio(at..at + twice.end(), Unit::Times, 2.0, 1.0);
        }
        if let Some(days) = re!(format!("^(?:{DAYS})")).exec(rest) {
            let days = Number {
                value: (place(DAYS, days.all()) + 1) as f64,
                step: 1.0,
                scale: 1.0,
                end: at + days.end(),
            };
            return Some(self.add(at, days.end, &days, Unit::Minutes, 1440.0));
        }
        if let Some(scale) =
            re!(r"^(?:천만|백만|십만|천억|백억|십억|천|백|만)(?=\s?(?:명|원|개|건|곳|대|가구|달러|톤))")
                .exec(rest)
        {
            let size = scale.all().chars().map(scale_of).product();
            let number = Number { value: size, step: size, scale: size, end: at + scale.end() };
            return self.counted(at, &number);
        }
        if let Some(number) = scale_first(self.text, at) {
            return self.counted(at, &number);
        }
        // 석 달 and 넉 장 are three and four.
        if let Some(few) = re!(r"^(?:(석)|넉)(?=\s?(?:달|장))").exec(rest) {
            let value = if few.get(1).is_some() { 3.0 } else { 4.0 };
            return self.counted(at, &Number { value, step: 1.0, scale: 1.0, end: at + few.end() });
        }
        let native = re!(format!("^(?:(스무)|({TENS})?({ONES})?)(?=\\s?[가-힣])"))
            .exec(rest)
            .filter(|c| c.end() > 0)?;
        let part = |i, names| native.get(i).map_or(0, |word| place(names, word));
        let count = if native.get(1).is_some() { 20 } else { part(2, TENS) * 10 + part(3, ONES) };
        let number = Number { value: count as f64, step: 1.0, scale: 1.0, end: at + native.end() };
        let tail = after(self.text, number.end, 6);
        let hour = re!(r"^\s?시(?:\s?(반)(?!(?![에부까이])[가-힣])|(?![가-힣])|(?=[에부까]))").exec(tail);
        if let Some(hour) = hour.filter(|_| count <= 12) {
            let minute = if hour.get(1).is_some() { 30 } else { 0 };
            return self.clock_at(
                at..number.end + hour.end(),
                count as u32,
                minute,
                before(self.text, at, 4),
            );
        }
        if let Some(people) = re!(r"^\s?분(?=[이은의을과께]|\s|$)").exec(tail) {
            return Some(self.add(at, number.end + people.end(), &number, Unit::Person, 1.0));
        }
        let (.., end) = unit_at(self.text, number.end)?;
        // 세 번째 is an order, and 두 개골 is no count.
        let whole = ends_word(after(self.text, end, 4)) && !re!(r"^\s?째").test(after(self.text, end, 2));
        whole.then(|| self.counted(at, &number))?
    }
    fn half(&mut self, range: Range<usize>) -> Option<usize> {
        let number = Number { value: 50.0, step: 5.0, scale: 1.0, end: range.end };
        Some(self.add(range.start, range.end, &number, Unit::Percent, 1.0))
    }

    /// A list or a range prints its unit once: 3~5만 명, 3·4월, 1·2심.
    fn share_units(&mut self) {
        for i in (1..self.figures.len()).rev() {
            let (left, right) = self.figures.split_at_mut(i);
            let (left, right) = (&mut left[i - 1], &right[0]);
            let gap = &self.text[left.range.end..right.range.start];
            let joined = re!(r"^\s?(?:[~\-·,/]|에서|부터|내지|와|과)\s?$").test(gap);
            let [Reading::Amount(bare)] = &left.readings[..] else { continue };
            if !joined || bare.unit != Unit::Bare {
                continue;
            }
            // 9월 57, 10월 61 and 신청 57, 3월 5일 are no lists of months.
            let whole = bare.value.fract() == 0.0 && !bare.rounded && !bare.text.contains(',');
            let listed = whole
                && !gap.contains('/')
                && (re!(r"[~\-·]").test(gap) || !has_own_name(&self.text[..left.range.start]));
            let shared = match &right.readings[0] {
                Reading::Amount(amount) if amount.unit != Unit::Bare || amount.rounded => {
                    let scale = number_at(self.text, right.range.start).map_or(1.0, |number| number.scale);
                    let range = re!(r"[~\-]").test(gap) && !bare.rounded;
                    let scaled = range && bare.value * scale * amount.size <= amount.value;
                    let size = if scaled { amount.size * scale } else { amount.size };
                    let text = format!(
                        "{}{}",
                        bare.text,
                        amount.text.trim_start_matches(|c: char| c.is_ascii_digit() || ".,".contains(c))
                    );
                    let (value, step) = (bare.value * size, bare.step * size);
                    // -9~2℃ begins below zero.
                    let (sign, bound) = (bare.sign, Bound::Exact);
                    Reading::Amount(Amount { value, step, text, bound, sign, ..amount.clone() })
                }
                Reading::Date(_, part)
                    if listed && *part != Part::Year && part.is_possible(bare.value as u32) =>
                {
                    Reading::Date(Date::default().with(*part, bare.value as u32), *part)
                }
                Reading::Clock(_, certain) if listed && bare.value <= 24.0 => {
                    Reading::Clock(bare.value as u32 * 60, *certain)
                }
                // 1·2심, but not the amount in: 32,000 / 2단계.
                Reading::Label(label) if label.number.parse().is_ok_and(|n: f64| bare.value < n) => {
                    Reading::Label(Label { number: bare.text.clone(), ..label.clone() })
                }
                _ => continue,
            };
            left.readings = vec![shared];
            // 20~29세 is 20대.
            let ages = [&*left, right].map(|figure| figure.amounts().find(|amount| amount.unit == Unit::Age));
            if let [Some(from), Some(to)] = ages
                && to.value == from.value + 9.0
            {
                let group = Reading::Label(age_group(from.value));
                self.figures[i - 1].readings.push(group.clone());
                self.figures[i].readings.push(group);
            }
        }
    }

    /// 열 명 중 네 명 can be a share of 40%.
    fn shares_of_a_group(&mut self) {
        for i in 1..self.figures.len() {
            let gap = &self.text[self.figures[i - 1].range.end..self.figures[i].range.start];
            let (Some(whole), Some(part)) =
                (self.figures[i - 1].amounts().next(), self.figures[i].amounts().next())
            else {
                continue;
            };
            let group = whole.value == 100.0 || (2.0..=10.0).contains(&whole.value);
            if !group
                || part.value >= whole.value
                || !whole.unit.counts()
                || whole.unit != part.unit
                || !re!(r"^\s?(?:중|가운데)\s?(?:에?서?\s?)?(?:약\s?)?$").test(gap)
            {
                continue;
            }
            let (value, step) = (100.0 * part.value / whole.value, 100.0 / whole.value);
            let text = self.text[self.figures[i - 1].range.start..self.figures[i].range.end].to_owned();
            let share = Reading::Amount(Amount {
                value,
                step,
                size: 1.0,
                unit: Unit::Percent,
                rounded: true,
                sign: Sign::None,
                bound: Bound::Exact,
                text,
            });
            self.figures[i - 1].readings.push(share.clone());
            self.figures[i].readings.push(share);
        }
    }
}

/// Whether a number has a name or a date directly before it. 오는 3, 4월 and 2026년 3, 4월 are
/// lists of months.
fn has_own_name(earlier: &str) -> bool {
    let free = re!(
        r"(?:^|[(\[,·~/:|]|\d{4}년|(?<![가-힣])(?:오는|지난|매년|매월|올해|내년|지난해|작년|해마다))\s?$"
    );
    !free.test(before(earlier, earlier.len(), 12)) && !trim_end(earlier).is_empty()
}

fn age_group(value: f64) -> Label {
    Label { kind: "연령대".into(), number: value.to_string() }
}

/// The word of a label without particles. 페이지 and 쪽 are the same.
fn label_kind(word: &str) -> String {
    if word.starts_with("차로") {
        return "차로".into();
    }
    let kind = re!(r"(?:[은는이가을를에로와과도만다]|에서|으로|까지|부터|보다|이다|였다|이었다|이며|이고)$")
        .remove_first(word);
    let kind = if kind.is_empty() { word.to_owned() } else { kind };
    if kind == "페이지" { "쪽".into() } else { kind.replace(' ', "") }
}

/// The length of a name, a telephone number or a list mark that holds a number and is no figure.
fn name_with_number(rest: &str, earlier: &str) -> Option<usize> {
    let telephone = re!(r"^(?:0\d{1,2}[-)]\d{3,4}-\d{4}|1[5-9]\d\d-\d{4})(?!\d)");
    let document = re!(
        r"^\d+(?:-\d+)+호|^(?:19|20)\d\d(?:고[단합]|노|도|두|누|가[단합]|나|다|구[단합]|헌[가나라마바])\d+"
    );
    // 5·18 민주화운동 is a name, and 3·4월 is a list.
    let event = re!(
        r"^3[-.]1절(?![가-힣])|^\d{1,2}·\d{1,2}(?![\d·~,.])(?=\s|$|[^가-힣]|절(?![가-힣])|운동|혁명|항쟁|전쟁|민주|사건|사태|참사|선언|만세|정신)|^\d{1,2}\.\d{1,2}\s?(?:비상계엄|계엄|혁명|항쟁|민주화|사태|참사|지방선거|총선|대선)"
    );
    // 2020=100 is the base of an index.
    let base = re!(r"^\d{4}(?:\.\d{1,2})?\s?=\s?100(?![\d,.%])");
    let generation = re!(r"^(?:1020|2030|3040|4050|5060|6070)\s?(?:세대|여성|남성|청년)");
    // 3-2로 옮겼다. A score has been read before.
    let place = re!(r"^\d{1,3}[-:]\d{1,3}(?=\s?(?:로|으로|승|패|무승부|완승|역전))");
    let list_mark = re!(r"^\d{1,2}[.)](?!\s?\d)(?=\s|[가-힣])");
    let starts_line = earlier.rsplit('\n').next().is_some_and(|line| line.trim().is_empty())
        && (earlier.contains('\n') || earlier.chars().count() < 8);
    let name = telephone.exec(rest).or_else(|| document.exec(rest)).or_else(|| generation.exec(rest));
    let name = name.or_else(|| place.exec(rest)).or_else(|| base.exec(rest));
    let name = name.or_else(|| event.exec(rest).filter(|name| unit_at(rest, name.end()).is_none()));
    name.or_else(|| list_mark.exec(rest).filter(|_| starts_line)).map(|name| name.end())
}

fn value(found: &Caps, group: usize) -> Option<u32> {
    found.get(group)?.parse().ok()
}

fn digits(text: &str) -> usize {
    text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len())
}

fn scale_of(c: char) -> f64 {
    match c {
        '십' => 1e1,
        '백' => 1e2,
        '천' => 1e3,
        '만' => 1e4,
        '억' => 1e8,
        '조' => 1e12,
        _ => 1.0,
    }
}

/// Read 1조 2천억, 3천500, 12,000억 or 61.2. `None` for a run that is no number.
pub(super) fn number_at(text: &str, at: usize) -> Option<Number> {
    let (mut total, mut group, mut end, mut step, mut scale) = (0.0, 0.0, at, 1.0, 1.0);
    let (mut below_big, mut below_small) = (f64::INFINITY, f64::INFINITY);
    let mut next = at;
    while let Some((value, decimals, digits_end)) = printed(text, next) {
        let first = next == at;
        let words = scale_words(text, digits_end);
        // The parts of a number become smaller: 3억 2억 are two numbers.
        let small: f64 = words.0.chars().map(scale_of).filter(|s| *s < 1e4).product();
        let big: f64 = words.0.chars().map(scale_of).filter(|s| *s >= 1e4).product();
        let part = value * small;
        let fits = part < below_small.min(below_big) && (big == 1.0 || big < below_big);
        let date =
            words.0.is_empty() && re!(r"^\s?(?:년|월|일|시|쪽|조|항|호)").test(after(text, digits_end, 2));
        if !first && (!fits || date) {
            break;
        }
        group += part;
        (end, step) = (words.1, decimals * small * big);
        scale = small * big;
        if big > 1.0 {
            total += group * big;
            (group, below_big, below_small) = (0.0, big, f64::INFINITY);
        } else {
            below_small = small;
        }
        if words.0.is_empty() {
            break;
        }
        next = end + usize::from(text[end..].starts_with(' '));
    }
    (end > at).then_some(Number { value: total + group, step, scale, end })
}

/// 만 2천 명, 천2백 명 and 백50명 leave out the 1 before the first scale word. 만 19세 and 만 3년 do
/// not: this 만 counts full years.
fn scale_first(text: &str, at: usize) -> Option<Number> {
    let rest = after(text, at, 40);
    let word = re!(r"^(?:천만|백만|십만|천억|백억|십억|[천백만억])\s?(?=\d)").exec(rest)?;
    let number = number_at(&format!("1{rest}"), 0)?;
    let end = number.end - 1;
    let full_years = word.all().starts_with('만')
        && !unit_at(rest, end).is_some_and(|(unit, ..)| unit == Unit::Won)
        && !re!(r"^만\s?\d+[천백십]").test(rest);
    (end > word.end() && !full_years).then_some(Number { end: at + end, ..number })
}

/// The scale words after a number and their end. 5조각 and 3 천안시 have none.
fn scale_words(text: &str, at: usize) -> (&str, usize) {
    let rest = after(text, at, 12);
    let words = re!(r"^\s?([천백십]?[만억조]|[천백십])").exec(rest);
    let Some(words) = words.filter(|words| {
        let tail = words.rest();
        let sure = words.all().ends_with(['만', '억']) && !words.all().starts_with(' ');
        sure || ends_word(tail) || unit_at(tail, 0).is_some() || re!(r"^\s?\d|^호").test(tail)
    }) else {
        return ("", at);
    };
    let end = at + words.end();
    let note = re!(r"^[⁰¹²³⁴-⁹⁽⁾]{1,4}(?=\s?[가-힣\d])").exec(after(text, end, 6));
    (words.get(1).unwrap_or_default(), end + note.map_or(0, |note| note.end()))
}

/// The digits at `at`: their value, the size of the last one and their end.
fn printed(text: &str, at: usize) -> Option<(f64, f64, usize)> {
    let run = after(text, at, 32);
    let found = re!(r"^(?:\d{1,3}(?:,\d{3})+(?!\d)|\d+)(\.\d+)?").exec(run)?;
    let decimals = found.get(1).map_or(0, |part| part.len() - 1);
    // Section numbers and long identifiers are no amounts.
    if found.end() > 20 || re!(r"^\.\d").test(found.rest()) {
        return None;
    }
    let value = found.all().replace(',', "").parse().ok()?;
    let end = at + found.end();
    Some((value, journal_source::js::decimal_step(decimals), end + note(text, end)))
}

/// The length of the raised number of a note between a figure and its unit: 71⁴억 원, 320¹⁾명. 10⁶ is a
/// power, except before a scale with its unit, 10³만 명.
fn note(text: &str, at: usize) -> usize {
    let note = re!(r"^(?:(?:⁽?[⁰¹²³⁴-⁹]{1,2}⁾)+|([¹²³⁴-⁹][⁰¹²³⁴-⁹]?))(?=\s?[가-힣%％])(?!\s?[년월일시분])");
    let Some(note) = note.exec(after(text, at, 12)) else { return 0 };
    let scaled = re!(r"^\s?[천백십]?[만억조]\s?(?:여\s?)?(?:원|명|개|건|곳|대|가구|달러|톤)");
    let power = re!(r"[×*·xX]\s?10$").test(before(text, at, 4))
        || re!(r"(?<![\d.,])10$").test(before(text, at, 3)) && !scaled.test(note.rest());
    if note.get(1).is_some() && power { 0 } else { note.end() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn amounts(text: &str) -> Vec<(String, f64, Unit)> {
        let figures = read(&fold(text));
        figures.iter().flat_map(|f| f.amounts().take(1)).map(|a| (a.text.clone(), a.value, a.unit)).collect()
    }
    fn one(text: &str) -> (String, f64, Unit) {
        let found = amounts(text);
        assert_eq!(found.len(), 1, "{text}: {found:?}");
        found[0].clone()
    }

    #[test]
    fn scales_join_while_they_become_smaller() {
        for (text, value) in [
            ("1조 2천억 원", 1.2e12),
            ("1천200억 원", 1.2e11),
            ("3천500만 원", 3.5e7),
            ("804만 5천 원", 8_045_000.0),
            ("2만5천300원", 25_300.0),
            ("12,000억 원", 1.2e12),
            ("3,400백만 원", 3.4e9),
            ("2,000천원", 2e6),
            ("1.5억 원", 1.5e8),
            ("천만 원", 1e7),
        ] {
            assert_eq!(one(text), (text.to_owned(), value, Unit::Won));
        }
        let two = amounts("예산 3억 2억");
        assert_eq!(two.iter().map(|a| a.1).collect::<Vec<_>>(), [3e8, 2e8]);
        assert_eq!(amounts("예산 3억 2026년").len(), 1);
    }

    #[test]
    fn numbers_in_words_need_a_counter() {
        assert_eq!(one("스물다섯 명"), ("스물다섯 명".into(), 25.0, Unit::Person));
        assert_eq!(one("세 곳이"), ("세 곳".into(), 3.0, Unit::Thing));
        assert_eq!(one("사흘"), ("사흘".into(), 4320.0, Unit::Minutes));
        for text in
            ["세 부담", "네 번째", "두세 명", "수천만 원", "세계 대회", "열린 회의", "만 나이", "한국 사람"]
        {
            assert_eq!(amounts(text), [], "{text}");
        }
    }

    #[test]
    fn names_hold_no_amount() {
        for text in [
            "5·18 민주화운동",
            "G20 회의",
            "031-123-4567",
            "2.1.3 항목",
            "주 52시간제",
            "제12조",
            "3위",
            "1인당",
            "12.3 비상계엄",
            "2030세대",
            "3대 과제",
            "1. 대상",
        ] {
            assert_eq!(amounts(text), [], "{text}");
        }
    }

    #[test]
    fn a_range_shares_the_unit_and_the_scale_of_its_end() {
        let values = |text| amounts(text).into_iter().map(|a| (a.1, a.2)).collect::<Vec<_>>();
        assert_eq!(values("3∼5만 명"), [(3e4, Unit::Person), (5e4, Unit::Person)]);
        assert_eq!(values("500~1천 명"), [(500.0, Unit::Person), (1000.0, Unit::Person)]);
        assert_eq!(values("30에서 35%로"), [(30.0, Unit::Percent), (35.0, Unit::Percent)]);
        assert_eq!(values("1.5~2.5배"), [(1.5, Unit::Times), (2.5, Unit::Times)]);
    }
}

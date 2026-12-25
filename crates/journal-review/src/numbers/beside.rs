//! Reads two things that the words beside an amount say: what a change is measured against
//! (전년 동월 대비, 한 달 전보다), and whether money was made or lost (흑자, 순매도).

use super::cues::{Cue, cue_after};
use super::parse::{Amount, Figure, Sign, lines, within};
use super::source::{Place, counts};
use super::terms::is_time;
use super::units::Unit;
use journal_source::js::{Caps, after, before};
use journal_source::re;
use std::borrow::Cow;
use std::cell::OnceCell;
use std::ops::Range;

/// The time that a change is measured against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Base {
    /// 전년, 작년 같은 달, 1년 전, 전년 동기.
    Year,
    /// 전분기, 직전 분기.
    Quarter,
    /// 전월, 한 달 전.
    Month,
    /// 전주, 한 주 전.
    Week,
    /// 전일, 전 거래일, 어제.
    Day,
}

/// One of two opposite results.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Side {
    /// `None` when only a minus sign tells it.
    kind: Option<Kind>,
    /// 흑자, 순매수 and 순유입.
    gain: bool,
    /// Whether it is a word of accounts. 이익 and 손실 alone can be those of two people.
    exact: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// 흑자·이익, 적자·손실
    Result,
    /// 순매수, 순매도
    Trade,
    /// 순유입, 순유출
    Flow,
}

impl Side {
    /// 흑자 in the sentence beside 적자 or a minus sign in the excerpt.
    pub fn is_opposite(self, printed: Self) -> bool {
        self.kind.is_some()
            && self.gain != printed.gain
            && (self.exact || printed.exact)
            && (printed.kind.is_none() || self.kind == printed.kind)
    }
}

/// The words for a time. 전년 말 and 작년 10월 are other times than 전년.
const TIMES: &str = r"(?<![가-힣\d])(?:((?:전년|작년|지난해|(?:1|일|한)\s?년\s?전|한\s?해\s?전)도?(?:\s?(?:같은\s?(?:달|기간|분기|시기)|동월|동기|동분기))?)|((?:전|직전|지난)\s?분기|전기(?=\s?(?:대비|비)))|(전월|전달|지난달|직전\s?달|(?:한\s?달|1\s?개월)\s?전)|(전주|지난주|(?:한\s?주|1\s?주일?|일주일)\s?전)|(?:전일|전날|어제|전\s?거래일|하루\s?전))";
const AGAINST: &str = r"(?:\([^()]{1,20}\))?\s?(?:대비|보다|비(?![가-힣])|에\s?(?:비해|비하면|견줘)|[과와]\s?(?:비교|견[줘주])[가-힣]*)";

/// Mark every amount with what the words beside it say.
pub(super) fn mark(text: &str, figures: &[Figure], places: &mut [Place]) {
    for line in lines(text) {
        let mut last: Option<(usize, Base)> = None;
        // Once a line has named two bases, nobody can tell which one a rate without its own has.
        let mut several = false;
        let row_loss = OnceCell::new();
        let row_tells_of_a_loss = || {
            let row = || &text[line.clone()];
            *row_loss.get_or_init(|| tells_of_a_loss(row()) || re!(TURNED).test(row()))
        };
        for i in within(figures, &line).filter(|i| counts(&figures[*i])) {
            let Some(amount) = figures[i].amounts().next() else { continue };
            let (start, end) = (figures[i].range.start, figures[i].range.end);
            let earlier = before(&text[line.start..start], start - line.start, 60);
            let tail = after(&text[..line.end], end, 60);
            let table = places[i].table.is_some();
            let own = if table { named_base(&places[i].names) } else { base(earlier, tail) };
            // 전년 대비 -90억원 is a change and no loss.
            if own.is_none() {
                let can_be_a_loss = || {
                    if table {
                        return row_tells_of_a_loss();
                    }
                    tells_of_a_loss(until_next_result(tail)) || turned(text, &line, start..end)
                };
                places[i].side = side(earlier, tail, &can_be_a_loss, amount, &places[i]);
            }
            let shared = || {
                // 전년 동월 대비 식료품은 3.1%, 의류는 1.2% 올랐다
                let (known, base) = last.filter(|_| !table && !several)?;
                let gap = &text[figures[known].range.end..start];
                let unit = |i: usize| figures[i].amounts().next().map(|amount| amount.unit);
                let near = gap.len() < earlier.len() && unit(known) == unit(i);
                // 근원물가 2.0% 상승(전년동월대비) names its own behind it.
                let behind = re!(format!(r"^[^\d()]{{0,12}}\([^\d()]*{TIMES}")).test(tail);
                (near && !behind && !names_a_time(gap)).then_some(base)
            };
            let base = own.or_else(shared);
            if let Some(base) = base {
                several |= last.is_some_and(|(_, other)| other != base);
                last = Some((i, base));
            }
            places[i].base = base;
        }
    }
}

/// Whether the words between two rates begin another sentence or can name another base.
fn names_a_time(gap: &str) -> bool {
    re!(r"[다요][.!?]\s|[;。]|전[년월달기분주일날]|작년|지난|어제|대비|보다|비해|비교|\s전").test(gap)
}

/// 전년 동월 대비 2.7%, 1년 전보다 수출이 2.7% 늘었다. 1년 전보다 많은 312명 and 312명으로 늘었다 are no
/// changes. In 전월보다 오름폭을 키우며 2.7% 올랐다 the pace is compared, and the rate can be one of a year.
fn base(earlier: &str, tail: &str) -> Option<Base> {
    // Most amounts have none. A long text holds many thousands of them.
    if !earlier.contains(['전', '작', '지', '어']) {
        return None;
    }
    let found = re!(format!("{TIMES}{AGAINST}(?:서|는|도)?")).match_all(earlier).pop()?;
    let between = found.rest();
    let beside =
        re!(r"^[\s(:]*(?:(?:약|평균|각각|무려|소폭|크게)\s)?(?:(?:마이너스|플러스)\s?|[-+△▽▼▲]\s?)?$");
    // Between the two can stand one word with 이 or 가, which is what has changed. Words with 은 and 는 can
    // describe the rate: 전월보다 작은 2.7% 상승.
    let apart = || {
        re!(r"^\s[가-힣A-Za-z·]+[이가]\s$").test(between)
            && !re!(r"많|적|높|낮|늘|줄|오[른르]|내[린려]|증가|감소|상승|하락").test(between)
            && cue_after(tail) != Cue::None
    };
    let level = re!(r"^\s?(?:으?로(?![가-힣])|에서)").test(tail);
    (!level && (beside.test(between) || apart())).then(|| which(&found))
}

/// The words of a gap with 지난해 같은 달 and 전년 동월 in one form. The time that something is compared with
/// is left out unless `compared` is set: in 지난해 같은 달보다 많은 312명 the 312명 are of this year.
pub(super) fn one_time(words: &str, compared: bool) -> Cow<'_, str> {
    if !["같은", "동월", "동기", "동분기", "보다", "비해", "비하", "비교", "견"]
        .iter()
        .any(|word| words.contains(word))
    {
        return words.into();
    }
    let past =
        re!(format!(r"{TIMES}\s?(?:보다|에\s?(?:비해|비하면|견줘)|[과와]\s?(?:비교|견[줘주])[가-힣]*)"));
    let same = re!(r"(?:전년|작년|지난해)도?\s?(?:같은\s?(?:달|기간|분기|시기)|동월|동기|동분기)");
    let words = if compared { words.to_owned() } else { past.remove_all(words) };
    same.replace_all(&words, |_| "전년동기".into()).into()
}

/// 전보다, 전과 비교하면 after 1년 or 한 달.
pub(super) fn begins_with_a_past(tail: &str) -> bool {
    re!(format!(r"^\s?전{AGAINST}")).test(tail)
}

/// The base in the row or the column of a table: 전년동월비, 전월 대비 증감률.
fn named_base(names: &[String]) -> Option<Base> {
    if !names.iter().any(|name| name.contains('비')) {
        return None;
    }
    let names = names.join(" ");
    let found = re!(format!(r"{TIMES}\s?(?:대비|비(?![가-힣]))")).match_all(&names);
    let first = which(found.first()?);
    found.iter().all(|other| which(other) == first).then_some(first)
}

fn which(found: &Caps) -> Base {
    let bases = [Base::Year, Base::Quarter, Base::Month, Base::Week];
    let named = bases.into_iter().zip(1..).find(|(_, group)| found.get(*group).is_some());
    named.map_or(Base::Day, |(base, _)| base)
}

const RESULTS: [&str; 9] = ["흑자", "이익", "순익", "적자", "손실", "순매수", "순매도", "순유입", "순유출"];
/// 당기순손실, 무역흑자, 순매도 or 손실 alone. 부당이익 is no result.
const RESULT: &str = r"(?:[가-힣]{0,5}?(흑자|적자|순익|(?:영업|순)(?:이익|손실)|순매수|순매도|순유입|순유출)|(?<![가-힣])(이익|손실))";

fn named_side(found: &Caps) -> Option<Side> {
    let word = found.get(1).or_else(|| found.get(2))?;
    let kind = match word {
        "순매수" | "순매도" => Kind::Trade,
        "순유입" | "순유출" => Kind::Flow,
        _ => Kind::Result,
    };
    let gain = !(word.ends_with("손실") || matches!(word, "적자" | "순매도" | "순유출"));
    Some(Side { kind: Some(kind), gain, exact: found.get(1).is_some() })
}

/// 410억 원 적자, 영업이익은 410억 원, 영업이익 △410억 원. A change of a result (적자가 410억 원 줄었다, 흑자는
/// 410억 원 적은 25억 원) has no side, and neither has a number that a table prints in brackets, which can be a
/// minus. `can_be_a_loss` reads more of the text for the amount of a profit.
fn side(
    earlier: &str,
    tail: &str,
    can_be_a_loss: &dyn Fn() -> bool,
    amount: &Amount,
    place: &Place,
) -> Option<Side> {
    if matches!(amount.unit, Unit::Percent | Unit::Point | Unit::Times) || amount.sign == Sign::Triangle {
        return None;
    }
    let says = |text: &str| RESULTS.iter().any(|word| text.contains(word));
    let named = place.table.is_some() && place.names.iter().any(|name| says(name));
    let minus = amount.sign == Sign::Minus;
    let difference = matches!(cue_after(tail), Cue::Change(_) | Cue::Compare(Some(_)));
    if !(minus || named || says(earlier) || says(tail)) || difference {
        return None;
    }
    // In 310억원 당기순손실 20억원 the word belongs to the next amount.
    const LEAD: &str = r"^(?:어치)?(?: ?(?:규모|상당|가량|정도|안팎|이상))?";
    const END: &str = r"(?![은는이가도]?\s?(?:약\s|총\s)?[(]?[-+△▽▼▲]?\s?\d| ?(?:보상|보전|충당|공유|잉여))(?=[은는이가을를의로으인였다했하한할됐되된될]|[^가-힣]|$)";
    let joined = re!(format!("{LEAD}(?:의|[을를이가](?= )) ?{RESULT}{END}")).exec(tail);
    let joined = joined.as_ref().and_then(named_side);
    let behind = re!(format!("{LEAD} ?{RESULT}{END}")).exec(tail);
    let behind = behind.as_ref().and_then(named_side);
    let ahead = if place.table.is_some() {
        let names = place.names.join(" ");
        let bracketed = earlier.trim_end().ends_with('(') && tail.starts_with(')');
        if joined.is_none() && behind.is_none() && (bracketed || re!(r"증감|증가|감소|변동").test(&names))
        {
            return None;
        }
        // 당기순이익(손실) can be either.
        let found = re!(format!(r"{RESULT}(?![가-힣])")).match_all(&names);
        let first = found.first().and_then(named_side);
        first.filter(|first| {
            found
                .iter()
                .filter_map(named_side)
                .all(|other| (other.kind, other.gain) == (first.kind, first.gain))
        })
    } else {
        let before = re!(format!(
            r"{RESULT}(?:액|금액|규모|폭)?(?:[은는이가도을를]|\s?:)?\s?(?:(?:올해|지난해|작년|전년|연간|약|모두|총|각각|무려|\d{{4}}년|\d분기|[상하]반기|\d{{1,2}}월)\s){{0,3}}[(]?(?:마이너스\s?|[-+△▽▼▲]\s?)?$"
        ));
        before.exec(earlier).as_ref().and_then(named_side)
    };
    let word = match (joined, behind, ahead) {
        (Some(word), ..) => Some(word),
        // 영업이익 312억원(적자전환) can be a loss.
        (_, None, Some(ahead)) if ahead.gain && ahead.kind == Some(Kind::Result) && !minus => {
            (!can_be_a_loss()).then_some(ahead)
        }
        // 영업이익 410억 원 적자 is a loss, and 순매수 3,210억원 순매도 상위 종목 can be either.
        (_, Some(behind), Some(ahead)) if behind.gain != ahead.gain || behind.kind != ahead.kind => {
            let is_loss = ahead.gain && ahead.kind == Some(Kind::Result) && re!("^[^가-힣]*적자").test(tail);
            if !is_loss {
                return None;
            }
            Some(behind)
        }
        (_, behind, ahead) => behind.or(ahead),
    };
    // 영업이익 △410억 원 is a loss, and so is 영업손실 △410억 원.
    if minus { Some(Side { kind: word.and_then(|side| side.kind), gain: false, exact: true }) } else { word }
}

/// The amount that 당기순손실 45억원 or 영업이익 | 312 names.
const NAMED: &str = r"(?:액|금액|규모|폭)?[은는이가도]?[\s:|(]*(?:약\s|총\s)?[-+△▽▼▲]?\s?\d[\d,.]*\s?(?:[조억만천백원달|)]|$)";

/// Whether 적자 or 손실 stands in a text without an amount of its own, 적자 확대. 88억원 적자에서 흑자전환, 적자
/// 탈출 and 적자 마감 tell of a loss that is over.
fn tells_of_a_loss(text: &str) -> bool {
    const AMOUNT: &str = r"\d\s?[조억만천백]{0,2}\s?(?:원|달러|유로|엔|위안)?의?\s?";
    const OVER: &str = r"에서|[^\d.,;()|\n]{0,12}(?:탈출|벗어|마감|흑자)";
    (text.contains("적자") || text.contains("손실"))
        && re!(format!("(?<!{AMOUNT})(?:적자|손실)(?!{NAMED}|{OVER})")).test(text)
}

/// The set phrases for a result that is a loss, with 적전 and 적지 of accounts. 적지 않은 is another word.
const TURNED: &str =
    r"적자\s?(?:전환|지속)|적자로\s?(?:돌아|전환)|(?<![가-힣])(?:적전|적지)(?![가-힣]|\s?않)";

/// Whether a set phrase stands on the line of an amount or on the one before or after it. The words beyond
/// another result with its own amount tell of that one, but 영업이익 312억원, 순이익 45억원으로 적자전환 can tell of
/// both.
fn turned(text: &str, line: &Range<usize>, amount: Range<usize>) -> bool {
    let above =
        text[..line.start].strip_suffix('\n').map_or(0, |text| text.rfind('\n').map_or(0, |at| at + 1));
    let below = &text[(line.end + 1).min(text.len())..];
    let below = text.len() - below.len() + below.find('\n').unwrap_or(below.len());
    let earlier = before(&text[above..amount.start], amount.start - above, LONG);
    let tail = after(&text[..below], amount.end, LONG);
    if [after_last_result(earlier), until_next_result(tail)].iter().any(|text| re!(TURNED).test(text)) {
        return true;
    }
    let sentence = re!(r"\n|[다요][.!?]\s|[;。]").exec(tail).map_or(tail, |end| &tail[..end.start()]);
    re!(TURNED).match_all(sentence).iter().any(|phrase| !in_brackets(sentence, phrase.start()))
}

/// A text without line breaks can be long.
const LONG: usize = 400;

/// Where the results with their own amounts stand, 당기순이익 45억원. In brackets that is mostly the one of last
/// year.
fn results(text: &str) -> Vec<Range<usize>> {
    let found = re!(format!("(?:흑자|이익|순익|적자|손실){NAMED}")).match_all(text);
    let found = found.iter().map(|found| found.start()..found.end());
    found.filter(|result| !in_brackets(text, result.start)).collect()
}

fn in_brackets(text: &str, at: usize) -> bool {
    text[..at].matches('(').count() > text[..at].matches(')').count()
}

fn until_next_result(tail: &str) -> &str {
    &tail[..results(tail).first().map_or(tail.len(), |result| result.start)]
}

fn after_last_result(earlier: &str) -> &str {
    &earlier[results(earlier).last().map_or(0, |result| result.end)..]
}

/// Whether a change belongs to a loss, `Some(true)`, or to a profit or a balance (이익, 수지), `Some(false)`. It
/// has none of the two in 매출은 1년 전보다 8.1% 줄었다.
pub(super) fn change_of_a_loss(earlier: &str, tail: &str) -> Option<bool> {
    const RESULT: &str = "(적자|손실)|이익|순익|손익|수지|흑자";
    // 30억 원 줄어든 45억 원의 영업손실 has the name behind it.
    let described = re!(format!(
        r"^(?:\s?[가-힣]+){{1,2}}(?<=[든난한된진린])\s(?:약\s)?(?:\d[\d,.조억만천 ]*(?:원|달러)(?:\s?규모)?의?\s)?[가-힣]*(?:{RESULT})"
    ));
    if let Some(found) = described.exec(tail) {
        return Some(found.get(1).is_some());
    }
    // 판매량은 1년 전보다 8.1% names another thing. 적자 폭은 and 올해는 do not.
    let direct = re!(format!(
        r"(?:(?<![가-힣\d])([가-힣]+)[은는이가]|(?:매출|수출|수입)액?)\s?:?\s?(?:\d[\d,.조억만천 ]*(?:원|달러)(?:으?로)?\s?)?[(,]?\s?(?:{TIMES}{AGAINST}(?:서|는|도)?\s?)?$"
    ));
    let results = re!(RESULT).match_all(earlier);
    if let Some(found) = direct.exec(earlier) {
        let beside = |end: usize| found.start() < end || earlier[end..found.start()].trim().is_empty();
        let own = results.last().is_some_and(|result| beside(result.end()));
        if !own && !found.get(1).is_some_and(is_time) {
            return None;
        }
    }
    results.last().map(|result| result.get(1).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_has_the_base_that_its_words_name() {
        for (earlier, tail, expected) in [
            ("물가는 작년 같은 달보다 ", " 올랐다.", Some(Base::Year)),
            ("물가는 1년 전보다 ", " 올랐다.", Some(Base::Year)),
            ("물가지수는 전년동월대비 ", " 상승", Some(Base::Year)),
            ("물가는 한 달 전과 비교하면 ", " 내렸다.", Some(Base::Month)),
            ("(전월비 +", ")", Some(Base::Month)),
            ("직전 분기 대비 ", " 성장", Some(Base::Quarter)),
            ("전년동월대비 5.1% 증가, 전월(512억 달러) 대비 ", " 감소", Some(Base::Month)),
            ("지난해 같은 기간보다 수출이 ", " 늘었다.", Some(Base::Year)),
            // The last base counts.
            ("전년보다 3% 올랐고 전월보다는 ", " 내렸다.", Some(Base::Month)),
            ("휘발유 값은 지난주보다 ", " 올랐다.", Some(Base::Week)),
            ("지난주보다 휘발유가 ", " 올랐다.", Some(Base::Week)),
            ("(전일대비 +", ")", Some(Base::Day)),
            // A level, another time and no comparison.
            ("신청자는 1년 전보다 많은 ", "이다.", None),
            ("수출은 전년보다 ", "으로 늘었다.", None),
            ("물가는 지난해 말보다 ", " 올랐다.", None),
            ("물가는 11년 전보다 ", " 올랐다.", None),
            ("전년 동월 실업률은 ", "였다.", None),
            // The words tell how the pace has changed.
            ("물가는 전월보다 오름폭을 키우며 ", " 올랐다.", None),
            ("물가는 전월보다 상승 폭이 커진 ", " 올랐다.", None),
            ("물가는 전월보다 오름폭이 작은 ", " 올랐다.", None),
            ("물가는 전월보다 안정돼 ", " 올랐다.", None),
            // They describe the rate or what has changed.
            ("물가는 전월보다 작은 ", " 상승에 그쳤다.", None),
            ("전월보다 안정된 물가가 ", " 올랐다.", None),
        ] {
            assert_eq!(base(earlier, tail), expected, "{earlier}_{tail}");
        }
        let named = |names: &str| named_base(&names.split(' ').map(str::to_owned).collect::<Vec<_>>());
        assert_eq!(named("총지수 전년동월비"), Some(Base::Year));
        assert_eq!((named("전년비용 합계"), named("전월비 전년비")), (None, None));
    }
}

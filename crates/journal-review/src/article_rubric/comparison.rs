//! Checks the two source passages behind a comparison of standards.

use super::rating::{RatingInput, SecondCitation, trimmed};
use crate::address::source_target;
use crate::error::{Error, Result, refuse};
use crate::report::Row;
use crate::source::{Source, same_source_document};
use journal_source::js::{length, nfkc, trim};
use journal_source::re;

/// A passage without case, spacing and punctuation.
fn passage_text(value: &str) -> String {
    re!(r"[\s\p{P}]").replace_all(&nfkc(value).to_lowercase(), |_| String::new())
}

fn same_source_location(sources: &[Source], a: &Source, b: &Source) -> Result<bool> {
    if a.id == b.id {
        return Ok(true);
    }
    if !same_source_document(sources, a, b)? {
        return Ok(false);
    }
    let page = |source: &Source| -> Result<Option<String>> {
        Ok(match source.pdf_page() {
            Some(page) => Some(page.to_owned()),
            None => source_target(source.location())?.and_then(|target| target.page),
        })
    };
    if let (Some(first), Some(second)) = (page(a)?, page(b)?)
        && first != second
    {
        return Ok(false);
    }
    Ok(passage_text(&a.locator) == passage_text(&b.locator))
}

/// The party that a claim is about.
///
/// Only pair explicitly named subjects with table-style evidence. A speaker, a
/// role such as "여당", or a pronoun needs an editor to interpret the context.
fn named_party_subject(text: &str) -> Option<&str> {
    let party = re!(r"^([가-힣]+당|국민의힘)(?:은|는|이|가|의)(?=\s)").exec(text)?.get(1)?;
    let role_or_other_word = re!(
        r"^(?:여당|야당|여야당|집권당|원내정당|제[일이삼]야당|상대당|우리당|소속당|정당|해당|담당|분당|식당|성당|법당|서당|강당|본당)$"
    );
    (!role_or_other_word.test(party)).then_some(party)
}

/// Whether a line is the row of a party in a table or an account.
fn is_party_record(line: &str, party: &str) -> bool {
    let column = re!(r"^\s*[|｜:\t]");
    let account_field = re!(
        r"^(?:의)?\s+(?:\d{4}년(?:도)?\s+)?(?:특별회계|일반회계|집행액|집행일|의결액|지출액|지급액|인쇄비|결산액|제출일|제출\s*여부|득표수|찬성표|반대표)(?=\s|[\d:·|.,]|$)"
    );
    line.strip_prefix(party).is_some_and(|tail| column.test(tail) || account_field.test(tail))
}

/// A passage of the article and the source passage that supports it.
#[derive(Clone, Copy)]
pub(super) struct Citation<'a> {
    pub quote: &'a str,
    pub row: &'a Row,
    pub source: &'a Source,
    pub source_quote: &'a str,
}

/// Refuse a source passage that is the other party's row of a table.
fn check_party_rows(first: Citation, second: Citation) -> Result<()> {
    let (Some(a), Some(b)) = (named_party_subject(first.quote), named_party_subject(second.quote)) else {
        return Ok(());
    };
    // Short and long forms of the same party, or passages concerning both
    // parties, do not establish two unambiguous targets.
    if a.ends_with(b) || b.ends_with(a) || first.row.text.contains(b) || second.row.text.contains(a) {
        return Ok(());
    }
    for (side, expected, opposite, citation) in [("첫째", a, b, first), ("둘째", b, a, second)] {
        if is_opposite_row(citation, expected, opposite) {
            return Err(Error::ComparisonNeedsReview(format!(
                "{side} 기사 구절은 {expected}에 관한 내용인데 선택한 자료 행에는 {opposite}의 기록이 표시됩니다. {expected}의 행이나 해당 주장을 확인할 수 있는 자료 구절을 다시 고르세요."
            )));
        }
    }
    Ok(())
}

/// Whether the cited source passage lies in a row of `opposite` that nothing ties to `expected`.
fn is_opposite_row(citation: Citation, expected: &str, opposite: &str) -> bool {
    let Citation { source, source_quote: selected, .. } = citation;
    let line_break = re!(r"\r\n|[\n\r\u2028\u2029]");
    let speech_or_role =
        re!(r#"[“”‘’"'「」『』]|상대(?:방|\s*당)|여당|야당|발언|주장|밝혔|말했|따르면|대변인"#);
    let repeats = source.excerpt.find(selected) != source.excerpt.rfind(selected);
    if selected.contains(expected) || line_break.test(selected) || repeats {
        return false;
    }
    let lines: Vec<_> = line_break.split(&source.excerpt).into_iter().map(trim).collect();
    let Some(index) = lines.iter().position(|line| line.contains(selected)) else { return false };
    let line = lines[index];
    if !is_party_record(line, opposite) || line.contains(expected) || speech_or_role.test(line) {
        return false;
    }
    // A caption naming the expected party can scope the data to that party.
    // The opposite name may be a payee or other column value in that table.
    let labels = [source.title(), &source.locator];
    let captioned = labels.iter().any(|label| label.contains(expected) && !label.contains(opposite));
    let headed =
        lines[..index].iter().any(|line| line.contains(expected) && !is_party_record(line, expected));
    !captioned && !headed
}

/// Whether the quotes overlap where the end of one clip continues in the next.
///
/// Align the suffix of one registered clip with the prefix of another in linear time.
fn joined_clip_overlap(first: &str, second: &str, left: &str, right: &str) -> bool {
    const MINIMUM: usize = 8;
    let units = |text: &str| text.encode_utf16().collect::<Vec<_>>();
    let (a, b) = (units(first), units(second));
    let size = a.len().min(b.len());
    if size < MINIMUM || !a[a.len() - size..].windows(MINIMUM).any(|window| window == &b[..MINIMUM]) {
        return false;
    }
    let mut prefix = vec![0; size];
    let mut n = 0;
    for i in 1..size {
        while n > 0 && b[n] != b[i] {
            n = prefix[n - 1];
        }
        n += usize::from(b[n] == b[i]);
        prefix[i] = n;
    }
    let mut width = 0;
    for unit in &a[a.len() - size..] {
        while width > 0 && b.get(width) != Some(unit) {
            width = prefix[width - 1];
        }
        width += usize::from(b.get(width) == Some(unit));
    }
    // The clips joined into one text. Only the intersection common to every possible
    // placement of each selected quote is relevant. The clips may share context while
    // their quotes are separate.
    let offset = a.len() - width;
    // A quote cut inside a composed character is not found, and JavaScript counts on from -1.
    let at = |text: &str, found: Option<usize>| found.map_or(-1, |at| length(&text[..at]) as isize);
    let start = at(first, first.rfind(left)).max(offset as isize + at(second, second.rfind(right)));
    let end = (at(first, first.find(left)) + length(left) as isize)
        .min(offset as isize + at(second, second.find(right)) + length(right) as isize);
    if start < 0 || end - start < MINIMUM as isize {
        return false;
    }
    // Bare dates, figures and units may repeat in distinct table rows.
    let shared = a.get(start as usize..a.len().min(end as usize)).unwrap_or_default();
    let intersection = String::from_utf16_lossy(shared);
    let figure =
        re!(r"\d+(?:[십백천만억조]*(?:원|달러|유로)|개월|년도?|월|일|명|건|회|개|톤|%p?|kg|g)?", "iu");
    !re!(r"^\d+\p{L}*$").test(&intersection)
        && re!(r"\p{L}{2,}").test(&figure.replace_all(&intersection, |_| " ".into()))
}

/// Check that the two compared claims cite two separate source passages.
pub(super) fn comparison_evidence(
    rating: &RatingInput,
    sources: &[Source],
    first: Citation,
    compare_quote: &str,
    compare_row: Option<&Row>,
) -> Result<SecondCitation> {
    let (first_claim, second_claim) = (passage_text(first.quote), passage_text(compare_quote));
    if first_claim.is_empty() || second_claim.is_empty() || first_claim == second_claim {
        return refuse("기사에서 비교할 주체나 주장이 각각 드러나는 두 구절을 옮기세요.");
    }
    let other_quote = trimmed(&rating.compare_source_quote);
    let other = rating.compare_source_id.get().and_then(|id| sources.iter().find(|source| source.id == *id));
    let Some(other) = other.filter(|other| !other_quote.is_empty() && other.excerpt.contains(other_quote))
    else {
        return refuse("둘째 기사 구절의 근거가 있는 원자료와 해당 발췌문 속 구절을 입력하세요.");
    };
    let (left, right) = (passage_text(first.source_quote), passage_text(other_quote));
    if left.is_empty() || right.is_empty() {
        return refuse("각 주장의 근거를 확인할 수 있는 자료 구절을 옮기세요.");
    }
    if same_source_location(sources, first.source, other)? {
        // The same document may cover both parties. A copied or overlapping passage at
        // one location does not supply two citations, even through another catalogue ID.
        let texts = [&first.source.excerpt, &other.excerpt].map(|excerpt| passage_text(excerpt));
        let mut common = texts.iter().filter(|text| text.contains(&left) && text.contains(&right)).peekable();
        let none_common = common.peek().is_none();
        if none_common
            && (joined_clip_overlap(&texts[0], &texts[1], &left, &right)
                || joined_clip_overlap(&texts[1], &texts[0], &right, &left))
        {
            return Err(Error::ComparisonNeedsReview("같은 위치에서 등록한 두 발췌의 인용이 겹칠 수 있습니다. 두 주장이 함께 나온 원문을 등록하고 겹치지 않는 두 구절을 고르거나, 각 행의 확인 위치를 구분하세요.".into()));
        }
        let apart = |text: &String, a: &str, b: &str| text.find(a).map(|at| at + a.len()) <= text.rfind(b);
        if left.contains(&right)
            || right.contains(&left)
            || (!none_common && !common.any(|text| apart(text, &left, &right) || apart(text, &right, &left)))
        {
            return refuse(
                "같은 자료 위치에서는 두 주장의 근거가 각각 드러나는 겹치지 않는 구절을 옮기세요.",
            );
        }
    }
    if let Some(row) = compare_row {
        check_party_rows(
            first,
            Citation { quote: compare_quote, row, source: other, source_quote: other_quote },
        )?;
    }
    Ok(SecondCitation { compare_source_id: other.id.clone(), compare_source_quote: other_quote.to_owned() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_clips_share_their_quotes_only_inside_the_overlap() {
        let (first, second) = ("예산심사결과도로정비사업비를삭감", "도로정비사업비를삭감했다고밝혔다");
        assert!(joined_clip_overlap(first, second, "도로정비사업비를", "도로정비사업비를삭감"));
        assert!(!joined_clip_overlap(first, second, "예산심사결과", "밝혔다"));
        assert!(!joined_clip_overlap("가나다", "나다라", "나다", "나다"));
        // The normalized clips do not contain a quote that ends inside 각.
        let (first, second) = ("심사결과도로정비사업비이십억원각", "도로정비사업비이십억원각결산했다");
        assert!(joined_clip_overlap(first, second, "도로정비사업비이십억원가", "도로정비사업비이십억원가"));
    }

    #[test]
    fn a_party_is_a_named_subject() {
        assert_eq!(named_party_subject("가나당은 예산을 썼다"), Some("가나당"));
        assert_eq!(
            (named_party_subject("여당은 예산을 썼다"), named_party_subject("의회는 끝났다")),
            (None, None)
        );
        assert!(
            is_party_record("가나당 | 3억", "가나당")
                && is_party_record("가나당 2024년 인쇄비 3억", "가나당")
        );
        assert!(!is_party_record("가나당 대변인", "가나당") && !is_party_record("다라당 | 3억", "가나당"));
    }
}

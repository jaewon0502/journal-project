//! Publisher tags in front of a query or a phrase.

use crate::re;

// A detached publisher/audience tag is not a search term for an independent
// factual subject. Keep it when the wording could ask about the outlet itself.
fn independent_subject(body: &str) -> bool {
    if body.starts_with('[') || !re!(r"(?:^|\s)[\p{L}\d]+\s+[\p{L}\d]+[은는이가](?=\s|[?,.])").test(body)
    {
        return false;
    }
    let publication = re!(
        r"신문|언론|매체|기사|보도|사설|표제|제목|제호|이름|지면|기자|필자|편집|독자|구독|발행|발간|창간|매출|영업이익|순이익"
    );
    let attribution = re!(
        r"인용|발언|논평|주장|발표|반박|게재|밝[히힌혔]|전했|말했|말한|썼|(?:찬성|반대|지지|선호|응답|평가|비판|지적|강조|설명)(?:했|한|하나|하는)"
    );
    !re!("[\"'“”‘’「」『』]").test(body) && !publication.test(body) && !attribution.test(body)
}

/// The query without a detached publisher tag, if its subject stands alone.
pub fn passage_query(raw: &str) -> &str {
    let tag = re!(
        r"^\s*\[(?:(?:발행처|매체)\s*[:：]\s*)?(?:보수|중도|진보)\s*성향\s*(?:신문|매체|일간지|주간지|독자용)\][ \t]+"
    );
    tag.exec(raw).map(|tag| tag.rest()).filter(|body| independent_subject(body)).unwrap_or(raw)
}

pub(crate) fn phrase_without_publisher_tag<'p>(article_query: &str, phrase: &'p str) -> &'p str {
    let article_body = passage_query(article_query);
    if !independent_subject(article_body) {
        return phrase;
    }
    let korean = passage_query(phrase);
    if korean != phrase {
        return korean;
    }
    // A bare translated tag is metadata only when the article carries a
    // detachable tag as well. Never erase a party, speaker or outlet name.
    let tag = re!(
        r"^\[(?:(publisher|outlet|source|audience)\s*[:：]\s*)?(?:conservative|centrist|liberal|progressive|(?:left|right)[- ]leaning)\s+(?:newspaper|news outlet|outlet|daily|weekly|audience)\][ \t]+",
        "iu"
    );
    let Some(tag) = tag.exec(phrase) else {
        return phrase;
    };
    if tag.get(1).is_none() && article_body == article_query {
        return phrase;
    }
    let body = tag.rest();
    if !re!(r"^[A-Za-z\d]").test(body) || re!("[[\\]\"'“”‘’]|[^\\p{Script=Latin}\\d\\s.,:/%?()-]").test(body)
    {
        return phrase;
    }
    // An incomplete quoted predicate, e.g. "[…] has denied …", can rely
    // on the tagged outlet as its subject. Keep ambiguous attribution searchable.
    if re!(r"^(?:\w+(?:ed|es)|says?|has|had|did|do|does|is|are|was|were|will|not|never|who|which|what|when|where|why|how)\b", "iu").test(body) {
        return phrase;
    }
    let outlet_or_statement = re!(
        r"\b(?:newspapers?|editors?|editorials?|headlines?|subscribers?|circulation|readership|publications?|outlets?|journalists?|revenue|profits?|according|quotes?|quoted|claim(?:s|ed)?|say(?:s)?|said|reports?|reported|wrote|writes?|den(?:y|ies|ied)|endors(?:e|es|ed)|support(?:s|ed)?|oppos(?:e|es|ed))\b",
        "iu"
    );
    if outlet_or_statement.test(body) { phrase } else { body }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_goes_only_when_the_subject_stands_alone() {
        assert_eq!(
            passage_query("[보수 성향 신문] 도서관 이용자는 몇 명인가?"),
            "도서관 이용자는 몇 명인가?"
        );
        for kept in [
            "[보수 성향 신문] 이 매체 구독자는 몇 명인가?",
            "[서울시] 도서관 이용자는 몇 명인가?",
            "[보수 성향 신문] 이용자 수",
        ] {
            assert_eq!(passage_query(kept), kept);
        }
    }

    #[test]
    fn a_translated_tag_goes_with_the_tag_of_the_article() {
        let article = "[보수 성향 신문] 도서관 이용자는 몇 명인가?";
        let strip = |article, phrase| phrase_without_publisher_tag(article, phrase);
        assert_eq!(strip(article, "[conservative newspaper] Library visits rose"), "Library visits rose");
        let kept = "[conservative newspaper] Subscribers rose";
        assert_eq!(strip(article, kept), kept);
        let bare = "[conservative newspaper] Library visits rose";
        assert_eq!(strip("도서관 이용자는 몇 명인가?", bare), bare);
    }
}

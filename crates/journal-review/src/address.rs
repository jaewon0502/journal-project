//! Web addresses of sources: opening a page and recognizing the same document.

use crate::error::{Result, refuse};
use crate::json::parse_url;
use crate::loose::number;
use crate::study;
use journal_source::js::{compare, nfkc};
use journal_source::re;
use serde::Serialize;
use url::{Url, form_urlencoded, quirks};

/// The address fields of a source.
#[derive(Clone, Copy, Debug, Default)]
pub struct Location<'a> {
    pub url: &'a str,
    /// The first publication, when the source reprints it.
    pub origin_url: Option<&'a str>,
    /// The page that the editor saw in the PDF. Empty means none.
    pub pdf_page: Option<&'a str>,
}

/// Where to open a source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceTarget {
    pub href: String,
    /// The page that the address opens.
    pub page: Option<String>,
    /// The page to turn to by hand, because the viewer takes no page number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_page: Option<String>,
}

pub(crate) fn physical_page(value: &str) -> Result<&str> {
    if is_page_number(value) {
        Ok(value)
    } else {
        refuse("PDF를 직접 열어 확인한 쪽번호를 1 이상의 정수로 입력하세요.")
    }
}

fn is_page_number(value: &str) -> bool {
    const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
    re!(r"^[1-9]\d*$").test(value) && value.parse::<f64>().is_ok_and(|page| page <= MAX_SAFE_INTEGER)
}

/// Whether the source is an example: its host ends in `.invalid`.
pub fn is_mock(url: Option<&str>, origin_url: Option<&str>) -> bool {
    [url, origin_url]
        .into_iter()
        .flatten()
        .filter_map(|address| Url::parse(address).ok())
        .any(|u| is_invalid_host(&u))
}

fn is_invalid_host(url: &Url) -> bool {
    let host = quirks::hostname(url);
    re!(r"(?:^|\.)invalid$", "iu").test(host.strip_suffix('.').unwrap_or(host))
}

pub(crate) fn is_public_web(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https") && url.username().is_empty() && quirks::password(url).is_empty()
}

/// Whether the locator names the page of the PDF. `None` means that the
/// written locator does not name a physical PDF page.
pub fn pdf_page_in_locator(locator: &str, page: &str) -> Option<bool> {
    let locator = nfkc(locator);
    let named = re!(r"PDF\s*(?:뷰어|파일)?\s*(\d+)(?:\s*(?:~|∼|–|-)\s*(\d+))?\s*(?:쪽|페이지)", "iu")
        .match_all(&locator);
    let page = number(page);
    (!named.is_empty()).then(|| {
        named.iter().any(|m| {
            let first = m.get(1).unwrap_or_default();
            number(first) <= page && page <= number(m.get(2).unwrap_or(first))
        })
    })
}

// ---- Query and fragment parameters ----

type Pairs = Vec<(String, String)>;

/// `new URLSearchParams(query)`.
fn pairs(query: &str) -> Pairs {
    form_urlencoded::parse(query.strip_prefix('?').unwrap_or(query).as_bytes()).into_owned().collect()
}

fn query_text(pairs: &[(String, String)]) -> String {
    form_urlencoded::Serializer::new(String::new()).extend_pairs(pairs).finish()
}

fn first<'p>(pairs: &'p Pairs, key: &str) -> Option<&'p str> {
    pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

/// Rewrites the value of a parameter that names a file.
type NormalizeFile<'a> = &'a mut dyn FnMut(&str, &str) -> String;

fn document_params(query: &str, fragment: bool, normalize_file: NormalizeFile) -> String {
    let mut kept = Pairs::new();
    for (key, value) in pairs(query) {
        if re!(r"^(?:utm_.*|gclid|fbclid|page|pageNo)$", "iu").test(&key)
            || grants_access(&key)
            || belongs_to_a_signature(&key)
            || (fragment && (is_view_parameter(&key) || re!(r"^(?:section|anchor|tab)$", "iu").test(&key)))
        {
            continue;
        }
        let value = normalize_file(&key, &value);
        kept.push((key, value));
    }
    kept.sort_by(|a, b| compare(&a.0, &b.0));
    query_text(&kept)
}

/// A token or a signature: whoever has the address can open the document with it.
fn grants_access(key: &str) -> bool {
    re!(r"^(?:token|access_?token|signature|x-(?:amz|goog)-signature|x-amz-security-token)$", "iu").test(key)
}

/// What a signed address holds beside its signature.
fn belongs_to_a_signature(key: &str) -> bool {
    re!(
        r"^(?:expires|x-(?:amz|goog)-(?:algorithm|credential|date|expires|signedheaders)|x-amz-content-sha256|AWSAccessKeyId|GoogleAccessId)$",
        "iu"
    )
    .test(key)
}

/// The address without its token or signature, or `None` if it has none. The rest stays as written.
pub fn without_access(address: &str) -> Option<String> {
    let (address, fragment) = cut(address, '#');
    let (path, query) = cut(address, '?');
    let open_query = query.and_then(fields_without_access);
    // A route in the fragment can have a query of its own.
    let open_fragment = fragment.and_then(|route| {
        if route.contains('?') { without_access(route) } else { fields_without_access(route) }
    });
    if open_query.is_none() && open_fragment.is_none() {
        return None;
    }
    let part = |mark: char, open: Option<String>, written: Option<&str>| {
        let fields = open.or(written.map(str::to_owned)).filter(|fields| !fields.is_empty());
        fields.map(|fields| format!("{mark}{fields}")).unwrap_or_default()
    };
    Some(format!("{path}{}{}", part('?', open_query, query), part('#', open_fragment, fragment)))
}

fn cut(text: &str, mark: char) -> (&str, Option<&str>) {
    text.split_once(mark).map_or((text, None), |(before, after)| (before, Some(after)))
}

fn fields_without_access(fields: &str) -> Option<String> {
    let fields: Vec<_> = fields.split('&').map(|field| (field, pairs(field).pop())).collect();
    let is_signed =
        fields.iter().flat_map(|(_, pair)| pair).any(|(key, value)| !value.is_empty() && grants_access(key));
    let mut changed = is_signed;
    let mut kept = vec![];
    for (field, pair) in fields {
        let (key, value) = pair.unwrap_or_default();
        if is_signed && (grants_access(&key) || belongs_to_a_signature(&key)) {
            continue;
        }
        // The address of a viewer can hold the signed address of a file, whole or from its own site.
        match without_access(&value) {
            Some(file) => {
                changed = true;
                kept.push(query_text(&[(key, file)]));
            }
            None => kept.push(field.to_owned()),
        }
    }
    changed.then(|| kept.join("&"))
}

fn is_view_parameter(key: &str) -> bool {
    [
        "page",
        "zoom",
        "view",
        "viewrect",
        "nameddest",
        "pagemode",
        "search",
        "highlight",
        "toolbar",
        "navpanes",
        "scrollbar",
        "statusbar",
    ]
    .contains(&key.to_lowercase().as_str())
}

/// A viewer may select the document in a hash route or parameter. Anchors,
/// PDF pages, and tracking tokens change the view without changing its source.
fn document_selector(hash: &str, normalize_file: NormalizeFile) -> String {
    let fragment = hash.strip_prefix('#').unwrap_or(hash);
    let fragment = fragment.split('#').next().unwrap_or_default().split(":~:").next().unwrap_or_default();
    if fragment.is_empty() {
        return String::new();
    }
    if let Some(route) = re!(r"^(!?[^?=&]*\/[^?=&]*|![^?=&]+)(?:\?(.*))?$").exec(fragment) {
        let query = document_params(route.get(2).unwrap_or_default(), true, normalize_file);
        let path = route.get(1).unwrap_or_default();
        let path = path.strip_prefix('!').unwrap_or(path).trim_end_matches('/');
        return match (path, query.as_str()) {
            ("", "") => String::new(),
            (path, "") => format!("#{path}"),
            (path, query) => format!("#{path}?{query}"),
        };
    }
    if !fragment.contains('=') {
        return String::new();
    }
    let selector = document_params(fragment.strip_prefix('?').unwrap_or(fragment), true, normalize_file);
    if selector.is_empty() { selector } else { format!("#{selector}") }
}

fn keep_file(_: &str, value: &str) -> String {
    value.to_owned()
}

// ---- Opening a source ----

/// The address that opens the source at its page, or `None` for an example source.
pub fn source_target(source: Location) -> Result<Option<SourceTarget>> {
    let mut url = parse_url(source.url)?;
    let origin = source.origin_url.filter(|origin| !origin.is_empty()).map(parse_url).transpose()?;
    if [Some(&url), origin.as_ref()].into_iter().flatten().any(|u| !is_public_web(u) || is_invalid_host(u)) {
        return Ok(None);
    }
    let fragment = pairs(quirks::hash(&url).strip_prefix('#').unwrap_or_default());
    let document_fragment = !document_selector(quirks::hash(&url), &mut keep_file).is_empty();
    let mut page = None;
    if let Some(given) = source.pdf_page.filter(|page| !page.is_empty()) {
        let given = physical_page(given)?.to_owned();
        if re!(r"\.(?:xlsx?|csv|docx?|hwpx?|pptx?|txt|png|jpe?g|zip)$", "iu").test(url.path())
            || (!document_fragment && re!(r"\.html?$", "iu").test(url.path()))
        {
            return refuse("쪽번호를 연결하려면 확인한 문서 주소에 PDF 파일을 여는 주소를 입력하세요.");
        }
        if document_fragment {
            return Ok(Some(SourceTarget { href: url.into(), page: None, local_page: Some(given) }));
        }
        // Direct PDF download endpoints may have no .pdf suffix. An explicit viewer
        // page is the editor's assertion about that file, never about its landing page.
        let mut view = vec![("page".to_owned(), given.clone())];
        for key in ["zoom", "view"] {
            view.extend(first(&fragment, key).map(|value| (key.to_owned(), value.to_owned())));
        }
        url.set_fragment(Some(&query_text(&view)));
        page = Some(given);
    } else if !document_fragment
        && re!(r"\.pdf$", "iu").test(url.path())
        && first(&fragment, "nameddest").is_none()
    {
        let mut pages = fragment.iter().filter(|(key, _)| key == "page").map(|(_, value)| value);
        if let (Some(only), None) = (pages.next(), pages.next())
            && is_page_number(only)
        {
            page = Some(only.clone());
        }
    }
    Ok(Some(SourceTarget { href: url.into(), page, local_page: None }))
}

// ---- Recognizing a document ----

/// The address of the document without the parts that only change its view.
///
/// Keep document selectors such as ?docId=, discard navigation and tracking variants.
pub(crate) fn origin_address(url: &str) -> Result<String> {
    Ok(document_address(&parse_url(url)?, 0))
}

/// The page that an archive keeps, when the address of the copy names it.
fn archived_page(url: &Url) -> Option<Url> {
    if study::is_measured() {
        return None;
    }
    let page = match quirks::host(url) {
        // The Wayback Machine also takes a page without its scheme.
        "web.archive.org" => re!(r"^\/web\/(?:[\d*][\w*]*\/)?(https?:.+|[^\/:]+\.[^\/].*)$"),
        // One archive under several names.
        host if re!(r"^archive\.(?:ph|today|is|li|fo|md|vn)$").test(host) => re!(r"\/(https?:.+)$"),
        _ => return None,
    };
    let encoded = re!(r"^\/web\/[\d*][\w*]*\/https?%3A", "iu").test(url.path());
    let path = if encoded {
        // A path has no fields, so the signs of a form stand for themselves.
        let plain = url.path().replace('&', "%26").replace('=', "%3D").replace('+', "%2B");
        form_urlencoded::parse(plain.as_bytes()).next()?.0.into_owned()
    } else {
        url.path().to_owned()
    };
    let page = page.exec(&path)?.get(1)?.to_owned();
    let scheme = if re!(r"^https?:").test(&page) { "" } else { "http://" };
    let page = format!("{scheme}{page}{}{}", quirks::search(url), quirks::hash(url));
    Url::parse(&page).ok().filter(is_public_web)
}

fn document_address(url: &Url, depth: u8) -> String {
    if depth < 4
        && let Some(page) = archived_page(url)
    {
        return document_address(&page, depth + 1);
    }
    struct File {
        address: String,
        selector: String,
    }
    let mut files: Vec<File> = vec![];
    let mut normalize_file = |key: &str, value: &str| {
        if depth >= 4 || !re!(r"^(?:file|pdf|fileUrl|pdfUrl|docUrl|documentUrl)$", "iu").test(key) {
            return value.to_owned();
        }
        // Viewers resolve path references against their own address. Plain IDs
        // such as file=A still select a viewer document, not a sibling file.
        if !re!(r"^(?:https?:\/\/|\/|\.\.?\/)|^[^?#:\\]+\.pdf(?:[?#]|$)", "iu").test(value) {
            return value.to_owned();
        }
        let Some(file) = url.join(value).ok().filter(is_public_web) else { return value.to_owned() };
        let address = document_address(&file, depth + 1);
        let normalized = format!("https://{address}");
        files.push(File { address, selector: query_text(&[(key.to_owned(), normalized.clone())]) });
        normalized
    };
    let query = document_params(quirks::search(url), false, &mut normalize_file);
    let hash = document_selector(quirks::hash(url), &mut normalize_file);
    // A viewer selecting only one file is another way to open that file. Keep
    // other selectors (such as an edition ID) when they also choose the document.
    if let [file] = &files[..]
        && ((hash.is_empty() && query == file.selector)
            || (query.is_empty() && hash.strip_prefix('#') == Some(&file.selector)))
    {
        return files.remove(0).address;
    }
    // A mobile or www copy is the same document as the desktop page.
    let host = quirks::host(url).to_lowercase();
    let host = re!(r"^(?:www|m|mobile)\.").replace_first(&host, |_| String::new());
    let query = if query.is_empty() { query } else { format!("?{query}") };
    format!("{host}{}{query}{hash}", url.path().trim_end_matches('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(url: &str) -> String {
        origin_address(url).unwrap_or_else(|error| panic!("{url}: {error}"))
    }

    #[test]
    fn an_archived_copy_is_the_page_that_it_keeps() {
        let page = address("https://a.example/view/9?docId=1");
        for copy in [
            "https://web.archive.org/web/20261202/https://a.example/view/9?docId=1",
            "http://web.archive.org/web/20261202093000/http://www.a.example/view/9?docId=1&utm_source=x#top",
            "https://web.archive.org/web/20261202093000id_/https://a.example/view/9?docId=1",
            "https://web.archive.org/web/2026*/https://a.example/view/9?docId=1",
            "https://web.archive.org/web/20261202/https:/a.example/view/9?docId=1",
            "https://web.archive.org/web/20261202/a.example/view/9?docId=1",
            "https://web.archive.org/web/https://a.example/view/9?docId=1",
            "https://web.archive.org/web/20261202/https%3A%2F%2Fa.example%2Fview%2F9%3FdocId%3D1",
            "https://archive.ph/20261202093000/https://a.example/view/9?docId=1",
            "https://archive.today/2026.12.02-093000/https://a.example/view/9?docId=1",
            "https://archive.is/newest/https://a.example/view/9?docId=1",
            "https://archive.ph/https://web.archive.org/web/2026/https://a.example/view/9?docId=1",
        ] {
            assert_eq!(address(copy), page, "{copy}");
        }
    }

    #[test]
    fn pages_in_an_archive_stay_apart() {
        let kept = |page: &str| address(&format!("https://web.archive.org/web/20261202/{page}"));
        assert_ne!(kept("https://a.example/1"), kept("https://a.example/2"));
        assert_ne!(kept("https://a.example/v?docId=1"), kept("https://a.example/v?docId=2"));
        // Half encoded, with signs that part the fields of a form.
        assert_eq!(kept("https%3A%2F%2Fa.example%2Fview=3"), address("https://a.example/view=3"));
        assert_eq!(kept("https%3A%2F%2Fa.example%2Fa+b&c"), address("https://a.example/a+b&c"));
        // A short address does not say which page it keeps, and other pages of an archive keep none.
        for (url, own) in [
            ("https://archive.ph/AbC12", "archive.ph/AbC12"),
            ("https://web.archive.org/", "web.archive.org"),
            ("https://web.archive.org/web/20261202/", "web.archive.org/web/20261202"),
            (
                "https://web.archive.org/web/20261202/ftp://a.example/1",
                "web.archive.org/web/20261202/ftp://a.example/1",
            ),
            ("https://archive.org/details/minutes-2026", "archive.org/details/minutes-2026"),
            ("https://a.example/web/2026/https://b.example/1", "a.example/web/2026/https://b.example/1"),
        ] {
            assert_eq!(address(url), own, "{url}");
        }
    }

    #[test]
    fn a_token_or_a_signature_is_left_out_and_the_rest_stays() {
        for (signed, open) in [
            ("https://a.example/f.pdf?id=3&token=abc", "https://a.example/f.pdf?id=3"),
            ("https://a.example/f.pdf?token=abc#page=3", "https://a.example/f.pdf#page=3"),
            (
                "https://b.example/명단.pdf?X-Amz-Date=1&name=%EA%B0%80&X-Amz-Credential=K&X-Amz-Signature=ff",
                "https://b.example/명단.pdf?name=%EA%B0%80",
            ),
            ("https://c.example/f?Expires=9&GoogleAccessId=k&Signature=s%2B&v=2", "https://c.example/f?v=2"),
            ("https://d.example/#access_token=abc", "https://d.example/"),
            ("https://d.example/a?accessToken=abc&id=3&token=def", "https://d.example/a?id=3"),
            ("https://d.example/app#/view/3?token=abc&lang=ko", "https://d.example/app#/view/3?lang=ko"),
            (
                "https://v.example/view?file=https%3A%2F%2Fa.example%2Ff.pdf%3Ftoken%3Dabc&z=1",
                "https://v.example/view?file=https%3A%2F%2Fa.example%2Ff.pdf&z=1",
            ),
            (
                "https://v.example/view?file=%2Fdown%2Ff.pdf%3Fid%3D3%26token%3Dabc&z=1",
                "https://v.example/view?file=%2Fdown%2Ff.pdf%3Fid%3D3&z=1",
            ),
            ("https://v.example/app#/view?pdf=f.pdf%3Ftoken%3Dabc", "https://v.example/app#/view?pdf=f.pdf"),
        ] {
            assert_eq!(without_access(signed).as_deref(), Some(open), "{signed}");
            assert_eq!(address(signed), address(open));
            assert_eq!(without_access(open), None, "{open}");
        }
    }

    #[test]
    fn an_ordinary_address_holds_no_access() {
        for url in [
            "https://a.example/view.do?id=31&page=2&utm_source=mail",
            "https://a.example/list?expires=2026-12-31",
            "https://a.example/list?token=",
            "https://a.example/tokens/signature?tokenId=3&q=token",
            "https://a.example/a?&b=%zz&&c",
            "https://a.example/a#token",
            "https://a.example/find?q=token%3Dabc&next=%2Flist%3Fid%3D3",
            "https://a.example/find?q=%EB%88%84%EA%B5%AC%3F%20token%20%3D%20abc",
            "",
        ] {
            assert_eq!(without_access(url), None, "{url}");
        }
    }

    #[test]
    fn a_study_compares_the_address_of_the_archive_itself() {
        crate::study::with_measured_rules(|| {
            let own = "web.archive.org/web/20261202/https://a.example/1";
            assert_eq!(address(&format!("https://{own}")), own);
        });
    }
}

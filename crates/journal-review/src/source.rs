//! The evidence that an editor registered.

use crate::address::{Location, is_public_web, origin_address, physical_page, source_target};
use crate::error::{Result, refuse};
use crate::json::{compare, digest};
use crate::loose::{self, Field};
use journal_source::js::trim;
use journal_source::re;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use url::Url;

/// One registered source. Its fields keep the order of an exported work file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub url: String,
    pub locator: String,
    pub excerpt: String,
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pdf_page: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pdf_sha256: Option<String>,
}

/// A source as JSON holds it, before any check.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SourceInput {
    pub id: Field<String>,
    pub title: Field<String>,
    pub url: Field<String>,
    pub locator: Field<String>,
    pub excerpt: Field<String>,
    pub version: Field<String>,
    pub origin_url: Field<String>,
    pub pdf_page: Field<String>,
    pub pdf_sha256: Field<String>,
}

impl SourceInput {
    pub fn read(value: &Value) -> Self {
        loose::read(value)
    }
    pub fn location(&self) -> Location<'_> {
        Location {
            url: self.url.text(),
            origin_url: self.origin_url.is_truthy().then_some(text_or_malformed(&self.origin_url)),
            pdf_page: Some(text_or_malformed(&self.pdf_page)).filter(|page| !page.is_empty()),
        }
    }
}

/// The text. A value of another type is neither an address nor a page number.
fn text_or_malformed(field: &Field<String>) -> &str {
    if field.is_malformed() { "?" } else { field.text() }
}

pub(crate) fn nonblank(text: &str) -> bool {
    !trim(text).is_empty()
}

/// A PDF fingerprint needs the page that the editor checked in that file.
pub fn validate_pdf_binding(hash: &Field<String>, page: &Field<String>) -> Result<()> {
    if !hash.is_present() {
        return Ok(());
    }
    if !page.is_truthy() || !hash.get().is_some_and(|hash| re!(r"^[0-9a-f]{64}$").test(hash)) {
        return refuse("PDF 판본에는 확인한 쪽번호와 올바른 SHA-256 값이 필요합니다.");
    }
    physical_page(text_or_malformed(page)).map(drop)
}

impl Source {
    pub fn title(&self) -> &str {
        self.title.as_deref().unwrap_or_default()
    }
    /// Whether both are the same version of one source, by every field that a checksum covers.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        CatalogEntry::from(self) == CatalogEntry::from(other)
    }
    /// The title and the location in the document.
    pub(crate) fn heading(&self) -> String {
        format!("{} {}", self.title(), self.locator)
    }
    pub(crate) fn origin_url(&self) -> Option<&str> {
        self.origin_url.as_deref().filter(|url| !url.is_empty())
    }
    pub(crate) fn pdf_page(&self) -> Option<&str> {
        self.pdf_page.as_deref().filter(|page| !page.is_empty())
    }
    pub(crate) fn pdf_sha256(&self) -> Option<&str> {
        self.pdf_sha256.as_deref().filter(|hash| !hash.is_empty())
    }
    pub fn location(&self) -> Location<'_> {
        Location { url: &self.url, origin_url: self.origin_url(), pdf_page: self.pdf_page() }
    }

    fn read(value: &Value) -> Result<Self> {
        let input = SourceInput::read(value);
        let required = [&input.id, &input.url, &input.locator, &input.excerpt, &input.version];
        if !required.iter().all(|field| nonblank(field.text())) {
            return refuse("근거의 식별자, 원문 주소, 확인 위치, 발췌문, 자료 버전을 입력하세요.");
        }
        if input.origin_url.is_malformed() {
            return refuse("최초 문서 주소를 확인하세요.");
        }
        for address in [input.url.text(), input.origin_url.text()].into_iter().filter(|text| !text.is_empty())
        {
            let Ok(url) = Url::parse(address) else { return refuse("원문 주소를 확인하세요.") };
            if !is_public_web(&url) {
                return refuse("원문의 HTTP 또는 HTTPS 주소를 입력하세요.");
            }
        }
        validate_pdf_binding(&input.pdf_sha256, &input.pdf_page)?;
        let owned = |field: &Field<String>| field.get().cloned();
        let source = Self {
            id: input.id.text().to_owned(),
            title: owned(&input.title),
            url: input.url.text().to_owned(),
            locator: input.locator.text().to_owned(),
            excerpt: input.excerpt.text().to_owned(),
            version: input.version.text().to_owned(),
            origin_url: owned(&input.origin_url),
            pdf_page: owned(&input.pdf_page),
            pdf_sha256: owned(&input.pdf_sha256),
        };
        // Also at a simulated address, which has no target to open.
        if let Some(page) = input.location().pdf_page {
            physical_page(page)?;
            source_target(source.location())?;
        }
        Ok(source)
    }
}

/// The fields and their order that the catalogue checksum covers.
#[derive(PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct CatalogEntry<'a> {
    id: &'a str,
    title: &'a str,
    url: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    origin_url: Option<&'a str>,
    locator: &'a str,
    excerpt: &'a str,
    version: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pdf_page: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pdf_sha256: Option<&'a str>,
}

impl<'a> From<&'a Source> for CatalogEntry<'a> {
    fn from(source: &'a Source) -> Self {
        Self {
            id: &source.id,
            title: source.title(),
            url: &source.url,
            origin_url: source.origin_url(),
            locator: &source.locator,
            excerpt: &source.excerpt,
            version: &source.version,
            pdf_page: source.pdf_page(),
            pdf_sha256: source.pdf_sha256(),
        }
    }
}

/// The checksum of a list of sources, in any order.
pub(crate) fn source_key(sources: &[Source]) -> String {
    let mut ordered: Vec<_> = sources.iter().map(CatalogEntry::from).collect();
    ordered.sort_by(|a, b| compare(a.id, b.id));
    digest(&ordered)
}

/// The checked sources of a workspace, and the checksum of all of them.
#[derive(Clone, Debug)]
pub struct Catalog {
    sources: Vec<Source>,
    key: String,
}

impl Catalog {
    /// Check a list of sources from a form or a work file.
    pub fn read(sources: &Value) -> Result<Self> {
        let Some(entries) = sources.as_array() else {
            return refuse("근거 목록 형식을 확인하세요.");
        };
        let (mut sources, mut ids) = (Vec::<Source>::with_capacity(entries.len()), HashSet::new());
        for entry in entries {
            let source = Source::read(entry)?;
            if !ids.insert(source.id.clone()) {
                return refuse("근거 식별자가 중복됐습니다.");
            }
            if !matches!(entry.get("title"), None | Some(Value::Null | Value::String(_))) {
                return refuse("근거 제목을 확인하세요.");
            }
            sources.push(source);
        }
        let key = source_key(&sources);
        Ok(Self { sources, key })
    }
    pub fn sources(&self) -> &[Source] {
        &self.sources
    }
    pub fn key(&self) -> &str {
        &self.key
    }
    pub fn get(&self, id: &str) -> Option<&Source> {
        self.sources.iter().find(|source| source.id == id)
    }
    /// The checksum of the cited sources, in the order given.
    pub(crate) fn references<'a>(&self, ids: impl IntoIterator<Item = &'a String>) -> String {
        digest(&ids.into_iter().filter_map(|id| self.get(id)).map(CatalogEntry::from).collect::<Vec<_>>())
    }
}

/// The addresses of all documents that the recorded origins and PDF
/// fingerprints link to the selected sources.
///
/// From the editor's recorded provenance only. Reprints may name another reprint
/// as their source, and two differently worded reports can share that chain.
pub(crate) fn related_documents(sources: &[Source], selected: &[&Source]) -> Result<HashSet<String>> {
    let mut links: HashMap<String, Vec<String>> = HashMap::new();
    for source in sources {
        let origin = source.origin_url().map(origin_address).transpose()?;
        let hash = source.pdf_sha256().map(|hash| format!("sha256:{hash}"));
        let aliases: Vec<_> = origin.into_iter().chain(hash).collect();
        if aliases.is_empty() {
            continue;
        }
        let copy = origin_address(&source.url)?;
        for alias in aliases {
            links.entry(copy.clone()).or_default().push(alias.clone());
            links.entry(alias).or_default().push(copy.clone());
        }
    }
    let mut waiting = selected.iter().map(|s| origin_address(&s.url)).collect::<Result<Vec<_>>>()?;
    let mut related = HashSet::new();
    while let Some(address) = waiting.pop() {
        if let Some(linked) = links.get(&address).filter(|_| !related.contains(&address)) {
            waiting.extend(linked.iter().cloned());
        }
        related.insert(address);
    }
    Ok(related)
}

/// Whether two sources are copies of one document, by the recorded origins.
pub fn same_source_document(sources: &[Source], a: &Source, b: &Source) -> Result<bool> {
    Ok(related_documents(sources, &[a])?.contains(&origin_address(&b.url)?))
}

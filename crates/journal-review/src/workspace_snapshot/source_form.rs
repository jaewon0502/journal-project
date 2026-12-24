//! The form for registering a source, and the identity of a registered one.

use crate::address::source_target;
use crate::error::Result;
use crate::json::stringify;
use crate::loose::Field;
use crate::source::{Source, SourceInput};
use journal_source::js::{compare, unique};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

/// The fields of the source form.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceFields {
    pub title: String,
    pub url: String,
    pub locator: String,
    pub excerpt: String,
    pub version: String,
    pub origin_url: String,
    pub pdf_page: String,
}

impl From<&SourceInput> for SourceFields {
    fn from(source: &SourceInput) -> Self {
        let text = |field: &Field<String>| field.text().to_owned();
        Self {
            title: text(&source.title),
            url: text(&source.url),
            locator: text(&source.locator),
            excerpt: text(&source.excerpt),
            version: text(&source.version),
            origin_url: text(&source.origin_url),
            pdf_page: text(&source.pdf_page),
        }
    }
}

/// The fields of the source form, in the order of a work file.
pub const SOURCE_FIELDS: [&str; 7] =
    ["title", "url", "locator", "excerpt", "version", "originUrl", "pdfPage"];

/// What the form of a new source takes from an earlier one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceDefaults {
    pub title: String,
    pub url: String,
    pub version: String,
    pub origin_url: String,
}

/// The defaults for an empty form are those of an empty source.
pub fn source_defaults(source: &SourceInput) -> Result<SourceDefaults> {
    let mut url = source.url.text().to_owned();
    if !url.is_empty() && source_target(source.location())?.is_some_and(|target| target.page.is_some()) {
        url = without_fragment(&url)?;
    }
    Ok(SourceDefaults {
        title: source.title.text().to_owned(),
        url,
        version: source.version.text().to_owned(),
        origin_url: source.origin_url.text().to_owned(),
    })
}

fn without_fragment(address: &str) -> Result<String> {
    let mut url = Url::parse(address)?;
    url.set_fragment(None);
    Ok(url.into())
}

/// The source form of a work file.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct SourceDraft {
    pub(super) fields: Value,
    id: Field<String>,
    prefill_id: Field<String>,
    pub(super) pdf_sha256: Field<String>,
    location_review: Field<String>,
}

impl SourceDraft {
    /// Whether the form with these `fields` holds something that was not registered in `sources`.
    pub(super) fn is_open(&self, fields: &SourceInput, sources: &Value) -> Result<bool> {
        if matches!(self.location_review.text(), "pending" | "confirmed") {
            return Ok(true);
        }
        let find = |id: &Field<String>| {
            let id = id.get()?;
            sources.as_array()?.iter().find(|source| source["id"] == **id).map(SourceInput::read)
        };
        let (baseline, hash) = match find(&self.id) {
            Some(source) => (SourceFields::from(&source), source.pdf_sha256),
            None => {
                let prefill = find(&self.prefill_id).unwrap_or_default();
                let SourceDefaults { title, url, version, origin_url } = source_defaults(&prefill)?;
                (SourceFields { title, url, version, origin_url, ..SourceFields::default() }, Field::Absent)
            }
        };
        Ok(self.pdf_sha256 != hash || SourceFields::from(fields) != baseline)
    }
}

/// Compare the cited version and passage independently of local IDs and display names.
pub fn source_identity(source: &Source) -> Result<String> {
    let page = source_target(source.location())?.and_then(|target| target.page);
    let url = if page.is_some() { without_fragment(&source.url)? } else { source.url.clone() };
    let page = page.as_deref().or(source.pdf_page()).unwrap_or_default();
    let origin = source.origin_url().unwrap_or_default();
    let mut fields = vec![&url, origin, &source.version, &source.locator, &source.excerpt, page];
    fields.extend(source.pdf_sha256());
    Ok(stringify(&fields))
}

pub fn source_identities(sources: &[Source]) -> Result<Vec<String>> {
    let mut identities = unique(sources.iter().map(source_identity).collect::<Result<Vec<_>>>()?);
    identities.sort_by(|a, b| compare(a, b));
    Ok(identities)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn source(id: &str, url: &str) -> Source {
        Source { id: id.into(), url: url.into(), locator: "PDF 3쪽".into(), ..Source::default() }
    }

    #[test]
    fn a_new_source_starts_without_the_page_of_the_last_one() {
        let defaults =
            |url: &str| source_defaults(&SourceInput::read(&json!({"url": url}))).map(|source| source.url);
        assert_eq!(
            defaults("https://a.example/x.pdf#page=3").ok().as_deref(),
            Some("https://a.example/x.pdf")
        );
        assert_eq!(defaults("https://a.example/x#part").ok().as_deref(), Some("https://a.example/x#part"));
        assert_eq!(defaults("").ok().as_deref(), Some(""));
    }

    #[test]
    fn copies_of_one_citation_have_one_identity() {
        let sources = [
            source("a", "https://a.example/x.pdf#page=3"),
            source("b", "https://a.example/x.pdf#page=3&zoom=2"),
        ];
        assert_eq!(source_identities(&sources).map(|identities| identities.len()).ok(), Some(1));
    }
}

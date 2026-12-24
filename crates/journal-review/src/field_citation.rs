//! Port of `tools/rust_parity/reference/field-citation.js`.
//!
//! The timed answer receives only the public document address and the editor's locator.

use crate::address::{is_mock, pdf_page_in_locator, source_target};
use crate::error::{Error, Result, refuse};
use crate::loose::{self, Field};
use crate::source::{SourceInput, nonblank, validate_pdf_binding};
use journal_source::js::trim;
use journal_source::re;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const MARKER: &str = "Journal 근거 위치";

/// A place in a public document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Citation {
    pub document_url: String,
    pub locator: String,
}

/// A citation from a work file, with the name that the editor chooses it by.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RegisteredCitation {
    pub location: Citation,
    pub label: String,
}

/// The place that a source cites.
pub fn from_source(source: &SourceInput) -> Result<Citation> {
    let locator = source.locator.text();
    if source.url.get().is_none() || !nonblank(locator) {
        return refuse("등록한 원자료의 주소와 확인 위치를 확인하세요.");
    }
    let target = match source_target(source.location()) {
        Err(Error::InvalidUrl) => return refuse("원자료의 웹 주소를 확인하세요."),
        target => target?,
    };
    let Some(target) = target else { return refuse("실제 원자료의 웹 주소가 필요합니다.") };
    let mut locator = trim(locator).to_owned();
    if let Some(page) = target.page.as_ref().or(target.local_page.as_ref()) {
        match pdf_page_in_locator(&locator, page) {
            Some(false) => {
                return refuse("확인 위치와 PDF 쪽번호가 다릅니다. 원자료에서 다시 대조하세요.");
            }
            Some(true) => {}
            None => locator += &format!(" · PDF {page}쪽"),
        }
    }
    Ok(Citation { document_url: target.href, locator })
}

/// The text that an editor copies.
pub fn encode(citation: &Citation) -> String {
    [MARKER, &citation.document_url, &citation.locator].join("\n")
}

/// Read a copied text.
pub fn decode(text: &str) -> Result<Citation> {
    let text = re!(r"\r\n?").replace_all(text, |_| "\n".into());
    let mut lines = trim(&text).splitn(3, '\n');
    match (lines.next(), lines.next(), lines.next()) {
        (Some(MARKER), Some(url), Some(locator)) if !url.is_empty() => from_source(&SourceInput {
            url: Field::Given(url.to_owned()),
            locator: Field::Given(locator.to_owned()),
            ..SourceInput::default()
        }),
        _ => refuse("팩트체크 화면에서 복사한 근거 위치를 붙여 넣으세요."),
    }
}

/// The citations of an editor's own work file.
pub fn registered(work: &Value) -> Result<Vec<RegisteredCitation>> {
    let article = work["article"].as_str().filter(|article| nonblank(article));
    let sources = work["sources"].as_array();
    let sources: Option<Vec<SourceInput>> = sources.map(|sources| sources.iter().map(loose::read).collect());
    let sources = sources.filter(|sources| {
        work["format"] == "journal-local-factcheck-v1"
            && work["demo"] == false
            && work.get("blindReview").is_none()
            && article.is_some()
            && work["articleDraft"].as_str() == article
            && !sources.iter().any(|s| is_mock(s.url.get().map(|u| &**u), s.origin_url.get().map(|u| &**u)))
    });
    let Some(sources) = sources else {
        return refuse("실제 기사를 검토하면서 저장한 자신의 팩트체크 작업 파일을 선택하세요.");
    };
    // Malformed or simulated sources cannot fill a field observation.
    let result: Vec<_> = sources.iter().filter_map(registered_citation).collect();
    if result.is_empty() {
        return refuse("이 파일에 가져올 수 있는 실제 원자료 위치가 없습니다.");
    }
    Ok(result)
}

fn registered_citation(source: &SourceInput) -> Option<RegisteredCitation> {
    if ![&source.id, &source.version, &source.excerpt].iter().all(|field| nonblank(field.text())) {
        return None;
    }
    validate_pdf_binding(&source.pdf_sha256, &source.pdf_page).ok()?;
    let location = from_source(source).ok()?;
    let label: Vec<_> =
        [&source.title, &source.version].into_iter().map(Field::text).filter(|text| nonblank(text)).collect();
    Some(RegisteredCitation { location, label: label.join(" · ") })
}

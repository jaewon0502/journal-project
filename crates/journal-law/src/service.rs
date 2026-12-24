//! The statute service of the Ministry of Government Legislation, and the answers it gives.
//!
//! It speaks JSON-RPC over HTTPS and wraps each answer, itself JSON, in a text item. Fields that
//! hold statute text allow no unknown neighbour: text this command does not know must not be lost
//! in silence.

use crate::Error;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub const ADDRESS: &str = "https://www.law.go.kr/lawmcp";

/// The service has answered a first question after more than 40 seconds.
const PATIENCE: &str = "120";

/// The most bytes one answer may have. The largest seen had 40,000.
const LARGEST: &str = "16777216";

/// What the service writes in place of a value it could not look up.
const FAILED: &str = "확인 불가";

/// Rows per search page, and the most pages read before the search counts as too wide. The past
/// versions of every act with `교육법` in its name take ten.
const PAGE_SIZE: usize = 100;
const PAGES: usize = 10;

/// Send requests with the system's curl, no more than one per second.
pub fn curl() -> impl FnMut(&str) -> Result<String, Error> {
    let mut last: Option<Instant> = None;
    move |request| {
        if let Some(last) = last {
            thread::sleep(Duration::from_secs(1).saturating_sub(last.elapsed()));
        }
        last = Some(Instant::now());
        post(request)
    }
}

fn post(request: &str) -> Result<String, Error> {
    // `-q` comes first: a personal curl configuration must not change the request.
    let mut child = Command::new("curl")
        .args(["-q", "--silent", "--proto", "=https", "--connect-timeout", "20", "--max-time", PATIENCE])
        .args(["--max-filesize", LARGEST])
        .args(["--write-out", "\n%{http_code}", "--user-agent", "statute-text-client"])
        .args(["--header", "Content-Type: application/json"])
        .args(["--header", "Accept: application/json, text/event-stream"])
        .args(["--data-binary", "@-", ADDRESS])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => Error::NoCurl,
            _ => Error::Io(error),
        })?;
    // A request is far smaller than a pipe holds. If curl has already failed, its exit code says why.
    let _ = child.stdin.take().map(|mut pipe| pipe.write_all(request.as_bytes()));
    let output = child.wait_with_output()?;
    match output.status.code() {
        Some(0) => {}
        Some(63) => return Err(Error::Unexpected("너무 긴 답")),
        code => return Err(Error::Unreachable(code)),
    }
    let answer = String::from_utf8(output.stdout).map_err(|_| Error::Unexpected("UTF-8이 아닌 답"))?;
    let (body, status) = answer.rsplit_once('\n').ok_or(Error::Unexpected("빈 답"))?;
    if status == "200" { Ok(body.to_owned()) } else { Err(Error::Refused(status.to_owned())) }
}

/// Asks the service through `send`, which takes a request body and returns the answer's body.
pub struct Service<S>(pub S);

impl<S: FnMut(&str) -> Result<String, Error>> Service<S> {
    fn call<A: DeserializeOwned>(&mut self, tool: &str, arguments: Value) -> Result<A, Error> {
        let request = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": tool, "arguments": arguments},
        });
        let body = (self.0)(&request.to_string())?;
        let answer: Value = serde_json::from_str(&body).map_err(|_| Error::Unexpected("JSON이 아닌 답"))?;
        let result = &answer["result"];
        let texts = result["content"].as_array().map(Vec::as_slice).unwrap_or_default();
        match texts {
            [only] if answer["id"] == 1 && result["isError"] != true => {
                let text = only["text"].as_str().ok_or(Error::Unexpected("본문이 없는 답"))?;
                let told: Value =
                    serde_json::from_str(text).map_err(|_| Error::Unexpected("JSON이 아닌 본문"))?;
                if broken(&told) {
                    return Err(Error::Unexpected("깨진 글자가 있는 답"));
                }
                let failed = told.as_object().is_some_and(|told| told.values().any(|value| value == FAILED));
                serde_json::from_value(told).map_err(|_| match failed {
                    true => Error::Failed,
                    false => Error::Unexpected("모르는 항목이 있거나 빠진 답"),
                })
            }
            _ => Err(Error::Unexpected("오류를 알리는 답")),
        }
    }

    /// Laws whose name or abbreviation holds `words`. `old` adds every past version.
    pub(crate) fn search(&mut self, words: &str, old: bool) -> Result<Vec<Row>, Error> {
        let mut rows = Vec::new();
        for page in 1..=PAGES {
            let mut arguments = json!({"query": words, "display": PAGE_SIZE});
            if old {
                arguments["include_history"] = true.into();
            }
            if page > 1 {
                arguments["page"] = page.into();
            }
            let found: Found = self.call("search_law_name", arguments)?;
            let total: usize = found.total.parse().map_err(|_| Error::Unexpected("검색 건수가 없는 답"))?;
            let (empty, wide) = (found.rows.is_empty(), total > PAGE_SIZE * PAGES);
            rows.extend(found.rows);
            if rows.len() == total {
                return Ok(rows);
            }
            if wide {
                return Err(Error::TooMany(words.to_owned(), total));
            }
            if empty || rows.len() > total {
                break;
            }
        }
        Err(Error::Unexpected("건수와 목록이 다른 검색 결과"))
    }

    /// The names of the law that the version numbered `serial` belongs to.
    pub(crate) fn info(&mut self, serial: &str) -> Result<Info, Error> {
        self.call("get_law_info", json!({"mst": serial}))
    }

    /// The version in force on `date`: one article of it, or without `article` the list of them.
    pub(crate) fn on_date(
        &mut self,
        serial: &str,
        date: &str,
        article: Option<&str>,
    ) -> Result<Answer, Error> {
        let mut arguments = json!({"mst": serial, "date": date});
        if let Some(article) = article {
            arguments["no"] = article.into();
        }
        let answer: Answer = self.call("get_law_as_of_date", arguments)?;
        if answer.date == date { Ok(answer) } else { Err(Error::Unexpected("다른 날짜의 답")) }
    }
}

/// Whether a text holds a control character. Shown in a terminal, one could rewrite the screen.
fn broken(value: &Value) -> bool {
    match value {
        Value::String(text) => text.contains(|c: char| c.is_control() && !"\n\r\t".contains(c)),
        Value::Array(values) => values.iter().any(broken),
        Value::Object(fields) => fields.values().any(broken),
        _ => false,
    }
}

#[derive(Deserialize)]
struct Found {
    #[serde(rename = "총건수")]
    total: String,
    #[serde(rename = "결과")]
    rows: Vec<Row>,
}

/// One version of a law in a search result.
#[derive(Clone, Debug, Deserialize)]
pub struct Row {
    #[serde(rename = "MST")]
    pub serial: String,
    #[serde(rename = "법령명")]
    pub name: String,
    #[serde(rename = "약칭", default)]
    pub short: Option<String>,
    #[serde(rename = "시행일자")]
    pub in_force: String,
    #[serde(rename = "공포일자")]
    pub promulgated: String,
    #[serde(rename = "법령구분")]
    pub kind: String,
    #[serde(rename = "제개정")]
    pub change: String,
}

#[derive(Deserialize)]
pub(crate) struct Info {
    /// The name in the version that was asked about.
    #[serde(rename = "법령명")]
    pub name: String,
    #[serde(rename = "법종구분")]
    pub kind: String,
    #[serde(rename = "현행_시행본")]
    current: Option<Current>,
}

#[derive(Deserialize)]
struct Current {
    /// There only when the present name is another one.
    #[serde(rename = "법령명")]
    name: Option<String>,
}

impl Info {
    pub fn present_name(&self) -> &str {
        self.current.as_ref().and_then(|current| current.name.as_deref()).unwrap_or(&self.name)
    }
}

/// The answer about one date. `outcome` is there only when there is no text to give.
#[derive(Deserialize)]
pub(crate) struct Answer {
    #[serde(rename = "결과")]
    pub outcome: Option<String>,
    /// The present name of the law.
    #[serde(rename = "법령명")]
    pub law: String,
    /// Its name on the date that was asked about, there only when it was another one.
    #[serde(rename = "당시_법령명")]
    pub former: Option<String>,
    #[serde(rename = "기준일")]
    pub date: String,
    #[serde(rename = "적용버전")]
    pub version: Option<Version>,
    #[serde(rename = "현행_시행본")]
    pub current: Option<Version>,
    #[serde(rename = "최초_시행본")]
    pub first: Option<Version>,
    #[serde(rename = "마지막_시행본")]
    pub last: Option<Version>,
    #[serde(rename = "시행예정_수")]
    pub coming: Option<Looked<usize>>,
    #[serde(rename = "조문_원문")]
    pub article: Option<Article>,
    #[serde(rename = "조문수")]
    pub count: Option<usize>,
    #[serde(rename = "조문목록")]
    pub articles: Option<Vec<Listed>>,
    #[serde(rename = "주변_조문", default)]
    pub nearby: Vec<String>,
    #[serde(rename = "부칙_적용례_경과조치")]
    pub addenda: Option<Looked<Addenda>>,
    /// Everything else, so that a field nobody expected can be shown.
    #[serde(flatten)]
    pub rest: BTreeMap<String, Value>,
}

/// A value, or the service's word that it could not look it up.
#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum Looked<T> {
    Found(T),
    Failed(serde::de::IgnoredAny),
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub(crate) struct Version {
    #[serde(rename = "시행일자")]
    pub in_force: String,
    #[serde(rename = "공포일자")]
    pub promulgated: String,
    #[serde(rename = "공포번호")]
    pub number: String,
    #[serde(rename = "mst")]
    pub serial: String,
    #[serde(rename = "다음_시행일자", default)]
    pub next: Option<String>,
    /// How it came about, such as `일부개정` or `타법폐지`.
    #[serde(rename = "제개정구분", default)]
    pub change: Option<String>,
}

impl Version {
    pub fn is(&self, other: &Self) -> bool {
        (&self.serial, &self.in_force) == (&other.serial, &other.in_force)
    }

    pub fn abolishes(&self) -> bool {
        self.change.as_ref().is_some_and(|change| change.ends_with("폐지"))
    }
}

#[derive(Deserialize)]
pub(crate) struct Listed {
    #[serde(rename = "조문")]
    pub number: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Article {
    #[serde(rename = "조문")]
    pub number: String,
    #[serde(rename = "제목")]
    pub title: String,
    #[serde(rename = "본문")]
    pub text: String,
    #[serde(rename = "항")]
    pub paragraphs: Vec<Paragraph>,
    #[serde(rename = "시행일자")]
    pub in_force: String,
    /// Marks printed under the article, such as its amendments and constitutional rulings.
    #[serde(rename = "참고자료")]
    pub remarks: String,
    /// The service's own caution, such as a table it had to break into lines.
    #[serde(rename = "주의", default)]
    pub caution: Option<String>,
    #[serde(rename = "삭제", default)]
    pub deleted: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Paragraph {
    #[serde(rename = "항번호")]
    _number: String,
    #[serde(rename = "내용")]
    text: String,
    #[serde(rename = "호", default)]
    items: Vec<Item>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    #[serde(rename = "호번호")]
    _number: String,
    #[serde(rename = "내용")]
    text: String,
    #[serde(rename = "목", default)]
    details: Vec<Detail>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Detail {
    #[serde(rename = "목번호")]
    _number: String,
    #[serde(rename = "내용")]
    text: String,
}

impl Article {
    /// The article as it is printed, from its heading down to the remarks.
    pub fn lines(&self) -> String {
        let mut parts = vec![self.text.as_str()];
        for paragraph in &self.paragraphs {
            parts.push(&paragraph.text);
            for item in &paragraph.items {
                parts.push(&item.text);
                parts.extend(item.details.iter().map(|detail| detail.text.as_str()));
            }
        }
        parts.push(&self.remarks);
        parts.retain(|part| !part.trim().is_empty());
        parts.join("\n").replace("\r\n", "\n").replace('\r', "\n")
    }
}

#[derive(Deserialize)]
pub(crate) struct Addenda {
    #[serde(rename = "발췌")]
    pub excerpts: Vec<Excerpt>,
    #[serde(rename = "생략", default)]
    pub omitted: Option<Omitted>,
}

/// Rules left out of an answer that would have been too long.
#[derive(Deserialize)]
pub(crate) struct Omitted {
    #[serde(rename = "건수")]
    pub count: usize,
}

/// A transitional rule from an amendment made after the date that was asked about.
#[derive(Deserialize)]
pub(crate) struct Excerpt {
    #[serde(rename = "공포번호")]
    pub number: String,
    #[serde(rename = "공포일자")]
    pub promulgated: String,
    #[serde(rename = "내용")]
    pub text: String,
}

//! Save statute text from the Ministry of Government Legislation as an offline Journal source.
//!
//! The answer must name the law, the article and the date that were asked for, and a version in
//! force on that date. Anything else is refused, and no file is written.

mod input;
mod notes;
mod service;

pub use input::{ArticleNumber, Date};
pub use service::{ADDRESS, Row, Service, curl};

use input::same_name;
use serde::Serialize;
use service::{Answer, Article, Version};
use std::fmt;
use std::io::{self, Write};
use std::path::Path;

/// Names shown when none is the one that was typed.
const SIMILAR: usize = 20;

/// The service lists no more articles of one version than this.
const LISTED: usize = 100;

#[derive(Debug)]
pub enum Error {
    NoCurl,
    /// curl's exit code.
    Unreachable(Option<i32>),
    /// The HTTP status.
    Refused(String),
    /// The service says it could not look the law up.
    Failed,
    Unexpected(&'static str),
    TooMany(String, usize),
    /// The name nobody bears, and the laws whose names resemble it.
    UnknownLaw(String, Vec<Row>),
    Ambiguous(String, Vec<Row>),
    /// The name that was asked for and the one that came back.
    WrongLaw(String, String),
    NoArticle {
        law: String,
        article: ArticleNumber,
        in_force: Date,
        nearby: Vec<String>,
    },
    /// The law and the line that stands in place of the article.
    Deleted(String, String),
    /// The law and the day it first takes effect.
    NotYet(String, Option<Date>),
    /// The law and the day it was abolished.
    Abolished(String, Option<Date>),
    /// A law without effect today, though no act abolished it.
    Lapsed(String),
    /// The number of articles in a law too long to read whole.
    TooLong(usize),
    OutputExists(String),
    NoFolder(String),
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::NoCurl => f.write_str("curl을 찾지 못했습니다. curl을 설치한 뒤 다시 실행하세요."),
            Self::Unreachable(Some(28)) => {
                f.write_str("법제처 서비스가 제때 답하지 않았습니다. 잠시 뒤 다시 실행하세요.")
            }
            Self::Unreachable(code) => {
                f.write_str("법제처 서비스에 연결하지 못했습니다. 인터넷 연결을 확인하고 다시 실행하세요.")?;
                code.map_or(Ok(()), |code| write!(f, " (curl 오류 {code})"))
            }
            Self::Refused(status) => {
                write!(f, "법제처 서비스가 요청을 처리하지 못했습니다. 잠시 뒤 다시 실행하세요. (HTTP {status})")
            }
            Self::Failed => f.write_str(
                "법제처가 지금은 이 법을 확인할 수 없다고 답했습니다. 없는 법이라는 뜻은 아닙니다. 잠시 뒤 다시 실행하세요.",
            ),
            Self::Unexpected(what) => write!(
                f,
                "법제처의 답이 예상과 달라 저장하지 않았습니다. ({what}) 국가법령정보센터(www.law.go.kr)에서 직접 확인하세요."
            ),
            Self::TooMany(words, total) => {
                write!(f, "「{words}」 검색 결과가 {total}건이라 다 살펴볼 수 없습니다. 이름을 더 길게 쓰세요.")
            }
            Self::UnknownLaw(name, similar) => {
                write!(f, "이런 이름의 법령을 찾지 못했습니다: 「{name}」.")?;
                if similar.is_empty() {
                    f.write_str(" 정식 이름이나 이름에 든 낱말로 찾아보세요: journal-law --search <낱말>")
                } else {
                    f.write_str(" 비슷한 이름은 다음과 같습니다.")?;
                    similar.iter().take(SIMILAR).try_for_each(|row| write!(f, "\n  {row}"))?;
                    match similar.len().saturating_sub(SIMILAR) {
                        0 => Ok(()),
                        more => write!(f, "\n  외 {more}건"),
                    }
                }
            }
            Self::Ambiguous(name, laws) => {
                write!(f, "「{name}」에 맞는 법령이 여럿입니다. 하나를 골라 목록에 적힌 이름과 --id 번호를 함께 쓰세요.")?;
                laws.iter().try_for_each(|row| write!(f, "\n  {row}"))
            }
            Self::WrongLaw(asked, got) => {
                write!(f, "물은 법령은 「{asked}」인데 답한 법령은 「{got}」입니다. 이름을 확인하고 다시 실행하세요.")
            }
            Self::NoArticle { law, article, in_force, nearby } => {
                write!(f, "{in_force}에 시행된 「{law}」에 없는 조입니다: {article}.")?;
                if !nearby.is_empty() {
                    write!(f, " 가까운 조: {}.", nearby.join(", "))?;
                }
                f.write_str(" 번호가 맞다면 이 날짜 뒤에 생겼거나 그 전에 없어진 조일 수 있습니다.")
            }
            Self::Deleted(law, line) => write!(
                f,
                "삭제된 조입니다: 「{law}」 {line}\n삭제되기 전 조문은 --date에 그 전 날짜를 넣어 받으세요."
            ),
            Self::NotYet(law, first) => {
                write!(f, "그날에는 아직 시행되지 않은 법령입니다: 「{law}」.")?;
                if let Some(first) = first {
                    write!(f, " 시행일은 {first}입니다.")?;
                }
                f.write_str(" 그 전에 있던 같은 이름의 옛 법은 --search와 --old로 찾을 수 있습니다.")
            }
            Self::Abolished(law, day) => {
                write!(f, "그날에는 이미 폐지된 법령입니다: 「{law}」.")?;
                match day {
                    Some(day) => write!(f, " {day}에 효력을 잃었습니다. 그 전 조문은 --date에 더 이른 날짜를 넣어 받으세요."),
                    None => Ok(()),
                }
            }
            Self::Lapsed(law) => write!(
                f,
                "지금은 효력이 없는 법령입니다: 「{law}」. 유효기간이 끝난 법일 수 있습니다. 옛 조문은 --date에 날짜를 넣어 받으세요."
            ),
            Self::TooLong(count) => write!(
                f,
                "조문이 {count}개라 한꺼번에 받을 수 없습니다. --all은 조문이 {LISTED}개 이하인 법에만 쓸 수 있습니다. 필요한 조를 하나씩 받으세요."
            ),
            Self::NoFolder(path) => write!(f, "저장할 폴더가 없습니다: {path}"),
            Self::OutputExists(path) => {
                write!(f, "출력 파일이 이미 있습니다. 다른 경로를 지정하세요. {path}")
            }
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl Row {
    fn abolished(&self) -> bool {
        self.change.ends_with("폐지")
    }
}

/// One line of a list to choose from.
impl fmt::Display for Row {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.name)?;
        if let Some(short) = &self.short {
            write!(f, " (약칭 {short})")?;
        }
        let day = self.in_force.parse::<Date>().map_or(self.in_force.clone(), |day| day.to_string());
        let day = if self.abolished() { format!("{day} 폐지") } else { format!("시행 {day}") };
        write!(f, " · {} · {day} · --id {}", self.kind, self.serial)
    }
}

/// What the editor asked for. Without `article` it is the whole law, without `date` the law of today.
pub struct Request {
    pub name: String,
    pub article: Option<ArticleNumber>,
    pub date: Option<Date>,
    /// The serial number of any version, to choose between laws that share a name.
    pub id: Option<String>,
}

/// The `journal-document-text-v1` file.
#[derive(Debug, Serialize)]
pub struct Document {
    format: &'static str,
    kind: &'static str,
    pub name: String,
    /// Empty: there is no original file.
    sha256: &'static str,
    extractor: &'static str,
    source: Source,
    pub notes: Vec<String>,
    text: String,
}

#[derive(Debug, Serialize)]
struct Source {
    title: String,
    url: String,
    published: String,
    /// Empty: the service gives the day a version was promulgated and the day it took effect.
    modified: &'static str,
    version: String,
}

impl Document {
    pub fn version(&self) -> &str {
        &self.source.version
    }

    pub fn url(&self) -> &str {
        &self.source.url
    }
}

/// Laws whose name or abbreviation holds `words`, each once. `old` adds abolished and earlier ones.
pub fn search<S>(service: &mut Service<S>, words: &str, old: bool) -> Result<Vec<Row>, Error>
where
    S: FnMut(&str) -> Result<String, Error>,
{
    let rows = service.search(words, old)?;
    Ok(if old { latest(rows) } else { rows })
}

/// Read the text that `request` asks for. `tell` receives a line for the editor during a long read.
pub fn read<S>(
    service: &mut Service<S>,
    request: &Request,
    today: &Date,
    tell: impl Fn(&str),
) -> Result<Document, Error>
where
    S: FnMut(&str) -> Result<String, Error>,
{
    let law = find(service, request)?;
    let date = request.date.as_ref().unwrap_or(today);
    let article = request.article.map(ArticleNumber::key);
    let answer = service.on_date(&law.serial, date.key(), article.as_deref())?;
    let version = check(&answer, &law, request, date, today)?;
    let name = answer.former.as_ref().unwrap_or(&answer.law);
    let (articles, text) = match request.article {
        Some(number) => {
            let article = take(&answer, number)?;
            if article.deleted {
                return Err(Error::Deleted(name.clone(), one_line(&article.lines())));
            }
            (vec![(number, notes::marks(&answer, article))], article.lines())
        }
        None => whole(service, &law, &answer, version, date, tell)?,
    };
    let in_force = day(&version.in_force)?;
    let promulgated = day(&version.promulgated)?;
    let number = version.number.trim_start_matches('0');
    // Ministries change their names, so an older decree may belong to another one.
    let same_kind = version.serial == law.serial || law.kind == "법률";
    let kind = if same_kind { format!("{} ", law.kind) } else { String::new() };
    let place = request.article.map(|number| number.to_string());
    let title = place.as_ref().map_or(name.clone(), |place| format!("{name} {place}"));
    let heading =
        answer.article.as_ref().map(|article| article.title.trim()).filter(|title| !title.is_empty());
    Ok(Document {
        format: "journal-document-text-v1",
        kind: "law",
        name: title.clone(),
        sha256: "",
        extractor: concat!("journal-law ", env!("CARGO_PKG_VERSION")),
        source: Source {
            title: heading.map_or(title.clone(), |heading| format!("{title}({})", one_line(heading))),
            url: address(name, version, place.as_deref()),
            published: promulgated.to_string(),
            modified: "",
            version: format!("시행 {in_force} · {kind}제{number}호"),
        },
        notes: notes::notes(&answer, version, &request.name, law.short.as_deref(), today, &articles)?
            .iter()
            .map(|note| one_line(note))
            .collect(),
        text,
    })
}

/// The page takes names, titles and notes of one line only.
fn one_line(text: &str) -> String {
    text.split(char::is_control).map(str::trim).filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ")
}

/// The one law that bears the name, by its full name, its abbreviation or an earlier name.
fn find<S>(service: &mut Service<S>, request: &Request) -> Result<Row, Error>
where
    S: FnMut(&str) -> Result<String, Error>,
{
    let name = request.name.as_str();
    if let Some(serial) = &request.id {
        let info = service.info(serial)?;
        if !same_name(&info.name, name) && !same_name(info.present_name(), name) {
            return Err(Error::WrongLaw(name.to_owned(), info.name));
        }
        return Ok(Row {
            serial: serial.clone(),
            name: info.present_name().to_owned(),
            kind: info.kind,
            short: None,
            in_force: String::new(),
            promulgated: String::new(),
            change: String::new(),
        });
    }
    let current = service.search(name, false)?;
    let bears = |row: &&Row| {
        same_name(&row.name, name) || row.short.as_ref().is_some_and(|short| same_name(short, name))
    };
    let mut found: Vec<Row> = current.iter().filter(bears).cloned().collect();
    if !found.iter().any(|row| same_name(&row.name, name)) {
        // An abbreviation can also be the full name of an abolished law, or an earlier name of any law.
        let past = latest(service.search(name, true)?);
        for mut row in past.into_iter().filter(|row| same_name(&row.name, name)) {
            if !row.abolished() {
                row.name = service.info(&row.serial)?.present_name().to_owned();
                if found.iter().any(|law| same_name(&law.name, &row.name)) {
                    continue;
                }
            }
            found.push(row);
        }
    }
    match found.len() {
        0 => Err(Error::UnknownLaw(name.to_owned(), current)),
        1 => Ok(found.remove(0)),
        _ => Err(Error::Ambiguous(name.to_owned(), found)),
    }
}

/// The last version of each law. A law that was enacted again under the same name counts as another.
fn latest(mut rows: Vec<Row>) -> Vec<Row> {
    // An act can be abolished and enacted again on one day. The new one is the later.
    let key = |row: &Row| (row.promulgated.clone(), row.in_force.clone(), !row.abolished());
    rows.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| key(b).cmp(&key(a))));
    let mut laws: Vec<Row> = Vec::new();
    let mut later: Option<Row> = None;
    for row in rows {
        // One act can take effect on several days, and then has several rows.
        let same_law = later.as_ref().is_some_and(|later| {
            later.name == row.name
                && (!later.change.contains("제정") || later.promulgated == row.promulgated)
                && (later.abolished() || !row.abolished())
        });
        if !same_law {
            laws.push(row.clone());
        }
        later = Some(row);
    }
    laws
}

/// The version an answer speaks of, once the answer fits the question.
fn check<'a>(
    answer: &'a Answer,
    law: &Row,
    request: &Request,
    date: &Date,
    today: &Date,
) -> Result<&'a Version, Error> {
    if !same_name(&answer.law, &law.name) {
        return Err(Error::WrongLaw(law.name.clone(), answer.law.clone()));
    }
    let since = |version: &Option<Version>| version.as_ref().and_then(|version| day(&version.in_force).ok());
    match answer.outcome.as_deref() {
        None => {}
        Some("없음") => {
            let version = answer.version.as_ref().ok_or(Error::Unexpected("판이 없는 답"))?;
            let article = request.article.ok_or(Error::Unexpected("조문 목록이 없는 답"))?;
            let (law, nearby) = (answer.law.clone(), answer.nearby.clone());
            return Err(Error::NoArticle { law, article, in_force: day(&version.in_force)?, nearby });
        }
        Some("시행 전") => return Err(Error::NotYet(answer.law.clone(), since(&answer.first))),
        Some("폐지") => return Err(Error::Abolished(answer.law.clone(), since(&answer.last))),
        Some("확인 불가") => return Err(Error::Failed),
        Some(_) => return Err(Error::Unexpected("모르는 결과")),
    }
    let version = answer.version.as_ref().ok_or(Error::Unexpected("판이 없는 답"))?;
    let replaced = version.next.as_deref().and_then(|next| day(next).ok()).is_some_and(|next| next <= *date);
    let in_force = day(&version.in_force)?;
    if in_force > *date || replaced {
        return Err(Error::Unexpected("그날 시행되지 않은 판"));
    }
    match &answer.current {
        _ if in_force > *today => Ok(version),
        // From the day the present version took effect, no earlier one fits.
        Some(current) if !current.is(version) && (date == today || day(&current.in_force)? <= *date) => {
            Err(Error::Unexpected("현행과 다른 판, 컴퓨터 날짜도 확인하세요"))
        }
        Some(_) => Ok(version),
        None if answer.last.is_none() => Err(Error::Unexpected("현행 판이 없는 답")),
        None if date >= today => Err(Error::Lapsed(answer.law.clone())),
        None => Ok(version),
    }
}

/// The article in an answer, once it is the one that was asked for.
fn take(answer: &Answer, number: ArticleNumber) -> Result<&Article, Error> {
    let article = answer.article.as_ref().ok_or(Error::Unexpected("조문이 없는 답"))?;
    let heading: String = article.text.chars().filter(|c| !c.is_whitespace()).collect();
    let rest = heading.strip_prefix(&number.to_string());
    // `제7조의2` also starts with `제7조`. So does an untitled `제2조 의사는`, which is the right one.
    let branch = |rest: &str| {
        rest.strip_prefix('의').is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
    };
    if article.number != number.to_string() || rest.is_none_or(branch) {
        return Err(Error::Unexpected("다른 조의 답"));
    }
    if article.in_force > answer.date {
        return Err(Error::Unexpected("그날 시행되지 않은 조"));
    }
    Ok(article)
}

type Marked = Vec<(ArticleNumber, Vec<notes::Mark>)>;

/// Every article of the version, asked for one by one: the service has no request for all of them.
fn whole<S>(
    service: &mut Service<S>,
    law: &Row,
    list: &Answer,
    version: &Version,
    date: &Date,
    tell: impl Fn(&str),
) -> Result<(Marked, String), Error>
where
    S: FnMut(&str) -> Result<String, Error>,
{
    let listed = list.articles.as_deref().unwrap_or_default();
    if let Some(count) = list.count.filter(|count| *count > LISTED) {
        return Err(Error::TooLong(count));
    }
    if listed.is_empty() || list.count != Some(listed.len()) {
        return Err(Error::Unexpected("조문 수와 목록이 다른 답"));
    }
    let total = listed.len();
    tell(&format!("조문 {total}개를 하나씩 받습니다. 하나에 몇 초씩 걸립니다."));
    let (mut marked, mut texts) = (Vec::new(), Vec::new());
    for (index, listed) in listed.iter().enumerate() {
        let number = listed.number.parse().map_err(|()| Error::Unexpected("조 번호가 아닌 목록"))?;
        let mut ask = || service.on_date(&law.serial, date.key(), Some(&ArticleNumber::key(number)));
        // One lost answer should not cost the hundreds before it.
        let answer = ask().or_else(|error| match error {
            Error::Unreachable(_) | Error::Refused(_) => ask(),
            _ => Err(error),
        })?;
        if answer.outcome.is_some() || !answer.version.as_ref().is_some_and(|other| other.is(version)) {
            return Err(Error::Unexpected("도중에 판이 바뀐 답"));
        }
        let article = take(&answer, number)?;
        marked.push((number, notes::marks(&answer, article)));
        texts.push(article.lines());
        if (index + 1) % 20 == 0 {
            tell(&format!("{} / {total}", index + 1));
        }
    }
    Ok((marked, texts.join("\n\n")))
}

fn day(digits: &str) -> Result<Date, Error> {
    digits.parse().map_err(|()| Error::Unexpected("날짜가 아닌 날짜"))
}

/// The lasting address of one version, which opens at the article.
fn address(law: &str, version: &Version, article: Option<&str>) -> String {
    let law: String = law.chars().filter(|c| !c.is_whitespace()).collect();
    let version = format!("({},{},{})", version.in_force, version.number, version.promulgated);
    let article = article.map_or(String::new(), |article| format!("/{article}"));
    format!("https://www.law.go.kr/법령/{law}/{version}{article}")
}

/// Write `document` to `output`. An existing file is never replaced.
pub fn save(document: &Document, output: &Path) -> Result<(), Error> {
    let folder = output.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    serde_json::to_writer(&mut file, document).map_err(io::Error::from)?;
    file.write_all(b"\n")?;
    // The finished file appears only if the output name is still free.
    file.persist_noclobber(output).map_err(|failed| match failed.error.kind() {
        io::ErrorKind::AlreadyExists => Error::OutputExists(output.display().to_string()),
        _ => Error::Io(failed.error),
    })?;
    Ok(())
}

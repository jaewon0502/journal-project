//! What an editor must know before citing the text, in short Korean sentences.

use crate::service::{Addenda, Answer, Article, Looked, Version};
use crate::{ArticleNumber, Date, Error, day, same_name};

/// Fields of an answer that need no note.
const SILENT: [&str; 6] =
    ["안내", "법령ID", "기준일_이후_시행본_수", "요청_조문", "출처", "부칙_확인불가_사유"];

/// The field about parts of an article that take effect later.
const LATE: &str = "늦은_시행";

/// Transitional rules named in one note, and the characters quoted from each that names the article.
const ADDENDA: usize = 5;
const QUOTED: usize = 400;

/// Something in one article that calls for a look at the official page.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Ruling,
    /// A `[시행일]` mark: parts of the article take effect on different days, or for different people.
    Staged,
    Drawn,
    Picture,
    /// The article has its own effective day.
    Since,
    /// Parts were not yet in force on the day that was asked about.
    Late,
    /// The service adds a caution of its own.
    Caution,
    /// The answer has fields this program does not know.
    Unknown,
}

impl Kind {
    const ALL: [Self; 8] = [
        Self::Ruling,
        Self::Staged,
        Self::Drawn,
        Self::Picture,
        Self::Since,
        Self::Late,
        Self::Caution,
        Self::Unknown,
    ];

    fn warning(self) -> &'static str {
        match self {
            Self::Ruling => "헌법재판소 결정이 적혀 있습니다.",
            Self::Staged => "항이나 적용 대상에 따라 시행일이 다릅니다. 글 끝의 [시행일] 표시를 확인하세요.",
            Self::Drawn => "표나 계산식이 있습니다. 줄이 어긋나 보일 수 있으니 법령 화면에서 확인하세요.",
            Self::Picture => "그림으로 된 부분은 이 글에 나오지 않습니다. 법령 화면에서 확인하세요.",
            Self::Since => "이 조의 시행일은 법 전체의 시행일과 다릅니다.",
            Self::Late => "그날 아직 시행되지 않은 부분이 섞여 있습니다. 법령 화면에서 확인하세요.",
            Self::Caution => "법제처가 붙인 주의가 있습니다.",
            Self::Unknown => "이 프로그램이 모르는 항목이 답에 있었습니다. 법령 화면에서 확인하세요.",
        }
    }
}

/// A kind of mark and the service's own words about it, if there are any.
pub(crate) struct Mark(Kind, String);

pub(crate) fn marks(answer: &Answer, article: &Article) -> Vec<Mark> {
    let text = article.lines();
    let ruling =
        |remark: &&str| ["위헌", "헌법불합치", "헌법재판소"].iter().any(|word| remark.contains(word));
    let rulings = article.remarks.split_inclusive(']').map(str::trim).filter(ruling);
    let mut marks: Vec<Mark> = rulings.map(|remark| Mark(Kind::Ruling, remark.to_owned())).collect();
    if article.remarks.contains("[시행일") {
        marks.push(Mark(Kind::Staged, String::new()));
    }
    if text.contains(['┌', '│', '├', '┃', '┏']) {
        marks.push(Mark(Kind::Drawn, String::new()));
    }
    if text.to_lowercase().contains("<img") {
        marks.push(Mark(Kind::Picture, String::new()));
    }
    if answer.version.as_ref().is_some_and(|version| version.in_force != article.in_force) {
        let since = article.in_force.parse::<Date>().map_or(article.in_force.clone(), |day| day.to_string());
        marks.push(Mark(Kind::Since, since));
    }
    marks.extend(article.caution.iter().map(|caution| Mark(Kind::Caution, caution.clone())));
    for (name, value) in &answer.rest {
        if name == LATE {
            marks.push(Mark(Kind::Late, value.to_string()));
        } else if !SILENT.contains(&name.as_str()) {
            marks.push(Mark(Kind::Unknown, name.clone()));
        }
    }
    marks
}

pub(crate) fn notes(
    answer: &Answer,
    version: &Version,
    asked: &str,
    short: Option<&str>,
    today: &Date,
    articles: &[(ArticleNumber, Vec<Mark>)],
) -> Result<Vec<String>, Error> {
    let only = match articles {
        [(number, _)] if answer.article.is_some() => Some(*number),
        _ => None,
    };
    let mut notes = Vec::new();
    let in_force = day(&version.in_force)?;
    // A later act may not have its day yet.
    let next = version.next.as_deref().and_then(|next| day(next).ok());
    let asked_day = day(&answer.date)?;
    if asked_day > *today && in_force <= *today {
        notes.push(format!(
            "{asked_day} 전에 이 법이 다시 바뀔 수 있습니다. 이 글은 지금까지 공포된 법만 따랐습니다."
        ));
    }
    match &answer.current {
        _ if in_force > *today => notes.push(format!(
            "아직 시행되지 않은 법의 조문입니다. {in_force}에 시행될 예정이고, 그 전에 다시 바뀔 수 있습니다."
        )),
        Some(current) if current.is(version) => {
            match (&answer.coming, &next) {
                (Some(Looked::Found(0)), _) => {}
                (Some(Looked::Found(coming)), Some(next)) => notes.push(format!(
                    "이 법은 곧 바뀝니다. 공포됐지만 아직 시행되지 않은 개정이 {coming}건 있고, 가장 이른 시행일은 {next}입니다. 이 조문도 바뀌는지는 그날 날짜로 다시 받아 비교하세요."
                )),
                (Some(Looked::Found(coming)), None) => {
                    notes.push(format!("이 법에는 공포됐지만 아직 시행되지 않은 개정이 {coming}건 있습니다."));
                }
                _ => notes.push("이 법이 곧 바뀌는지는 법제처가 확인하지 못했습니다.".to_owned()),
            }
        }
        Some(current) => {
            let changed = next.map_or(String::new(), |next| format!("이 법은 {next}에 다시 바뀌었고, "));
            notes.push(format!(
                "옛 법의 조문입니다. {in_force}에 시행된 법에서 가져왔습니다. {changed}지금은 {}에 시행된 법을 씁니다. 문구가 그사이 바뀌었는지는 오늘 조문과 비교하세요.",
                day(&current.in_force)?
            ));
        }
        None => {
            let state = match answer.last.as_ref().filter(|last| last.abolishes()) {
                Some(last) => format!("{}에 폐지된 법령입니다.", day(&last.in_force)?),
                // The last version is an ordinary one, so its day is not the day the law ended.
                None => format!(
                    "지금은 효력이 없는 법령입니다. 폐지된 기록이 없어 유효기간이 끝난 법일 수 있습니다. {asked_day}에 효력이 있었는지는 법령 화면의 부칙에서 확인하세요."
                ),
            };
            notes.push(format!("{state} 이 글은 {in_force}에 시행된 옛 조문입니다."));
        }
    }
    // An older name may differ from the present one in its spaces alone.
    if let Some(former) = answer.former.as_ref().filter(|former| !same_name(former, &answer.law)) {
        notes.push(format!("그때 이름은 「{former}」이고, 지금 이름은 「{}」입니다.", answer.law));
    } else if !same_name(asked, &answer.law) && !short.is_some_and(|short| same_name(asked, short)) {
        notes.push(format!("「{asked}」의 지금 이름은 「{}」입니다.", answer.law));
    }
    // The page of a version prints the whole act, with parts that take effect later and no mark on them.
    if version.next.is_some()
        || answer.current.as_ref().is_some_and(|current| current.in_force > version.in_force)
    {
        notes.push(
            "법령 화면에는 더 나중에 시행되는 문구가 표시 없이 섞여 있을 수 있습니다. 이 글과 다르면 화면의 부칙에서 시행일을 확인하세요."
                .to_owned(),
        );
    }
    for kind in Kind::ALL {
        let mut found = Vec::new();
        for (number, marks) in articles {
            let mut own = marks.iter().filter(|mark| mark.0 == kind).map(|mark| mark.1.clone()).peekable();
            match only {
                Some(_) => found.extend(own),
                None => found.extend(own.peek().is_some().then(|| number.to_string())),
            }
        }
        if !found.is_empty() {
            found.retain(|detail| !detail.is_empty());
            let details = if found.is_empty() { String::new() } else { format!(" ({})", found.join(", ")) };
            notes.push(format!("{}{details}", kind.warning()));
        }
    }
    match &answer.addenda {
        Some(Looked::Found(addenda)) => transitional(addenda, only, &mut notes)?,
        _ => notes.push(
            "뒤에 이뤄진 개정의 부칙은 법제처가 확인하지 못했습니다. 옛 일을 다룬다면 법령 화면에서 부칙을 확인하세요."
                .to_owned(),
        ),
    }
    notes.push(match only {
        Some(number) => format!("{number}만 담은 파일입니다. 다른 조와 부칙, 별표는 없습니다."),
        None => "조문만 담은 파일입니다. 부칙과 별표, 장·절 제목은 없습니다.".to_owned(),
    });
    Ok(notes)
}

/// Rules from later amendments about which text applies to earlier cases.
fn transitional(
    addenda: &Addenda,
    only: Option<ArticleNumber>,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    let mut others = Vec::new();
    for excerpt in &addenda.excerpts {
        let promulgated = day(&excerpt.promulgated)?;
        // `제2조(이행강제금에 관한 적용례) 제33조의 …`: the first number is the rule's own.
        let (title, rule) = excerpt
            .text
            .split_once('(')
            .and_then(|(_, rest)| rest.split_once(')'))
            .unwrap_or(("제목 없음", &excerpt.text));
        if only.is_some_and(|number| names(title, number) || names(rule, number)) {
            let mut text: String = excerpt.text.chars().take(QUOTED).collect();
            if text.len() < excerpt.text.len() {
                text += "… (줄임)";
            }
            let act = excerpt.number.trim_start_matches('0');
            notes.push(format!(
                "{promulgated}에 공포된 개정(제{act}호)의 부칙에 이 조 번호가 나옵니다. {text}"
            ));
        } else {
            others.push(format!("{title} {promulgated}"));
        }
    }
    let omitted = addenda.omitted.as_ref().map_or(0, |omitted| omitted.count);
    let total = others.len() + omitted;
    if total > 0 {
        let further = if others.len() < addenda.excerpts.len() { "더 " } else { "" };
        let unread = match omitted {
            0 => String::new(),
            _ => format!(" 그중 {omitted}건은 법제처가 내용을 보내지 않아 살피지 못했습니다."),
        };
        others.truncate(ADDENDA);
        let titles = match total - others.len() {
            _ if others.is_empty() => String::new(),
            0 => format!(" ({})", others.join(", ")),
            more => format!(" ({} 외 {more}건)", others.join(", ")),
        };
        notes.push(format!(
            "뒤에 공포된 개정의 부칙에 적용례나 경과조치가 {total}건 {further}있습니다.{unread} 옛 일에 어느 조문을 쓰는지는 법령 화면의 부칙에서 확인하세요.{titles}"
        ));
    }
    Ok(())
}

/// Whether `text` names the article itself, not `제7조의2` when asked about `제7조`, nor `「다른 법」 제7조`.
fn names(text: &str, number: ArticleNumber) -> bool {
    let number = number.to_string();
    text.match_indices(&number).any(|(at, _)| {
        let rest = &text[at + number.len()..];
        if text[..at].trim_end().ends_with('」') {
            return false;
        }
        !rest.starts_with(|c: char| c == '의' || c.is_ascii_digit())
            || rest.strip_prefix('의').is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_digit()))
    })
}

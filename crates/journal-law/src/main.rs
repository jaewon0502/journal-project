use journal_law::{ArticleNumber, Date, Error, Request, Service, curl, read, save, search};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "법제처 국가법령정보센터에서 법령 조문을 받아 JSON 파일로 저장합니다.

사용법: journal-law <법령 이름> <조> [--date <날짜>] [--id <번호>] [-o <출력 경로>]
       journal-law <법령 이름> --all [--date <날짜>] [--id <번호>] [-o <출력 경로>]
       journal-law --search <낱말> [--old]
조는 7, 제7조, 7의2처럼 씁니다. 항이나 호는 따로 받을 수 없습니다.
--date에는 2005-01-01처럼 쓰고, 그날 시행되던 조문을 받습니다. 생략하면 오늘 시행 중인 조문입니다.
--all은 조문을 하나씩 모두 받습니다. 조문이 100개를 넘는 법에는 쓸 수 없습니다.
--search는 이름에 낱말이 든 법령의 목록만 보여 줍니다. --old를 붙이면 폐지된 법과 옛 이름도 찾습니다.
--id는 이름이 겹치는 법령을 목록의 번호로 고를 때 씁니다.
출력 경로를 생략하면 지금 폴더에 *.journal-source.json으로 저장합니다.
법령 이름과 조, 날짜, 낱말은 www.law.go.kr로 보냅니다.";

const WAIT: &str = "답이 오는 데 1분 넘게 걸리기도 합니다.";

enum Job {
    Search { words: String, old: bool },
    Read { request: Request, output: PathBuf },
}

fn main() -> ExitCode {
    let job = match arguments(std::env::args_os().skip(1)) {
        Ok(job) => job,
        Err(problem) => {
            eprintln!("{problem}{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&job) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run(job: &Job) -> Result<(), Error> {
    let mut service = Service(curl());
    match job {
        Job::Search { words, old } => {
            eprintln!("법제처(www.law.go.kr)에 보내는 말: {words}\n{WAIT}");
            let laws = search(&mut service, words, *old)?;
            if laws.is_empty() {
                return Err(Error::UnknownLaw(words.clone(), Vec::new()));
            }
            laws.iter().for_each(|law| println!("{law}"));
        }
        Job::Read { request, output } => {
            // Look before asking the service, and again when the file is written.
            if output.exists() {
                return Err(Error::OutputExists(output.display().to_string()));
            }
            if let Some(folder) = output.parent().filter(|p| !p.as_os_str().is_empty() && !p.is_dir()) {
                return Err(Error::NoFolder(folder.display().to_string()));
            }
            let today = Date::today();
            let article = request.article.map_or("모든 조문".to_owned(), |article| article.to_string());
            let date = request.date.as_ref().unwrap_or(&today);
            let id = request.id.as_ref().map_or(String::new(), |id| format!(" / {id}"));
            eprintln!("법제처(www.law.go.kr)에 보내는 말: {} / {article} / {date}{id}\n{WAIT}", request.name);
            let document = read(&mut service, request, &today, |line| eprintln!("{line}"))?;
            save(&document, output)?;
            println!("{}", output.display());
            println!("{}\n{}", document.version(), document.url());
            document.notes.iter().for_each(|note| println!("- {note}"));
        }
    }
    Ok(())
}

/// What to do, or a sentence about the argument that is wrong.
fn arguments(args: impl Iterator<Item = OsString>) -> Result<Job, String> {
    let (mut words, mut date, mut id, mut output) = (Vec::new(), None, None, None);
    let (mut all, mut old, mut list) = (false, false, false);
    let mut args = args.map(|arg| arg.into_string().map_err(|_| String::new()));
    while let Some(arg) = args.next().transpose()? {
        let slot = match arg.as_str() {
            "--all" => {
                all = true;
                continue;
            }
            "--old" => {
                old = true;
                continue;
            }
            "--search" => {
                list = true;
                continue;
            }
            "--date" => &mut date,
            "--id" => &mut id,
            "-o" | "--output" => &mut output,
            _ if arg.starts_with('-') => return Err(String::new()),
            _ => {
                words.push(arg);
                continue;
            }
        };
        if slot.replace(args.next().transpose()?.ok_or("")?).is_some() {
            return Err(String::new());
        }
    }
    if list {
        let words = words.join(" ").trim().to_owned();
        let alone = !all && date.is_none() && id.is_none() && output.is_none();
        return if alone && !words.is_empty() { Ok(Job::Search { words, old }) } else { Err(String::new()) };
    }
    if old {
        return Err(String::new());
    }
    let article = if all {
        None
    } else {
        let typed = words.pop().ok_or("")?;
        let article: Result<ArticleNumber, ()> = typed.parse();
        Some(article.map_err(|()| format!("조 번호를 알아볼 수 없습니다: {typed}\n\n"))?)
    };
    let date = date
        .map(|typed| typed.parse::<Date>().map_err(|()| format!("날짜를 알아볼 수 없습니다: {typed}\n\n")));
    let date = date.transpose()?;
    // A law name may come unquoted, as several words.
    let name = words.join(" ").trim().to_owned();
    if name.is_empty()
        || id.as_ref().is_some_and(|id| id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(String::new());
    }
    let output = output.map_or_else(|| default_output(&name, article, date.as_ref()), PathBuf::from);
    Ok(Job::Read { request: Request { name, article, date, id }, output })
}

/// `한국은행법 제7조 2005-01-01.journal-source.json` in the current folder.
fn default_output(name: &str, article: Option<ArticleNumber>, date: Option<&Date>) -> PathBuf {
    let mut parts = vec![name.replace(|c: char| r#"/\:*?"<>|"#.contains(c) || c.is_control(), " ")];
    parts.extend(article.map(|article| article.to_string()));
    parts.extend(date.map(|date| date.to_string()));
    Path::new(&format!("{}.journal-source.json", parts.join(" "))).to_owned()
}

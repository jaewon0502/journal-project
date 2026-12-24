use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "PDF의 물리 페이지별 원문과 SHA-256을 JSON 파일로 저장합니다.

사용법: journal-pdf <원본.pdf> [-o <출력 경로>]
출력 경로를 생략하면 PDF 옆에 *.journal-source.json으로 저장합니다.";

fn main() -> ExitCode {
    let Some((pdf, output)) = arguments() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let output = output.unwrap_or_else(|| pdf.with_extension("journal-source.json"));
    match journal_pdf::prepare(&pdf, &output, journal_pdf::pdftotext) {
        Ok(count) => {
            println!("{} ({count}쪽)", output.display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn arguments() -> Option<(PathBuf, Option<PathBuf>)> {
    let (mut pdf, mut output) = (None, None);
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let slot = if arg == "-o" || arg == "--output" {
            (&mut output, args.next()?)
        } else if arg.to_string_lossy().starts_with('-') {
            return None;
        } else {
            (&mut pdf, arg)
        };
        if slot.0.replace(PathBuf::from(slot.1)).is_some() {
            return None;
        }
    }
    Some((pdf?, output))
}

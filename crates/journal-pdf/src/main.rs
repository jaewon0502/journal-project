use journal_pdf::{BUILTIN, layout_text, pdftotext, pdftotext_version, prepare};
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "PDF의 물리 페이지별 원문과 SHA-256을 JSON 파일로 저장합니다.

사용법: journal-pdf <원본.pdf> [-o <출력 경로>] [--builtin]
출력 경로를 생략하면 PDF 옆에 *.journal-source.json으로 저장합니다.
--builtin을 붙이면 Poppler 없이 읽고, 글자가 빠지거나 틀릴 수 있는 파일은 저장하지 않습니다.
이때는 숫자에 붙은 각주 번호와 지수를 가려내지 않습니다. 번호가 수치 자리에 올 수 있으니 원본 PDF와 대조하세요.
다른 그림에 가려졌거나 흰색이라 화면에 보이지 않는 글자는 가려내지 못하고 본문에 넣습니다.";

fn main() -> ExitCode {
    let Some((pdf, output, builtin)) = arguments() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let output = output.unwrap_or_else(|| pdf.with_extension("journal-source.json"));
    let prepared = if builtin {
        prepare(&pdf, &output, BUILTIN, |data| Ok((layout_text(data)?, Vec::new())))
    } else {
        pdftotext_version().and_then(|version| prepare(&pdf, &output, &version, pdftotext))
    };
    match prepared {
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

/// The PDF, the output path and whether to use the built-in reader.
fn arguments() -> Option<(PathBuf, Option<PathBuf>, bool)> {
    let (mut pdf, mut output, mut builtin) = (None, None, false);
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--builtin" {
            builtin = true;
            continue;
        }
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
    Some((pdf?, output, builtin))
}

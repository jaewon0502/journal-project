use journal_hwp::prepare;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "한글 문서(HWP 5.x, HWPX)의 본문과 표, SHA-256을 JSON 파일로 저장합니다.

사용법: journal-hwp <원본.hwp 또는 원본.hwpx> [-o <출력 경로>]
출력 경로를 생략하면 원본 옆에 *.hwp.journal-source.json으로 저장합니다.
표는 한 행을 한 줄로 적고 칸 사이에 탭을 넣습니다. 합친 칸의 제목은 걸친 칸마다 다시 적고, 긴 이름은 …로 줄입니다.
글자가 빠지거나 틀릴 수 있는 파일은 저장하지 않습니다.
한글 문서에는 쪽 정보가 없으므로 쪽 번호는 원본에서 확인하세요.
그림에 가려진 글자는 가려내지 못하고 본문에 그대로 넣습니다.";

fn main() -> ExitCode {
    let Some((input, output)) = arguments() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let output = output.unwrap_or_else(|| {
        // Keep the extension: the PDF of the same document usually has the same name.
        let mut name = input.clone().into_os_string();
        name.push(".journal-source.json");
        name.into()
    });
    match prepare(&input, &output) {
        Ok(read) => {
            println!("{} ({}줄)", output.display(), read.text.lines().count());
            for note in read.notes {
                println!("- {note}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// The document and the output path.
fn arguments() -> Option<(PathBuf, Option<PathBuf>)> {
    let (mut input, mut output) = (None, None);
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let slot = if arg == "-o" || arg == "--output" {
            (&mut output, args.next()?)
        } else if arg.to_string_lossy().starts_with('-') {
            return None;
        } else {
            (&mut input, arg)
        };
        if slot.0.replace(PathBuf::from(slot.1)).is_some() {
            return None;
        }
    }
    Some((input?, output))
}

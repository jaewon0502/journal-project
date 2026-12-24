//! The command and the file that it writes.

mod build;

use build::*;
use journal_hwp::{Error, prepare};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{fs, str};

fn run(args: &[&Path]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_journal-hwp")).args(args).output().unwrap()
}

fn files(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<_> = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect();
    found.sort();
    found
}

#[test]
fn writes_the_common_format_and_never_replaces_a_file() {
    let content = [line("첫 줄"), Para(0, vec![Part::Picture]), line("끝")];
    for (kind, data) in [("hwp", hwp::file(&content)), ("hwpx", hwpx::file(&content))] {
        let folder = tempfile::tempdir().unwrap();
        let name = format!("보도 자료.{kind}");
        let input = folder.path().join(&name);
        fs::write(&input, &data).unwrap();
        let result = run(&[&input]);
        assert!(result.status.success(), "{}", str::from_utf8(&result.stderr).unwrap());
        assert!(str::from_utf8(&result.stdout).unwrap().contains("그림 1개"), "{result:?}");

        let output = folder.path().join(format!("{name}.journal-source.json"));
        let source: Value = serde_json::from_slice(&fs::read(&output).unwrap()).unwrap();
        let hash = source["sha256"].as_str().unwrap();
        assert!(hash.len() == 64 && hash.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')), "{hash}");
        assert_eq!(
            source,
            json!({
                "format": "journal-document-text-v1",
                "kind": kind,
                "name": name,
                "sha256": hash,
                "extractor": concat!("journal-hwp ", env!("CARGO_PKG_VERSION")),
                "source": {"title": "", "url": "", "published": "", "modified": "", "version": ""},
                "notes": ["그림 1개는 읽지 않았습니다. 그림 속 글자는 원본에서 확인하세요."],
                "text": "첫 줄\n\n끝",
            })
        );

        let existing = folder.path().join("existing.json");
        fs::write(&existing, "keep me").unwrap();
        let result = run(&[&input, Path::new("--output"), &existing]);
        assert_eq!(result.status.code(), Some(1));
        assert!(str::from_utf8(&result.stderr).unwrap().contains("이미 있습니다"));
        assert_eq!(fs::read(&existing).unwrap(), b"keep me");
        assert!(matches!(prepare(&input, &output), Err(Error::OutputExists(_))));
        let mut expected = vec![input, output, existing];
        expected.sort();
        assert_eq!(files(folder.path()), expected);
    }
}

#[test]
fn hashes_the_original_file() {
    let folder = tempfile::tempdir().unwrap();
    let (input, output) = (folder.path().join("a.hwpx"), folder.path().join("a.json"));
    let data = hwpx::file(&[line("본문")]);
    fs::write(&input, &data).unwrap();
    prepare(&input, &output).unwrap();
    let source: Value = serde_json::from_slice(&fs::read(&output).unwrap()).unwrap();
    use sha2::Digest;
    let hash: String = sha2::Sha256::digest(&data).iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(source["sha256"], hash);
}

#[test]
fn unusable_files_leave_nothing_behind() {
    let mut cut = hwp::file(&[line("본문")]);
    cut.truncate(cut.len() / 2);
    for data in [vec![], b"not HWP".to_vec(), cut, hwp::file(&[line("")]), hwpx::file(&[line(" ")])] {
        let folder = tempfile::tempdir().unwrap();
        let input = folder.path().join("source.hwp");
        fs::write(&input, data).unwrap();
        let result = run(&[&input, Path::new("-o"), &folder.path().join("requested.json")]);
        assert_eq!(result.status.code(), Some(1));
        assert!(!result.stderr.is_empty() && result.stdout.is_empty());
        assert_eq!(files(folder.path()), [input]);
    }
}

#[test]
fn explains_itself_when_called_wrongly() {
    for args in [&[][..], &["a.hwp", "b.hwp"], &["a.hwp", "-o"], &["--unknown"]] {
        let args: Vec<_> = args.iter().map(Path::new).collect();
        let result = run(&args);
        assert_eq!(result.status.code(), Some(2));
        assert!(str::from_utf8(&result.stderr).unwrap().contains("사용법"));
    }
}

//! The command itself, with a stand-in for curl. Nothing here reaches the network.
#![cfg(unix)]

use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};
use std::{fs, str};

/// A folder with a `curl` that keeps its arguments and answers with `script`.
fn folder(script: &str) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    let bin = folder.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let answers: Value = serde_json::from_str(include_str!("answers.json")).unwrap();
    for (file, name) in [("search", "search 근로기준법"), ("article", "286771 20190716 76의2")] {
        let content = json!([{"type": "text", "text": answers[name].to_string()}]);
        let answer = json!({"jsonrpc": "2.0", "id": 1, "result": {"content": content}});
        fs::write(bin.join(file), answer.to_string()).unwrap();
    }
    let curl = bin.join("curl");
    fs::write(&curl, format!("#!/bin/sh\ncd \"$(dirname \"$0\")\"\necho $* >> asked\n{script}\n")).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    folder
}

const ANSWERING: &str =
    r#"case "$(cat)" in *get_law_as_of_date*) cat article ;; *) cat search ;; esac; printf '\n200'"#;

fn run(folder: &Path, args: &[&str]) -> Output {
    let path = format!("{}:/usr/bin:/bin", folder.join("bin").display());
    Command::new(env!("CARGO_BIN_EXE_journal-law"))
        .current_dir(folder)
        .env("PATH", path)
        .args(args)
        .output()
        .unwrap()
}

/// Everything in the folder but the stand-in.
fn files(folder: &Path) -> Vec<String> {
    let names = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap());
    names.filter(|name| name != "bin").collect()
}

#[test]
fn saves_beside_the_editor_and_shows_the_cautions() {
    let folder = folder(ANSWERING);
    let args = ["근로기준법", "제76조의2", "--date", "2019-07-16"];
    let result = run(folder.path(), &args);
    let (shown, told) = (str::from_utf8(&result.stdout).unwrap(), str::from_utf8(&result.stderr).unwrap());
    assert!(result.status.success(), "{told}");
    assert_eq!(
        told,
        "법제처(www.law.go.kr)에 보내는 말: 근로기준법 / 제76조의2 / 2019-07-16\n답이 오는 데 1분 넘게 걸리기도 합니다.\n"
    );
    let name = "근로기준법 제76조의2 2019-07-16.journal-source.json";
    assert!(shown.starts_with(&format!("{name}\n시행 2019-07-16 · 법률 제16270호\nhttps://")), "{shown}");
    assert!(shown.contains("\n- 옛 법의 조문입니다."), "{shown}");
    assert_eq!(files(folder.path()), [name]);
    let asked = fs::read_to_string(folder.path().join("bin/asked")).unwrap();
    assert_eq!(asked.lines().count(), 2, "{asked}");
    assert!(
        asked.lines().all(|line| line.starts_with("-q ") && line.ends_with(" https://www.law.go.kr/lawmcp"))
    );
    assert!(asked.lines().all(|line| line.contains(" --max-filesize ") && !line.contains("--location")));

    // The second run stops before it asks anything.
    let again = run(folder.path(), &args);
    assert!(
        !again.status.success()
            && str::from_utf8(&again.stderr).unwrap().starts_with("출력 파일이 이미 있습니다.")
    );
    assert_eq!(fs::read_to_string(folder.path().join("bin/asked")).unwrap(), asked);
}

#[test]
fn an_unquoted_name_is_one_name() {
    let folder = folder("exit 6");
    let result = run(folder.path(), &["국경일에", "관한", "법률", "2", "--date", "20200101"]);
    let told = str::from_utf8(&result.stderr).unwrap();
    assert!(
        told.starts_with("법제처(www.law.go.kr)에 보내는 말: 국경일에 관한 법률 / 제2조 / 2020-01-01\n"),
        "{told}"
    );
}

#[test]
fn a_service_that_is_down_leaves_nothing_behind() {
    for (script, words) in [
        ("exit 6", "연결하지 못했습니다."),
        ("exit 28", "제때 답하지 않았습니다."),
        ("exit 63", "(너무 긴 답)"),
        ("cat > /dev/null; printf 'busy\\n503'", "(HTTP 503)"),
        ("cat > /dev/null; printf '<html></html>\\n200'", "예상과 달라 저장하지 않았습니다."),
    ] {
        let folder = folder(script);
        let result = run(folder.path(), &["근로기준법", "54", "-o", "out.json"]);
        let told = str::from_utf8(&result.stderr).unwrap();
        assert_eq!(result.status.code(), Some(1));
        assert!(told.starts_with("법제처(www.law.go.kr)에 보내는 말: ") && told.contains(words), "{told}");
        assert!(files(folder.path()).is_empty());
    }
}

#[test]
fn a_missing_folder_is_told_before_asking() {
    let folder = folder(ANSWERING);
    let result = run(folder.path(), &["근로기준법", "54", "-o", "none/out.json"]);
    assert_eq!(str::from_utf8(&result.stderr).unwrap(), "저장할 폴더가 없습니다: none\n");
    assert!(!folder.path().join("bin/asked").exists());
}

#[test]
fn lists_names_only() {
    let folder = folder(ANSWERING);
    let result = run(folder.path(), &["--search", "근로기준법"]);
    let shown = "근로기준법 · 법률 · 시행 2026-12-10 · --id 286771\n근로기준법 시행령 · 대통령령 · 시행 2026-12-08 · --id 292561\n";
    assert_eq!(str::from_utf8(&result.stdout).unwrap(), shown);
    assert!(files(folder.path()).is_empty());
}

#[test]
fn a_question_it_cannot_read_is_not_sent() {
    let folder = folder(ANSWERING);
    for args in [
        &[][..],
        &["근로기준법"],
        &["7"],
        &["근로기준법", "제7조제2항"],
        &["근로기준법", "7", "--date", "2005-02-30"],
        &["근로기준법", "7", "--date"],
        &["근로기준법", "7", "--id", "없음"],
        &["근로기준법", "7", "--old"],
        &["근로기준법", "7", "-o", "a", "-o", "b"],
        &["근로기준법", "7", "--fast"],
        &["--search"],
        &["--search", "근로", "--all"],
    ] {
        assert_eq!(run(folder.path(), args).status.code(), Some(2), "{args:?}");
    }
    assert!(!folder.path().join("bin/asked").exists());
}

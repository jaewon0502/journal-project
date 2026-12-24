//! docs/reader/third-party-licenses.txt: the licences of the code inside journal-core.js.

use serde_json::Value;
use std::collections::BTreeSet;
use std::error::Error;
use std::fmt::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::{env, fs};

const TARGET: &str = "wasm32-unknown-unknown";
/// The parts of the standard library that the Rust project wrote itself.
const IN_TREE: [&str; 14] = [
    "alloc",
    "compiler_builtins",
    "core",
    "panic_abort",
    "panic_unwind",
    "proc_macro",
    "rustc_std_workspace_alloc",
    "rustc_std_workspace_core",
    "rustc_std_workspace_std",
    "std",
    "std_detect",
    "sysroot",
    "test",
    "unwind",
];

struct Package {
    name: String,
    version: String,
    license: String,
    address: String,
    /// Names and contents of the licence files.
    texts: Vec<(String, String)>,
}

/// List the licences of the packages with these ids and of the standard library in `module`.
pub fn text(root: &Path, ids: &BTreeSet<String>, module: &[u8]) -> Result<String, Box<dyn Error>> {
    Ok(render(&packages(root, ids)?, &standard_library(root, module)?))
}

fn packages(root: &Path, ids: &BTreeSet<String>) -> Result<Vec<Package>, Box<dyn Error>> {
    let cargo = env::var_os("CARGO").unwrap_or("cargo".into());
    let arguments = ["metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET];
    let metadata: Value = serde_json::from_str(&run(root, Command::new(cargo).args(arguments))?)?;
    let mut found = Vec::new();
    for package in metadata["packages"].as_array().into_iter().flatten() {
        let field = |name: &str| package[name].as_str().unwrap_or_default().to_owned();
        // The crates of this repository have no source.
        if package["source"].is_null() || !ids.contains(&field("id")) {
            continue;
        }
        let folder = Path::new(package["manifest_path"].as_str().unwrap_or_default()).with_file_name("");
        let mut texts = Vec::new();
        for file in fs::read_dir(&folder)? {
            let file = file?;
            let name = file.file_name().to_string_lossy().into_owned();
            let named = ["LICENSE", "LICENCE", "COPYING", "UNLICENSE", "NOTICE", "COPYRIGHT"]
                .iter()
                .any(|start| name.to_uppercase().starts_with(start));
            if file.file_type()?.is_file() && (named || name == field("license_file")) {
                texts.push((name, tidy(&String::from_utf8_lossy(&fs::read(file.path())?))));
            }
        }
        texts.sort();
        found.push(Package {
            name: field("name"),
            version: field("version"),
            license: field("license"),
            address: field("repository"),
            texts,
        });
    }
    found.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));
    Ok(found)
}

/// Read the list that comes with the compiler. It covers more systems than this one.
fn standard_library(root: &Path, module: &[u8]) -> Result<Vec<Package>, Box<dyn Error>> {
    let rustc = || Command::new(env::var_os("RUSTC").unwrap_or("rustc".into()));
    let sysroot = run(root, rustc().args(["--print", "sysroot"]))?;
    let version = run(root, rustc().arg("--version"))?;
    let documents = Path::new(sysroot.trim()).join("share/doc/rust");
    let list = fs::read_to_string(documents.join("COPYRIGHT-library.html"))?;
    let (own, others) =
        list.split_once("<h2 id=\"out-of-tree-dependencies\">").ok_or("the list of the compiler changed")?;
    let own = own.split_once("<h2 id=\"in-tree-files\">").ok_or("the list of the compiler changed")?.1;
    let own: Vec<_> = own.split("</p>").skip(1).map(words).filter(|line| !line.is_empty()).collect();
    let own = own.join("\n");
    let mut texts = vec![("COPYRIGHT-library.html".to_owned(), own.clone())];
    for file in fs::read_dir(documents.join("licenses"))? {
        let path = file?.path();
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        if own.split([' ', '\n', '(', ')']).any(|word| word == name) {
            texts.push((name, tidy(&fs::read_to_string(path)?)));
        }
    }
    texts[1..].sort();
    let mut found = vec![Package {
        name: "Rust 표준 라이브러리".into(),
        version: version.split(' ').nth(1).unwrap_or_default().into(),
        license: "Apache-2.0 OR MIT".into(),
        address: "https://github.com/rust-lang/rust".into(),
        texts,
    }];

    let mut crates = BTreeSet::new();
    for file in fs::read_dir(Path::new(sysroot.trim()).join(format!("lib/rustlib/{TARGET}/lib")))? {
        let name = file?.file_name().to_string_lossy().into_owned();
        if let Some((name, _)) = name.strip_prefix("lib").and_then(|name| name.rsplit_once('-')) {
            crates.insert(name.to_owned());
        }
    }
    let listed: Vec<_> = others.split("<h3>").skip(1).filter_map(listed_package).collect();
    for name in crates.iter().filter(|name| !IN_TREE.contains(&name.as_str())) {
        let is_known = listed.iter().any(|package| package.name.replace('-', "_") == *name);
        // Every function of a crate has its name in the module before wasm-bindgen reads it.
        let symbol = format!("_{}{name}", name.len());
        if !is_known && module.windows(symbol.len()).any(|part| part == symbol.as_bytes()) {
            return Err(format!("the compiler lists no licence for {name}").into());
        }
    }
    found.extend(listed.into_iter().filter(|package| crates.contains(&package.name.replace('-', "_"))));
    Ok(found)
}

/// Read `📦 name-1.0.0</h3>` and what follows up to the next package.
fn listed_package(part: &str) -> Option<Package> {
    let (title, rest) = part.split_once("</h3>")?;
    let (name, version) = title.split_whitespace().last()?.rsplit_once('-')?;
    let after = |start: &str, end: &str| Some(rest.split_once(start)?.1.split_once(end)?.0);
    let texts = rest.split("<summary><code>").skip(1).filter_map(|file| {
        let (name, rest) = file.split_once("</code>")?;
        Some((name.to_owned(), tidy(&unescape(rest.split_once("<pre>")?.1.split_once("</pre>")?.0))))
    });
    Some(Package {
        name: name.to_owned(),
        version: version.to_owned(),
        license: words(after("<b>License:</b>", "</p>")?),
        address: words(after("<b>URL:</b>", "</p>")?),
        texts: texts.collect(),
    })
}

/// The words of a piece of HTML without its tags.
fn words(html: &str) -> String {
    let text: String =
        html.split('<').map(|part| part.split_once('>').map_or(part, |(_, text)| text)).collect();
    unescape(&text).split_whitespace().collect::<Vec<_>>().join(" ")
}

fn unescape(text: &str) -> String {
    let text = text.replace("&#34;", "\"").replace("&#39;", "'").replace("&#60;", "<").replace("&#62;", ">");
    text.replace("&#38;", "&")
}

/// Leave out what differs only between editors, so that equal texts are printed once.
fn tidy(text: &str) -> String {
    let lines: Vec<_> = text.trim_start_matches('\u{feff}').lines().map(str::trim_end).collect();
    lines.join("\n").trim_matches('\n').to_owned()
}

fn run(root: &Path, command: &mut Command) -> Result<String, Box<dyn Error>> {
    let output = command.current_dir(root).stderr(Stdio::inherit()).output()?;
    if !output.status.success() {
        return Err(format!("{command:?} failed").into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

fn render(packages: &[Package], library: &[Package]) -> String {
    let mut texts: Vec<&str> = Vec::new();
    // The mark at the start keeps a browser from guessing another encoding for a local file.
    let mut page = "\u{feff}journal-core.js에 들어 있는 외부 코드의 라이선스\n\n\
        이 파일은 cargo xtask core가 만듭니다. 직접 고치지 마세요.\n\
        내용이 같은 전문은 한 번만 싣고 번호로 가리킵니다.\n"
        .to_owned();
    let headings = [
        format!("Rust 패키지 {}개", packages.len()),
        "Rust 표준 라이브러리와 그 안의 패키지. 여러 판이 있으면 모두 적습니다.".to_owned(),
    ];
    for (heading, list) in headings.iter().zip([packages, library]) {
        let _ = write!(page, "\n{}\n{heading}\n", "=".repeat(80));
        for Package { name, version, license, address, texts: files } in list {
            let _ = write!(page, "\n{name} {version}\n  라이선스: {license}\n  주소: {address}\n  전문: ");
            let mut places = Vec::new();
            for (file, text) in files {
                let place = texts.iter().position(|known| known == text).unwrap_or(texts.len());
                if place == texts.len() {
                    texts.push(text);
                }
                places.push(format!("[{}] {file}", place + 1));
            }
            page += &match places.is_empty() {
                true => "패키지에 라이선스 파일이 없습니다. 위의 표기와 주소를 보세요.\n".to_owned(),
                false => places.join(", ") + "\n",
            };
        }
    }
    for (i, text) in texts.iter().enumerate() {
        let _ = write!(page, "\n{}\n[{}]\n\n{text}\n", "=".repeat(80), i + 1);
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(name: &str, texts: &[(&str, &str)]) -> Package {
        Package {
            name: name.into(),
            version: "1.2.3".into(),
            license: "MIT".into(),
            address: format!("https://example.org/{name}"),
            texts: texts.iter().map(|(file, text)| (file.to_string(), text.to_string())).collect(),
        }
    }

    #[test]
    fn equal_texts_are_printed_once_and_a_missing_file_is_named() {
        let first = package("first", &[("LICENSE", "Copyright A"), ("NOTICE", "Thanks")]);
        let second = package("second", &[("COPYING", "Copyright A")]);
        let page = render(&[first, second], &[package("bare", &[])]);
        for part in [
            "Rust 패키지 2개\n",
            "\nfirst 1.2.3\n  라이선스: MIT\n  주소: https://example.org/first\n  전문: [1] LICENSE, [2] NOTICE\n",
            "\nsecond 1.2.3\n  라이선스: MIT\n  주소: https://example.org/second\n  전문: [1] COPYING\n",
            "\nbare 1.2.3\n  라이선스: MIT\n  주소: https://example.org/bare\n  전문: 패키지에 라이선스 파일이 없습니다.",
        ] {
            assert!(page.contains(part), "{part}\n{page}");
        }
        assert_eq!(page.matches("Copyright A").count(), 1);
    }

    #[test]
    fn a_library_crate_without_a_licence_stops_the_build() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let library = standard_library(root, b"").unwrap();
        assert!(library[0].texts.iter().any(|(name, text)| name == "MIT" && text.contains("Permission")));
        let memory = library.iter().find(|package| package.name == "dlmalloc").unwrap();
        assert!(memory.texts.iter().any(|(_, text)| text.contains("Alex Crichton")), "{:?}", memory.texts);
        // The compiler builds this crate but leaves it out of its list.
        let error = standard_library(root, b"_RNvCs1_9addr2line4find").err().unwrap();
        assert_eq!(error.to_string(), "the compiler lists no licence for addr2line");
    }
}

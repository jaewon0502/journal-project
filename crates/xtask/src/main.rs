//! `cargo xtask core` builds docs/reader/journal-core.js, the Rust readers as one
//! classic script, and the licence texts of the code inside it. `cargo xtask core --check`
//! fails when one of the two files is out of date.

mod licenses;

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::Value;
use std::collections::BTreeSet;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, fs};
use wasm_bindgen_cli_support::Bindgen;

const OUTPUT: &str = "docs/reader/journal-core.js";
const LICENSES: &str = "docs/reader/third-party-licenses.txt";
/// Chrome compiles no more than this synchronously on the main thread.
const SYNC_LIMIT: usize = 8 << 20;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let check = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["core"] => false,
        ["core", "--check"] => true,
        _ => return Err("usage: cargo xtask core [--check]".into()),
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize()?;
    let (module, packages) = wasm(&root)?;
    let licenses = licenses::text(&root, &packages, &fs::read(&module)?)?;
    for (output, text) in [(OUTPUT, core(&root, &module)?), (LICENSES, licenses)] {
        let path = root.join(output);
        if !check {
            fs::write(path, text)?;
        } else if fs::read(path).ok().as_deref() != Some(text.as_bytes()) {
            return Err(format!("{output} is out of date. Run `cargo xtask core`.").into());
        }
    }
    Ok(())
}

fn core(root: &Path, module: &Path) -> Result<String, Box<dyn Error>> {
    let mut output = Bindgen::new()
        .input_path(module)
        .no_modules(true)?
        .no_modules_global("bindings")?
        .omit_default_module_path(true)
        .typescript(false)
        .remove_name_section(true)
        .remove_producers_section(true)
        .generate_output()?;
    let bytes = output.wasm_mut().emit_wasm();
    if bytes.len() > SYNC_LIMIT {
        return Err(format!("{} bytes of WebAssembly, more than Chrome starts at once", bytes.len()).into());
    }
    let page = fs::read_to_string(root.join("crates/journal-wasm/core.js"))?;
    Ok(page.replace("@GLUE@", output.js().trim()).replace("@WASM@", &STANDARD.encode(bytes)))
}

/// Compile the readers. Panic messages name source files, so the paths of this
/// computer are left out to give the same bytes on every Mac. Linux gives others.
/// Return the module and the ids of the packages compiled for it, without those that
/// only run during the build.
fn wasm(root: &Path) -> Result<(PathBuf, BTreeSet<String>), Box<dyn Error>> {
    let home =
        env::var_os("CARGO_HOME").map(PathBuf::from).or(env::home_dir().map(|home| home.join(".cargo")));
    let flags = home.map(|home| format!("--remap-path-prefix={}=cargo", home.display())).unwrap_or_default();
    let built = Command::new(env::var_os("CARGO").unwrap_or("cargo".into()))
        .args(["build", "--quiet", "--locked", "--profile", "wasm", "--package", "journal-wasm"])
        .args(["--target", "wasm32-unknown-unknown", "--target-dir", "target"])
        .args(["--message-format", "json-render-diagnostics"])
        .env("CARGO_ENCODED_RUSTFLAGS", flags)
        .current_dir(root)
        .stderr(Stdio::inherit())
        .output()?;
    if !built.status.success() {
        return Err("the WebAssembly build failed".into());
    }
    let folder = root.join("target/wasm32-unknown-unknown/wasm");
    let mut packages = BTreeSet::new();
    for line in str::from_utf8(&built.stdout)?.lines() {
        let message: Value = serde_json::from_str(line)?;
        let mut files = message["filenames"].as_array().into_iter().flatten().filter_map(Value::as_str);
        if message["reason"] == "compiler-artifact" && files.any(|file| Path::new(file).starts_with(&folder))
        {
            packages.extend(message["package_id"].as_str().map(str::to_owned));
        }
    }
    Ok((folder.join("journal_wasm.wasm"), packages))
}

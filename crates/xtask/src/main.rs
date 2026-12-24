//! `cargo xtask core` builds docs/reader/journal-core.js, the Rust readers as one
//! classic script. `cargo xtask core --check` fails when that file is out of date.

use base64::{Engine, engine::general_purpose::STANDARD};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};
use wasm_bindgen_cli_support::Bindgen;

const OUTPUT: &str = "docs/reader/journal-core.js";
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
    let (script, path) = (core(&root)?, root.join(OUTPUT));
    if !check {
        fs::write(path, script)?;
    } else if fs::read(path).ok().as_deref() != Some(script.as_bytes()) {
        return Err(format!("{OUTPUT} is out of date. Run `cargo xtask core`.").into());
    }
    Ok(())
}

fn core(root: &Path) -> Result<String, Box<dyn Error>> {
    let mut output = Bindgen::new()
        .input_path(wasm(root)?)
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
fn wasm(root: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let home =
        env::var_os("CARGO_HOME").map(PathBuf::from).or(env::home_dir().map(|home| home.join(".cargo")));
    let flags = home.map(|home| format!("--remap-path-prefix={}=cargo", home.display())).unwrap_or_default();
    let built = Command::new(env::var_os("CARGO").unwrap_or("cargo".into()))
        .args(["build", "--quiet", "--locked", "--profile", "wasm", "--package", "journal-wasm"])
        .args(["--target", "wasm32-unknown-unknown", "--target-dir", "target"])
        .env("CARGO_ENCODED_RUSTFLAGS", flags)
        .current_dir(root)
        .status()?;
    if !built.success() {
        return Err("the WebAssembly build failed".into());
    }
    Ok(root.join("target/wasm32-unknown-unknown/wasm/journal_wasm.wasm"))
}

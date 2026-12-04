//! Until laravel-rust-mobile is on crates.io, `init` vendors it into the app. A CLI built in this
//! repository embeds the crate and the config crate it depends on, with what they inherit from
//! the workspace spelled out. A CLI built from crates.io has no sibling crates, so it embeds
//! nothing and apps get the plain crates.io dependency.

use std::fmt::Write;
use std::path::{Path, PathBuf};

/// Each crate's folder here and its folder under the app's `vendor/`.
const CRATES: &[(&str, &str)] = &[("laravel", "laravel-rust-mobile"), ("config", "laravel-mobile-config")];

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let crates = manifest.join("..");
    let workspace = manifest.join("../../Cargo.toml");

    let mut files = Vec::new();
    if crates.join("laravel/Cargo.toml").exists() && workspace.exists() {
        println!("cargo::rerun-if-changed={}", workspace.display());
        let workspace = std::fs::read_to_string(&workspace).unwrap();
        for (folder, name) in CRATES {
            let source = crates.join(folder);
            println!("cargo::rerun-if-changed={}", source.join("Cargo.toml").display());
            let cargo = standalone(&std::fs::read_to_string(source.join("Cargo.toml")).unwrap(), &workspace);
            let copy = out.join(format!("{name}.Cargo.toml"));
            std::fs::write(&copy, cargo).unwrap();
            files.push((format!("{name}/Cargo.toml"), copy));
            for dir in ["src", "docs"] {
                if source.join(dir).exists() {
                    println!("cargo::rerun-if-changed={}", source.join(dir).display());
                    collect(&source, &source.join(dir), name, &mut files);
                }
            }
        }
    }

    let mut code = String::from("&[\n");
    for (path, file) in &files {
        writeln!(code, "    ({path:?}, include_bytes!({:?})),", file.display().to_string()).unwrap();
    }
    code.push(']');
    std::fs::write(out.join("vendored.rs"), code).unwrap();
}

/// The crate's Cargo.toml without the workspace: inherited keys spelled out, the config crate
/// found next to it under `vendor/`, and no dev-dependencies.
fn standalone(cargo: &str, workspace: &str) -> String {
    let mut lines = Vec::new();
    for line in cargo.lines() {
        if line.starts_with("[dev-dependencies]") {
            break;
        }
        let line = match line.strip_suffix(".workspace = true") {
            Some("repository") => continue,
            Some(key) => workspace
                .lines()
                .find(|line| line.starts_with(&format!("{key} = ")))
                .unwrap_or_else(|| panic!("[workspace.package] has no {key}"))
                .to_owned(),
            None => line.replace("path = \"../config\"", "path = \"../laravel-mobile-config\""),
        };
        lines.push(line);
    }
    lines.join("\n").trim_end().to_owned() + "\n"
}

fn collect(root: &Path, dir: &Path, name: &str, files: &mut Vec<(String, PathBuf)>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect(root, &path, name, files);
        } else {
            let relative = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            files.push((format!("{name}/{relative}"), path));
        }
    }
}

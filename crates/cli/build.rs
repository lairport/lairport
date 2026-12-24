//! Puts the commit the CLI was built from into `lairport --version`, such as `0.6.0 (abc1234)`, so
//! builds of one version can be told apart: from git in a checkout, or from the
//! `.cargo_vcs_info.json` Cargo adds to a published crate.

use std::path::Path;
use std::process::Command;

fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").expect("Cargo sets it");
    let git = |args: &[&str]| {
        let output = Command::new("git").arg("-C").arg(&dir).args(args).output().ok()?;
        output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
    };
    // A published crate says its own commit; git would answer for whatever repository holds the
    // registry's copy, such as a home directory kept in git.
    let commit = published_commit(Path::new(&dir)).or_else(|| git(&["rev-parse", "--short=7", "HEAD"]));
    let suffix = commit.map(|commit| format!(" ({commit})")).unwrap_or_default();
    println!("cargo:rustc-env=LAIRPORT_COMMIT={suffix}");

    // Rebuild when HEAD moves: a new commit, or another branch.
    if let Some(git_dir) = git(&["rev-parse", "--absolute-git-dir"]) {
        println!("cargo:rerun-if-changed={git_dir}/HEAD");
        if let Some(branch) = git(&["symbolic-ref", "-q", "HEAD"]) {
            println!("cargo:rerun-if-changed={git_dir}/{branch}");
        }
        println!("cargo:rerun-if-changed={git_dir}/packed-refs");
    }
    println!("cargo:rerun-if-changed=build.rs");
    // `include_dir!` doesn't tell Cargo which files it read.
    println!("cargo:rerun-if-changed=templates/starter-kits");
}

/// The commit in `.cargo_vcs_info.json`, which `cargo publish` writes into the crate.
fn published_commit(dir: &Path) -> Option<String> {
    let info = std::fs::read_to_string(dir.join(".cargo_vcs_info.json")).ok()?;
    let sha = info.split("\"sha1\"").nth(1)?.split('"').nth(1)?;
    Some(sha.chars().take(7).collect())
}

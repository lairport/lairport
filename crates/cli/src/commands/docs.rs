//! `lairport docs`: the Markdown docs that ship with the `lairport` crate the app depends on, so
//! a coding agent reads the docs for the version it builds with, on any OS.

use std::path::{Path, PathBuf};
use std::process::Command;

use miette::{Result, miette};
use serde_json::Value;

use crate::DocsArgs;
use crate::project::Project;
use crate::ui;

const ONLINE: &str = "https://docs.lairport.app";

pub fn run(cwd: &Path, args: DocsArgs) -> Result<u8> {
    let project = match Project::find(cwd) {
        Ok(project) => project,
        Err(error) if error.code().is_some_and(|code| code.to_string() == "project::not_found") => {
            let url = match &args.topic {
                Some(topic) => format!("{ONLINE}/{}/", topic.trim_end_matches(".md").trim_matches('/')),
                None => ONLINE.to_owned(),
            };
            ui::data("url", &url);
            if args.path {
                if !ui::json() {
                    println!("{url}");
                }
                return Ok(0);
            }
            ui::info(
                "Not inside a Laravel Rust project, so reading the online docs URL instead of bundled crate docs.",
            );
            if !ui::json() {
                println!("{url}");
            }
            return Ok(0);
        }
        Err(error) => return Err(error),
    };
    let dir = docs_dir(&project.root)?;
    ui::data("path", dir.display().to_string());
    if args.path {
        if !ui::json() {
            println!("{}", dir.display());
        }
        return Ok(0);
    }
    let pages = pages(&dir);
    let Some(topic) = args.topic else {
        ui::data(
            "topics",
            pages.iter().map(|(name, title)| serde_json::json!({ "topic": name, "title": title })).collect::<Vec<_>>(),
        );
        if !ui::json() {
            let width = pages.iter().map(|(name, _)| name.len()).max().unwrap_or(0);
            for (name, title) in &pages {
                println!("{name:<width$}  {title}");
            }
        }
        ui::info("Run `lairport docs <topic>` to read one, such as `lairport docs push-notifications`.");
        return Ok(0);
    };

    let topic = topic.trim_end_matches(".md").to_lowercase();
    let text = match pages.iter().find(|(name, _)| *name == topic) {
        Some((name, _)) => read(&dir.join(format!("{name}.md")))?,
        None => sections(&dir, &pages, &topic).ok_or_else(|| {
            let names: Vec<&str> = pages.iter().map(|(name, _)| name.as_str()).collect();
            miette!(
                code = "docs::unknown_topic",
                help = format!("run `lairport docs` to list the topics: {}", names.join(", ")),
                "no page or section of the docs is about `{topic}`"
            )
        })?,
    };
    ui::data("topic", &topic);
    ui::data("markdown", &text);
    if !ui::json() {
        print!("{text}");
    }
    Ok(0)
}

/// Where the app's `lairport` crate keeps its docs, from `cargo metadata`, which knows the
/// version in `Cargo.lock` and where Cargo unpacked it.
fn docs_dir(root: &Path) -> Result<PathBuf> {
    // This machine's platform alone, so Cargo needs no crates for other ones and can work offline.
    let host = Command::new("rustc").arg("-vV").output().ok().and_then(|output| {
        String::from_utf8_lossy(&output.stdout).lines().find_map(|line| line.strip_prefix("host: ").map(str::to_owned))
    });
    let metadata = |offline: bool| -> Option<Value> {
        let mut command = Command::new("cargo");
        command.args(["metadata", "--format-version", "1"]).current_dir(root);
        if let Some(host) = &host {
            command.args(["--filter-platform", host]);
        }
        if offline {
            command.arg("--offline");
        }
        let output = command.output().ok().filter(|output| output.status.success())?;
        serde_json::from_slice(&output.stdout).ok()
    };
    let found = metadata(true).or_else(|| metadata(false)).and_then(|metadata| {
        // The library is `lairport-laravel` from 0.6; an app on 0.5 or earlier depends on `lairport`.
        let packages = metadata["packages"].as_array()?;
        let named = |name: &str| packages.iter().find(|package| package["name"] == name);
        named(crate::commands::init::PACKAGE_NAME).or_else(|| named("lairport")).and_then(|package| {
            let manifest = PathBuf::from(package["manifest_path"].as_str()?);
            Some(manifest.parent()?.join("docs"))
        })
    });
    match found {
        Some(dir) if dir.is_dir() => Ok(dir),
        Some(dir) => Err(miette!(
            code = "docs::missing",
            help = format!("update the lairport crate with `cargo update -p lairport-laravel`, or read {ONLINE}"),
            "this version of the lairport crate has no docs at {}",
            dir.display()
        )),
        None => Err(miette!(
            code = "docs::no_lairport_crate",
            help = format!("run `lairport init`, which adds the lairport crate to Cargo.toml, or read {ONLINE}"),
            "this app doesn't depend on the lairport crate yet, or `cargo metadata` failed"
        )),
    }
}

/// Every page's name and title, in the order `documentation.md` lists them, then the rest.
fn pages(dir: &Path) -> Vec<(String, String)> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| entry.file_name().to_str()?.strip_suffix(".md").map(str::to_owned))
                .filter(|name| name != "documentation")
                .collect()
        })
        .unwrap_or_default();
    let index = std::fs::read_to_string(dir.join("documentation.md")).unwrap_or_default();
    names.sort_by_key(|name| (index.find(&format!("({name}.md)")).unwrap_or(usize::MAX), name.clone()));
    names
        .into_iter()
        .map(|name| {
            let title = std::fs::read_to_string(dir.join(format!("{name}.md")))
                .ok()
                .and_then(|text| text.lines().find_map(|line| line.strip_prefix("# ").map(str::to_owned)))
                .unwrap_or_else(|| name.clone());
            (name, title)
        })
        .collect()
}

/// The sections whose heading names `topic`, such as `tabs` for "## Tabs" in configuration.md,
/// each with the page it comes from.
fn sections(dir: &Path, pages: &[(String, String)], topic: &str) -> Option<String> {
    let words = topic.replace(['-', '_'], " ");
    let mut found = String::new();
    for (name, _) in pages {
        let Ok(text) = std::fs::read_to_string(dir.join(format!("{name}.md"))) else { continue };
        let lines: Vec<&str> = text.lines().collect();
        // A `#` comment in a code block isn't a heading.
        let mut fenced = false;
        let levels: Vec<usize> = lines
            .iter()
            .map(|line| {
                if line.trim_start().starts_with("```") {
                    fenced = !fenced;
                }
                if fenced { 0 } else { heading_level(line) }
            })
            .collect();
        let mut index = 0;
        while index < lines.len() {
            let level = levels[index];
            let heading = lines[index].trim_start_matches('#').trim().to_lowercase().replace(['`', '[', ']'], "");
            if level >= 2 && (heading.contains(&words) || heading.contains(topic)) {
                let end =
                    (index + 1..lines.len()).find(|&next| (1..=level).contains(&levels[next])).unwrap_or(lines.len());
                found.push_str(&format!("<!-- From {name}.md; `lairport docs {name}` prints the whole page. -->\n"));
                found.push_str(&lines[index..end].join("\n"));
                found.push_str("\n\n");
                index = end;
            } else {
                index += 1;
            }
        }
    }
    (!found.is_empty()).then_some(found)
}

/// 2 for `## Tabs`, 0 for a line that isn't a heading.
fn heading_level(line: &str) -> usize {
    let hashes = line.chars().take_while(|c| *c == '#').count();
    if hashes > 0 && line[hashes..].starts_with(' ') { hashes } else { 0 }
}

fn read(path: &Path) -> Result<String> {
    std::fs::read_to_string(path)
        .map_err(|error| miette!(code = "docs::unreadable", "cannot read {}: {error}", path.display()))
}

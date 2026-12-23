//! `lairport agent pull`: what a Lairport Cloud agent run applied, written into this checkout, so
//! an app built from the CLI gets the agent's work without GitHub.

use std::io::Read as _;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use miette::{Result, miette};
use serde_json::{Value, json};

use crate::cloud::Cloud;
use crate::project::{Project, cannot_remove, cannot_write};
use crate::ui;

/// One run's changes: each added or changed file with its contents, and each deleted path.
struct Changes {
    files: Vec<(PathBuf, Vec<u8>, u32)>,
    deleted: Vec<PathBuf>,
    skipped: Vec<PathBuf>,
}

pub fn pull(cwd: &Path, run: &str, force: bool, dry_run: bool) -> Result<u8> {
    let project = Project::find(cwd)?;
    let app = project.config()?.app.id;
    let cloud = Cloud::connect()?;
    let id = find_run(&cloud, &app, run)?;
    let build = cloud.call("GET", &format!("/v1/builds/{id}"), None)?;
    let name = format!("Agent #{}", build["number"].as_u64().map_or_else(|| id.clone(), |number| number.to_string()));
    let page = cloud.app_url(&app, &format!("/agent/{id}"));

    if build["kind"] != "apply" {
        return Err(miette!(
            code = "agent::not_applied",
            help = format!("pull a run that applied suggestions; see them at {}", cloud.app_url(&app, "/agent")),
            "{name} is a review, which changes no files"
        ));
    }
    if build["state"] != "succeeded" {
        return Err(miette!(
            code = "agent::not_finished",
            help = format!("only a run that succeeded has changes to pull; see it at {page}"),
            "{name} is {}",
            build["state"].as_str().unwrap_or("not finished")
        ));
    }

    ui::step(format!("Downloading the changes of {name}..."));
    let changes = Changes::read(&cloud.fetch(&format!("/v1/builds/{id}/changes"))?)?;
    let root = &project.root;

    if let (Some(started), Some(here)) = (build["git"]["sha"].as_str(), git(root, &["rev-parse", "HEAD"]))
        && here != started
    {
        ui::warn(format!(
            "{name} started from commit {}, and this checkout is at {}. The agent's files replace yours, so check `git diff` for changes you made since.",
            short(started),
            short(&here)
        ));
    }

    let touched: Vec<&PathBuf> = changes
        .files
        .iter()
        .filter(|(path, contents, _)| std::fs::read(root.join(path)).ok().as_ref() != Some(contents))
        .map(|(path, ..)| path)
        .chain(changes.deleted.iter().filter(|path| root.join(path).exists()))
        .collect();
    if !force && !dry_run {
        refuse_to_lose_work(root, &touched)?;
    }

    let shown = |path: &PathBuf| path.display().to_string();
    let written: Vec<String> = changes.files.iter().map(|(path, ..)| shown(path)).collect();
    let deleted: Vec<String> = changes.deleted.iter().map(shown).collect();
    ui::data("run", json!({ "id": id, "number": build["number"], "suggestions": build["agent_ids"] }));
    ui::data("written", &written);
    ui::data("deleted", &deleted);
    ui::data("dry_run", dry_run);
    for path in &changes.skipped {
        ui::warn(format!(
            "Skipped {}, which isn't a regular file. Get it from the download at {page}.",
            path.display()
        ));
    }

    if dry_run {
        let write = |path: &String| format!("{} {path}", if root.join(path).exists() { "change" } else { "create" });
        let mut steps: Vec<String> = written.iter().map(write).collect();
        steps.extend(deleted.iter().map(|path| format!("delete {path}")));
        ui::plan("lairport agent pull would:", &steps);
        ui::info(format!(
            "{name} would write {} and delete {}. Nothing was written.",
            files(written.len()),
            files(deleted.len())
        ));
        return Ok(0);
    }

    for (path, contents, mode) in &changes.files {
        let target = root.join(path);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(cannot_write(parent))?;
        }
        std::fs::write(&target, contents).map_err(cannot_write(&target))?;
        #[cfg(unix)]
        if mode & 0o111 != 0 {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).map_err(cannot_write(&target))?;
        }
        #[cfg(not(unix))]
        let _ = mode;
    }
    for path in &changes.deleted {
        let target = root.join(path);
        if target.is_file() || target.is_symlink() {
            std::fs::remove_file(&target).map_err(cannot_remove(&target))?;
        }
    }

    let suggestions =
        build["agent_ids"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(", ");
    ui::success(format!(
        "Pulled {name} ({suggestions}): wrote {} and deleted {}.",
        files(written.len()),
        files(deleted.len())
    ));
    ui::next_steps(&[
        ("git diff", "review what the agent changed, then commit it"),
        ("lairport dev", "try it on a phone"),
    ]);
    Ok(0)
}

/// The run's ID, from its number on the dashboard (Agent #2) or the ID itself.
fn find_run(cloud: &Cloud, app: &str, run: &str) -> Result<String> {
    let number = run.trim_start_matches('#');
    if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(run.to_owned());
    }
    let runs = cloud.call("GET", &format!("/v1/builds?project={app}&kind=agent&limit=50"), None)?;
    runs.as_array()
        .into_iter()
        .flatten()
        .find(|each| each["number"].as_u64().map(|found| found.to_string()) == Some(number.to_owned()))
        .and_then(|each| each["id"].as_str())
        .map(str::to_owned)
        .ok_or_else(|| {
            miette!(
                code = "agent::no_such_run",
                help = format!("see {app}'s agent runs at {}, or pass the run's ID", cloud.app_url(app, "/agent")),
                "{app} has no recent agent run #{number}"
            )
        })
}

/// Stops before the run replaces or deletes files with work the developer hasn't committed.
fn refuse_to_lose_work(root: &Path, touched: &[&PathBuf]) -> Result<()> {
    if touched.is_empty() {
        return Ok(());
    }
    let paths: Vec<String> = touched.iter().map(|path| path.display().to_string()).collect();
    let listed = |args: &[&str]| -> Option<Vec<String>> {
        let mut command = Command::new("git");
        command.args(args).arg("--").args(&paths).current_dir(root);
        let out = command.output().ok().filter(|out| out.status.success())?;
        Some(
            String::from_utf8_lossy(&out.stdout)
                .split('\0')
                .filter(|line| !line.is_empty())
                .map(str::to_owned)
                .collect(),
        )
    };
    let uncommitted = listed(&["diff", "--name-only", "--relative", "-z", "HEAD"])
        .zip(listed(&["ls-files", "--others", "--exclude-standard", "-z"]))
        .map(|(changed, untracked)| [changed, untracked].concat());
    match uncommitted {
        Some(files) if files.is_empty() => Ok(()),
        Some(files) => Err(miette!(
            code = "agent::uncommitted_changes",
            help = "commit or stash them first, or pass --force to replace them",
            "the agent's changes would replace uncommitted work in {}",
            files.join(", ")
        )),
        None => Err(miette!(
            code = "agent::not_a_checkout",
            help =
                "run it in a Git checkout to review the changes with `git diff`, or pass --force to write them anyway",
            "{} isn't a Git checkout, so the {} the agent replaces couldn't be recovered",
            root.display(),
            files(touched.len())
        )),
    }
}

impl Changes {
    /// Reads the run's changes.tar.gz: `files/<path>` for each added or changed file, and
    /// `deleted.txt`. Refuses any path that would leave the app's directory.
    fn read(tarball: &[u8]) -> Result<Self> {
        let mut changes = Self { files: Vec::new(), deleted: Vec::new(), skipped: Vec::new() };
        let broken = |error: std::io::Error| {
            miette!(
                code = "agent::broken_download",
                help = "nothing was written; run this command again to download the changes again",
                "cannot read the run's changes: {error}"
            )
        };
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(tarball));
        for entry in archive.entries().map_err(broken)? {
            let mut entry = entry.map_err(broken)?;
            let path = entry.path().map_err(broken)?.into_owned();
            if path == Path::new("deleted.txt") {
                let mut text = String::new();
                entry.read_to_string(&mut text).map_err(broken)?;
                for line in text.lines().filter(|line| !line.is_empty()) {
                    changes.deleted.push(inside(Path::new(line))?);
                }
                continue;
            }
            let Ok(relative) = path.strip_prefix("files") else { continue };
            if relative.as_os_str().is_empty() || entry.header().entry_type().is_dir() {
                continue;
            }
            let relative = inside(relative)?;
            if !entry.header().entry_type().is_file() {
                changes.skipped.push(relative);
                continue;
            }
            let mode = entry.header().mode().unwrap_or(0o644);
            let mut contents = Vec::new();
            entry.read_to_end(&mut contents).map_err(broken)?;
            changes.files.push((relative, contents, mode));
        }
        Ok(changes)
    }
}

/// The path, if it stays inside the app's directory.
fn inside(path: &Path) -> Result<PathBuf> {
    if path.components().all(|part| matches!(part, Component::Normal(_))) {
        return Ok(path.to_path_buf());
    }
    Err(miette!(
        code = "agent::unsafe_path",
        help = "nothing was written; get the files you need from the download on the run's page",
        "the run's changes include {}, which is outside the app's directory",
        path.display()
    ))
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).current_dir(root).output().ok().filter(|out| out.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn short(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

fn files(count: usize) -> String {
    format!("{count} {}", if count == 1 { "file" } else { "files" })
}

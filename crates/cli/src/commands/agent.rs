//! `lairport agent pull`: what a Lairport Cloud agent run applied, written into this checkout, so
//! an app built from the CLI gets the agent's work without GitHub.

use std::io::{ErrorKind, Read as _};
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use miette::{Report, Result, miette};
use serde_json::{Value, json};

use crate::cloud::Cloud;
use crate::project::{Project, cannot_remove, cannot_write, write_atomic};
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

    if let Some(other) = build["app_id"].as_str().filter(|other| *other != app) {
        return Err(miette!(
            code = "agent::wrong_app",
            help = format!(
                "run this command in the folder of {other}, or pick one of {app}'s runs at {}",
                cloud.app_url(&app, "/agent")
            ),
            "{name} is a run for {other}, and lairport.toml here is for {app}"
        ));
    }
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
    let mut changes = Changes::read(&cloud.fetch(&format!("/v1/builds/{id}/changes"))?)?;
    let root = &project.root;

    for path in changes.files.iter().map(|(path, ..)| path).chain(&changes.deleted) {
        resolves_inside(root, path)?;
    }

    let touched: Vec<&PathBuf> = changes
        .files
        .iter()
        .filter(|(path, contents, _)| std::fs::read(root.join(path)).ok().as_ref() != Some(contents))
        .map(|(path, ..)| path)
        .chain(changes.deleted.iter().filter(|path| root.join(path).exists()))
        .collect();
    let differs = !touched.is_empty();
    if !force && !dry_run {
        refuse_to_lose_work(root, &touched)?;
    }

    let started = build["git"]["sha"].as_str();
    let replaced: Vec<PathBuf> = touched.into_iter().filter(|path| root.join(path).exists()).cloned().collect();
    if started.is_none() && !force && !replaced.is_empty() {
        return Err(miette!(
            code = "agent::base_missing",
            help = "nothing was written; pass --force to replace your files with the agent's, then bring back any changes you made since from `git diff`",
            "{name} started from an upload with no Git commit, so its changes can't be merged with yours in {}",
            list(&replaced)
        ));
    }

    let mut merged = Vec::new();
    if let (Some(started), Some(here)) = (started, git(root, &["rev-parse", "HEAD"]))
        && here != started
        && differs
    {
        if force {
            ui::warn(format!(
                "{name} started from commit {}, and this checkout is at {}. With --force the agent's files replace yours, so check `git diff` for changes you made since.",
                short(started),
                short(&here)
            ));
        } else {
            merged = changes.merge(root, started, build["git"]["dirty"] == true, &name)?;
        }
    }

    let shown = |path: &PathBuf| path.display().to_string();
    let written: Vec<String> = changes.files.iter().map(|(path, ..)| shown(path)).collect();
    let deleted: Vec<String> = changes.deleted.iter().map(shown).collect();
    ui::data("run", json!({ "id": id, "number": build["number"], "suggestions": build["agent_ids"] }));
    ui::data("written", &written);
    ui::data("deleted", &deleted);
    ui::data("merged", merged.iter().map(shown).collect::<Vec<_>>());
    ui::data("dry_run", dry_run);
    for path in &changes.skipped {
        ui::warn(format!(
            "Skipped {}, which isn't a regular file. Get it from the download at {page}.",
            path.display()
        ));
    }

    if dry_run {
        let write = |(path, ..): &(PathBuf, Vec<u8>, u32)| {
            let verb = match root.join(path).exists() {
                true if merged.contains(path) => "merge",
                true => "change",
                false => "create",
            };
            format!("{verb} {}", path.display())
        };
        let mut steps: Vec<String> = changes.files.iter().map(write).collect();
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
        write_atomic(&target, contents).map_err(cannot_write(&target))?;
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
    if !merged.is_empty() {
        ui::info(format!("Merged the agent's changes with yours in {}.", list(&merged)));
    }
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
        command.arg("--literal-pathspecs").args(args).arg("--").args(&paths).current_dir(root);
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
        // Without --exclude-standard, so it lists ignored files too: Git can't bring those back.
        .zip(listed(&["ls-files", "--others", "-z"]))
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

    /// Merges the commits made here since `started`, the run's commit, into the agent's files, and
    /// returns the files where both sides had changes. Fails without writing when one can't merge.
    /// A `dirty` run also had uncommitted changes, which its files hold and `started` lacks.
    fn merge(&mut self, root: &Path, started: &str, dirty: bool, name: &str) -> Result<Vec<PathBuf>> {
        if git(root, &["cat-file", "-e", &format!("{started}^{{commit}}")]).is_none() {
            return Err(miette!(
                code = "agent::base_missing",
                help =
                    "run `git fetch`, then this command again, or pass --force to replace your files with the agent's",
                "{name} started from commit {}, which isn't in this checkout, so its changes can't be merged with yours",
                short(started)
            ));
        }
        let mut merged = Vec::new();
        let mut conflicts = Vec::new();
        for (path, theirs, _) in &mut self.files {
            let ours = read_if_there(&root.join(&*path));
            let base = at_commit(root, started, path);
            match (ours, base) {
                (Ok(ours), base) if ours == base || ours.as_ref() == Some(theirs) => {}
                (Ok(Some(ours)), Some(base)) => match merge_file(root, &ours, &base, theirs)? {
                    Some(both) => {
                        *theirs = both;
                        merged.push(path.clone());
                    }
                    None => conflicts.push(path.clone()),
                },
                _ => conflicts.push(path.clone()),
            }
        }
        for path in &self.deleted {
            match read_if_there(&root.join(path)) {
                Ok(None) => {}
                Ok(ours) if ours == at_commit(root, started, path) => {}
                _ => conflicts.push(path.clone()),
            }
        }
        if conflicts.is_empty() {
            return Ok(merged);
        }
        if dirty {
            return Err(miette!(
                code = "agent::changed_since",
                help = "nothing was written; the agent's files already hold those uncommitted changes, so pass --force to replace yours, then bring back anything you changed later from `git diff`",
                "{name} started from commit {} with uncommitted changes, so it can't be merged with yours in {}",
                short(started),
                list(&conflicts)
            ));
        }
        Err(miette!(
            code = "agent::changed_since",
            help = format!(
                "nothing was written; run `git switch -c agent-changes {}`, pull and commit there, then merge that branch with Git, or pass --force to replace your files with the agent's",
                short(started)
            ),
            "{name} can't be merged with what changed here since it started, in {}",
            list(&conflicts)
        ))
    }
}

/// The file's contents, or None when there is no such file.
fn read_if_there(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(contents) => Ok(Some(contents)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// The file as Git would check it out at `commit`, line endings included, or None when the commit
/// doesn't have it.
fn at_commit(root: &Path, commit: &str, path: &Path) -> Option<Vec<u8>> {
    let object = format!("{commit}:./{}", path.display());
    let out = Command::new("git").args(["cat-file", "--filters", &object]).current_dir(root).output().ok()?;
    out.status.success().then_some(out.stdout)
}

/// The text with the line endings of `ours`, since GitHub, Windows and this checkout can each have
/// their own. Unchanged when `ours` has no line endings or mixes them.
fn with_endings_of(ours: &[u8], text: &[u8]) -> Vec<u8> {
    let count = |text: &[u8]| {
        let crlf = text.windows(2).filter(|pair| pair == b"\r\n").count();
        (crlf, text.iter().filter(|byte| **byte == b'\n').count() - crlf)
    };
    let ending: &[u8] = match count(ours) {
        (0, 1..) => b"\n",
        (1.., 0) => b"\r\n",
        _ => return text.to_vec(),
    };
    let lines: Vec<&[u8]> = text.split(|byte| *byte == b'\n').collect();
    let last = lines.len() - 1;
    let ended = lines[..last].iter().map(|line| line.strip_suffix(b"\r").unwrap_or(line));
    ended.chain([lines[last]]).collect::<Vec<_>>().join(ending)
}

/// Both sides' changes to `base` in one file, or None when they conflict or the file isn't text.
fn merge_file(root: &Path, ours: &[u8], base: &[u8], theirs: &[u8]) -> Result<Option<Vec<u8>>> {
    let folder = std::env::temp_dir();
    let dir = tempfile::tempdir().map_err(cannot_write(&folder))?;
    let (base, theirs) = (with_endings_of(ours, base), with_endings_of(ours, theirs));
    let mut command = Command::new("git");
    command.args(["merge-file", "-p", "--quiet"]).current_dir(root);
    for (name, contents) in [("ours", ours), ("base", &base), ("theirs", &theirs)] {
        let file = dir.path().join(name);
        std::fs::write(&file, contents).map_err(cannot_write(&file))?;
        command.arg(file);
    }
    Ok(command.output().ok().filter(|out| out.status.success()).map(|out| out.stdout))
}

/// The path, if it stays inside the app's directory and out of Git's own folder, where a file such
/// as a hook runs as code.
fn inside(path: &Path) -> Result<PathBuf> {
    if !path.components().all(|part| matches!(part, Component::Normal(_))) {
        return Err(unsafe_path(path, "is outside the app's directory"));
    }
    if in_git_folder(path) {
        return Err(unsafe_path(path, "is in Git's own folder"));
    }
    Ok(path.to_path_buf())
}

/// Refuses a path that a symbolic link here would take somewhere else.
fn resolves_inside(root: &Path, path: &Path) -> Result<()> {
    let target = root.join(path);
    if target.is_symlink() {
        return Err(unsafe_path(path, "is a symbolic link here"));
    }
    let parent = target.ancestors().skip(1).find(|parent| parent.symlink_metadata().is_ok()).unwrap_or(root);
    let stays = parent
        .canonicalize()
        .ok()
        .zip(root.canonicalize().ok())
        .is_some_and(|(parent, root)| parent.strip_prefix(root).is_ok_and(|relative| !in_git_folder(relative)));
    if stays { Ok(()) } else { Err(unsafe_path(path, "leaves the app's directory through a symbolic link")) }
}

/// Whether part of the path is `.git`, in any spelling that macOS or Windows opens as `.git`.
fn in_git_folder(path: &Path) -> bool {
    path.components().any(|part| {
        let name = part.as_os_str().to_string_lossy().to_lowercase();
        let name = name.split(':').next().unwrap_or_default().trim_end_matches(['.', ' ']);
        name == ".git" || name == "git~1"
    })
}

fn unsafe_path(path: &Path, why: &str) -> Report {
    miette!(
        code = "agent::unsafe_path",
        help = "nothing was written; get the files you need from the download on the run's page",
        "the run's changes include {}, which {why}",
        path.display()
    )
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).current_dir(root).output().ok().filter(|out| out.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn short(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

fn list(paths: &[PathBuf]) -> String {
    paths.iter().map(|path| path.display().to_string()).collect::<Vec<_>>().join(", ")
}

fn files(count: usize) -> String {
    format!("{count} {}", if count == 1 { "file" } else { "files" })
}

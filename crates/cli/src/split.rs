//! Gives `apps/native` a Cargo workspace and `Cargo.lock` of its own once a paid plugin is on.
//! Cargo reads the registry of every crate in a `Cargo.lock`, so in one shared with the native app
//! a paid plugin would make the server's build ask for a Lairport token.

use std::path::{Path, PathBuf};

use lairport_config::Config;
use miette::{Result, miette};
use toml_edit::{Array, DocumentMut, Item, Table, TableLike, value};

use crate::paid;
use crate::process::Process;
use crate::project::{NATIVE_DIR, Project, member_dirs};
use crate::ui;

/// The app's workflow, whose Cargo command for the native app older releases ran at the root.
const WORKFLOW: &str = ".github/workflows/lairport.yml";

/// What the move writes and removes, apart from the native app's Cargo settings.
pub struct Split {
    /// The native app's `Cargo.toml`, to write last: a move that stopped halfway then starts again.
    pub manifest: String,
    pub writes: Vec<(PathBuf, Vec<u8>)>,
    pub removals: Vec<PathBuf>,
}

/// The Cargo workspace the server builds in: the app's own, or the one around it.
struct Server {
    manifest: PathBuf,
    doc: DocumentMut,
    /// `apps/native` as this workspace names it, such as `examples/shop/apps/native`.
    native: String,
}

impl Server {
    fn find(project: &Project) -> Option<Self> {
        let read = |path: &Path| std::fs::read_to_string(path).ok()?.parse::<DocumentMut>().ok();
        let manifest = project.path("Cargo.toml");
        if let Some(doc) = read(&manifest).filter(|doc| doc.contains_key("workspace")) {
            return Some(Self { manifest, doc, native: NATIVE_DIR.to_owned() });
        }
        let (manifest, prefix) = project.enclosing_workspace()?;
        Some(Self { doc: read(&manifest)?, manifest, native: format!("{prefix}/{NATIVE_DIR}") })
    }

    fn dir(&self) -> &Path {
        self.manifest.parent().expect("Cargo.toml is in a folder")
    }

    fn lock(&self) -> PathBuf {
        self.dir().join("Cargo.lock")
    }

    fn members(&self) -> Vec<String> {
        let members = self.doc.get("workspace").and_then(|workspace| workspace.get("members")).and_then(Item::as_array);
        members.into_iter().flatten().filter_map(|member| member.as_str().map(str::to_owned)).collect()
    }
}

/// Whether `sync` moves `apps/native` to its own workspace.
pub fn due(project: &Project, config: &Config) -> bool {
    paid::registry(config).is_some()
        && !project.native_workspace()
        && Server::find(project).is_some_and(|server| obstacle(project, &server).is_none())
}

/// Why `apps/native` stays in the server's workspace with a paid plugin on, and what the server's
/// build then needs. `None` when `sync` moves it, or has.
pub fn warning(project: &Project) -> Option<String> {
    if project.native_workspace() {
        return None;
    }
    let reason = obstacle(project, &Server::find(project)?)?;
    Some(format!(
        "{NATIVE_DIR} stays in your server's Cargo workspace, because {reason}. Your server's build then reads the Lairport registry too. Where `lairport` isn't installed, such as on Laravel Cloud, {}.",
        paid::server_token()
    ))
}

/// What would stop working in two workspaces.
fn obstacle(project: &Project, server: &Server) -> Option<String> {
    let file = ui::relative(&server.manifest, &project.root);
    if let Some(table) = ["patch", "replace"].into_iter().find(|table| server.doc.contains_key(table)) {
        return Some(format!("`[{table}]` in {file} works in one workspace only"));
    }
    let read = |path: PathBuf| std::fs::read_to_string(path).ok()?.parse::<DocumentMut>().ok();
    let native = read(project.path(NATIVE_DIR).join("Cargo.toml"))?;
    if has(native.as_table(), "workspace", &|item| item.as_bool() == Some(true)) {
        return Some(format!(
            "{NATIVE_DIR}/Cargo.toml inherits from it. To let `lairport sync` move it, replace each `workspace = true` there with the value itself"
        ));
    }
    let members = member_dirs(server.dir(), server.members());
    if let Some(inside) = members.iter().find(|member| member.starts_with(&format!("{}/", server.native))) {
        return Some(format!("`members` in {file} also lists {inside}"));
    }
    let uses_registry =
        |doc: &DocumentMut| has(doc.as_table(), "registry", &|item| item.as_str() == Some(paid::REGISTRY));
    if uses_registry(&server.doc) {
        return Some(format!("{file} uses the Lairport registry itself"));
    }
    let other = members
        .iter()
        .filter(|member| !is(member, &server.native))
        .find(|member| read(server.dir().join(member).join("Cargo.toml")).is_some_and(|doc| uses_registry(&doc)))?;
    Some(format!("{other}/Cargo.toml uses the Lairport registry itself"))
}

/// Whether `table`, or a table in it, has `key` with a value that `matches`.
fn has(table: &dyn TableLike, key: &str, matches: &dyn Fn(&Item) -> bool) -> bool {
    table.iter().any(|(name, item)| {
        (name == key && matches(item)) || item.as_table_like().is_some_and(|inner| has(inner, key, matches))
    })
}

/// Whether the workspace path `member`, such as `./apps/native/`, is `dir`.
fn is(member: &str, dir: &str) -> bool {
    let member = Path::new(member);
    member.strip_prefix(".").unwrap_or(member) == Path::new(dir)
}

/// The move, when it is [`due`]. `manifest` is the native app's `Cargo.toml` as `sync` writes it.
pub fn plan(project: &Project, config: &Config, manifest: &str) -> Result<Option<Split>> {
    let Some(mut server) = Server::find(project).filter(|_| due(project, config)) else { return Ok(None) };
    let (mut writes, mut removals) = (Vec::new(), Vec::new());

    // The native app starts from the server's versions, so none of them moves.
    if let Ok(lock) = std::fs::read_to_string(server.lock()) {
        writes.push((project.path(NATIVE_DIR).join("Cargo.lock"), lock.clone().into_bytes()));
        if let Some(pruned) = without_paid_crates(&lock) {
            writes.push((server.lock(), pruned.into_bytes()));
        }
    }

    let settings = project.path(paid::CARGO_CONFIG);
    if let Some(text) = std::fs::read_to_string(&settings).ok().and_then(|text| paid::without_registry(&text)) {
        match text.trim().is_empty() {
            true => removals.push(settings),
            false => writes.push((settings, text.into_bytes())),
        }
    }

    let workflow = project.path(WORKFLOW);
    if let Some(text) = std::fs::read_to_string(&workflow).ok().and_then(|text| in_native_dir(&text)) {
        writes.push((workflow, text.into_bytes()));
    }

    let manifest = with_workspace(manifest, &server.doc)?;
    leave(&mut server.doc, &server.native)?;
    writes.push((server.manifest, server.doc.to_string().into_bytes()));
    Ok(Some(Split { manifest, writes, removals }))
}

/// Takes `native` out of the server's workspace. `exclude` wins over a glob such as `apps/*`.
fn leave(server: &mut DocumentMut, native: &str) -> Result<()> {
    let invalid = |what: &str| miette!(code = "sync::invalid_cargo_toml", "{what} in the server's Cargo.toml");
    let workspace = server
        .get_mut("workspace")
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| invalid("`workspace` must be a table"))?;
    let position = |paths: &Array| paths.iter().position(|path| path.as_str().is_some_and(|path| is(path, native)));
    for key in ["members", "default-members"] {
        let Some(paths) = workspace.get_mut(key).and_then(Item::as_array_mut) else { continue };
        while let Some(at) = position(paths) {
            let removed = paths.remove(at);
            // The next path takes the place, and the spacing, of the first.
            if at == 0
                && let Some(next) = paths.get_mut(0)
                && next.decor().prefix().and_then(|space| space.as_str()) == Some(" ")
            {
                next.decor_mut().set_prefix(removed.decor().prefix().cloned().unwrap_or_default());
            }
        }
        // Cargo builds nothing by default with an empty list.
        if key == "default-members" && paths.is_empty() {
            workspace.remove(key);
        }
    }
    let exclude = workspace
        .entry("exclude")
        .or_insert(value(Array::new()))
        .as_array_mut()
        .ok_or_else(|| invalid("`workspace.exclude` must be an array"))?;
    if position(exclude).is_none() {
        exclude.push(native);
    }
    Ok(())
}

/// The native app's `Cargo.toml` as the root of a workspace, with the server's build profiles,
/// which Cargo reads from a workspace's root only.
fn with_workspace(manifest: &str, server: &DocumentMut) -> Result<String> {
    let mut native: DocumentMut = manifest.parse().map_err(|error| {
        miette!(code = "sync::invalid_cargo_toml", "the native app's Cargo.toml is not valid TOML: {error}")
    })?;
    let mut added = DocumentMut::new();
    if let Some(profiles) = server.get("profile").and_then(Item::as_table_like) {
        let mut copy = Table::new();
        copy.set_implicit(true);
        for (name, profile) in profiles.iter() {
            let Ok(mut profile) = profile.clone().into_table() else { continue };
            profile.set_dotted(false);
            copy.insert(name, Item::Table(profile));
            // The native app's own was never in use.
            if let Some(own) = native.get_mut("profile").and_then(Item::as_table_like_mut) {
                own.remove(name);
            }
        }
        added.insert("profile", Item::Table(copy));
    }
    let profiles = added.to_string();
    let parts = [native.to_string(), profiles, "[workspace]".to_owned()];
    let parts: Vec<&str> = parts.iter().map(|part| part.trim()).filter(|part| !part.is_empty()).collect();
    Ok(parts.join("\n\n") + "\n")
}

/// A `Cargo.lock` without the crates from the Lairport registry. `None` when it has none.
fn without_paid_crates(lock: &str) -> Option<String> {
    let mut doc: DocumentMut = lock.parse().ok()?;
    let packages = doc.get_mut("package")?.as_array_of_tables_mut()?;
    let before = packages.len();
    packages.retain(|package| package.get("source").and_then(Item::as_str) != Some(paid::INDEX));
    (packages.len() < before).then(|| doc.to_string())
}

/// The workflow with the native app's check run in `apps/native`, where Cargo finds its workspace
/// and its registry. `None` without the line that `init` wrote up to 0.13.
fn in_native_dir(workflow: &str) -> Option<String> {
    let (old, new) = ("run: cargo check -p native", "run: cd apps/native && cargo check");
    let lines = workflow.split_inclusive('\n').map(|line| {
        let step = line.trim();
        if step.strip_prefix("- ").unwrap_or(step) == old { line.replace(old, new) } else { line.to_owned() }
    });
    let updated: String = lines.collect();
    (updated != workflow).then_some(updated)
}

/// The build folder the native app shared with the server, from `apps/native`, so apps stay where
/// they were built before. `None` when the server's Cargo settings name one, which Cargo reads
/// from `apps/native` too.
pub fn target_dir(project: &Project) -> Option<String> {
    let server = Server::find(project);
    let top = server.as_ref().map_or(project.root.as_path(), Server::dir);
    let named = project.root.ancestors().take_while(|dir| dir.starts_with(top)).any(|dir| {
        std::fs::read_to_string(dir.join(paid::CARGO_CONFIG))
            .ok()
            .and_then(|text| text.parse::<DocumentMut>().ok())
            .is_some_and(|doc| doc.get("build").and_then(|build| build.get("target-dir")).is_some())
    });
    let native = server.as_ref().map_or(NATIVE_DIR, |server| &server.native);
    (!named).then(|| format!("{}target", "../".repeat(native.split('/').count())))
}

/// Says that `apps/native` moved, and takes the crates only it used out of the server's
/// `Cargo.lock`, which `cargo build --locked` needs.
pub fn finish(project: &Project) {
    ui::success(format!(
        "Moved {NATIVE_DIR} to its own Cargo workspace, so your server builds without the Lairport registry."
    ));
    if !Server::find(project).is_some_and(|server| server.lock().exists()) {
        return;
    }
    let mut metadata = Process::new("cargo", "cargo", &["metadata", "--format-version", "1", "--offline"], "");
    metadata.quiet = true;
    if metadata.command(project).output().is_ok_and(|output| output.status.success()) {
        return;
    }
    // A crate that was never downloaded here, such as one for another system.
    metadata.args.pop();
    if let Err(error) = metadata.run(project) {
        ui::error(error);
        ui::warn(
            "Your server's Cargo.lock still lists crates that only the native app uses, so `cargo build --locked` fails. Fix the error above, then run `cargo check` and commit Cargo.lock.",
        );
    }
}

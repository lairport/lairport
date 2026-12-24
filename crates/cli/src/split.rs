//! Gives `apps/native` a Cargo workspace and `Cargo.lock` of its own once a paid plugin is on.
//! Cargo reads the registry of every crate in a `Cargo.lock`, so in one shared with the native app
//! a paid plugin would make the server's build ask for a Lairport token.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use lairport_config::Config;
use miette::{Result, miette};
use toml_edit::{Array, DocumentMut, Item, Table, TableLike, value};

use crate::paid;
use crate::process::Process;
use crate::project::{NATIVE_DIR, Project, member_dirs, workspace_path, write_atomic};
use crate::ui;

/// The app's workflow, whose Cargo command for the native app older releases ran at the root.
const WORKFLOW: &str = ".github/workflows/lairport.yml";

/// What the move writes and removes, apart from the native app's Cargo settings.
pub struct Split {
    /// The native app's `Cargo.toml`, to write last: a move that stopped halfway then starts again.
    pub manifest: String,
    pub writes: Vec<(PathBuf, Vec<u8>)>,
    pub removals: Vec<PathBuf>,
    /// What to tell the developer about their own settings.
    pub changes: Vec<String>,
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
        members.into_iter().flatten().filter_map(|member| member.as_str().map(workspace_path)).collect()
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
        .filter(|member| **member != server.native)
        .find(|member| read(server.dir().join(member).join("Cargo.toml")).is_some_and(|doc| uses_registry(&doc)))?;
    Some(format!("{other}/Cargo.toml uses the Lairport registry itself"))
}

/// Whether `table`, or a table in it, has `key` with a value that `matches`.
fn has(table: &dyn TableLike, key: &str, matches: &dyn Fn(&Item) -> bool) -> bool {
    table.iter().any(|(name, item)| {
        (name == key && matches(item)) || item.as_table_like().is_some_and(|inner| has(inner, key, matches))
    })
}

/// The move, when it is [`due`]. `manifest` is the native app's `Cargo.toml` as `sync` writes it.
pub fn plan(project: &Project, config: &Config, manifest: &str) -> Result<Option<Split>> {
    let Some(mut server) = Server::find(project).filter(|_| due(project, config)) else { return Ok(None) };
    let (mut writes, mut removals, mut changes) = (Vec::new(), Vec::new(), Vec::new());

    // The native app starts from the server's versions, so none of them moves.
    if let Ok(lock) = std::fs::read_to_string(server.lock()) {
        writes.push((project.path(NATIVE_DIR).join("Cargo.lock"), lock.clone().into_bytes()));
        if let Some(pruned) = without_paid_crates(&lock) {
            writes.push((server.lock(), pruned.into_bytes()));
        }
    }

    for settings in cargo_settings(project) {
        let text = std::fs::read_to_string(&settings).ok().and_then(|text| paid::without_registry(&text));
        let Some(text) = text else { continue };
        match text.trim().is_empty() {
            true => removals.push(settings),
            false => writes.push((settings, text.into_bytes())),
        }
    }

    let workflow = project.path(WORKFLOW);
    if let Some(text) = std::fs::read_to_string(&workflow).ok().and_then(|text| in_native_dir(&text)) {
        writes.push((workflow, text.into_bytes()));
    }

    let (manifest, had_profiles) = with_workspace(manifest, &server.doc)?;
    if had_profiles {
        changes.push(format!(
            "Removed the build profiles in {NATIVE_DIR}/Cargo.toml, which Cargo ignored in favor of those in {}.",
            ui::relative(&server.manifest, &project.root)
        ));
    }
    leave(&mut server.doc, &server.native)?;
    writes.push((server.manifest, server.doc.to_string().into_bytes()));
    Ok(Some(Split { manifest, writes, removals, changes }))
}

/// Takes `native` out of the server's workspace. `exclude` wins over a glob such as `apps/*`.
fn leave(server: &mut DocumentMut, native: &str) -> Result<()> {
    let invalid = |what: &str| miette!(code = "sync::invalid_cargo_toml", "{what} in the server's Cargo.toml");
    let workspace = server
        .get_mut("workspace")
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| invalid("`workspace` must be a table"))?;
    let position =
        |paths: &Array| paths.iter().position(|path| path.as_str().is_some_and(|path| workspace_path(path) == native));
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
/// which Cargo reads from a workspace's root only, and whether it had profiles of its own. Those were
/// never in use, and would be now.
fn with_workspace(manifest: &str, server: &DocumentMut) -> Result<(String, bool)> {
    let mut native: DocumentMut = manifest.parse().map_err(|error| {
        miette!(code = "sync::invalid_cargo_toml", "the native app's Cargo.toml is not valid TOML: {error}")
    })?;
    let had_profiles = native.remove("profile").is_some();
    let mut added = DocumentMut::new();
    if let Some(profiles) = server.get("profile").and_then(Item::as_table_like) {
        let mut copy = Table::new();
        copy.set_implicit(true);
        for (name, profile) in profiles.iter() {
            let Ok(mut profile) = profile.clone().into_table() else { continue };
            profile.set_dotted(false);
            copy.insert(name, Item::Table(profile));
        }
        added.insert("profile", Item::Table(copy));
    }
    let profiles = added.to_string();
    let parts = [native.to_string(), profiles, "[workspace]".to_owned()];
    let parts: Vec<&str> = parts.iter().map(|part| part.trim()).filter(|part| !part.is_empty()).collect();
    Ok((parts.join("\n\n") + "\n", had_profiles))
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
/// and its registry, and the build folder still the one at the root, which the workflow caches.
/// `None` without the lines that `init` wrote up to 0.13.
fn in_native_dir(workflow: &str) -> Option<String> {
    const LINES: [(&str, &str); 2] = [
        ("run: cargo check -p native", "run: cd apps/native && cargo check"),
        ("CARGO_BUILD_BUILD_DIR: '{workspace-root}/target'", "CARGO_BUILD_BUILD_DIR: ${{ github.workspace }}/target"),
    ];
    let lines = workflow.split_inclusive('\n').map(|line| {
        let step = line.trim();
        let step = step.strip_prefix("- ").unwrap_or(step);
        match LINES.iter().find(|(old, _)| *old == step) {
            Some((old, new)) => line.replace(old, new),
            None => line.to_owned(),
        }
    });
    let updated: String = lines.collect();
    (updated != workflow).then_some(updated)
}

/// The Cargo settings that both the server and the native app read, nearest first: the app's, and
/// those of each folder up to the server's workspace.
pub fn cargo_settings(project: &Project) -> Vec<PathBuf> {
    let server = Server::find(project);
    let top = server.as_ref().map_or(project.root.as_path(), Server::dir);
    let dirs = project.root.ancestors().take_while(|dir| dir.starts_with(top));
    dirs.map(|dir| dir.join(paid::CARGO_CONFIG)).collect()
}

/// The build folder the native app shared with the server, from `apps/native`, so apps stay where
/// they were built before. `None` when the server's Cargo settings name one, which Cargo reads
/// from `apps/native` too.
pub fn target_dir(project: &Project) -> Option<String> {
    let server = Server::find(project);
    let named = cargo_settings(project).iter().any(|settings| {
        std::fs::read_to_string(settings)
            .ok()
            .and_then(|text| text.parse::<DocumentMut>().ok())
            .is_some_and(|doc| doc.get("build").and_then(|build| build.get("target-dir")).is_some())
    });
    let native = server.as_ref().map_or(NATIVE_DIR, |server| &server.native);
    (!named).then(|| format!("{}target", "../".repeat(native.split('/').count())))
}

/// Says that `apps/native` moved, and takes the crates only the other one uses out of each
/// `Cargo.lock`, which `cargo build --locked` needs.
pub fn finish(project: &Project) {
    ui::success(format!(
        "Moved {NATIVE_DIR} to its own Cargo workspace, so your server builds without the Lairport registry."
    ));
    if Server::find(project).is_some_and(|server| server.lock().exists()) {
        prune_lock(project);
        if !prune_native_lock(project) {
            ui::info(format!(
                "{NATIVE_DIR}/Cargo.lock still lists your server's crates. The app's next build takes them out, so commit the file after it."
            ));
        }
    }
}

/// Takes the crates only the server uses out of the native app's `Cargo.lock`, and returns whether
/// it could. Without a network Cargo locks a crate that is new, such as the paid plugin, at an old
/// version it has here, so the file then stays as it was for the next build.
fn prune_native_lock(project: &Project) -> bool {
    let path = project.path(NATIVE_DIR).join("Cargo.lock");
    let Ok(before) = std::fs::read_to_string(&path) else { return false };
    let args = ["metadata", "--format-version", "1", "--offline"];
    let mut metadata = Process::new("cargo", "cargo", &args, NATIVE_DIR).command(project);
    let finished = metadata.output().is_ok_and(|output| output.status.success());
    let Ok(after) = std::fs::read_to_string(&path) else { return false };
    // Cargo writes the file before it looks for each crate's source, and fails when one was never
    // downloaded here, such as one for another system.
    if after == before {
        return finished;
    }
    if packages(&after).is_subset(&packages(&before)) {
        return true;
    }
    if let Err(error) = write_atomic(&path, before) {
        ui::warn(format!("Could not put {NATIVE_DIR}/Cargo.lock back: {error}. Read `git diff` before you commit it."));
    }
    false
}

/// The name, version and source of each package in a `Cargo.lock`.
fn packages(lock: &str) -> HashSet<[String; 3]> {
    let doc = lock.parse::<DocumentMut>().unwrap_or_default();
    let packages = doc.get("package").and_then(Item::as_array_of_tables);
    let text = |package: &Table, key| package.get(key).and_then(Item::as_str).unwrap_or_default().to_owned();
    packages.into_iter().flatten().map(|package| ["name", "version", "source"].map(|key| text(package, key))).collect()
}

/// The server's `Cargo.lock`, when it still lists the native app, which has a workspace of its own.
/// `cargo build --locked` then fails. The move leaves it so when it stops halfway or Cargo fails.
pub fn stale_lock(project: &Project) -> Option<PathBuf> {
    if !project.native_workspace() {
        return None;
    }
    let read = |path: PathBuf| std::fs::read_to_string(path).ok()?.parse::<DocumentMut>().ok();
    let name = |doc: DocumentMut| doc.get("package")?.get("name")?.as_str().map(str::to_owned);
    let native = name(read(project.path(NATIVE_DIR).join("Cargo.toml"))?)?;
    let server = Server::find(project)?;
    // Another app in the workspace can have a crate of the same name.
    let is_member = |dir: &String| {
        *dir != server.native
            && read(server.dir().join(dir).join("Cargo.toml")).and_then(name).as_ref() == Some(&native)
    };
    if member_dirs(server.dir(), server.members()).iter().any(is_member) {
        return None;
    }
    let lock = read(server.lock())?;
    let packages = lock.get("package")?.as_array_of_tables()?;
    let listed = packages
        .iter()
        .any(|package| package.get("name").and_then(Item::as_str) == Some(&native) && !package.contains_key("source"));
    // As can a crate from a folder, which another crate then depends on.
    let used = packages
        .iter()
        .filter_map(|package| package.get("dependencies")?.as_array())
        .flatten()
        .any(|dependency| dependency.as_str().and_then(|text| text.split(' ').next()) == Some(&native));
    (listed && !used).then(|| server.lock())
}

/// Takes the crates only the native app uses out of the server's `Cargo.lock`. Says why when Cargo
/// can't, and returns whether it could.
pub fn prune_lock(project: &Project) -> bool {
    let mut metadata = Process::new("cargo", "cargo", &["metadata", "--format-version", "1", "--offline"], "");
    metadata.quiet = true;
    if metadata.command(project).output().is_ok_and(|output| output.status.success()) {
        return true;
    }
    // A crate that was never downloaded here, such as one for another system.
    metadata.args.pop();
    let Err(error) = metadata.run(project) else { return true };
    ui::error(error);
    ui::warn(
        "Your server's Cargo.lock still lists crates that only the native app uses, so `cargo build --locked` fails. Fix the error above, then run `lairport sync` again and commit Cargo.lock.",
    );
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_native_lock_loses_the_servers_crates_and_gains_none() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project { root: dir.path().to_path_buf(), package_name: "app".into() };
        let native = project.path(NATIVE_DIR);
        for (folder, name, rest) in [
            ("", "native", "[dependencies]\nshared = { path = \"shared\" }\n\n[workspace]\n"),
            ("shared", "shared", ""),
            ("added", "added", ""),
        ] {
            std::fs::create_dir_all(native.join(folder).join("src")).unwrap();
            std::fs::write(native.join(folder).join("src/lib.rs"), "").unwrap();
            let manifest = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n\n{rest}");
            std::fs::write(native.join(folder).join("Cargo.toml"), manifest).unwrap();
        }
        let package = |name: &str| format!("\n[[package]]\nname = \"{name}\"\nversion = \"0.1.0\"\n");
        let native_package = package("native") + "dependencies = [\n \"shared\",\n]\n";
        let copy = format!("version = 4\n{native_package}{}{}", package("server"), package("shared"));
        let lock = native.join("Cargo.lock");
        std::fs::write(&lock, &copy).unwrap();

        assert!(prune_native_lock(&project));
        let pruned = std::fs::read_to_string(&lock).unwrap();
        assert!(pruned.contains("\"shared\"") && !pruned.contains("\"server\""), "{pruned}");

        // A crate the lock doesn't have yet waits for a build, which can ask the registry.
        std::fs::write(&lock, &copy).unwrap();
        let manifest = std::fs::read_to_string(native.join("Cargo.toml")).unwrap();
        let manifest = manifest.replace("[dependencies]\n", "[dependencies]\nadded = { path = \"added\" }\n");
        std::fs::write(native.join("Cargo.toml"), manifest).unwrap();
        assert!(!prune_native_lock(&project));
        assert_eq!(std::fs::read_to_string(&lock).unwrap(), copy);
    }

    #[test]
    fn a_crate_that_was_never_downloaded_does_not_spoil_the_native_lock() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project { root: dir.path().to_path_buf(), package_name: "app".into() };
        let native = project.path(NATIVE_DIR);
        let write = |path: &str, text: &str| {
            let path = native.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let manifest = "[package]\nname = \"native\"\nversion = \"0.1.0\"\n\n[dependencies]\nwinapi = \"1\"\n";
        write("src/lib.rs", "");
        write("Cargo.toml", &format!("{manifest}\n[workspace]\n"));
        // A registry that names the crate, but whose file Cargo can't use.
        write(
            ".cargo/config.toml",
            "[source.crates-io]\nreplace-with = \"here\"\n\n[source.here]\nlocal-registry = \"registry\"\n",
        );
        let checksum = "0".repeat(64);
        let entry = |name: &str| {
            format!(
                r#"{{"name":"{name}","vers":"1.0.0","deps":[],"cksum":"{checksum}","features":{{}},"yanked":false}}"#
            )
        };
        write("registry/index/wi/na/winapi", &entry("winapi"));
        write("registry/winapi-1.0.0.crate", "");
        write("registry/index/ad/de/added1", &entry("added1"));
        write("registry/added1-1.0.0.crate", "");
        let copy = format!(
            "version = 4\n\n[[package]]\nname = \"native\"\nversion = \"0.1.0\"\ndependencies = [\n \"winapi\",\n]\n\n\
             [[package]]\nname = \"server\"\nversion = \"0.1.0\"\n\n\
             [[package]]\nname = \"winapi\"\nversion = \"1.0.0\"\n\
             source = \"registry+https://github.com/rust-lang/crates.io-index\"\nchecksum = \"{checksum}\"\n"
        );
        let lock = native.join("Cargo.lock");
        std::fs::write(&lock, &copy).unwrap();
        assert!(prune_native_lock(&project), "Cargo took the server's crates out before it failed");
        let pruned = std::fs::read_to_string(&lock).unwrap();
        assert!(pruned.contains("\"winapi\"") && !pruned.contains("\"server\""), "{pruned}");

        std::fs::write(&lock, &copy).unwrap();
        write("Cargo.toml", &format!("{manifest}added1 = \"1\"\n\n[workspace]\n"));
        assert!(!prune_native_lock(&project));
        assert_eq!(std::fs::read_to_string(&lock).unwrap(), copy, "a new crate waits for a build");
    }
}

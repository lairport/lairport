//! `lairport diff`: whether your changes since a release reach installed apps with a deploy, or need
//! a new build in the stores. It reads the old commit with Git and makes no checkout.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use lairport_config::{Config, ConfigError, FILE_NAME, Issue};
use miette::{Result, miette};
use serde_json::{Map, Value};

use crate::commands::sync;
use crate::paid::CARGO_CONFIG;
use crate::project::{NATIVE_DIR, PRODUCTION, Project, RESOURCES_DIR, SHARED_DIR};
use crate::ui;

/// What a deploy or a store's own settings change in lairport.toml, without a new build.
const NOT_IN_THE_APP: [&str; 11] = [
    "rules",
    "cloud",
    "dev",
    "release",
    "profiles",
    "app.version",
    "app.build",
    "app.minimum_version",
    "ios.app_store_id",
    // Only the server answers with these, in `/.well-known/assetlinks.json` and Apple's file.
    "deep_links.android_fingerprints",
    "deep_links.credentials",
];

/// What the move of `apps/native` to its own workspace writes in its `Cargo.toml`.
const WORKSPACE_KEYS: [&str; 2] = ["workspace", "profile"];

/// Where Cargo downloads and builds, which `sync` writes too. The app is the same.
const CARGO_FOLDERS: [&str; 4] = ["registries", "registry", "build.target-dir", "build.build-dir"];

/// How many changes the line for GitHub Actions names.
const IN_ANNOTATION: usize = 5;

pub fn run(cwd: &Path, against: Option<String>) -> Result<u8> {
    let project = Project::find(cwd)?;
    let source = project.config_source()?;
    let commit = Commit::find(&project, against)?;
    ui::step(format!("Comparing your app with {}...", commit.name));

    let changes = changes(&project, &commit, &source)?;
    ui::data("against", &commit.name);
    ui::data("needs_release", !changes.is_empty());
    ui::data("changes", &changes);
    if changes.is_empty() {
        ui::success("Web only. Installed apps get these changes when you deploy.");
        return Ok(0);
    }
    ui::warn(format!("These changes need a store release:\n{}", changes.join("\n")));
    if std::env::var_os("GITHUB_ACTIONS").is_some() {
        // GitHub reads both streams, and stdout may hold the JSON.
        ui::err_line(annotation(&changes));
    }
    Ok(0)
}

/// The line GitHub shows on the pull request.
fn annotation(changes: &[String]) -> String {
    let mut text = changes.iter().take(IN_ANNOTATION).map(String::as_str).collect::<Vec<_>>().join(" ");
    if changes.len() > IN_ANNOTATION {
        text += &format!(" And {} more.", changes.len() - IN_ANNOTATION);
    }
    let text = text.replace('%', "%25").replace('\r', "%0D").replace('\n', "%0A");
    format!("::warning::These changes need a store release: {text}")
}

/// Everything that installed apps lack until a new build is in the stores, each as a sentence.
fn changes(project: &Project, commit: &Commit, source: &str) -> Result<Vec<String>> {
    let Some(old_source) = commit.show(&commit.in_repo(FILE_NAME)) else {
        return Ok(vec![format!("{} has no {FILE_NAME}, so the whole app is new.", commit.name)]);
    };
    let (new, issues) = lenient(source, FILE_NAME)?;
    for issue in issues {
        let line = issue.line().map(|line| format!(" line {line}")).unwrap_or_default();
        ui::warn(format!("{FILE_NAME}{line}: {}. The comparison leaves it out.", issue.message()));
    }
    let old_name = format!("{FILE_NAME} at {}", commit.name);
    let (old, old_settings, new_settings) = match lenient(&old_source, &old_name) {
        Ok((old, _)) => {
            let settings = [&old, &new].map(|config| serde_json::to_value(config).expect("a config serializes"));
            let [old_settings, new_settings] = settings;
            (Some(old), old_settings, new_settings)
        }
        // Today's checks refuse a value in the old file, so compare what the two files say.
        Err(error) => match (toml::from_str(&old_source), toml::from_str(source)) {
            (Ok(old), Ok(new)) => (None, old, new),
            _ => return Err(error.into()),
        },
    };

    let mut changes = changed_settings(old_settings, new_settings);
    changes.extend(changed_files(project, commit, old.as_ref(), &new)?);
    changes.extend(changed_versions(project, commit));
    Ok(changes)
}

/// lairport.toml as a store build reads it, and the problems it stepped over: a file from another
/// release may not pass today's checks.
fn lenient(source: &str, name: &str) -> std::result::Result<(Config, Vec<Issue>), ConfigError> {
    let (config, issues) = Config::parse_lenient(source, name, None)?;
    if config.profiles.contains_key(PRODUCTION) {
        return Config::parse_lenient(source, name, Some(PRODUCTION));
    }
    Ok((config, issues))
}

/// What changed in lairport.toml, and the paths that installed apps still open.
fn changed_settings(mut old: Value, mut new: Value) -> Vec<String> {
    for key in NOT_IN_THE_APP {
        remove(&mut old, key);
        remove(&mut new, key);
    }
    let mut keys = Vec::new();
    changed_keys(&old, &new, "", &mut keys);
    let mut changes: Vec<String> = keys
        .into_iter()
        .map(|key| match key.as_str() {
            "server.allowed_hosts" => {
                format!("{key} changed. Installed apps keep the old hosts until people update.")
            }
            _ => format!("{key} changed."),
        })
        .collect();

    let kept: BTreeSet<&str> = app_paths(&new).into_iter().map(|(_, path)| path).collect();
    changes.extend(app_paths(&old).into_iter().filter(|(_, path)| !kept.contains(path)).map(|(what, path)| {
        format!(
            "The {what} path {path} is gone. Keep that route rendering the page, because installed apps still open it."
        )
    }));
    changes
}

/// The pages the app opens by itself, each with what opens it.
fn app_paths(settings: &Value) -> Vec<(&'static str, &str)> {
    let start = settings["server"]["start_path"].as_str().map(|path| ("start", path));
    let listed = [("tab", "tabs"), ("menu", "menu")].into_iter().flat_map(|(what, key)| {
        let entries = settings[key].as_array().into_iter().flatten();
        entries.filter_map(move |entry| Some((what, entry["path"].as_str()?)))
    });
    start.into_iter().chain(listed).collect()
}

/// Takes `key`, such as `app.version`, out of `table`, and the tables that leaves empty.
fn remove(table: &mut Value, key: &str) {
    let Some(table) = table.as_object_mut() else { return };
    match key.split_once('.') {
        None => drop(table.remove(key)),
        Some((outer, inner)) => {
            let Some(value) = table.get_mut(outer) else { return };
            remove(value, inner);
            if value.as_object().is_some_and(Map::is_empty) {
                table.remove(outer);
            }
        }
    }
}

/// The keys that differ, such as `plugins.camera`. A table that only one side has is one key.
fn changed_keys(old: &Value, new: &Value, at: &str, keys: &mut Vec<String>) {
    match (old, new) {
        _ if old == new => {}
        (Value::Object(old), Value::Object(new)) => {
            for key in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
                let inner = if at.is_empty() { key.clone() } else { format!("{at}.{key}") };
                changed_keys(old.get(key).unwrap_or(&Value::Null), new.get(key).unwrap_or(&Value::Null), &inner, keys);
            }
        }
        _ => keys.push(at.to_owned()),
    }
}

/// The files that changed among those the app is built from. Not the ones `sync` writes: what they
/// are made from is compared instead, so a new rule doesn't count.
fn changed_files(project: &Project, commit: &Commit, old: Option<&Config>, new: &Config) -> Result<Vec<String>> {
    let lang = format!("{}/", project.server_path("lang"));
    let mut sources: BTreeSet<String> =
        [NATIVE_DIR, SHARED_DIR, RESOURCES_DIR, lang.trim_end_matches('/'), new.icon.source.as_str()]
            .map(|path| commit.in_repo(path))
            .into();
    sources.extend(local_crates(project).iter().filter_map(|dir| commit.inside(dir)));
    let generated: BTreeSet<String> =
        old.into_iter().chain([new]).flat_map(|config| config.generated_files(&[])).map(|file| file.path).collect();

    let mut changes = Vec::new();
    for file in commit.changed(&sources)? {
        let own = file.strip_prefix(&commit.prefix);
        let in_app = match own.and_then(|own| own.strip_prefix(NATIVE_DIR)?.strip_prefix('/')) {
            Some("Cargo.toml") => !commit.same_settings(&file, &WORKSPACE_KEYS),
            Some(CARGO_CONFIG) => !commit.same_settings(&file, &CARGO_FOLDERS),
            // The versions in the lock file are compared by package.
            Some("Cargo.lock" | ".gitignore" | ".gitattributes") => false,
            Some(native) => !native.starts_with("gen/") && !generated.contains(native),
            None => match own.and_then(|own| own.strip_prefix(&lang)) {
                Some(name) => translates_the_app(project, commit, new, &file, name)?,
                None => true,
            },
        };
        if in_app {
            changes.push(format!("{} changed.", own.unwrap_or(&file)));
        }
    }
    Ok(changes)
}

/// Whether the change in a translation, `name` in the server's `lang` folder, is in the app's own
/// text, such as a tab's title. Most are only in pages.
fn translates_the_app(project: &Project, commit: &Commit, config: &Config, file: &str, name: &str) -> Result<bool> {
    let Some(language) = name.strip_suffix(".json").filter(|name| !name.contains('/') && !name.starts_with('.')) else {
        return Ok(false);
    };
    let mut new = Config { translations: sync::translations(project)?, ..config.clone() };
    new.native_screens = project.native_screens();
    let mut old = new.clone();
    match commit.show(file).and_then(|text| sync::translation(name, text.as_bytes()).ok()) {
        Some(texts) => old.translations.insert(language.to_owned(), texts),
        None => old.translations.remove(language),
    };
    let texts = |config: &Config| {
        let files = config.generated_files(&[]).into_iter().map(|file| file.contents);
        files.chain([config.android_plugin()]).collect::<Vec<_>>()
    };
    Ok(texts(&old) != texts(&new))
}

/// The folders of the native app's crate and of each crate it depends on by `path`, such as
/// `crates/shared`.
fn local_crates(project: &Project) -> BTreeSet<PathBuf> {
    let read = |dir: &Path| std::fs::read_to_string(dir.join("Cargo.toml")).ok()?.parse::<toml::Table>().ok();
    let path = |dependency: &toml::Value| dependency.get("path")?.as_str().map(PathBuf::from);
    let workspace = match read(&project.root).is_some_and(|manifest| manifest.contains_key("workspace")) {
        true => None,
        false => project.enclosing_workspace().and_then(|(manifest, _)| Some(manifest.parent()?.to_path_buf())),
    };
    let workspace = workspace.unwrap_or_else(|| project.root.clone());
    let inherited = read(&workspace)
        .and_then(|manifest| manifest.get("workspace")?.get("dependencies")?.as_table().cloned())
        .unwrap_or_default();

    let mut found = BTreeSet::new();
    let mut next = vec![project.native_dir()];
    while let Some(dir) = next.pop() {
        let Ok(dir) = dir.canonicalize() else { continue };
        let Some(manifest) = read(&dir).filter(|_| !found.contains(&dir)) else { continue };
        let targets = manifest.get("target").and_then(toml::Value::as_table);
        let targets = targets.into_iter().flat_map(toml::Table::values).filter_map(toml::Value::as_table);
        let tables = [&manifest].into_iter().chain(targets).flat_map(|table| {
            ["dependencies", "build-dependencies"].into_iter().filter_map(|kind| table.get(kind)?.as_table())
        });
        for (name, dependency) in tables.flatten() {
            next.extend(match dependency.get("workspace") {
                Some(_) => inherited.get(name).and_then(path).map(|path| workspace.join(path)),
                None => path(dependency).map(|path| dir.join(path)),
            });
        }
        found.insert(dir);
    }
    found
}

/// The packages the native app builds with whose version changed. The lock file also has the
/// server's, unless the native app has a workspace of its own.
fn changed_versions(project: &Project, commit: &Commit) -> Vec<String> {
    let mut locks = vec![commit.in_repo(&format!("{NATIVE_DIR}/Cargo.lock")), commit.in_repo("Cargo.lock")];
    let around = project.enclosing_workspace().and_then(|(manifest, _)| manifest.parent()?.canonicalize().ok());
    locks.extend(around.and_then(|dir| commit.inside(&dir.join("Cargo.lock"))));
    let versions = |read: &dyn Fn(&str) -> Option<String>| {
        let manifest: toml::Table = read(&commit.in_repo(&format!("{NATIVE_DIR}/Cargo.toml")))?.parse().ok()?;
        let native = manifest.get("package")?.get("name")?.as_str()?;
        locks.iter().find_map(|lock| native_versions(&read(lock)?, native))
    };
    let old = versions(&|path| commit.show(path));
    let new = versions(&|path| std::fs::read_to_string(commit.top.join(path)).ok());
    let (Some(old), Some(new)) = (&old, &new) else {
        let place = if old.is_none() { commit.name.as_str() } else { "your app" };
        ui::warn(format!(
            "Cargo.lock in {place} doesn't list the native app, so new versions of its packages don't show here."
        ));
        return Vec::new();
    };
    new.iter()
        .filter_map(|(name, versions)| {
            // A package that comes or goes has its cause in another file. Cargo also drops some from
            // the lock file when the native app gets a workspace of its own.
            let before = old.get(name)?;
            let list = |versions: BTreeSet<&String>| versions.into_iter().cloned().collect::<Vec<_>>().join(" and ");
            let added = list(versions.difference(before).collect());
            let removed = list(before.difference(versions).collect());
            match (added.is_empty(), removed.is_empty()) {
                (true, _) => None,
                (false, true) => Some(format!("{name} {added} is new, besides {}.", list(before.iter().collect()))),
                (false, false) => Some(format!("{name} went from {removed} to {added}.")),
            }
        })
        .collect()
}

/// The versions of each package that `native` reaches in `lock`, with the commit of one from Git.
/// Crates in the repository have none here: their files are compared. `None` when `lock` doesn't
/// list `native`.
fn native_versions(lock: &str, native: &str) -> Option<BTreeMap<String, BTreeSet<String>>> {
    let lock: toml::Table = lock.parse().ok()?;
    let packages = lock.get("package")?.as_array()?;
    let text = |package: &toml::Value, key: &str| package.get(key).and_then(toml::Value::as_str).map(str::to_owned);
    let root =
        packages.iter().position(|package| text(package, "name").as_deref() == Some(native) && !has_source(package))?;

    let mut reached = BTreeSet::new();
    let mut next = vec![root];
    while let Some(index) = next.pop() {
        if !reached.insert(index) {
            continue;
        }
        let dependencies = packages[index].get("dependencies").and_then(toml::Value::as_array);
        for dependency in dependencies.into_iter().flatten().filter_map(toml::Value::as_str) {
            // `name`, and when several match, `name version` or `name version (source)`.
            let mut parts = dependency.splitn(3, ' ');
            let (name, version) = (parts.next(), parts.next());
            let source = parts.next().map(|source| source.trim_matches(['(', ')']));
            next.extend(packages.iter().enumerate().filter_map(|(index, package)| {
                let matches = text(package, "name").as_deref() == name
                    && (version.is_none() || text(package, "version").as_deref() == version)
                    && (source.is_none()
                        || text(package, "source").is_some_and(|full| full.split('#').next() == source));
                matches.then_some(index)
            }));
        }
    }

    let mut versions = BTreeMap::<String, BTreeSet<String>>::new();
    for package in reached.into_iter().map(|index| &packages[index]).filter(|package| has_source(package)) {
        let (Some(name), Some(mut version)) = (text(package, "name"), text(package, "version")) else { continue };
        let source = text(package, "source").unwrap_or_default();
        if let Some((_, commit)) = source.strip_prefix("git+").and_then(|source| source.rsplit_once('#')) {
            version += &format!(" ({})", commit.get(..7).unwrap_or(commit));
        }
        versions.entry(name).or_default().insert(version);
    }
    Some(versions)
}

fn has_source(package: &toml::Value) -> bool {
    package.get("source").is_some()
}

/// The commit to compare with. Its paths start at the top of the repository, with `/`.
struct Commit {
    /// As the developer named it, or the tag of the newest release.
    name: String,
    id: String,
    top: PathBuf,
    /// The app's folder, such as `examples/shop/`. Empty at the top.
    prefix: String,
}

impl Commit {
    fn find(project: &Project, name: Option<String>) -> Result<Self> {
        let line = |args: &[&str]| -> Result<String> {
            Ok(String::from_utf8_lossy(&git(&project.root, args)?).trim_end_matches(['\r', '\n']).to_owned())
        };
        let top = PathBuf::from(line(&["rev-parse", "--show-toplevel"])?);
        let prefix = line(&["rev-parse", "--show-prefix"])?;
        let name = match name {
            Some(name) => name,
            None => {
                // By version, not date: a fix for an older release can come after a newer one.
                let tags = line(&["tag", "--list", "app-v*", "--sort=-version:refname"])?;
                tags.lines().next().map(str::to_owned).ok_or_else(|| {
                    miette!(
                        code = "diff::no_release_tag",
                        help = "name a commit or tag, such as `lairport diff origin/main`",
                        "there is no `app-v*` tag to compare with"
                    )
                })?
            }
        };
        let id = line(&["rev-parse", "--verify", "--quiet", &format!("{name}^{{commit}}")]).map_err(|_| {
            miette!(
                code = "diff::unknown_commit",
                help = "run `git fetch --tags`, or check the name",
                "git has no commit or tag named `{name}`"
            )
        })?;
        Ok(Self { name, id, top, prefix })
    }

    /// `path` in the app, from the top of the repository.
    fn in_repo(&self, path: &str) -> String {
        format!("{}{path}", self.prefix)
    }

    /// `path`, without symbolic links, from the top of the repository. `None` outside it.
    fn inside(&self, path: &Path) -> Option<String> {
        let inside = path.strip_prefix(self.top.canonicalize().ok()?).ok()?;
        Some(ui::relative(inside, Path::new(""))).filter(|path| !path.is_empty())
    }

    /// The text of a file in the commit, or `None` when it has none.
    fn show(&self, path: &str) -> Option<String> {
        let text = git(&self.top, &["show", "--no-textconv", &format!("{}:{path}", self.id)]).ok()?;
        String::from_utf8(text).ok()
    }

    /// The files in `paths` that are not as in the commit, committed or not, new ones included.
    fn changed(&self, paths: &BTreeSet<String>) -> Result<BTreeSet<String>> {
        let mut files = BTreeSet::new();
        for command in [
            &["diff", "--name-only", "--no-renames", "-z", self.id.as_str()][..],
            &["ls-files", "--others", "--exclude-standard", "-z"],
        ] {
            let args = [&["--literal-pathspecs"], command, &["--"]].concat();
            let args: Vec<&str> = args.into_iter().chain(paths.iter().map(String::as_str)).collect();
            let listed = git(&self.top, &args)?;
            let listed = String::from_utf8_lossy(&listed);
            files.extend(listed.split('\0').filter(|file| !file.is_empty()).map(str::to_owned));
        }
        Ok(files)
    }

    /// Whether a TOML file has the same settings as in the commit, apart from `ignored`.
    fn same_settings(&self, path: &str, ignored: &[&str]) -> bool {
        let settings = |text: Option<String>| {
            let mut settings: Value = toml::from_str(&text.unwrap_or_default()).ok()?;
            ignored.iter().for_each(|key| remove(&mut settings, key));
            Some(settings)
        };
        let new = settings(std::fs::read_to_string(self.top.join(path)).ok());
        new.is_some() && settings(self.show(path)) == new
    }
}

/// What a Git command prints.
fn git(dir: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let why = match std::process::Command::new("git").args(args).current_dir(dir).output() {
        Ok(out) if out.status.success() => return Ok(out.stdout),
        Ok(out) => String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("it gave no reason").to_owned(),
        Err(error) => format!("it did not start: {error}"),
    };
    Err(miette!(
        code = "diff::git_failed",
        help = "run `git status` in your app to see how to fix it",
        "Git can't compare the files in {}: {why}",
        dir.display()
    ))
}

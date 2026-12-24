//! `lairport init`: adds `lairport.toml`, `apps/native`, and `crates/shared` to a Laravel
//! Rust app and joins them into its Cargo workspace.

use std::io::ErrorKind;
use std::path::Path;

use lairport_config::{Config, FILE_NAME, app_id_problem};
use miette::{Report, Result, miette};
use toml_edit::{Array, DocumentMut, Item, Table, value};

use crate::InitArgs;
use crate::commands::install::{self, Feature};
use crate::commands::starter_kit::{self, StarterKit};
use crate::commands::{doctor, sync, upgrade};
use crate::process::Process;
use crate::project::{NATIVE_DIR, Project, SHARED_DIR, cannot_read, cannot_write, local_url, write_atomic};
use crate::tauri::{self, PackageManager};
use crate::{paid, skill, ui};

const LAIRPORT_TOML: &str = include_str!("../../templates/lairport.toml");
const ICON: &[u8] = include_bytes!("../../templates/icon.png");
const ICON_PATH: &str = lairport_config::DEFAULT_ICON;
/// The CI that checks the native apps and builds the Android one, next to the CI a
/// `laravel new --rust` app ships with.
const WORKFLOWS: [(&str, &str); 2] = [
    (".github/workflows/lairport.yml", include_str!("../../templates/workflow.yml")),
    (".github/workflows/lairport-android.yml", include_str!("../../templates/workflow-android.yml")),
];

/// The two crates' manifests, which tell a crate from a folder of the same name.
const NATIVE_MANIFEST: &str = "apps/native/Cargo.toml";
const SHARED_MANIFEST: &str = "crates/shared/Cargo.toml";

/// The starter files, relative to the project root.
const TEMPLATES: &[(&str, &[u8])] = &[
    (NATIVE_MANIFEST, include_bytes!("../../templates/native/Cargo.toml.stub")),
    ("apps/native/src/main.rs", include_bytes!("../../templates/native/src/main.rs")),
    ("apps/native/src/lib.rs", include_bytes!("../../templates/native/src/lib.rs")),
    ("apps/native/.gitignore", include_bytes!("../../templates/native/gitignore.txt")),
    // The manifest after the code, because init never writes in a crate that has one.
    ("crates/shared/src/lib.rs", include_bytes!("../../templates/shared/src/lib.rs")),
    (SHARED_MANIFEST, include_bytes!("../../templates/shared/Cargo.toml.stub")),
];

/// The Laravel Rust package, its provider, and the shared prop that tells pages they run in the app.
/// The app depends on `lairport-laravel` under the `lairport` name, so its code says `lairport::`.
const PACKAGE: &str = "lairport";
pub const PACKAGE_NAME: &str = "lairport-laravel";
/// The `lairport-laravel` version `init` asks for: the CLI's minor version, such as "0.6", or a
/// pre-release itself, such as "0.6.0-rc.1", which "0.6" doesn't match.
pub fn package_version() -> String {
    let version = env!("CARGO_PKG_VERSION");
    match version.rsplit_once('.') {
        Some((minor, _)) if !version.contains('-') => minor.to_owned(),
        _ => version.to_owned(),
    }
}
const APP_PATH: &str = "src/app.rs";
const INERTIA_PATH: &str = "src/http/middleware/handle_inertia_requests.rs";
const VIEW_PATH: &str = "resources/views/app.html";
const PROVIDER: &str = "providers.add(lairport::NativeServiceProvider);";
const NATIVE_PROP: &str = "native => lairport::Native::from(request),";

#[derive(Debug, Clone)]
struct Answers {
    name: String,
    id: String,
    url: String,
}

impl Answers {
    fn render(&self) -> String {
        let quote = |text: &str| toml_edit::Value::from(text).to_string();
        LAIRPORT_TOML
            .replace("{{name}}", &quote(&self.name))
            .replace("{{id}}", &quote(&self.id))
            .replace("{{url}}", &quote(&self.url))
    }

    /// The problem with the answer at `path`, such as `app.id`, as one line.
    fn problem(&self, path: &str) -> Option<String> {
        let error = Config::parse(&self.render(), FILE_NAME).err()?;
        let issue = error.issues().iter().find(|issue| issue.path() == path)?;
        Some(match issue.help_text() {
            Some(help) => format!("{}: {help}", issue.message()),
            None => issue.message().to_owned(),
        })
    }
}

pub fn run(cwd: &Path, args: InitArgs) -> Result<u8> {
    let project = Project::find(cwd)?;

    // The lairport-laravel that init adds asks for laravel-rust 0.2 or newer, so an older one
    // builds two `laravel` crates and the server stops compiling. Phone-only builds never compile
    // the server, so say it now.
    if let Some(version) = project.outdated_laravel_rust() {
        return Err(miette!(
            code = "init::laravel_rust_outdated",
            help = format!("upgrade first: {}", crate::project::laravel_rust_upgrade()),
            "this app uses laravel-rust {version}, and lairport works with {}",
            crate::project::laravel_rust_range()
        ));
    }

    if let Some(version) = project.newer_laravel_rust() {
        let (major, minor) = crate::project::LARAVEL_RUST.1;
        ui::warn(format!(
            "This app uses laravel-rust {version}, which this Lairport hasn't been tested with. If the server doesn't compile, set `laravel-rust = \"{major}.{minor}\"` in Cargo.toml."
        ));
    }

    // `lairport.toml` is written last, so with it the app is set up. Lairport's `apps/native` alone is
    // what an interrupted run left, and this one adds the rest.
    let had_settings = project.path(FILE_NAME).exists();
    let had_native = project.path(NATIVE_DIR).exists();
    let foreign_native = had_native && !had_settings && !is_lairports(&project);
    if !args.force {
        if had_settings {
            let help = "run `lairport sync` to regenerate the native files, or pass --force to replace lairport.toml and the starter files in apps/native";
            // As Ctrl+C during the install leaves it.
            let help = match doctor::installed_core(&project) {
                Some(_) => help.to_owned(),
                None => format!(
                    "run `{}` to finish the setup, because {} isn't installed. Once it is, {help}",
                    PackageManager::detect(&project.root).install(),
                    tauri::CORE_PACKAGE
                ),
            };
            return Err(miette!(
                code = "init::already_initialized",
                help = help,
                "this project already has {FILE_NAME}"
            ));
        }
        if foreign_native {
            return Err(miette!(
                code = "init::already_initialized",
                help = format!(
                    "move {NATIVE_DIR} to another folder, or pass --force to add Lairport's files to it, in place of yours with the same names"
                ),
                "this project already has an {NATIVE_DIR} folder, which `lairport init` didn't make"
            ));
        }
    }

    // A crates/shared that was here first can have another name.
    let had_shared = project.path(SHARED_MANIFEST).exists();
    let shared = project.crate_name(SHARED_DIR).unwrap_or_else(|| "shared".to_owned());
    refuse_a_taken_name(&project, "init::package_named_native", "native", NATIVE_DIR, false)?;
    refuse_a_taken_name(&project, "init::package_named_shared", &shared, SHARED_DIR, had_shared)?;

    // Before the prompts and the first write, as --force would replace a newer CLI's files.
    if !args.dry_run {
        project.require_current_cli()?;
    }

    if let Some(kit) = args.starter_kit {
        kit.check(&project, args.force)?;
    }
    let (answers, mut features, starter_kit) = ask(&project, &args).map_err(nothing_written)?;
    paid::check_plan(&install::paid_plugins(&features)).map_err(|error| match paid::is_not_in_plan(&error) {
        true => miette!(
            code = "paid::not_in_plan",
            help = "choose the Starter plan in your dashboard, or leave paid plugins out of `--with`, then run `lairport init` again",
            "{error}"
        ),
        false => error,
    })?;
    let cargo_path = project.path("Cargo.toml");
    let cargo = std::fs::read_to_string(&cargo_path).map_err(cannot_read(&cargo_path))?;
    let enclosing = project.enclosing_workspace();
    let (new_cargo, parent_ws) = match &enclosing {
        Some((ws_path, prefix)) if !cargo.parse::<DocumentMut>().is_ok_and(|doc| doc.contains_key("workspace")) => {
            let ws_text = std::fs::read_to_string(ws_path).map_err(cannot_read(ws_path))?;
            let new_ws = add_members_to_workspace(&ws_text, prefix)?;
            let new_app_cargo = add_package_dependency(&cargo)?;
            (new_app_cargo, (new_ws != ws_text).then(|| (ws_path.clone(), new_ws)))
        }
        _ => (add_to_workspace(&cargo)?, None),
    };
    // In a virtual workspace, the server's own crate takes the package from the workspace.
    let server_dir = project.server_dir();
    let server_cargo_path = project.path(&format!("{server_dir}/Cargo.toml"));
    let server_cargo = match server_dir.as_str() {
        "" => None,
        _ => {
            let text = std::fs::read_to_string(&server_cargo_path).map_err(cannot_read(&server_cargo_path))?;
            let updated = use_workspace_package(&text, &server_dir)?;
            (updated != text).then_some(updated)
        }
    };
    // `sync` reads them after the first write.
    sync::translations(&project)?;
    let (app_path, inertia_path) = (project.server_path(APP_PATH), project.server_path(INERTIA_PATH));
    if starter_kit.is_some() && !features.contains(&Feature::Tabs) {
        features.insert(0, Feature::Tabs);
    }

    // The files init owns. Everything is worked out here, before the first write, so a problem in one
    // of the app's files leaves the app as it was.
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for (path, contents) in TEMPLATES {
        let missing = !project.path(path).exists();
        let wanted = if path.starts_with(SHARED_DIR) { missing && !had_shared } else { missing || args.force };
        if wanted {
            files.push(((*path).to_owned(), contents.to_vec()));
        }
    }
    let kit_files = starter_kit.map(StarterKit::contents).unwrap_or_default();
    files.extend(kit_files.iter().map(|(path, contents)| (path.clone(), contents.to_vec())));
    if !project.path(ICON_PATH).exists() {
        files.push((ICON_PATH.into(), ICON.to_vec()));
    }
    let manager = PackageManager::detect(&project.root);
    // Only for an app that already runs GitHub Actions, as a new Laravel Rust app does.
    if project.path(".github/workflows").is_dir() {
        for (path, workflow) in WORKFLOWS {
            if !project.path(path).exists() {
                let workflow = workflow
                    .replace("cargo test -p shared", &format!("cargo test -p {shared}"))
                    .replace(" lang/ ", &format!(" {}/ ", project.server_path("lang")))
                    .replace("run: npm ci", &format!("run: {}", manager.install_in_ci()));
                files.push((path.into(), workflow.into_bytes()));
            }
        }
    }
    // Last, because it says that the app is set up.
    files.push((FILE_NAME.into(), answers.render().into_bytes()));
    files.retain(|(path, contents)| std::fs::read(project.path(path)).ok().as_ref() != Some(contents));
    let mut replaced: Vec<String> =
        files.iter().map(|(path, _)| path).filter(|path| project.path(path).exists()).cloned().collect();
    // `sync` replaces these on every run, but in a folder that isn't Lairport's they are the developer's.
    if foreign_native {
        for file in Config::parse(&answers.render(), FILE_NAME)?.generated_files(&[]) {
            let path = format!("{NATIVE_DIR}/{}", file.path);
            if std::fs::read(project.path(&path)).is_ok_and(|contents| contents != file.contents.as_bytes()) {
                replaced.push(path);
            }
        }
    }
    // Not the developer's own: `sync` replaces them with this version's.
    let skills: Vec<(String, Vec<u8>)> =
        skill::files().into_iter().map(|(path, contents)| (path, contents.to_vec())).collect();

    // The device API adapter and the Tauri CLI arrive with the project's own `npm install`,
    // like the rest of its tooling. An app without a package.json, such as one that builds its
    // pages without Vite, gets one to hold them.
    let package_path = project.path("package.json");
    let package = match std::fs::read_to_string(&package_path) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(cannot_read(&package_path)(error)),
    };
    let text = package.as_deref().unwrap_or("{\n  \"private\": true\n}\n");
    let with_kit = match starter_kit {
        Some(kit) => tauri::add_packages(text, kit.packages())?.map(|(updated, _)| updated),
        None => None,
    };
    let new_package = match tauri::add_to_package_json(with_kit.as_deref().unwrap_or(text))? {
        Some((updated, added)) => Some((updated, added.join(" and "))),
        None => with_kit.map(|updated| (updated, "the starter kit's packages".to_owned())),
    };
    // The Laravel package: its provider in src/app.rs and the `native` prop on every page. The same
    // file gets the lines that make forms work through the dev tunnel.
    let app_rs = std::fs::read_to_string(project.path(&app_path)).unwrap_or_default();
    let with_provider = register_provider(&app_rs);
    let with_proxies = trust_local_proxies(with_provider.as_deref().unwrap_or(&app_rs));
    // A kit's pages run no script that someone else put on them.
    let with_policy = starter_kit.and_then(|_| {
        send_content_security_policy(with_proxies.as_deref().or(with_provider.as_deref()).unwrap_or(&app_rs))
    });
    let view = std::fs::read_to_string(project.path(VIEW_PATH)).unwrap_or_default();
    let new_view = starter_kit.and_then(|_| starter_kit::fit_view(&view));
    let inertia_rs = match kit_files.get(&inertia_path) {
        Some(contents) => String::from_utf8_lossy(contents).into_owned(),
        None => std::fs::read_to_string(project.path(&inertia_path)).unwrap_or_default(),
    };
    let new_inertia_rs = share_native_prop(&inertia_rs);
    let added = new_package.as_ref().map(|(_, added)| added.as_str()).unwrap_or_default();

    if !args.dry_run {
        let asks = ui::interactive() && !args.yes;
        let committed = project.has_a_commit();
        refuse_to_lose_work(&project, &replaced, args.force || committed, asks)?;
        if asks && (args.force || !committed) && !replaced.is_empty() {
            ui::warn(match args.force {
                true => "--force replaces these files:",
                false => "The starter kit replaces these files, and Git has no commit to bring them back from:",
            });
            for path in &replaced {
                ui::err_line(format_args!("  {path}"));
            }
            let replace = ui::answer(cliclack::confirm("Replace them?").initial_value(false).interact());
            if !replace.map_err(nothing_written)? {
                ui::info("Stopped. Nothing was written.");
                return Ok(0);
            }
        }
    }
    if ui::interactive() && !args.yes {
        ui::answer(cliclack::outro("Writing your iOS, Android, and desktop apps"))?;
    }

    if args.dry_run {
        let mut steps = Vec::new();
        if let Some(kit) = starter_kit {
            steps.push(format!(
                "add the {} starter kit: {} files, and its packages in package.json",
                kit.name(),
                kit_files.len()
            ));
        }
        for (path, _) in &files {
            let verb = if replaced.contains(path) { "replace" } else { "create" };
            steps.push(format!("{verb} {path}"));
        }
        if had_shared {
            steps.push(format!("keep {SHARED_DIR}, which is already in this project"));
        }
        if new_cargo != cargo {
            if parent_ws.is_some() {
                steps.push(format!("update Cargo.toml: add {PACKAGE}"));
            } else {
                steps.push(format!(
                    "update Cargo.toml: add {NATIVE_DIR} and {SHARED_DIR} to [workspace], and {PACKAGE}"
                ));
            }
        }
        if let Some((ws_path, _)) = &parent_ws {
            steps.push(format!("update {}: add {NATIVE_DIR} and {SHARED_DIR} to [workspace]", ws_path.display()));
        }
        if server_cargo.is_some() {
            steps.push(format!("update {server_dir}/Cargo.toml: use {PACKAGE} from the workspace"));
        }
        if with_provider.is_some() {
            steps.push(format!("update {app_path}: add NativeServiceProvider"));
        }
        if with_proxies.is_some() {
            steps.push(format!("update {app_path}: trust this machine's proxies in local"));
        }
        if with_policy.is_some() {
            steps.push(format!("update {app_path}: send a content security policy"));
        }
        if new_view.is_some() {
            steps.push(format!("update {VIEW_PATH}: fit it to the kit and its content security policy"));
        }
        if new_inertia_rs.is_some() {
            steps.push(format!("update {inertia_path}: share the native prop"));
        }
        if new_package.is_some() {
            let verb = if package.is_some() { "update" } else { "create" };
            steps.push(format!("{verb} package.json: add {added}"));
            if !args.no_install {
                steps.push(format!("run {}", manager.install()));
            }
        }
        if std::fs::read_to_string(project.path("AGENTS.md"))
            .ok()
            .and_then(|agents| skill::list_in_agents(&agents))
            .is_some()
        {
            steps.push("update AGENTS.md: list the building-native-apps and releasing-to-the-stores skills".to_owned());
        }
        let config = Config::parse(&answers.render(), FILE_NAME)?;
        steps.extend(skills.iter().map(|(path, _)| format!("generate {path}")));
        for file in config.generated_files(&[]) {
            let path = format!("{NATIVE_DIR}/{}", file.path);
            let verb = if replaced.contains(&path) { "replace" } else { "generate" };
            steps.push(format!("{verb} {path}"));
        }
        steps.push(format!("generate {NATIVE_DIR}/{}", sync::GIT_ATTRIBUTES));
        for feature in &features {
            steps.push(format!("install {}", feature.name()));
        }
        if let Some(repair) = upgrade::lock_repair(&project) {
            steps.push(format!("run {}", repair.display()));
        }
        ui::plan("lairport init would:", &steps);
        return Ok(0);
    }

    let write = |(path, contents): &(String, Vec<u8>)| -> Result<()> {
        let full = project.path(path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).map_err(cannot_write(parent))?;
        }
        write_atomic(&full, contents)
            .map_err(|error| miette!(code = "init::cannot_write", "cannot write {path}: {error}"))
    };
    let (settings, others) = match files.split_last() {
        Some((last, others)) if last.0 == FILE_NAME => (Some(last), others),
        _ => (None, &files[..]),
    };
    others.iter().chain(&skills).try_for_each(write)?;
    if new_cargo != cargo {
        project.write("Cargo.toml", &new_cargo)?;
    }
    if let Some((ws_path, new_ws)) = &parent_ws {
        write_atomic(ws_path, new_ws).map_err(cannot_write(ws_path))?;
    }
    if let Some(server_cargo) = &server_cargo {
        write_atomic(&server_cargo_path, server_cargo).map_err(cannot_write(&server_cargo_path))?;
    }
    if let Some(app_rs) = with_policy.as_ref().or(with_proxies.as_ref()).or(with_provider.as_ref()) {
        project.write(&app_path, app_rs)?;
    }
    if let Some(view) = &new_view {
        project.write(VIEW_PATH, view)?;
    }
    if let Some(inertia_rs) = &new_inertia_rs {
        project.write(&inertia_path, inertia_rs)?;
    }
    let agents_path = project.path("AGENTS.md");
    if let Ok(agents) = std::fs::read_to_string(&agents_path)
        && let Some(updated) = skill::list_in_agents(&agents)
    {
        project.write("AGENTS.md", &updated)?;
    }

    if let Some((new_package, _)) = &new_package {
        project.write("package.json", new_package)?;
    }
    settings.map_or(Ok(()), write)?;
    ui::data("files", files.iter().chain(&skills).map(|(path, _)| path).collect::<Vec<_>>());
    ui::data("replaced", &replaced);

    let config = project.config()?;
    let plan = sync::plan(&project, &config, None)?;
    sync::write(&plan)?;

    if let Some(kit) = starter_kit {
        ui::success(format!(
            "Added the {} starter kit's {} files: login, registration, settings, and a layout for the web and the app.",
            kit.name(),
            kit_files.len()
        ));
    }
    let created = [(FILE_NAME, had_settings), (NATIVE_DIR, had_native), (SHARED_DIR, had_shared)];
    let created: Vec<&str> = created.into_iter().filter(|(_, had)| !had).map(|(path, _)| path).collect();
    match created[..] {
        [] => {}
        [one] => ui::success(format!("Created {one}.")),
        [one, two] => ui::success(format!("Created {one} and {two}.")),
        _ => ui::success(format!("Created {}, {}, and {}.", created[0], created[1], created[2])),
    }
    if !replaced.is_empty() {
        ui::info(format!("Replaced {}.", replaced.join(", ")));
    }
    if had_native && !args.force {
        ui::info(format!("`{NATIVE_DIR}` is already in this project. Lairport added only what was missing."));
    }
    if had_shared {
        ui::info(format!("`{SHARED_DIR}` is already in this project. Lairport keeps it."));
    }
    if new_cargo != cargo {
        let msg = if let Some((ws_path, _)) = &parent_ws {
            format!("Added {NATIVE_DIR} and {SHARED_DIR} to {}, and {PACKAGE} to Cargo.toml.", ws_path.display())
        } else {
            format!("Added {NATIVE_DIR} and {SHARED_DIR} to the Cargo workspace, and {PACKAGE} to its dependencies.")
        };
        ui::success(msg);
    }
    ui::success(format!("Generated {} native files from {FILE_NAME}.", plan.writes.len()));
    match with_provider {
        Some(_) => ui::success(format!("Registered NativeServiceProvider in {app_path}.")),
        None if !app_rs.contains("NativeServiceProvider") && !app_rs.contains("MobileServiceProvider") => {
            ui::warn(format!(
                "Add `.with_providers(|providers| {{ {PROVIDER} }})` to your Application::configure() chain; {app_path} did not match the skeleton's."
            ))
        }
        None => {}
    }
    match with_proxies {
        Some(_) => ui::success(format!(
            "Trusted this machine's proxies in {app_path}, so forms work through `lairport dev --tunnel`."
        )),
        None if !trusts_proxies(&app_rs) => ui::warn(format!(
            "Add `{}` to your `.with_middleware(|middleware, config| ...)`, so forms work through `lairport dev --tunnel`; {app_path} did not match the skeleton's.",
            trust_proxies_line("middleware", "config")
        )),
        None => {}
    }
    if starter_kit.is_some() {
        match with_policy {
            Some(_) => ui::success(format!(
                "Added a content security policy in {app_path}, so a script that someone else puts on a page doesn't run."
            )),
            None if !sends_content_security_policy(&app_rs) => ui::warn(format!(
                "Add `{}` to your `middleware.web(|web| ...)`, so a script that someone else puts on a page doesn't run; {app_path} did not match the skeleton's.",
                policy_line("web")
            )),
            None => {}
        }
        if !view.contains("<html") {
            ui::warn(format!(
                "Write each inline script in your root view as `<script nonce=\"{{{{ csp_nonce() }}}}\">`, or the content security policy blocks it; {VIEW_PATH} did not match the skeleton's."
            ));
        }
    }
    match new_inertia_rs {
        Some(_) => ui::success(format!("Shared the native prop from {inertia_path}.")),
        None if !inertia_rs.contains("lairport::Native") && !inertia_rs.contains("lairport::Mobile") => {
            ui::warn(format!(
                "Add `{NATIVE_PROP}` to the props your HandleInertiaRequests shares, so pages know when they run in the app."
            ))
        }
        None => {}
    }
    if local_url(&config.server.url) {
        ui::warn(format!(
            "server.url is {}, which your users' phones can't reach. `lairport dev` uses this machine either way. \
             Before a store build, set your production URL with `lairport profiles set production --url \
             https://acme.com`. A build with `--profile development` picks its server on the phone instead.",
            config.server.url
        ));
    }

    // The updater needs the Tauri CLI, which arrives with the packages. The rest goes first, so
    // Ctrl+C while they install leaves nothing out of lairport.toml.
    let updater = |feature: &&Feature| **feature == Feature::Updater;
    for feature in features.iter().filter(|feature| !updater(feature)) {
        install::add(&project, *feature)?;
    }
    if let Some(kit) = starter_kit {
        kit.configure(&project)?;
    }
    let mut install_failed = false;
    match &new_package {
        Some(_) if args.no_install => {
            ui::success(format!("Added {added} to package.json. Run `{}` to install them.", manager.install()))
        }
        Some(_) => {
            // Run directly, not captured: a package manager shows its progress only in a terminal.
            match Process::new("install", manager.name(), &["install"], "").run(&project) {
                Ok(()) => ui::success(format!("Added {added} to package.json and installed them.")),
                Err(_) => {
                    ui::error(format!("Added {added} to package.json, but `{}` failed.", manager.install()));
                    install_failed = true;
                }
            }
        }
        None => {}
    }
    for feature in features.iter().filter(updater) {
        install::add(&project, *feature)?;
    }
    upgrade::repair_lock(&project);

    let mut steps = vec![
        ("lairport doctor".to_owned(), "check the iOS and Android toolchains"),
        ("lairport dev".to_owned(), "open the app on a phone on your network"),
    ];
    // Only a Mac builds for iOS.
    if cfg!(target_os = "macos") {
        steps.push(("lairport dev ios".to_owned(), "or run it in the iOS simulator (dev android for Android)"));
    } else {
        steps.push(("lairport dev android".to_owned(), "or run it in the Android emulator"));
    }
    if !features.contains(&Feature::Tabs) {
        steps.push(("lairport install tabs".to_owned(), "add a native tab bar when you're ready"));
    }
    // The kit sends verification and password reset links.
    if starter_kit.is_some() {
        steps.push((
            "[deep_links] hosts".to_owned(),
            "set it in lairport.toml to your server's host, so links in emails open in the app",
        ));
    }
    if let Some(shell) = std::env::var("SHELL").ok().and_then(|shell| shell.rsplit('/').next().map(str::to_owned))
        && ["bash", "zsh", "fish"].contains(&shell.as_str())
    {
        steps.push((
            format!("lairport completions {shell}"),
            "the script that completes commands and device names; `lairport completions --help` says where it goes",
        ));
    }
    // A coding agent with the skill can read the app and suggest features to install, such as tabs
    // from its own navigation and an offline page in its own style.
    let review = ui::interactive() && !args.yes;
    if !review {
        steps.push((format!("\"{REVIEW_PROMPT}\""), "ask your coding agent, which suggests features to add"));
    }
    let steps: Vec<(&str, &str)> = steps.iter().map(|(command, why)| (command.as_str(), *why)).collect();
    ui::next_steps(&steps);

    // The app is set up by now, so a cancel here is a no.
    let review = review
        && match ui::answer(
            cliclack::confirm("Have your coding agent review the app and suggest native features?")
                .initial_value(true)
                .interact(),
        ) {
            Err(error) if ui::cancelled(&error) => false,
            answer => answer?,
        };
    if review {
        ui::err_line("");
        ui::info("Paste this into Claude Code, Cursor, Amp, or any agent that reads .agents/skills:");
        ui::err_line("");
        ui::err_line(format_args!("  {}", ui::cyan(REVIEW_PROMPT)));
    }
    if install_failed {
        return Err(miette!(
            code = "init::install_failed",
            help = format!("fix the error above, then run `{}`; everything else is set up", manager.install()),
            "`{}` failed, so {} and the Tauri CLI are not installed",
            manager.install(),
            tauri::CORE_PACKAGE
        ));
    }
    Ok(0)
}

/// A prompt that was cancelled before the first write says so.
fn nothing_written(error: Report) -> Report {
    match ui::cancelled(&error) {
        true => miette!(code = "cli::cancelled", "Cancelled. Nothing was written."),
        false => error,
    }
}

/// Whether `apps/native` is one that `init` made: it has the template's names, and no Tauri files but
/// the ones `sync` wrote. JSON has no comment to mark it, so `build.rs`, which has one, speaks for both.
fn is_lairports(project: &Project) -> bool {
    let read = |path: &str| std::fs::read_to_string(project.path(path));
    let Some(manifest) = read(NATIVE_MANIFEST).ok().and_then(|text| text.parse::<DocumentMut>().ok()) else {
        return false;
    };
    let name = |table: &str| manifest.get(table)?.get("name")?.as_str();
    if (name("package"), name("lib")) != (Some("native"), Some("native_lib")) {
        return false;
    }
    match read(&format!("{NATIVE_DIR}/build.rs")) {
        Ok(text) => text.starts_with("// @generated by `lairport sync`"),
        Err(error) => {
            error.kind() == ErrorKind::NotFound && !project.path(&format!("{NATIVE_DIR}/tauri.conf.json")).exists()
        }
    }
}

/// Stops before init replaces files with work the developer hasn't committed. With `strict`, that is
/// any work Git has no commit of. Without it, a starter kit goes on an app that Git doesn't have yet:
/// init asks first, or, when it `asks` nothing, replaces only the files of a new app.
fn refuse_to_lose_work(project: &Project, replaced: &[String], strict: bool, asks: bool) -> Result<()> {
    let lost = match strict {
        // Without a commit there is nothing to compare with.
        true => project.uncommitted(replaced).map(|work| [work.changed, work.untracked].concat()).unwrap_or_default(),
        false if asks => Vec::new(),
        false => replaced.iter().filter(|path| !starter_kit::in_new_app(path)).cloned().collect(),
    };
    if lost.is_empty() {
        return Ok(());
    }
    Err(miette!(
        code = "init::uncommitted_changes",
        help = "nothing was written; commit these files or move them somewhere else, then run this command again",
        "init would replace uncommitted work in {}",
        lost.join(", ")
    ))
}

/// What to ask a coding agent, whose `building-native-apps` skill knows how to review the app.
const REVIEW_PROMPT: &str = "Review this app for native features with the building-native-apps skill";

/// The answers from flags, then prompts in a terminal, then defaults from `lairport.toml`,
/// `.env` and `Cargo.toml`, the features to add, and the starter kit, if any.
fn ask(project: &Project, args: &InitArgs) -> Result<(Answers, Vec<Feature>, Option<StarterKit>)> {
    let env = project.env();
    // With --force, what the app is called now. A file that can't say so stops init, or the app would
    // get another ID.
    let answered = args.name.is_some() && args.id.is_some() && args.url.is_some();
    let current = match project.document() {
        _ if !project.path(FILE_NAME).exists() => None,
        Err(error) if !answered => return Err(error),
        document => document.ok(),
    };
    if let Some(document) = current.as_ref().filter(|_| !answered) {
        let unreadable = |(table, key): (&str, &str)| {
            document.get(table).is_some_and(|table| {
                !table.is_table_like() || table.get(key).is_some_and(|setting| setting.as_str().is_none())
            })
        };
        if [("app", "name"), ("app", "id"), ("server", "url")].into_iter().any(unreadable) {
            Config::parse(&document.to_string(), FILE_NAME)?;
        }
    }
    let setting = |table: &str, key: &str| -> Option<String> {
        let text = current.as_ref()?.get(table)?.get(key)?.as_str()?;
        (!text.is_empty()).then(|| text.to_owned())
    };
    let given_id = args.id.clone().or_else(|| setting("app", "id"));
    let mut answers = Answers {
        name: args.name.clone().or_else(|| setting("app", "name")).unwrap_or_else(|| {
            env.get("APP_NAME")
                .filter(|name| !name.is_empty() && *name != "Laravel")
                .map(|name| shorten(name))
                .unwrap_or_else(|| title_case(&project.package_name))
        }),
        id: String::new(),
        url: args.url.clone().or_else(|| setting("server", "url")).unwrap_or_else(|| {
            env.get("APP_URL").filter(|url| !url.is_empty()).cloned().unwrap_or_else(|| "http://localhost:8000".into())
        }),
    };
    answers.url = answers.url.trim_end_matches('/').to_owned();
    answers.id = given_id.clone().unwrap_or_else(|| suggested_id(&answers.url, &project.package_name));
    let mut features = args.with.clone();
    let mut starter_kit = args.starter_kit;

    if ui::interactive() && !args.yes {
        ui::answer(cliclack::intro("lairport init"))?;
        // An APP_URL on this machine or its network is no use to other people's phones, so ask for the
        // production URL before offering the rest. Enter keeps it, and the warning below says what to
        // do later.
        let asked_url = args.url.is_none() && local_url(&answers.url);
        if asked_url {
            let current = answers.clone();
            let url: String = ui::answer(
                cliclack::input("Production URL the app loads")
                    .placeholder("https://acme.com")
                    .default_input(&answers.url)
                    .validate(move |input: &String| -> Result<(), String> {
                        let mut candidate = current.clone();
                        set(&mut candidate, "server.url", input.trim());
                        candidate.problem("server.url").map_or(Ok(()), Err)
                    })
                    .interact(),
            )?;
            set(&mut answers, "server.url", url.trim());
            if given_id.is_none() {
                answers.id = suggested_id(&answers.url, &project.package_name);
            }
        }
        // The URL comes before the bundle ID, which is suggested from it.
        let prompts: [(&str, &str, bool); 3] = [
            ("app.name", "App name, shown under its icon", args.name.is_none()),
            ("server.url", "Production URL the app loads", args.url.is_none() && !asked_url),
            ("app.id", "Bundle ID, used by the App Store and Google Play", args.id.is_none()),
        ];
        let valid = ["app.name", "app.id", "server.url"].iter().all(|path| answers.problem(path).is_none());
        let accepted = valid && {
            let summary =
                format!("App name     {}\nBundle ID    {}\nServer URL   {}", answers.name, answers.id, answers.url);
            let source = if current.is_some() { FILE_NAME } else { ".env and Cargo.toml" };
            ui::answer(cliclack::note(format!("From your {source}"), summary))?;
            ui::answer(cliclack::confirm("Use these?").initial_value(true).interact())?
        };
        for (path, prompt, ask) in prompts {
            if accepted || !ask {
                continue;
            }
            if path == "app.id" && given_id.is_none() {
                answers.id = suggested_id(&answers.url, &project.package_name);
            }
            let current = answers.clone();
            let default = match path {
                "app.name" => &answers.name,
                "app.id" => &answers.id,
                _ => &answers.url,
            }
            .clone();
            let answer: String = ui::answer(
                cliclack::input(prompt)
                    .default_input(&default)
                    .validate(move |input: &String| -> Result<(), String> {
                        let mut candidate = current.clone();
                        set(&mut candidate, path, input.trim());
                        candidate.problem(path).map_or(Ok(()), Err)
                    })
                    .interact(),
            )?;
            set(&mut answers, path, answer.trim());
        }
        // Only a new app is offered a kit, and the default is no: most apps already have pages.
        if starter_kit.is_none()
            && StarterKit::Hybrid.check(project, false).is_ok()
            && ui::answer(
                cliclack::confirm("Add the starter kit's login, registration, and settings pages?")
                    .initial_value(false)
                    .interact(),
            )?
        {
            starter_kit = Some(StarterKit::Hybrid);
        }
        if args.with.is_empty() {
            let mut prompt = cliclack::multiselect(
                "Add any of these now? `lairport install` lists the rest. (space to pick, enter to go on)",
            )
            .required(false);
            for feature in install::COMMON {
                prompt = prompt.item(*feature, feature.name(), feature.about());
            }
            features = ui::answer(prompt.interact())?;
        }
    }

    let problems: Vec<String> = [("app.name", "--name"), ("app.id", "--id"), ("server.url", "--url")]
        .into_iter()
        .filter_map(|(path, flag)| answers.problem(path).map(|problem| format!("{flag}: {problem}")))
        .collect();
    if !problems.is_empty() {
        return Err(miette!(
            code = "init::invalid_answer",
            help = "pass a valid value with the flag",
            "{}",
            problems.join("\n")
        ));
    }
    // Not for the ID an app has already, which may be in a store.
    if let Some(start) = answers.id.strip_suffix(".app").filter(|_| setting("app", "id").as_ref() != Some(&answers.id))
    {
        ui::warn(format!(
            "`{}` ends in `.app`, as macOS apps do, so Tauri warns about it. An ID can't change after the first store release. To use another, set `app.id` in {FILE_NAME}, such as to `{start}.mobile`.",
            answers.id
        ));
    }
    Ok((answers, features, starter_kit))
}

fn set(answers: &mut Answers, path: &str, value: &str) {
    match path {
        "app.name" => answers.name = value.to_owned(),
        "app.id" => answers.id = value.to_owned(),
        _ => answers.url = value.trim_end_matches('/').to_owned(),
    }
}

/// `name` in whole words up to the stores' 30 characters, such as a long `APP_NAME` from `.env`.
fn shorten(name: &str) -> String {
    let mut short = String::new();
    for word in name.split_whitespace() {
        let separator = if short.is_empty() { "" } else { " " };
        if short.chars().count() + separator.len() + word.chars().count() > 30 {
            break;
        }
        short = format!("{short}{separator}{word}");
    }
    // A single word longer than that is cut.
    if short.is_empty() { name.trim().chars().take(30).collect() } else { short }
}

/// The app name a package name suggests, such as `Laravel Rust Skeleton`, in whole words up to
/// the App Store's 30 characters, so the default always passes validation.
fn title_case(package: &str) -> String {
    let mut name = String::new();
    for word in package.split(['-', '_']).filter(|word| !word.is_empty()) {
        let mut chars = word.chars();
        let word: String = chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default();
        let separator = if name.is_empty() { "" } else { " " };
        if name.chars().count() + separator.len() + word.chars().count() > 30 {
            break;
        }
        name = format!("{name}{separator}{word}");
    }
    name
}

/// The bundle ID the app's domain suggests, reversed as the stores expect: `https://acme.com`
/// and `my-app` suggest `com.acme.myapp`. Local and shared hosting addresses aren't the
/// developer's own domain, so they fall back to `com.example`. A package named `app` gives
/// `com.acme.mobile`, because Tauri warns about an ID that ends in `.app`.
fn suggested_id(url: &str, package: &str) -> String {
    let host = host(url);
    let labels: Vec<&str> = host.split('.').filter(|label| !label.is_empty() && *label != "www").collect();
    let local = local_url(url) || labels.iter().all(|label| label.chars().all(|c| c.is_ascii_digit()));
    let shared = ["laravel.cloud", "onamp.dev", "workers.dev", "herokuapp.com", "vercel.app", "ngrok-free.app"]
        .iter()
        .any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")));
    let domain = if labels.len() < 2 || local || shared {
        "com.example".to_owned()
    } else {
        labels.iter().rev().map(|label| id_segment(label)).collect::<Vec<_>>().join(".")
    };
    let name = match id_segment(package) {
        name if name == "app" => "mobile".to_owned(),
        name => name,
    };
    let id = format!("{domain}.{name}");
    // Each segment is fine by now, but Tauri also refuses an ID that ends in `java` or `kotlin`.
    if app_id_problem(&id).is_some() { format!("{id}app") } else { id }
}

/// The host of `url`, such as `acme.com` for `https://acme.com:8443/home`.
fn host(url: &str) -> &str {
    url.split("://").nth(1).unwrap_or(url).split(['/', ':', '?', '#']).next().unwrap_or("")
}

/// `my-app` → `myapp`, a valid app ID segment. A Java keyword, which Android rejects, gets `app`
/// at its end: `new` → `newapp`.
fn id_segment(package: &str) -> String {
    // Only letters and digits: Android rejects `-` and Tauri rejects `_`.
    let segment: String = package.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect();
    match segment.chars().next() {
        Some(_) if app_id_problem(&format!("com.{segment}.id")).is_none() => segment,
        Some(first) if first.is_ascii_alphabetic() => format!("{segment}app"),
        Some(_) => format!("app{segment}"),
        None => "app".to_owned(),
    }
}

/// Stops when another crate of the workspace has the `name` of the one in `dir`, which `init` adds or,
/// when it is `there`, makes a member. Cargo allows each name once, and the developer's code can use
/// these two.
fn refuse_a_taken_name(project: &Project, code: &str, name: &str, dir: &str, there: bool) -> Result<()> {
    let mut crates = vec![project.server_dir()];
    crates.extend(project.workspace_member_dirs().into_iter().filter(|member| !project.workspace_excludes(member)));
    let taken = crates.iter().find(|other| *other != dir && project.crate_name(other).as_deref() == Some(name));
    let Some(other) = taken else { return Ok(()) };
    let whose = if *other == project.server_dir() {
        "this app's Cargo package".to_owned()
    } else {
        format!("the Cargo package in {other}")
    };
    let manifest = if other.is_empty() { "Cargo.toml".to_owned() } else { format!("{other}/Cargo.toml") };
    let ours = if there { "the one" } else { "the one Lairport adds" };
    Err(miette!(
        code = code,
        help = format!("rename it in {manifest}, such as to `name = \"{name}-app\"`, then run `lairport init` again"),
        "{whose} is named `{name}`, and so is {ours} in {dir}"
    ))
}

/// Adds `apps/native` and `crates/shared` to `[workspace] members` and the Laravel package to the
/// server's dependencies, keeping the file's comments and formatting. `shared` is not declared as a
/// dependency anywhere until a crate uses it, because Cargo warns on every build about a dependency
/// nothing uses.
fn add_to_workspace(text: &str) -> Result<String> {
    let invalid = |what: &str| miette!(code = "init::invalid_cargo_toml", "{what} in Cargo.toml must be a table");
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|error| miette!(code = "init::invalid_cargo_toml", "Cargo.toml is not valid TOML: {error}"))?;
    // A virtual workspace has no package of its own, so the version goes in
    // `[workspace.dependencies]` and the server's crate takes it from there.
    let virtual_workspace = !doc.contains_key("package");

    let workspace = doc
        .entry("workspace")
        .or_insert(Item::Table(Table::new()))
        .as_table_mut()
        .ok_or_else(|| invalid("`workspace`"))?;
    let members = workspace.entry("members").or_insert(value(Array::new())).as_array_mut().ok_or_else(|| {
        miette!(code = "init::invalid_cargo_toml", "`workspace.members` in Cargo.toml must be an array")
    })?;
    for member in [NATIVE_DIR, SHARED_DIR] {
        if !members.iter().any(|existing| existing.as_str() == Some(member)) {
            members.push(member);
        }
    }
    let dependencies = if virtual_workspace { workspace.entry("dependencies") } else { doc.entry("dependencies") };
    let dependencies = dependencies
        .or_insert(Item::Table(Table::new()))
        .as_table_like_mut()
        .ok_or_else(|| invalid("the dependencies"))?;
    insert_package_dependency(dependencies);
    Ok(doc.to_string())
}

/// Inserts `{PACKAGE}` into a `[dependencies]` table in alphabetical order when already sorted.
fn insert_package_dependency(dependencies: &mut dyn toml_edit::TableLike) {
    if !dependencies.contains_key(PACKAGE) {
        // In alphabetical order when the list already is, as `cargo add` does.
        let keys: Vec<String> = dependencies.iter().map(|(key, _)| key.to_owned()).collect();
        let sorted = keys.is_sorted();
        dependencies.insert(PACKAGE, value(package()));
        if sorted {
            dependencies.sort_values();
        }
    }
}

/// Adds `{NATIVE_DIR}` and `{SHARED_DIR}` under `prefix/` to an enclosing parent `[workspace]`.
fn add_members_to_workspace(text: &str, prefix: &str) -> Result<String> {
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|error| miette!(code = "init::invalid_cargo_toml", "parent Cargo.toml is not valid TOML: {error}"))?;
    let workspace = doc.entry("workspace").or_insert(Item::Table(Table::new())).as_table_mut().ok_or_else(|| {
        miette!(code = "init::invalid_cargo_toml", "`workspace` in parent Cargo.toml must be a table")
    })?;
    let members = workspace.entry("members").or_insert(value(Array::new())).as_array_mut().ok_or_else(|| {
        miette!(code = "init::invalid_cargo_toml", "`workspace.members` in parent Cargo.toml must be an array")
    })?;
    for member in [format!("{prefix}/{NATIVE_DIR}"), format!("{prefix}/{SHARED_DIR}")] {
        if !members.iter().any(|existing| existing.as_str() == Some(member.as_str())) {
            members.push(member);
        }
    }
    Ok(doc.to_string())
}

/// Adds `{PACKAGE}` to `[dependencies]` of a crate that already lives inside a parent workspace.
fn add_package_dependency(text: &str) -> Result<String> {
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|error| miette!(code = "init::invalid_cargo_toml", "Cargo.toml is not valid TOML: {error}"))?;
    let dependencies =
        doc.entry("dependencies").or_insert(Item::Table(Table::new())).as_table_like_mut().ok_or_else(|| {
            miette!(code = "init::invalid_cargo_toml", "`dependencies` in Cargo.toml must be a table")
        })?;
    insert_package_dependency(dependencies);
    Ok(doc.to_string())
}

/// `{ package = "lairport-laravel", version = "0.6" }`, the `lairport` dependency `init` adds.
pub fn package() -> toml_edit::InlineTable {
    let mut package = toml_edit::InlineTable::new();
    package.insert("package", PACKAGE_NAME.into());
    package.insert("version", package_version().into());
    package
}

/// Adds `lairport = { workspace = true }` to the server crate's `Cargo.toml` in `dir`, in a
/// virtual workspace.
fn use_workspace_package(text: &str, dir: &str) -> Result<String> {
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|error| miette!(code = "init::invalid_cargo_toml", "{dir}/Cargo.toml is not valid TOML: {error}"))?;
    let dependencies =
        doc.entry("dependencies").or_insert(Item::Table(Table::new())).as_table_like_mut().ok_or_else(|| {
            miette!(code = "init::invalid_cargo_toml", "`dependencies` in {dir}/Cargo.toml must be a table")
        })?;
    if !dependencies.contains_key(PACKAGE) {
        let mut package = toml_edit::InlineTable::new();
        package.insert("workspace", true.into());
        dependencies.insert(PACKAGE, value(package));
    }
    Ok(doc.to_string())
}

/// Registers `NativeServiceProvider` in the skeleton's `src/app.rs`. `None` when it already is,
/// or when the file doesn't look like the skeleton's, so `init` says what to add instead.
fn register_provider(app: &str) -> Option<String> {
    let code = crate::source::without_comments(app, b"\"");
    if code.contains("NativeServiceProvider") || code.contains("MobileServiceProvider") {
        return None;
    }
    if let Some(at) = code.find(".with_providers(|providers| {") {
        let after = at + ".with_providers(|providers| {".len();
        return Some(insert_after(app, after, PROVIDER, &(indent_of(app, at) + "    ")));
    }
    let after = code.find("Application::configure()")? + "Application::configure()".len();
    // On its own line, the chain continues on the next one; otherwise it stays on this one.
    if app[after..].starts_with('\n') || app[after..].starts_with("\r\n") {
        let line_end = after + app[after..].find('\n')?;
        let indent = indent_of(app, line_end + 1);
        return Some(format!(
            "{}\n{indent}.with_providers(|providers| {{\n{indent}    {PROVIDER}\n{indent}}}){}",
            &app[..line_end],
            &app[line_end..]
        ));
    }
    Some(format!("{}.with_providers(|providers| {{ {PROVIDER} }}){}", &app[..after], &app[after..]))
}

/// Trusts this machine's proxies while the app runs locally, in the skeleton's `src/app.rs`.
/// `lairport dev --tunnel` forwards https from this machine, and Laravel Rust drops that from a
/// proxy it doesn't trust, so forms and logins fail. `None` when the app already trusts proxies, or
/// when the file doesn't look like the skeleton's, so `init` says what to add instead.
fn trust_local_proxies(app: &str) -> Option<String> {
    if trusts_proxies(app) {
        return None;
    }
    let code = crate::source::without_comments(app, b"\"");
    let call = ".with_middleware(|";
    let at = code.find(call)?;
    let arguments = at + call.len();
    let (names, _) = code[arguments..].split_once("| {")?;
    let (middleware, config) = names.split_once(", ")?;
    let named = |name: &str| name != "_" && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !named(middleware) || !(config == "_" || named(config)) {
        return None;
    }
    let block = arguments + names.len() + "| {".len();
    let config = if config == "_" { "config" } else { config };
    let opening = format!("{}{middleware}, {config}| {{", &app[..arguments]);
    let line = trust_proxies_line(middleware, config);
    if !app[block..].lines().next().unwrap_or_default().trim().is_empty() {
        return Some(format!("{opening} {line}{}", &app[block..]));
    }
    // On lines of its own, as rustfmt writes it.
    let indent = indent_of(app, at) + "    ";
    let lines = line.replace("{ ", &format!("{{\n{indent}    ")).replace(" }", &format!("\n{indent}}}"));
    Some(format!(
        "{opening}\n{indent}// `lairport dev --tunnel` forwards https from this machine.\n{indent}{lines}{}",
        &app[block..]
    ))
}

fn trusts_proxies(app: &str) -> bool {
    crate::source::without_comments(app, b"\"").contains("trust_proxies")
}

fn trust_proxies_line(middleware: &str, config: &str) -> String {
    format!(r#"if {config}.app.env.is_local() {{ {middleware}.trust_proxies(["127.0.0.1", "::1"]); }}"#)
}

/// Adds the `content_security_policy` middleware to the `web` group in the skeleton's `src/app.rs`.
/// `None` when it is there, or when the file doesn't look like the skeleton's, so `init` says what to
/// add instead.
fn send_content_security_policy(app: &str) -> Option<String> {
    if sends_content_security_policy(app) {
        return None;
    }
    let code = crate::source::without_comments(app, b"\"");
    let open = code.find(".with_middleware(")? + ".with_middleware".len();
    let end = crate::source::closing(&code, open, b"\"")?;
    let at = open + code[open..end].find(".web(|")?;
    let arguments = at + ".web(|".len();
    let (web, _) = code[arguments..end].split_once("| {")?;
    if web == "_" || !web.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let block = arguments + web.len() + "| {".len();
    Some(insert_after(app, block, &policy_line(web), &(indent_of(app, at) + "    ")))
}

fn sends_content_security_policy(app: &str) -> bool {
    crate::source::without_comments(app, b"\"").contains("content_security_policy")
}

fn policy_line(web: &str) -> String {
    format!("{web}.append(lairport::content_security_policy);")
}

/// Shares the `native` prop from the skeleton's `HandleInertiaRequests`, so every page knows
/// whether it runs in the app. `None` when it already does, or when the file doesn't match.
fn share_native_prop(middleware: &str) -> Option<String> {
    let code = crate::source::without_comments(middleware, b"\"");
    if code.contains("lairport::Native") || code.contains("lairport::Mobile") || !code.contains(", request: &Request") {
        return None;
    }
    let after = code.find("props! {")? + "props! {".len();
    let indent = indent_of(middleware, after);
    let next = middleware[after..].find('\n').map_or(middleware.len(), |end| after + end);
    // The props' own indent, from the line after `props! {`, when they are on their own lines.
    let indent =
        if middleware[after..next].trim().is_empty() { indent_of(middleware, next + 1) } else { indent + "    " };
    Some(insert_after(middleware, after, NATIVE_PROP, &indent))
}

/// `text` with `line` added right after byte `at`, the end of an opening `{`: on a line of its
/// own at `indent` when the `{` ends its line, and inline when the block is on one line.
fn insert_after(text: &str, at: usize, line: &str, indent: &str) -> String {
    let rest = &text[at..];
    let line_end = rest.find('\n').map_or(text.len(), |end| at + end);
    if text[at..line_end].trim().is_empty() {
        format!("{}\n{indent}{line}{}", &text[..line_end], &text[line_end..])
    } else {
        format!("{} {line}{}", &text[..at], &text[at..])
    }
}

/// The whitespace that starts the line containing byte `at`.
fn indent_of(text: &str, at: usize) -> String {
    let start = text[..at].rfind('\n').map_or(0, |newline| newline + 1);
    text[start..].chars().take_while(|c| *c == ' ' || *c == '\t').collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_names_become_names_and_ids() {
        assert_eq!(shorten("Acme Expense Receipts and Mileage Tracker"), "Acme Expense Receipts and");
        assert_eq!(shorten("Acme"), "Acme");
        assert_eq!(shorten(&"x".repeat(40)).len(), 30);
        assert_eq!(title_case("laravel-rust-skeleton"), "Laravel Rust Skeleton");
        // 31 characters in full; the default drops the last word rather than fail validation.
        assert_eq!(title_case("laravel-rust-mobile-starter-kit"), "Laravel Rust Mobile Starter");
        assert_eq!(id_segment("endo-baddie"), "endobaddie");
        assert_eq!(id_segment("my_app"), "myapp");
        assert_eq!(id_segment("3d-shop"), "app3dshop");
        assert_eq!(id_segment("new"), "newapp");
    }

    #[test]
    fn the_bundle_id_comes_from_the_apps_own_domain() {
        assert_eq!(suggested_id("https://acme.com", "my-app"), "com.acme.myapp");
        assert_eq!(suggested_id("https://www.shop.acme-corp.co.uk/", "shop"), "uk.co.acmecorp.shop.shop");
        assert_eq!(suggested_id("https://acme.com:8443/app", "my-app"), "com.acme.myapp");
        // Tauri warns about an ID that ends in `.app`.
        for package in ["app", "--"] {
            assert_eq!(suggested_id("https://acme.com", package), "com.acme.mobile");
        }
        // Android rejects Java's keywords, and Tauri an ID that ends in `java` or `kotlin`.
        assert_eq!(suggested_id("https://new.acme.com", "native"), "com.acme.newapp.nativeapp");
        assert_eq!(suggested_id("https://java.com", "learn-kotlin"), "com.java.learnkotlinapp");
        // Not the developer's own domain, so the placeholder stays.
        for url in [
            "http://localhost:8000",
            "http://127.0.0.1:8000",
            "http://my-app.test",
            "https://receipts-main-x1y2.laravel.cloud",
            "",
        ] {
            assert_eq!(suggested_id(url, "my-app"), "com.example.myapp", "{url}");
        }
    }

    #[test]
    fn the_workspace_edit_is_idempotent_and_keeps_comments() {
        let original = "# My app\n[package]\nname = \"acme\"\n\n[dependencies]\nlaravel-rust = \"0.1\" # pinned\n";
        let once = add_to_workspace(original).unwrap();
        assert!(once.starts_with("# My app\n"));
        assert!(once.contains("laravel-rust = \"0.1\" # pinned"));
        assert!(once.contains("[workspace]\nmembers = [\"apps/native\", \"crates/shared\"]"));
        // Nothing depends on `shared` until a crate uses it, or Cargo warns on every build.
        assert!(!once.contains("shared ="), "{once}");
        assert!(
            once.contains(&format!(
                "lairport = {{ package = \"lairport-laravel\", version = \"{}\" }}\nlaravel-rust = \"0.1\" # pinned\n",
                package_version()
            )),
            "{once}"
        );
        assert_eq!(add_to_workspace(&once).unwrap(), once);

        // A list the developer keeps in their own order gets lairport at the end.
        let unsorted =
            add_to_workspace("[package]\nname = \"acme\"\n\n[dependencies]\ntokio = \"1\"\nlaravel-rust = \"0.3\"\n")
                .unwrap();
        assert!(unsorted.contains("tokio = \"1\"\nlaravel-rust = \"0.3\"\nlairport = "), "{unsorted}");
    }

    #[test]
    fn the_provider_and_prop_join_the_skeleton_once() {
        let app = "pub fn configure() -> ApplicationBuilder {\n    Application::configure()\n        .with_migrations(migrations())\n}\n";
        let registered = register_provider(app).unwrap();
        assert_eq!(
            registered,
            "pub fn configure() -> ApplicationBuilder {\n    Application::configure()\n        .with_providers(|providers| {\n            providers.add(lairport::NativeServiceProvider);\n        })\n        .with_migrations(migrations())\n}\n"
        );
        assert_eq!(register_provider(&registered), None);

        // An app that already adds providers gets one more line in its closure.
        let with_providers = "    Application::configure()\n        .with_providers(|providers| {\n            providers.add(Stripe);\n        })\n";
        assert!(register_provider(with_providers).unwrap().contains(
            ".with_providers(|providers| {\n            providers.add(lairport::NativeServiceProvider);\n            providers.add(Stripe);"
        ));
        assert_eq!(register_provider("fn main() {}\n"), None);

        let middleware = "    async fn share(&self, request: &Request) -> laravel::Result<Props> {\n        Ok(props! {\n            name => laravel::config().app.name.clone(),\n        })\n";
        let shared = share_native_prop(middleware).unwrap();
        assert!(
            shared.contains("Ok(props! {\n            native => lairport::Native::from(request),\n            name =>"),
            "{shared}"
        );
        assert_eq!(share_native_prop(&shared), None);
        assert_eq!(share_native_prop(&middleware.replace("request: &Request", "_request: &Request")), None);

        // On one line, the edits stay on that line instead of breaking it.
        assert_eq!(
            register_provider("fn app() -> Application { Application::configure().create() }\n").unwrap(),
            "fn app() -> Application { Application::configure().with_providers(|providers| { providers.add(lairport::NativeServiceProvider); }).create() }\n"
        );
        assert_eq!(
            share_native_prop("fn share(&self, request: &Request) -> Props { props! { name => n } }\n").unwrap(),
            "fn share(&self, request: &Request) -> Props { props! { native => lairport::Native::from(request), name => n } }\n"
        );
        // A name in a comment is not a registration.
        assert!(
            register_provider("// TODO: NativeServiceProvider\nApplication::configure()\n    .create()\n").is_some()
        );
    }

    #[test]
    fn the_skeleton_trusts_this_machines_proxies_once() {
        let skeleton = |arguments: &str, lines: &str| {
            format!(
                "    Application::configure()\n        .with_auth(|auth, _| {{\n            auth.session();\n        }})\n        .with_middleware(|{arguments}| {{\n{lines}            middleware.web(|web| {{}});\n        }})\n"
            )
        };
        let lines = |config: &str| {
            format!(
                "            // `lairport dev --tunnel` forwards https from this machine.\n            if {config}.app.env.is_local() {{\n                middleware.trust_proxies([\"127.0.0.1\", \"::1\"]);\n            }}\n"
            )
        };
        let trusted = skeleton("middleware, config", &lines("config"));
        assert_eq!(trust_local_proxies(&skeleton("middleware, _", "")).unwrap(), trusted);
        assert_eq!(trust_local_proxies(&skeleton("middleware, config", "")).unwrap(), trusted);
        assert_eq!(trust_local_proxies(&trusted), None);
        // The developer's own name for the config stays, as their code may use it.
        assert_eq!(
            trust_local_proxies(&skeleton("middleware, settings", "")).unwrap(),
            skeleton("middleware, settings", &lines("settings"))
        );

        // It goes on the text that has just got the provider.
        let registered = register_provider(&skeleton("middleware, _", "")).unwrap();
        let both = trust_local_proxies(&registered).unwrap();
        assert!(both.contains(PROVIDER) && both.contains(&lines("config")), "{both}");

        // On one line, the edit stays on that line.
        assert_eq!(
            trust_local_proxies("app.with_middleware(|m, _| { m.web(|web| {}); })\n").unwrap(),
            "app.with_middleware(|m, config| { if config.app.env.is_local() { m.trust_proxies([\"127.0.0.1\", \"::1\"]); } m.web(|web| {}); })\n"
        );

        // A call in a comment trusts nothing.
        assert!(trust_local_proxies(&skeleton("middleware, _", "            // trust_proxies\n")).is_some());

        // Any other shape is left to the developer.
        for unknown in [
            "",
            "Application::configure().create()\n",
            "Application::configure().with_middleware(web_middleware)\n",
            "Application::configure().with_middleware(|middleware, _| middleware.web(|web| {}))\n",
            "Application::configure().with_middleware(|_, _| {})\n",
        ] {
            assert_eq!(trust_local_proxies(unknown), None, "{unknown}");
        }
    }

    #[test]
    fn the_web_group_sends_the_policy_once() {
        let skeleton = |lines: &str| {
            format!(
                "    Application::configure()\n        .with_routing(|routing, _| {{\n            routing.web(routes::web::routes);\n        }})\n        .with_middleware(|middleware, _| {{\n            middleware.web(|web| {{\n{lines}                web.append(inertia::middleware(HandleInertiaRequests))\n                    .append(example_middleware);\n            }});\n        }})\n"
            )
        };
        let added = skeleton("                web.append(lairport::content_security_policy);\n");
        assert_eq!(send_content_security_policy(&skeleton("")).unwrap(), added);
        assert_eq!(send_content_security_policy(&added), None);
        // A name in a comment adds nothing.
        assert!(send_content_security_policy(&skeleton("                // content_security_policy\n")).is_some());

        // On one line, and with the developer's own name for the group.
        assert_eq!(
            send_content_security_policy("app.with_middleware(|m, _| { m.web(|group| {}); })\n").unwrap(),
            "app.with_middleware(|m, _| { m.web(|group| { group.append(lairport::content_security_policy);}); })\n"
        );

        // Any other shape is left to the developer.
        for unknown in [
            "",
            "Application::configure().create()\n",
            "Application::configure().with_middleware(web_middleware)\n",
            "Application::configure().with_middleware(|middleware, _| { middleware.web(|_| {}); })\n",
            "Application::configure().with_middleware(|_, _| {}).with_groups(|g| { g.web(|web| {}); })\n",
        ] {
            assert_eq!(send_content_security_policy(unknown), None, "{unknown}");
        }
    }
}

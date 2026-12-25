//! End-to-end tests of the `lairport` binary against a project shaped like `laravel new --rust`.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;
use yaml_rust2::YamlLoader;

/// A minimal Laravel Rust app: the files the CLI reads from a real skeleton.
fn laravel_app() -> TempDir {
    let dir = tempfile::Builder::new().prefix("acme-app").tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"acme-app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n# Keep `app` as the library name.\n[lib]\nname = \"app\"\n\n[dependencies]\nlaravel-rust = { version = \"0.5\", features = [\"database-postgres\"] }\n",
    )
    .unwrap();
    std::fs::write(root.join("src/lib.rs"), "").unwrap();
    std::fs::write(
        root.join("package.json"),
        r#"{ "scripts": { "dev:server": "cargo run", "dev:queue": "cargo run -- queue:work", "dev:vite": "vp dev" } }"#,
    )
    .unwrap();
    std::fs::write(root.join("AGENTS.md"), "# App\n\n## Skills\n\n- `inertia-frontend` — Pages.\n").unwrap();
    std::fs::create_dir_all(root.join(".github/workflows")).unwrap();
    std::fs::write(root.join(".github/workflows/ci.yml"), "name: CI\n").unwrap();
    std::fs::write(root.join(".env"), "APP_NAME=Acme\nAPP_URL=http://localhost:8000\nSERVER_PORT=8080\n").unwrap();
    dir
}

/// The binary on a machine with nothing set up: an empty home folder, and none of your own Android,
/// Apple, Google Play or Lairport settings. Cargo and rustup stay where they are.
fn lairport() -> Command {
    static EMPTY_HOME: LazyLock<TempDir> = LazyLock::new(|| TempDir::new().unwrap());
    let mut command = Command::cargo_bin("lairport").unwrap();
    for (name, _) in std::env::vars_os() {
        let text = name.to_string_lossy();
        if ["ANDROID_", "APPLE_", "LAIRPORT_"].iter().any(|prefix| text.starts_with(prefix))
            || ["NDK_HOME", "GOOGLE_APPLICATION_CREDENTIALS", "XDG_CONFIG_HOME"].contains(&&*text)
        {
            command.env_remove(&name);
        }
    }
    for (name, folder) in [("CARGO_HOME", ".cargo"), ("RUSTUP_HOME", ".rustup")] {
        if std::env::var_os(name).is_none() {
            command.env(name, std::env::home_dir().unwrap().join(folder));
        }
    }
    home(&mut command, EMPTY_HOME.path()).env("LOCALAPPDATA", EMPTY_HOME.path());
    command
}

/// Gives the command `dir` as its home folder, which Windows reads from `USERPROFILE`. Tests with a
/// `home` variable of their own call it as `crate::home`.
fn home<'a>(command: &'a mut Command, dir: &Path) -> &'a mut Command {
    command.env("HOME", dir).env("USERPROFILE", dir)
}

fn cli(dir: &Path) -> Command {
    let mut command = lairport();
    command.current_dir(dir).env("NO_COLOR", "1");
    command
}

/// A call of the Tauri CLI from `node_modules` in a printed command.
fn tauri(args: &str) -> String {
    format!("../../node_modules/.bin/tauri{} {args}", if cfg!(windows) { ".cmd" } else { "" })
}

/// The same call, right after the `CARGO_BUILD_BUILD_DIR` that gives the app its own build folder.
fn tauri_in_build_dir(args: &str) -> String {
    format!("{BUILD_DIR_END} {}", tauri(args))
}

/// How the app's build folder ends in a printed command, with the closing quote on Windows.
const BUILD_DIR_END: &str = if cfg!(windows) { r"\target\mobile-build'" } else { "/target/mobile-build" };

/// A path in a printed command. Windows paths have backslashes, so they are quoted.
fn printed(path: &Path) -> String {
    if cfg!(windows) { format!("'{}'", path.display()) } else { path.display().to_string() }
}

/// An upload key's `.properties` file, where a Windows path's backslashes are escaped.
fn key_properties(keystore: &Path) -> String {
    let keystore = keystore.display().to_string().replace('\\', r"\\");
    format!("storeFile={keystore}\nstorePassword=secret\nkeyAlias=upload\n")
}

/// The plugin `lairport.toml` turns on with `key`.
fn plugin(key: &str) -> &'static lairport_config::Plugin {
    lairport_config::PLUGINS.iter().find(|plugin| plugin.key == key).unwrap()
}

/// The line `sync` writes in `apps/native/Cargo.toml` for a plugin without features.
fn plugin_line(key: &str) -> String {
    format!("{} = \"{}\"\n", plugin(key).crate_name, plugin(key).version)
}

fn init(dir: &Path) {
    cli(dir)
        .args(["init", "--yes", "--no-install", "--id", "com.acme.app", "--url", "https://acme.com"])
        .assert()
        .success();
}

#[test]
fn init_scaffolds_the_workspace_and_generates_native_files() {
    let app = laravel_app();
    let root = app.path();

    cli(root)
        .args(["init", "--yes", "--no-install", "--id", "com.acme.app", "--url", "https://acme.com/"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Created lairport.toml, apps/native, and crates/shared"))
        .stderr(predicate::str::contains(
            "Added @lairport/core and @tauri-apps/cli to package.json. Run `npm install` to install them.",
        ))
        .stderr(predicate::str::contains("lairport dev"));

    // The Tauri CLI arrives with the project's npm install instead of `cargo install tauri-cli`.
    let package: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("package.json")).unwrap()).unwrap();
    assert_eq!(package["devDependencies"]["@tauri-apps/cli"], "^2");
    assert_eq!(
        package["dependencies"]["@lairport/core"],
        concat!("^", env!("CARGO_PKG_VERSION")),
        "device APIs work in pages right away"
    );
    assert_eq!(package["scripts"]["dev:server"], "cargo run", "the rest of package.json is kept");

    let mobile = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    assert!(mobile.contains("name = \"Acme\""), "APP_NAME from .env: {mobile}");
    assert!(mobile.contains("url = \"https://acme.com\""), "trailing slash trimmed: {mobile}");

    let cargo = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("# Keep `app` as the library name."));
    assert!(cargo.contains("members = [\"apps/native\", \"crates/shared\"]"));
    assert!(!cargo.contains("shared ="), "an unused dependency warns on every build: {cargo}");

    for file in [
        "apps/native/tauri.conf.json",
        "apps/native/capabilities/mobile.json",
        "apps/native/src/plugins.rs",
        "apps/native/icons/icon.png",
        "crates/shared/src/lib.rs",
        "resources/native/icon.png",
        ".agents/skills/building-native-apps/SKILL.md",
        ".claude/skills/building-native-apps/SKILL.md",
        ".github/workflows/lairport.yml",
        ".github/workflows/lairport-android.yml",
        "apps/native/ios/LairportPlugin.swift",
    ] {
        assert!(root.join(file).exists(), "{file} was not created");
    }
    let manifest = std::fs::read_to_string(root.join("apps/native/Cargo.toml")).unwrap();
    assert!(manifest.contains(&plugin_line("haptics")), "{manifest}");
    let agents = std::fs::read_to_string(root.join("AGENTS.md")).unwrap();
    assert!(agents.contains("- `inertia-frontend` — Pages.\n- `building-native-apps` —"), "{agents}");

    cli(root).args(["sync", "--check"]).assert().success();
    cli(root)
        .args(["init", "--yes", "--no-install"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("already has lairport.toml"));
}

#[test]
fn init_workflows_give_the_token_to_one_step() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    for (file, job, last) in [
        ("lairport.yml", "native", "cd apps/native && cargo check"),
        ("lairport-android.yml", "build", "lairport build ${{ matrix.build }}"),
    ] {
        let text = std::fs::read_to_string(root.join(".github/workflows").join(file)).unwrap();
        let workflow = &YamlLoader::load_from_str(&text).unwrap()[0];
        let steps = workflow["jobs"][job]["steps"].as_vec().unwrap();
        assert_eq!(steps.last().unwrap()["run"].as_str(), Some(last), "{file}");

        assert_eq!(text.matches("LAIRPORT_CLOUD_TOKEN:").count(), 1, "{file}");
        let download = steps.iter().find(|step| step["name"].as_str() == Some("Download crates")).unwrap();
        assert!(!download["env"]["LAIRPORT_CLOUD_TOKEN"].is_badvalue(), "{file}");
    }

    // The developer's own version stays.
    let android = root.join(".github/workflows/lairport-android.yml");
    std::fs::write(&android, "name: Mine\n").unwrap();
    init_with(root, &["--force"]).success();
    assert_eq!(std::fs::read_to_string(&android).unwrap(), "name: Mine\n");
}

#[test]
fn init_refuses_a_package_named_native_before_it_writes() {
    let app = laravel_app();
    let root = app.path();
    let cargo = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let named = cargo.replacen("name = \"acme-app\"", "name = \"native\"", 1);
    assert_ne!(named, cargo);
    std::fs::write(root.join("Cargo.toml"), named).unwrap();
    let before = snapshot(root, &["."]);
    init_with(root, &[])
        .code(1)
        .stderr(predicate::str::contains("init::package_named_native"))
        .stderr(predicate::str::contains("rename it in Cargo.toml, such as to `name = \"native-app\"`"));
    assert!(snapshot(root, &["."]) == before);
}

#[test]
fn init_refuses_a_name_that_crates_shared_has() {
    let refused = |root: &Path, message: &str, manifest: &str| {
        let before = snapshot(root, &["."]);
        init_with(root, &[])
            .code(1)
            .stderr(predicate::str::contains("init::package_named_shared"))
            .stderr(predicate::str::contains(message))
            .stderr(predicate::str::contains(format!("rename it in {manifest}, such as to `name = \"shared-app\"`")));
        assert!(snapshot(root, &["."]) == before);
    };
    let write_crate = |root: &Path, dir: &str, name: &str| {
        std::fs::create_dir_all(root.join(dir).join("src")).unwrap();
        let manifest = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n");
        std::fs::write(root.join(dir).join("Cargo.toml"), manifest).unwrap();
        std::fs::write(root.join(dir).join("src/lib.rs"), "").unwrap();
    };

    let app = laravel_app();
    let root = app.path();
    let cargo = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    std::fs::write(root.join("Cargo.toml"), cargo.replacen("name = \"acme-app\"", "name = \"shared\"", 1)).unwrap();
    refused(
        root,
        "this app's Cargo package is named `shared`, and so is the one Lairport adds in crates/shared",
        "Cargo.toml",
    );
    write_crate(root, "crates/shared", "shared");
    refused(root, "and so is the one in crates/shared", "Cargo.toml");
    // One of your own there with another name is no problem.
    write_crate(root, "crates/shared", "acme-shared");
    init_with(root, &[]).success();

    // Another crate of the workspace can have the name too.
    let app = laravel_app();
    let root = app.path();
    std::fs::write(root.join("Cargo.toml"), format!("{cargo}\n[workspace]\nmembers = [\"crates/*\"]\n")).unwrap();
    write_crate(root, "crates/common", "shared");
    refused(root, "the Cargo package in crates/common is named `shared`", "crates/common/Cargo.toml");
}

#[test]
fn the_workflows_keep_paid_crates_out_of_a_public_cache() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    for (file, job) in [("lairport.yml", "native"), ("lairport-android.yml", "build")] {
        let text = std::fs::read_to_string(root.join(".github/workflows").join(file)).unwrap();
        assert_eq!(text.matches("rust-cache@").count(), 1, "{file}");
        let workflow = &YamlLoader::load_from_str(&text).unwrap()[0];
        let steps = workflow["jobs"][job]["steps"].as_vec().unwrap();
        let cache = steps.iter().find(|step| step["uses"].as_str().is_some_and(|uses| uses.contains("rust-cache@")));
        let condition = cache.unwrap()["if"].as_str().unwrap_or_default();
        assert!(condition.contains(".outputs.paid == 'false'"), "{file}: {condition}");
        assert!(condition.contains("github.event.repository.private"), "{file}: {condition}");
    }
}

/// The guide "Releasing from GitHub Actions" shows this file, and the developer copies it.
#[test]
fn the_release_workflow_runs_commands_the_cli_has() {
    let text = include_str!("../templates/workflow-release.yml");
    let workflow = &YamlLoader::load_from_str(text).unwrap()[0];
    let mut commands = Vec::new();
    for (_, job) in workflow["jobs"].as_hash().unwrap() {
        let runs = job["steps"].as_vec().unwrap().iter().filter_map(|step| step["run"].as_str());
        commands.extend(runs.flat_map(str::lines).map(str::trim).filter(|line| line.starts_with("lairport ")));
    }
    assert_eq!(commands.len(), 4, "{commands:?}");
    for command in commands {
        let cli = <lairport::Cli as clap::Parser>::try_parse_from(command.split_whitespace());
        match cli.unwrap_or_else(|error| panic!("{command}: {error}")).command {
            // The tag started the workflow, so it is there already.
            lairport::Command::Submit(args) => assert!(!args.tag, "{command}"),
            lairport::Command::Build(args) => assert!(args.release, "{command}"),
            other => panic!("{command}: {other:?}"),
        }
    }
}

/// Runs the script of the step `name` in the workflow `file` as GitHub does, and gives its outputs.
#[cfg(unix)]
fn workflow_step(root: &Path, file: &str, job: &str, name: &str, env: (&str, &str)) -> String {
    let text = std::fs::read_to_string(root.join(".github/workflows").join(file)).unwrap();
    let workflow = &YamlLoader::load_from_str(&text).unwrap()[0];
    let steps = workflow["jobs"][job]["steps"].as_vec().unwrap();
    let step = steps.iter().find(|step| step["name"].as_str() == Some(name)).unwrap();
    let folder = TempDir::new().unwrap();
    let outputs = folder.path().join("outputs");
    let run = std::process::Command::new("bash")
        .args(["-e", "-c", step["run"].as_str().unwrap()])
        .current_dir(root)
        .env("GITHUB_OUTPUT", &outputs)
        .env(env.0, env.1)
        .output()
        .unwrap();
    assert!(run.status.success(), "{file}: {}", String::from_utf8_lossy(&run.stderr));
    std::fs::read_to_string(outputs).unwrap()
}

#[cfg(unix)]
#[test]
fn the_workflow_looks_for_native_changes() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let toml = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    git(root, &["init", "-q"]);
    let commit = || {
        git(root, &["add", "-A"]);
        git(root, &["commit", "-qm", "Change"]);
    };
    // What the check says about a commit that changes only `path`.
    let native = |path: &str| {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, format!("{}\n", std::fs::read_to_string(&file).unwrap_or_default())).unwrap();
        commit();
        workflow_step(root, "lairport.yml", "changes", "Look for native changes", ("BASE", "HEAD~1"))
    };

    commit();
    assert_eq!(native("resources/css/app.css"), "native=false\n");
    assert_eq!(native("public/logo.png"), "native=false\n", "not the app's icon yet");
    for path in [
        "lairport.toml",
        "apps/native/src/lib.rs",
        "crates/shared/src/lib.rs",
        "resources/native/icon.png",
        "lang/fr.json",
    ] {
        assert_eq!(native(path), "native=true\n", "{path}");
    }

    // The icon can be anywhere, and lairport.toml has two ways to write it.
    for icon in ["[icon]\nsource = \"public/logo.png\"\n", "icon.source = 'public/logo.png'\n"] {
        std::fs::write(root.join("lairport.toml"), format!("{icon}\n{toml}")).unwrap();
        commit();
        assert_eq!(native("public/logo.png"), "native=true\n", "{icon}");
        assert_eq!(native("resources/css/app.css"), "native=false\n", "{icon}");
    }

    // A first push has no commit to compare with.
    let zeros = "0".repeat(40);
    let first = workflow_step(root, "lairport.yml", "changes", "Look for native changes", ("BASE", &zeros));
    assert_eq!(first, "native=true\n");
}

#[cfg(unix)]
#[test]
fn the_workflows_look_for_paid_plugins() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let step = |file: &str, job: &str, token: &str| {
        workflow_step(root, file, job, "Look for paid plugins", ("HAS_TOKEN", token))
    };
    let lairport = |token: &str| step("lairport.yml", "native", token);
    let android = |token: &str| step("lairport-android.yml", "plugins", token);

    assert_eq!(lairport("false"), "paid=false\ncompile=true\nshared=true\n", "a free app needs no token");
    assert_eq!(android("false"), "paid=false\ncompile=true\n");

    let manifest = root.join("apps/native/Cargo.toml");
    let paid = "\n[dependencies.lairport-oauth]\nversion = \"0.1\"\nregistry = \"lairport\"\n";
    std::fs::write(&manifest, std::fs::read_to_string(&manifest).unwrap() + paid).unwrap();
    assert_eq!(lairport("true"), "paid=true\ncompile=true\nshared=true\n");
    assert_eq!(android("true"), "paid=true\ncompile=true\n");
    assert_eq!(android("false"), "paid=true\ncompile=false\n");

    // Without a token, the shared tests need a root lock file that names no paid crate.
    let lock = root.join("Cargo.lock");
    for (text, shared) in [
        (None, false),
        (Some("version = 4\n"), true),
        (Some("source = \"sparse+https://registry.lairport.app/index/\"\n"), false),
    ] {
        let _ = std::fs::remove_file(&lock);
        if let Some(text) = text {
            std::fs::write(&lock, text).unwrap();
        }
        assert_eq!(lairport("false"), format!("paid=true\ncompile=false\nshared={shared}\n"), "{text:?}");
    }
}

#[test]
fn init_installs_with_the_apps_package_manager_in_ci() {
    for (lock, install) in [
        ("package-lock.json", "npm ci"),
        ("pnpm-lock.yaml", "npm install --global pnpm && pnpm install --frozen-lockfile"),
        ("yarn.lock", "corepack enable && yarn install"),
        ("bun.lock", "npm install --global bun && bun install --frozen-lockfile"),
    ] {
        let app = laravel_app();
        let root = app.path();
        std::fs::write(root.join(lock), "").unwrap();
        init(root);
        let text = std::fs::read_to_string(root.join(".github/workflows/lairport-android.yml")).unwrap();
        let workflow = &YamlLoader::load_from_str(&text).unwrap()[0];
        let steps = workflow["jobs"]["build"]["steps"].as_vec().unwrap();
        let step = steps.iter().find(|step| step["name"].as_str() == Some("Install npm packages")).unwrap();
        assert_eq!(step["run"].as_str(), Some(install), "{lock}");
    }
}

#[test]
fn init_warns_about_a_new_id_that_ends_in_app() {
    let warning = "`com.acme.app` ends in `.app`, as macOS apps do";
    let app = laravel_app();
    let root = app.path();
    init_with(root, &["--id", "com.acme.app"])
        .success()
        .stderr(predicate::str::contains(warning))
        .stderr(predicate::str::contains("such as to `com.acme.mobile`"));
    // The app may be in a store with the ID it has.
    init_with(root, &["--force"]).success().stderr(predicate::str::contains(warning).not());
    init_with(root, &["--force", "--id", "com.acme.receipts"])
        .success()
        .stderr(predicate::str::contains("ends in `.app`").not());
}

#[test]
fn init_in_a_virtual_workspace_takes_lairport_from_the_workspace() {
    let dir = tempfile::Builder::new().prefix("acme-workspace").tempdir().unwrap();
    let root = dir.path();
    std::fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n\n[workspace.dependencies]\nlaravel-rust = { version = \"0.5\", features = [\"reverb\"] }\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("crates/billing/src")).unwrap();
    std::fs::write(root.join("crates/billing/Cargo.toml"), "[package]\nname = \"billing\"\nversion = \"0.1.0\"\n")
        .unwrap();
    std::fs::create_dir_all(root.join("crates/server/src")).unwrap();
    std::fs::write(
        root.join("crates/server/Cargo.toml"),
        "[package]\nname = \"server\"\nversion = \"0.1.0\"\n\n[dependencies]\nlaravel-rust.workspace = true\n",
    )
    .unwrap();
    std::fs::write(
        root.join("crates/server/src/app.rs"),
        "pub fn app() -> Application {\n    Application::configure()\n        .create()\n}\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join(".github/workflows")).unwrap();

    cli(root)
        .args(["init", "--yes", "--no-install", "--id", "com.acme.app", "--url", "https://acme.com"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Registered NativeServiceProvider in crates/server/src/app.rs."));
    let workflow = std::fs::read_to_string(root.join(".github/workflows/lairport.yml")).unwrap();
    assert!(workflow.contains(" resources/native/ crates/server/lang/ Cargo.toml "), "{workflow}");

    let workspace: toml_edit::DocumentMut = std::fs::read_to_string(root.join("Cargo.toml")).unwrap().parse().unwrap();
    assert!(workspace.get("dependencies").is_none(), "a virtual manifest can't have [dependencies]");
    let lairport = &workspace["workspace"]["dependencies"]["lairport"];
    assert_eq!(
        (lairport["package"].as_str(), lairport["version"].as_str()),
        (Some("lairport-laravel"), Some(package_version().as_str()))
    );
    let members: Vec<&str> =
        workspace["workspace"]["members"].as_array().unwrap().iter().filter_map(|member| member.as_str()).collect();
    assert_eq!(members, ["crates/*", "apps/native", "crates/shared"]);
    let server = std::fs::read_to_string(root.join("crates/server/Cargo.toml")).unwrap();
    assert!(server.contains("lairport = { workspace = true }"), "{server}");
    let billing = std::fs::read_to_string(root.join("crates/billing/Cargo.toml")).unwrap();
    assert!(!billing.contains("lairport"), "only the server's crate uses it");
    assert!(std::fs::read_to_string(root.join("crates/server/src/app.rs")).unwrap().contains("NativeServiceProvider"));
    assert!(!root.join("src/app.rs").exists());
}

#[test]
fn init_fails_when_the_package_install_fails_after_setting_everything_else_up() {
    let app = laravel_app();
    let root = app.path();
    // No package manager on the PATH, so the install fails to start.
    let empty = TempDir::new().unwrap();
    cli(root)
        .args(["init", "--yes", "--id", "com.acme.app", "--url", "https://acme.com"])
        .env("PATH", empty.path())
        .assert()
        .failure()
        .stderr(predicate::str::contains("init::install_failed"))
        .stderr(predicate::str::contains("everything else is set up"));
    assert!(root.join("lairport.toml").exists());
    assert!(root.join("apps/native/src/plugins.rs").exists());
}

#[test]
fn init_shortens_a_long_app_name_from_env_to_fit_the_stores() {
    let app = laravel_app();
    let root = app.path();
    std::fs::write(root.join(".env"), "APP_NAME=\"Acme Expense Receipts and Mileage Tracker\"\n").unwrap();
    init(root);
    let config = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    assert!(config.contains("name = \"Acme Expense Receipts and\""), "{config}");
}

#[test]
fn init_dry_run_with_a_starter_kit_writes_nothing() {
    let app = laravel_app();
    let root = app.path();
    let before = std::fs::read_dir(root).unwrap().count();
    let cargo = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let package = std::fs::read_to_string(root.join("package.json")).unwrap();
    cli(root)
        .args([
            "init",
            "--yes",
            "--dry-run",
            "--starter-kit",
            "hybrid",
            "--id",
            "com.acme.app",
            "--url",
            "https://acme.com",
        ])
        .assert()
        .success()
        .stderr(predicate::str::contains("add the hybrid starter kit"));
    assert_eq!(std::fs::read_dir(root).unwrap().count(), before);
    assert_eq!(std::fs::read_to_string(root.join("Cargo.toml")).unwrap(), cargo);
    assert_eq!(std::fs::read_to_string(root.join("package.json")).unwrap(), package);
}

#[test]
fn init_native_kit_lists_each_file_once() {
    let app = laravel_app();
    let output = cli(app.path()).args(["init", "--yes", "--dry-run", "--starter-kit=native"]).output().unwrap();
    assert!(output.status.success());
    let plan = String::from_utf8(output.stderr).unwrap();
    let mut files: Vec<&str> = plan
        .lines()
        .filter_map(|line| line.trim().split_once(' '))
        .filter(|(verb, _)| ["create", "replace", "generate"].contains(verb))
        .map(|(_, path)| path)
        .collect();
    // In both kits, and in the native one alone.
    assert!(files.contains(&"src/routes/web.rs") && files.contains(&"src/models/note.rs"), "{plan}");
    files.sort();
    let listed = files.len();
    files.dedup();
    assert_eq!(files.len(), listed, "{plan}");
}

#[test]
fn init_dry_run_writes_nothing() {
    let app = laravel_app();
    cli(app.path())
        .args(["init", "--yes", "--no-install", "--dry-run", "--url", "https://acme.com"])
        .assert()
        .success()
        .stderr(predicate::str::contains("create apps/native/Cargo.toml"))
        .stderr(predicate::str::contains("update package.json: add @lairport/core and @tauri-apps/cli"))
        .stderr(predicate::str::contains("generate apps/native/tauri.conf.json"))
        .stderr(predicate::str::contains("generate apps/native/.gitattributes"));
    assert!(!app.path().join("lairport.toml").exists());
}

#[test]
fn init_rejects_an_invalid_flag_value_with_the_fix() {
    let app = laravel_app();
    cli(app.path())
        .args(["init", "--yes", "--no-install", "--id", "com.acme-corp.app"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("--id: `com.acme-corp.app` is not a valid app ID"))
        .stderr(predicate::str::contains("try `com.acmecorp.app`"));
    // Tauri refuses to build an ID with `_`, so it is rejected here rather than at build time.
    cli(app.path())
        .args(["init", "--yes", "--no-install", "--id", "com.example.endo_baddie"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("try `com.example.endobaddie`"));
    cli(app.path()).args(["init", "--yes", "--no-install", "--id", "com.new.app"]).assert().code(1).stderr(
        predicate::str::contains("`new` is a Java keyword, which Android rejects in app IDs; try `com.newapp.app`"),
    );
    assert!(!app.path().join("lairport.toml").exists());
}

#[test]
fn editing_lairport_toml_makes_sync_check_fail_until_sync_runs() {
    let app = laravel_app();
    let root = app.path();
    init(root);

    let path = root.join("lairport.toml");
    let edited = std::fs::read_to_string(&path).unwrap().replace("haptics = true", "haptics = true\nstore = true");
    std::fs::write(&path, edited).unwrap();

    cli(root)
        .args(["sync", "--check"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("apps/native/Cargo.toml"))
        .stderr(predicate::str::contains("apps/native/src/plugins.rs"));
    cli(root).arg("sync").assert().success();
    cli(root).args(["sync", "--check"]).assert().success();
    let plugins = std::fs::read_to_string(root.join("apps/native/src/plugins.rs")).unwrap();
    assert!(plugins.contains("tauri_plugin_store::Builder::default().build()"));
}

/// Every file under `dirs`, with its bytes, so a test can tell that nothing changed.
fn snapshot(root: &Path, dirs: &[&str]) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(path: &Path, files: &mut Vec<(PathBuf, Vec<u8>)>) {
        if path.is_dir() {
            for entry in std::fs::read_dir(path).unwrap() {
                walk(&entry.unwrap().path(), files);
            }
        } else {
            files.push((path.to_owned(), std::fs::read(path).unwrap()));
        }
    }
    let mut files = Vec::new();
    for dir in dirs {
        walk(&root.join(dir), &mut files);
    }
    files.sort();
    files
}

#[test]
fn syncing_twice_changes_no_file() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    // Every table lairport.toml has, so every generator runs.
    std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../config/tests/full.toml"), root.join("lairport.toml"))
        .unwrap();
    cli(root).arg("sync").assert().success();
    let synced = snapshot(root, &["apps", "lairport.toml"]);

    cli(root).arg("sync").assert().success().stderr(predicate::str::contains("Native files are already up to date."));
    assert!(snapshot(root, &["apps", "lairport.toml"]) == synced, "the second sync changed a file");
}

/// An app with Compose screens and an Android project, whose top-level Gradle file has `classpath`.
fn app_with_compose_screens(classpath: &str) -> TempDir {
    let app = laravel_app();
    let root = app.path();
    init(root);
    cli(root).args(["install", "native-screens"]).assert().success();
    let android = root.join("apps/native/gen/android");
    let activity = android.join("app/src/main/java/com/acme/app");
    std::fs::create_dir_all(&activity).unwrap();
    std::fs::write(activity.join("MainActivity.kt"), "class MainActivity : TauriActivity()\n").unwrap();
    let gradle = format!("buildscript {{\n    dependencies {{\n        {classpath}\n    }}\n}}\n");
    std::fs::write(android.join("build.gradle.kts"), gradle).unwrap();
    app
}

#[test]
fn sync_writes_the_navigator() {
    let app = app_with_compose_screens(r#"classpath("org.jetbrains.kotlin:kotlin-gradle-plugin:2.2.10")"#);
    let root = app.path();
    cli(root).arg("sync").assert().success();
    let navigator = root.join("apps/native/gen/android/app/src/main/java/screens/NativeNavigator.kt");
    let kotlin = std::fs::read_to_string(&navigator).unwrap();
    assert!(kotlin.contains("\npackage screens\n") && kotlin.contains("class NativeNavigator"), "{kotlin}");
    let synced = snapshot(root, &["apps"]);
    cli(root).arg("sync").assert().success().stderr(predicate::str::contains("Native files are already up to date."));
    assert!(snapshot(root, &["apps"]) == synced, "the second sync changed a file");

    // Without the screens nothing in it needs Compose.
    std::fs::remove_dir_all(root.join("apps/native/android/screens")).unwrap();
    cli(root).arg("sync").assert().success();
    assert!(std::fs::read_to_string(&navigator).unwrap().ends_with("\npackage screens\n"));
}

/// Tauri compiles `icons/icon.png` into the app, and takes only 8-bit RGBA.
#[test]
fn sync_gives_the_icon_an_alpha_channel() {
    use image::{DynamicImage, ImageFormat, Rgba};

    let app = laravel_app();
    let root = app.path();
    init(root);
    let picture = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(8, 8, Rgba([200, 10, 10, 255])));
    let ours = root.join("resources/native/icon.png");
    let tauris = root.join("apps/native/icons/icon.png");
    for source in [
        DynamicImage::ImageRgb8(picture.to_rgb8()),
        DynamicImage::ImageLuma8(picture.to_luma8()),
        DynamicImage::ImageRgba16(picture.to_rgba16()),
    ] {
        source.save_with_format(&ours, ImageFormat::Png).unwrap();
        cli(root).arg("sync").assert().success();
        let written = image::open(&tauris).unwrap();
        assert_eq!(written.color(), image::ColorType::Rgba8, "from {:?}", source.color());
        assert_eq!(written.to_rgba8(), source.to_rgba8());
    }

    picture.save_with_format(&ours, ImageFormat::Png).unwrap();
    cli(root).arg("sync").assert().success();
    assert_eq!(std::fs::read(&tauris).unwrap(), std::fs::read(&ours).unwrap(), "an RGBA icon stays as it is");
}

#[test]
fn sync_warns_without_the_kotlin_plugin() {
    let app = app_with_compose_screens(r#"classpath("com.android.tools.build:gradle:9.5.2")"#);
    let root = app.path();
    let missing = "gen/android/build.gradle.kts has no `classpath(\"org.jetbrains.kotlin:kotlin-gradle-plugin:`";
    for args in [&["sync"][..], &["sync", "--check"]] {
        cli(root).args(args).assert().success().stderr(predicate::str::contains(missing).count(1));
    }

    // An app without Compose screens doesn't need the line.
    std::fs::remove_dir_all(root.join("apps/native/android/screens")).unwrap();
    cli(root).arg("sync").assert().success().stderr(predicate::str::contains(missing).not());
}

#[test]
fn sync_removes_an_old_capability_file() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let toml = root.join("lairport.toml");
    let before = std::fs::read_to_string(&toml).unwrap();
    // A plugin that only one desktop system has gets a file for that system.
    let custom =
        "\n[plugins.custom.hello]\nversion = \"=1.0.0\"\nplatforms = [\"macos\"]\npermissions = [\"hello:default\"]\n";
    std::fs::write(&toml, format!("{before}{custom}")).unwrap();
    cli(root).arg("sync").assert().success();
    let macos = root.join("apps/native/capabilities/macos.json");
    let generated = std::fs::read_to_string(&macos).unwrap();

    std::fs::write(&toml, &before).unwrap();
    cli(root)
        .args(["sync", "--check"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("apps/native/capabilities/macos.json"));
    assert!(macos.exists(), "--check removes nothing");
    cli(root)
        .arg("sync")
        .assert()
        .success()
        .stderr(predicate::str::contains("Removed apps/native/capabilities/macos.json."));
    assert!(!macos.exists());
    cli(root).args(["sync", "--check"]).assert().success();

    // Also when it is all that is left to do, as after a merge that brings the file back.
    std::fs::write(&macos, generated).unwrap();
    cli(root)
        .args(["sync", "--check"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("1 generated file is out of date:"));
    cli(root).arg("sync").assert().success().stderr(predicate::str::contains("already up to date").not());
    assert!(!macos.exists());

    // One of your own stays.
    let own = r#"{ "identifier": "macos", "windows": ["main"], "permissions": ["core:default"] }"#;
    std::fs::write(&macos, own).unwrap();
    cli(root).args(["sync", "--check"]).assert().success();
    cli(root).arg("sync").assert().success();
    assert_eq!(std::fs::read_to_string(&macos).unwrap(), own);
}

#[test]
fn sync_keeps_project_files_out_of_vite_and_doctor_checks_it() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let vite = root.join("vite.config.ts");
    let check = || {
        let output = cli(root).args(["doctor", "--json", "--platform", "android"]).output().unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        report["checks"].as_array().unwrap().iter().find(|check| check["name"] == "Vite file access").cloned()
    };
    assert_eq!(check(), None, "an app without Vite has nothing to check");

    let config = "export default defineConfig({\n    server: {\n        host: 'localhost',\n        watch: { ignored: ['**/target/**'] },\n    },\n});\n";
    std::fs::write(&vite, config).unwrap();
    let before = check().unwrap();
    assert_eq!(before["status"], "warn");
    assert_eq!(before["fix"], "lairport sync");

    cli(root).arg("sync").assert().success().stderr(predicate::str::contains("Wrote vite.config.ts."));
    let synced = std::fs::read_to_string(&vite).unwrap();
    assert!(synced.contains("'*.rs',"), "{synced}");
    assert!(synced.contains("watch: { ignored: ['**/target/**', '**/apps/native/**'] },"), "{synced}");
    assert_eq!(check().unwrap()["status"], "ok");
    cli(root).args(["sync", "--check"]).assert().success();

    // Options of your own stay as they are, and doctor says what to add.
    let own = "export default defineConfig({ server: { fs: { allow: ['..'] } } });\n";
    std::fs::write(&vite, own).unwrap();
    cli(root).arg("sync").assert().success();
    assert_eq!(std::fs::read_to_string(&vite).unwrap(), own);
    let own = check().unwrap();
    assert_eq!(own["status"], "warn");
    let hint = own["hint"].as_str().unwrap();
    assert!(hint.contains("'.env', '.env.*'") && hint.contains("'*.rs'"), "{hint}");
}

#[test]
fn sync_raises_an_older_plugin_and_removes_one_you_turn_off() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    cli(root).args(["install", "camera"]).assert().success();
    let manifest = root.join("apps/native/Cargo.toml");
    let synced = std::fs::read_to_string(&manifest).unwrap();
    let wanted = plugin("camera").version;
    let line = format!("lairport-camera = \"{wanted}\"");
    assert!(synced.contains(&line), "{synced}");

    std::fs::write(&manifest, synced.replace(&line, "lairport-camera = \"0.1.0-alpha.1\"")).unwrap();
    cli(root).args(["sync", "--check"]).assert().code(1).stderr(predicate::str::contains("apps/native/Cargo.toml"));
    cli(root).arg("sync").assert().success().stderr(predicate::str::contains(format!(
        "Raised `lairport-camera` from 0.1.0-alpha.1 to {wanted} in apps/native/Cargo.toml."
    )));
    assert_eq!(std::fs::read_to_string(&manifest).unwrap(), synced);

    let toml = root.join("lairport.toml");
    let edited = std::fs::read_to_string(&toml).unwrap().replace("haptics = true", "haptics = false");
    std::fs::write(&toml, edited).unwrap();
    cli(root).arg("sync").assert().success().stderr(predicate::str::contains(
        "Removed `tauri-plugin-haptics` from apps/native/Cargo.toml, because `haptics` is off in lairport.toml.",
    ));
    assert!(!std::fs::read_to_string(&manifest).unwrap().contains("tauri-plugin-haptics"));

    // The same crate, added back by hand for the app's own Rust, stays.
    let own = std::fs::read_to_string(&manifest)
        .unwrap()
        .replace("[dependencies]\n", "[dependencies]\ntauri-plugin-haptics = \"2\"\n");
    std::fs::write(&manifest, &own).unwrap();
    cli(root).arg("sync").assert().success().stderr(predicate::str::contains("run `lairport install haptics`"));
    assert_eq!(std::fs::read_to_string(&manifest).unwrap(), own);
}

#[test]
fn sync_keeps_the_crate_a_custom_plugin_uses() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    cli(root).args(["install", "store"]).assert().success();
    let (toml, manifest) = (root.join("lairport.toml"), root.join("apps/native/Cargo.toml"));
    let on = std::fs::read_to_string(&toml).unwrap();
    assert!(on.contains("store = true"), "{on}");
    let off = on.replace("store = true", "store = false");
    let custom = "\n[plugins.custom.settings]\ninit = \"tauri_plugin_store::Builder::new().build()\"\n";
    std::fs::write(&toml, format!("{off}{custom}")).unwrap();
    // The first sync still finds its own registration in src/plugins.rs, and the second the custom one.
    for _ in 0..2 {
        cli(root)
            .arg("sync")
            .assert()
            .success()
            .stderr(predicate::str::contains("Removed").not())
            .stderr(predicate::str::contains("lairport install store").not());
        assert!(std::fs::read_to_string(&manifest).unwrap().contains("tauri-plugin-store"));
    }
    // Without the entry the crate is still the developer's.
    std::fs::write(&toml, off).unwrap();
    cli(root).arg("sync").assert().success().stderr(predicate::str::contains("run `lairport install store`"));
    assert!(std::fs::read_to_string(&manifest).unwrap().contains("tauri-plugin-store"));
}

#[test]
fn sync_adds_and_removes_a_custom_plugin() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let toml = root.join("lairport.toml");
    let before = std::fs::read_to_string(&toml).unwrap();
    let read = |file: &str| std::fs::read_to_string(root.join("apps/native").join(file)).unwrap();
    let manifest = read("Cargo.toml");
    let custom = "\n[plugins.custom.hello]\npath = \"plugins/hello\"\nplatforms = [\"ios\"]\npermissions = [\"hello:default\"]\n";
    std::fs::write(&toml, format!("{before}{custom}")).unwrap();

    cli(root)
        .arg("sync")
        .assert()
        .failure()
        .stderr(predicate::str::contains("sync::custom_plugin_missing"))
        .stderr(predicate::str::contains("There is no crate at plugins/hello."))
        .stderr(predicate::str::contains("fix `path` in [plugins.custom.hello]"));
    assert_eq!(read("Cargo.toml"), manifest);

    std::fs::create_dir_all(root.join("plugins/hello")).unwrap();
    std::fs::write(root.join("plugins/hello/Cargo.toml"), "[package]\nname = \"tauri-plugin-hello\"\n").unwrap();
    cli(root).arg("sync").assert().success();
    let table =
        "[target.'cfg(target_os = \"ios\")'.dependencies]\ntauri-plugin-hello = { path = \"../../plugins/hello\" }\n";
    assert!(read("Cargo.toml").contains(table), "{}", read("Cargo.toml"));
    assert!(read("src/plugins.rs").contains("tauri_plugin_hello::init()"));
    assert!(read("capabilities/ios.json").contains("hello:default"));
    cli(root).args(["sync", "--check"]).assert().success();
    cli(root).arg("sync").assert().success().stderr(predicate::str::contains("already up to date"));

    std::fs::write(&toml, &before).unwrap();
    cli(root)
        .arg("sync")
        .assert()
        .success()
        .stderr(predicate::str::contains(
            "Removed `tauri-plugin-hello` from apps/native/Cargo.toml, because no [plugins.custom] entry in lairport.toml uses it.",
        ))
        .stderr(predicate::str::contains("Removed apps/native/capabilities/ios.json."));
    assert_eq!(read("Cargo.toml"), manifest);
    assert!(!read("src/plugins.rs").contains("tauri_plugin_hello"));
    assert!(root.join("plugins/hello/Cargo.toml").exists(), "your plugin's own files stay");
}

/// The record of the CLI that made the native files.
const VERSION_FILE: &str = "apps/native/.lairport-version";

/// This CLI's version, as the record holds it.
const RECORD: &str = concat!(env!("CARGO_PKG_VERSION"), "\n");

/// A release before every other one with this CLI's minor version, such as `0.14.0-0`.
fn older_patch() -> String {
    let (major, minor) = (env!("CARGO_PKG_VERSION_MAJOR"), env!("CARGO_PKG_VERSION_MINOR"));
    format!("{major}.{minor}.0-0")
}

#[test]
fn sync_records_its_version() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let record = root.join(VERSION_FILE);
    assert_eq!(std::fs::read_to_string(&record).unwrap(), RECORD);

    // An app from before 0.14 has no record, which is not an error.
    std::fs::remove_file(&record).unwrap();
    cli(root).args(["sync", "--check"]).assert().code(1).stderr(predicate::str::contains(VERSION_FILE));
    assert!(!record.exists(), "--check writes nothing");
    cli(root).arg("sync").assert().success().stderr(predicate::str::contains("moved from").not());
    assert_eq!(std::fs::read_to_string(&record).unwrap(), RECORD);

    // Another minor version moves the app, even when no other file differs.
    std::fs::write(&record, "0.1.0\n").unwrap();
    cli(root).arg("sync").assert().success().stderr(predicate::str::contains(concat!(
        "This app moved from Lairport 0.1.0 to ",
        env!("CARGO_PKG_VERSION"),
        ". Run `lairport upgrade` to move its packages too."
    )));
    assert_eq!(std::fs::read_to_string(&record).unwrap(), RECORD);
    cli(root).args(["sync", "--check"]).assert().success();
}

#[test]
fn an_older_cli_refuses_to_sync() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    std::fs::write(root.join(VERSION_FILE), "99.0.0\n").unwrap();
    // A change each command would write.
    let path = root.join("lairport.toml");
    let edited = std::fs::read_to_string(&path).unwrap().replace("haptics = true", "haptics = true\nstore = true");
    std::fs::write(&path, edited).unwrap();
    let files = ["apps", "crates", "resources", ".agents", "lairport.toml", "Cargo.toml", "package.json"];
    let before = snapshot(root, &files);

    for args in [
        &["sync"][..],
        &["sync", "--check"],
        &["dev", "--no-server"],
        &["build", "desktop"],
        &["verify", "browser"],
        &["install", "native-screens", "clipboard-manager"],
        &["init", "--yes", "--no-install", "--force", "--id", "com.acme.app", "--url", "https://acme.com"],
    ] {
        cli(root)
            .args(args)
            .assert()
            .code(1)
            .stderr(predicate::str::contains("project::older_cli"))
            .stderr(predicate::str::contains("this app's native files come from Lairport 99.0.0"))
            .stderr(predicate::str::contains("cargo install lairport --version 99.0.0 --locked"));
        assert!(snapshot(root, &files) == before, "{args:?} changed a file");
    }

    // Lairport Cloud's builder may be older. It leaves the record alone.
    cli(root).arg("sync").env("LAIRPORT_SKIP_VERSION_CHECK", "1").assert().success();
    assert!(std::fs::read_to_string(root.join("apps/native/src/plugins.rs")).unwrap().contains("tauri_plugin_store"));
    assert_eq!(std::fs::read_to_string(root.join(VERSION_FILE)).unwrap(), "99.0.0\n");
}

#[test]
fn a_newer_patch_with_no_changes_writes_nothing() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let older = older_patch();
    std::fs::write(root.join(VERSION_FILE), format!("{older}\n")).unwrap();
    // A file that names the version that made it names the older one.
    for file in [
        "src/plugins.rs",
        "ios/LairportPlugin.swift",
        "tauri.ios.conf.json",
        "tauri.macos.conf.json",
        "tauri.windows.conf.json",
        "tauri.linux.conf.json",
    ] {
        let file = format!("apps/native/{file}");
        let text = std::fs::read_to_string(root.join(&file)).unwrap();
        assert!(text.contains(env!("CARGO_PKG_VERSION")), "{file} names no version");
        std::fs::write(root.join(&file), text.replace(env!("CARGO_PKG_VERSION"), &older)).unwrap();
    }
    let before = snapshot(root, &["apps"]);
    cli(root).args(["sync", "--check"]).assert().success();
    cli(root).arg("sync").assert().success().stderr(predicate::str::contains("already up to date"));
    assert!(snapshot(root, &["apps"]) == before, "sync changed a file");

    // Once a file differs, the agent skill included, the app moves to this version.
    std::fs::write(root.join(".agents/skills/building-native-apps/SKILL.md"), "old").unwrap();
    cli(root)
        .arg("sync")
        .assert()
        .success()
        .stderr(predicate::str::contains(format!("This app moved from Lairport {older} to ")));
    assert_eq!(std::fs::read_to_string(root.join(VERSION_FILE)).unwrap(), RECORD);
}

/// The parts of the Xcode project that `cargo tauri ios init` makes and `sync` changes, as a run of
/// `dev ios` over the network leaves them. Returns its folder.
fn xcode_project(root: &Path) -> PathBuf {
    let apple = root.join("apps/native/gen/apple");
    let app = apple.join("acme-app_iOS");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(
        apple.join("project.yml"),
        "name: acme-app\ntargets:\n  acme-app_iOS:\n    type: application\n    settings:\n      base:\n        ENABLE_BITCODE: false\n",
    )
    .unwrap();
    let info = serde_json::json!({
        "CFBundleVersion": "1",
        "UILaunchStoryboardName": "LaunchScreen",
        "FromAPlugin": "theirs",
        "NSAppTransportSecurity": { "NSAllowsLocalNetworking": true },
        "NSLocalNetworkUsageDescription": "Loads your app from lairport dev on your computer.",
    });
    plist::to_file_xml(app.join("Info.plist"), &info).unwrap();
    std::fs::write(app.join("acme-app_iOS.entitlements"), "<plist version=\"1.0\">\n<dict/>\n</plist>\n").unwrap();
    apple
}

/// Records what `gen/<platform>` was made with, as `dev` and `build` do.
fn stamp(root: &Path, platform: &str, made_with: serde_json::Value) {
    let dir = root.join("apps/native/gen").join(platform);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(".lairport-project.json"), made_with.to_string()).unwrap();
}

fn read_plist(path: &Path) -> serde_json::Value {
    plist::from_file(path).unwrap()
}

fn append(path: &Path, text: &str) {
    let current = std::fs::read_to_string(path).unwrap();
    std::fs::write(path, current + text).unwrap();
}

#[test]
fn sync_merges_the_plists_of_the_xcode_project() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let apple = xcode_project(root);
    let (info, entitlements) =
        (apple.join("acme-app_iOS/Info.plist"), apple.join("acme-app_iOS/acme-app_iOS.entitlements"));
    let toml = root.join("lairport.toml");
    let plain = std::fs::read_to_string(&toml).unwrap();
    append(
        &toml,
        "\n[ios.info_plist]\nITSAppUsesNonExemptEncryption = false\nUILaunchStoryboardName = \"Own\"\n\n[ios.entitlements]\n\"com.apple.security.application-groups\" = [\"group.com.acme.app\"]\n",
    );
    cli(root).arg("sync").assert().success();
    let written = read_plist(&info);
    assert_eq!(written["ITSAppUsesNonExemptEncryption"], false);
    assert_eq!(written["UILaunchStoryboardName"], "Own");
    assert_eq!(written["FromAPlugin"], "theirs");
    assert_eq!(written["CFBundleVersion"], "1");
    assert!(written.get("NSAppTransportSecurity").is_none(), "a store build has no exception of dev's: {written}");
    assert!(written.get("NSLocalNetworkUsageDescription").is_none(), "{written}");
    assert_eq!(
        read_plist(&entitlements),
        serde_json::json!({ "com.apple.security.application-groups": ["group.com.acme.app"] })
    );
    let keys: serde_json::Value =
        serde_json::from_slice(&std::fs::read(apple.join("lairport-keys.json")).unwrap()).unwrap();
    assert_eq!(keys["entitlements"], serde_json::json!(["com.apple.security.application-groups"]));
    cli(root).args(["sync", "--check"]).assert().success();

    // What lairport.toml no longer asks for leaves both files. The template's own key gets its value back.
    std::fs::write(&toml, plain).unwrap();
    cli(root).arg("sync").assert().success();
    let written = read_plist(&info);
    assert!(written.get("ITSAppUsesNonExemptEncryption").is_none(), "{written}");
    assert_eq!(written["UILaunchStoryboardName"], "LaunchScreen");
    assert_eq!(written["FromAPlugin"], "theirs");
    assert_eq!(read_plist(&entitlements), serde_json::json!({}));
    cli(root).args(["sync", "--check"]).assert().success();

    std::fs::write(&info, "<<<<<<< HEAD\n").unwrap();
    cli(root)
        .arg("sync")
        .assert()
        .failure()
        .stderr(predicate::str::contains("sync::invalid_plist"))
        .stderr(predicate::str::contains("delete apps/native/gen/apple"));
}

#[test]
fn sync_copies_the_privacy_manifest_to_the_xcode_project() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let copy = xcode_project(root).join("acme-app_iOS/PrivacyInfo.xcprivacy");
    let manifest = root.join("apps/native/PrivacyInfo.xcprivacy");
    cli(root).arg("sync").assert().success();
    assert_eq!(std::fs::read(&copy).unwrap(), std::fs::read(&manifest).unwrap());

    for file in [&manifest, &copy] {
        append(file, "<!-- edited -->\n");
        cli(root).args(["sync", "--check"]).assert().code(1).stderr(predicate::str::contains(
            file.strip_prefix(root).unwrap().display().to_string().replace('\\', "/"),
        ));
        cli(root).arg("sync").assert().success();
    }
}

#[test]
fn ios_ipad_false_builds_for_the_iphone_only() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let project = xcode_project(root).join("project.yml");
    cli(root).arg("sync").assert().success();
    assert!(std::fs::read_to_string(&project).unwrap().contains("TARGETED_DEVICE_FAMILY: \"1,2\""));
    let toml = root.join("lairport.toml");
    let edited = std::fs::read_to_string(&toml).unwrap().replace("[ios]\n", "[ios]\nipad = false\n");
    std::fs::write(&toml, edited).unwrap();
    cli(root).arg("sync").assert().success();
    assert!(std::fs::read_to_string(&project).unwrap().contains("TARGETED_DEVICE_FAMILY: \"1\""));
}

#[test]
fn sync_beside_dev_ios_keeps_the_keys_dev_added() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let info = xcode_project(root).join("acme-app_iOS/Info.plist");
    let (_, lock) = dev_marker(root, "ios", std::process::id(), &[]);
    fs4::FileExt::lock(&lock).unwrap();
    cli(root).arg("sync").assert().success();
    assert_eq!(read_plist(&info)["NSAppTransportSecurity"]["NSAllowsLocalNetworking"], true);
    cli(root).args(["sync", "--check"]).assert().success();

    fs4::FileExt::unlock(&lock).unwrap();
    cli(root).args(["sync", "--check"]).assert().code(1).stderr(predicate::str::contains("Info.plist"));
    cli(root).arg("sync").assert().success();
    assert!(read_plist(&info).get("NSAppTransportSecurity").is_none());
}

#[test]
fn a_changed_skill_is_out_of_date() {
    const SKILL: &str = ".claude/skills/building-native-apps/SKILL.md";
    let app = laravel_app();
    let root = app.path();
    init(root);
    let native_files = || {
        let output = cli(root).args(["doctor", "--json"]).assert().get_output().stdout.clone();
        let report: serde_json::Value = serde_json::from_slice(&output).unwrap();
        report["checks"].as_array().unwrap().iter().find(|check| check["name"] == "Native files").unwrap().clone()
    };
    let text = std::fs::read_to_string(root.join(SKILL)).unwrap();

    // Git for Windows checks it out with other line endings, which is no change.
    std::fs::write(root.join(SKILL), text.replace('\n', "\r\n")).unwrap();
    assert_eq!(native_files()["status"], "ok");
    cli(root).args(["sync", "--check"]).assert().success();

    std::fs::write(root.join(SKILL), "old").unwrap();
    let check = native_files();
    assert_eq!(check["status"], "warn", "{check}");
    assert_eq!(check["detail"], format!("{SKILL} is out of date"));
    cli(root).args(["sync", "--check"]).assert().code(1).stderr(predicate::str::contains(SKILL));

    cli(root).arg("sync").assert().success();
    assert_eq!(std::fs::read_to_string(root.join(SKILL)).unwrap(), text);
}

#[test]
fn a_bad_version_file_is_named() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let record = root.join(VERSION_FILE);
    let conflict = "<<<<<<< HEAD\n0.14.0\n=======\n0.14.1\n>>>>>>> main\n";
    std::fs::write(&record, conflict).unwrap();

    cli(root)
        .args(["install", "clipboard-manager"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("project::invalid_version_file"))
        .stderr(predicate::str::contains("apps/native/.lairport-version does not hold a version"))
        .stderr(predicate::str::contains("run `lairport sync` with the newest CLI to write it again"));
    assert_eq!(std::fs::read_to_string(&record).unwrap(), conflict);

    cli(root).arg("sync").assert().success();
    assert_eq!(std::fs::read_to_string(&record).unwrap(), RECORD);
}

#[test]
fn dev_leaves_every_file_as_it_found_it() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    cli(root).arg("sync").assert().success();
    // Scripts that end at once, so the session starts every process and stops.
    std::fs::write(
        root.join("package.json"),
        r#"{ "scripts": { "dev:server": "node -e 0", "dev:queue": "node -e 0", "dev:vite": "node -e 0" } }"#,
    )
    .unwrap();
    let files = ["apps", "lairport.toml", ".env", "Cargo.toml", "package.json"];
    let before = snapshot(root, &files);

    // dev points the app at this machine through Tauri's --config, never by writing the LAN
    // address, a cleartext exception, or a dev capability into the project's files.
    cli(root)
        .args(["dev", "--host", "192.168.1.20"])
        .timeout(std::time::Duration::from_secs(60))
        .assert()
        .stderr(predicate::str::contains("Stopping the others"));
    assert!(snapshot(root, &files) == before, "dev changed a file");
}

#[test]
fn generated_files_checked_out_with_crlf_line_endings_are_up_to_date() {
    let app = laravel_app();
    let root = app.path();
    init(root);

    // As Git for Windows checks them out.
    for file in ["apps/native/tauri.conf.json", "apps/native/src/plugins.rs", "apps/native/Cargo.toml"] {
        let path = root.join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains('\r'));
        std::fs::write(&path, text.replace('\n', "\r\n")).unwrap();
    }

    cli(root).args(["sync", "--check"]).assert().success();
}

#[test]
fn sync_tells_pages_which_commands_the_app_has() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let toml = root.join("lairport.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, text.replacen("[server]\n", "[server]\nblocked_commands = [\"wipe\"]\n", 1)).unwrap();
    let lib = root.join("apps/native/src/lib.rs");
    let text = std::fs::read_to_string(&lib).unwrap();
    let handler =
        "        .invoke_handler(tauri::generate_handler![greet, #[cfg(desktop)] open_window, wipe])\n        .run(";
    std::fs::write(&lib, text.replacen("        .run(", handler, 1)).unwrap();
    cli(root).args(["sync", "--check"]).assert().code(1).stderr(predicate::str::contains("src/plugins.rs"));
    cli(root)
        .arg("sync")
        .assert()
        .success()
        .stderr(predicate::str::contains("Pages can now call greet.").count(1))
        .stderr(predicate::str::contains("Pages can now call open_window.").count(1))
        .stderr(predicate::str::contains("Pages can now call").count(2));
    let permission = std::fs::read_to_string(root.join("apps/native/permissions/app-commands.toml")).unwrap();
    assert!(permission.contains(r#"commands.allow = ["greet", "open_window"]"#), "{permission}");

    let plugins = std::fs::read_to_string(root.join("apps/native/src/plugins.rs")).unwrap();
    let (_, list) = plugins.split_once("const COMMANDS: &[&str] = &[").unwrap();
    let (list, _) = list.split_once("];").unwrap();
    let list: Vec<&str> = list.split_whitespace().collect();
    assert_eq!(list, ["\"greet\",", "#[cfg(desktop)]", "\"open_window\","]);

    // Only a command that pages could not call before is named.
    let text = std::fs::read_to_string(&lib).unwrap();
    std::fs::write(&lib, text.replacen("[greet, ", "[greet, export_csv, ", 1)).unwrap();
    cli(root)
        .arg("sync")
        .assert()
        .success()
        .stderr(predicate::str::contains("Pages can now call export_csv."))
        .stderr(predicate::str::contains("Pages can now call").count(1));
    cli(root)
        .arg("sync")
        .assert()
        .success()
        .stderr(predicate::str::contains("Pages can now call").not())
        .stderr(predicate::str::contains("blocks nothing").not());

    // A name that is no command blocks nothing.
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, text.replacen("[\"wipe\"]", "[\"wipe\", \"wype\"]", 1)).unwrap();
    cli(root).args(["config", "check"]).assert().success().stderr(predicate::str::contains(
        "`wype` in `server.blocked_commands` blocks nothing, because no `generate_handler!` in apps/native/src has it. Remove it, or use the name of a command the app has: `export_csv`, `greet`, `open_window`, `wipe`.",
    ));
}

/// Replaces `from` in the app's `lairport.toml`.
fn edit_config(root: &Path, from: &str, to: &str) {
    let path = root.join("lairport.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(from), "{text}");
    std::fs::write(&path, text.replacen(from, to, 1)).unwrap();
}

#[test]
fn a_store_build_of_a_preview_app_warns() {
    const WARNING: &str = "`server.preview` lets this app open any server";
    let app = laravel_app();
    let root = app.path();
    init(root);
    let warns = |args: &[&str], times: usize| {
        cli(root).args(args).assert().success().stderr(predicate::str::contains(WARNING).count(times));
    };
    let store = ["build", "android", "--aab", "--dry-run"];
    warns(&store, 0);
    warns(&["config", "check"], 0);

    edit_config(root, "[server]\n", "[server]\npreview = true\n");
    warns(&store, 1);
    warns(&["config", "check"], 1);
    warns(&["sync"], 1);
    // One to install yourself opens other servers on purpose.
    warns(&["build", "android", "--apk", "--dry-run"], 0);
}

#[test]
fn contacts_warn_until_a_command_may_read_them() {
    const WARNING: &str = "`permissions.contacts` asks for the user's contacts";
    let app = laravel_app();
    let root = app.path();
    init(root);
    edit_config(root, "[server]\n", "[permissions]\ncontacts = \"Finds your friends.\"\n\n[server]\n");
    cli(root).arg("sync").assert().success().stderr(predicate::str::contains(WARNING).count(1));

    let lib = root.join("apps/native/src/lib.rs");
    let text = std::fs::read_to_string(&lib).unwrap();
    let handler = "        .invoke_handler(tauri::generate_handler![find_friends])\n        .run(";
    std::fs::write(&lib, text.replacen("        .run(", handler, 1)).unwrap();
    cli(root).arg("sync").assert().success().stderr(predicate::str::contains(WARNING).not());
}

#[test]
fn sync_and_config_check_warn_about_tabs_and_patterns() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    edit_config(
        root,
        "[server]\n",
        "[[tabs]]\ntitle = \"Team\"\npath = \"/{team}\"\nicon = \"home\"\n\n[[tabs]]\ntitle = \"You\"\npath = \"/{user}\"\nicon = \"user\"\n\n\
         [[rules]]\npatterns = [\"^/a}$\"]\npresentation = \"native\"\n\n[server]\n",
    );
    for command in [&["sync"][..], &["config", "check"]] {
        cli(root)
            .args(command)
            .assert()
            .success()
            .stderr(predicate::str::contains("`/{team}` and `/{user}` can both match one page.").count(1))
            .stderr(predicate::str::contains("`^/a}$` is not a pattern every phone can read.").count(1))
            .stderr(predicate::str::contains("The iOS app has no native screens").count(1));
    }
}

#[test]
fn doctor_release_shows_what_needs_attention() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    edit_config(
        root,
        "[server]\n",
        "[android]\nphoto_library = true\n\n[[rules]]\npatterns = [\"^/a$\"]\npresentation = \"native\"\n\n[server]\npreview = true\n",
    );
    let names = |args: &[&str]| -> Vec<String> {
        let output = without_internet(cli(root).args(["doctor", "--json"]).args(args)).output().unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let checks = report["checks"].as_array().unwrap().iter().filter(|check| check["status"] == "warn");
        checks.map(|check| check["name"].as_str().unwrap().to_owned()).collect()
    };
    let count = |names: &[String], name: &str| names.iter().filter(|found| *found == name).count();
    let release = names(&["--release", "--platform", "android"]);
    assert_eq!(count(&release, "server.preview"), 1, "{release:?}");
    assert_eq!(count(&release, "android.photo_library"), 1, "{release:?}");
    assert_eq!(count(&release, "Native screens"), 2, "{release:?}");
    assert_eq!(count(&release, "rules[0].presentation"), 0, "`Native screens` says it: {release:?}");
    let ios = names(&["--release", "--platform", "ios"]);
    assert_eq!((count(&ios, "server.preview"), count(&ios, "android.photo_library")), (1, 0), "{ios:?}");
    assert_eq!(count(&names(&["--platform", "android"]), "server.preview"), 0);
}

#[test]
fn sync_puts_the_apps_translations_in_the_native_text() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let swift = root.join("apps/native/ios/LairportPlugin.swift");
    let spanish = root.join("lang/es.json");
    std::fs::create_dir(root.join("lang")).unwrap();
    // Plural forms, as Laravel has them, use `other`.
    std::fs::write(
        &spanish,
        r#"{ "Close": "Cerrar", "Menu": { "one": "Un menú", "other": "Menús" }, "Your own text": "Tu texto" }"#,
    )
    .unwrap();
    std::fs::write(root.join("lang/README.md"), "Not a language.\n").unwrap();
    cli(root).args(["sync", "--check"]).assert().code(1).stderr(predicate::str::contains("ios/LairportPlugin.swift"));
    cli(root).arg("sync").assert().success();
    let text = std::fs::read_to_string(&swift).unwrap();
    assert!(text.contains(r#""Close": "Cerrar""#) && text.contains(r#""Menu": "Menús""#), "{text}");
    assert!(!text.contains("Tu texto"), "only the app's own words are bundled");
    let info = std::fs::read_to_string(root.join("apps/native/Info.ios.plist")).unwrap();
    assert!(info.contains("<string>es</string>") && !info.contains("README"), "{info}");
    cli(root).args(["sync", "--check"]).assert().success();

    // The copy of the offline page to edit has them too.
    std::fs::write(&spanish, r#"{ "Try again": "Reintentar" }"#).unwrap();
    cli(root).args(["install", "offline-page"]).assert().success();
    let page = std::fs::read_to_string(root.join("resources/native/offline.html")).unwrap();
    assert!(page.contains("Reintentar"), "{page}");
}

#[test]
fn a_broken_translation_is_named_before_anything_is_written() {
    let app = laravel_app();
    let root = app.path();
    std::fs::create_dir(root.join("lang")).unwrap();
    let spanish = root.join("lang/es.json");
    let broken = "{\n    \"Close\": \"Cerrar\",\n}\n";
    let refuses = |args: &[&str], message: &str| {
        let before = snapshot(root, &["."]);
        cli(root)
            .args(args)
            .assert()
            .code(1)
            .stderr(predicate::str::contains("sync::invalid_translation"))
            .stderr(predicate::str::contains(message));
        assert!(snapshot(root, &["."]) == before, "{args:?} changed a file");
    };
    std::fs::write(&spanish, broken).unwrap();
    refuses(&["init", "--yes", "--no-install"], "lang/es.json is not valid JSON");
    std::fs::remove_file(&spanish).unwrap();
    init(root);

    std::fs::write(&spanish, broken).unwrap();
    for args in [&["sync"][..], &["sync", "--check"], &["install", "store"], &["install", "store", "--dry-run"]] {
        refuses(args, "line 3");
    }
    std::fs::write(&spanish, "[]").unwrap();
    refuses(&["sync"], "lang/es.json is not a JSON object");
}

#[test]
fn git_marks_the_files_that_sync_writes() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    git(root, &["init", "-q"]);
    let toml = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    let mut config = lairport_config::Config::parse(&toml, "lairport.toml").unwrap();
    // The page where a development build picks its server.
    config.server.connect = Some(Vec::new());
    let mut files: Vec<String> = config.generated_files(&[]).into_iter().map(|file| file.path).collect();
    assert!(files.iter().any(|file| file == "connect/index.html"));
    let generated = files.len();
    files.extend(["Cargo.toml", "src/lib.rs", "src/main.rs"].map(str::to_owned));
    let output = std::process::Command::new("git")
        .args(["check-attr", "linguist-generated", "--"])
        .args(&files)
        .current_dir(root.join("apps/native"))
        .output()
        .unwrap();
    let marks = String::from_utf8(output.stdout).unwrap();
    let marks: Vec<&str> = marks.lines().collect();
    assert_eq!(marks.len(), files.len());
    for (at, (file, mark)) in files.iter().zip(marks).enumerate() {
        let value = if at < generated { "set" } else { "unspecified" };
        assert_eq!(mark, format!("{file}: linguist-generated: {value}"));
    }

    // An older app gets the file, and one of your own stays.
    let attributes = root.join("apps/native/.gitattributes");
    std::fs::remove_file(&attributes).unwrap();
    cli(root).args(["sync", "--check"]).assert().code(1).stderr(predicate::str::contains("apps/native/.gitattributes"));
    std::fs::write(&attributes, "*.swift text\n").unwrap();
    cli(root).args(["sync", "--check"]).assert().success();
    cli(root).arg("sync").assert().success();
    assert_eq!(std::fs::read_to_string(&attributes).unwrap(), "*.swift text\n");
}

#[test]
fn config_errors_show_the_line_and_suggestion() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let path = root.join("lairport.toml");
    let edited = std::fs::read_to_string(&path).unwrap().replace("[plugins]", "[plugin]");
    std::fs::write(&path, edited).unwrap();

    cli(root)
        .args(["config", "check"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("lairport.toml has a problem"))
        .stderr(predicate::str::contains("unknown key `plugin`"))
        .stderr(predicate::str::contains("did you mean `plugins`?"))
        .stderr(predicate::str::contains("[lairport.toml:22:2]"));
}

#[test]
fn config_check_warns_about_a_material_icon_that_isnt_shipped() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let path = root.join("lairport.toml");
    let mut config = std::fs::read_to_string(&path).unwrap();
    config.push_str(
        "\n[[tabs]]\ntitle = \"Guide\"\npath = \"/guide\"\nicon = \"book\"\nmaterial_icon = \"menu_book\"\n\n\
         [[tabs]]\ntitle = \"Library\"\npath = \"/library\"\nicon = \"folder\"\nmaterial_icon = \"local_library\"\n",
    );
    std::fs::write(&path, config).unwrap();

    cli(root)
        .args(["config", "check"])
        .assert()
        .success()
        .stderr(predicate::str::contains("has no `local_library` icon, so the Library tab shows its `icon` instead"))
        .stderr(predicate::str::contains("menu_book, bookmark"))
        .stderr(predicate::str::contains("no `menu_book` icon").not());
}

#[test]
fn dev_dry_run_serves_on_the_lan_with_the_env_port() {
    let app = laravel_app();
    let root = app.path();
    init(root);

    cli(root)
        .args(["dev", "--dry-run", "--host", "192.168.1.20"])
        .assert()
        .success()
        .stderr(predicate::str::contains(
            "SERVER_HOST=0.0.0.0 SERVER_PORT=8080 APP_URL=http://192.168.1.20:8080 npm run dev:server",
        ))
        .stderr(predicate::str::contains("npm run dev:vite -- --host 192.168.1.20 --port 5173 --strictPort"))
        .stderr(predicate::str::contains("tauri").not());

    // Only a phone on the network needs the server to listen there.
    for private in [&["dev", "desktop"][..], &["dev", "--host", "127.0.0.1"], &["dev", "--host", "localhost"]] {
        cli(root)
            .args(private)
            .arg("--dry-run")
            .assert()
            .success()
            .stderr(predicate::str::contains("SERVER_HOST=127.0.0.1 SERVER_PORT=8080"))
            .stderr(predicate::str::contains("0.0.0.0").not());
    }

    // What the app adds to its own `npm run dev` runs too, reachable from the phone like the server.
    let mut package: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("package.json")).unwrap()).unwrap();
    let scripts = package["scripts"].as_object_mut().unwrap();
    scripts.insert(
        "dev".into(),
        r#"concurrently "npm run dev:server" "npm run dev:queue" "npm run dev:schedule" "npm run dev:vite""#.into(),
    );
    scripts.insert("dev:schedule".into(), "cargo run -- schedule:work".into());
    scripts.insert("dev:ssr".into(), "node ssr.js".into());
    std::fs::write(root.join("package.json"), package.to_string()).unwrap();
    cli(root)
        .args(["dev", "--dry-run", "--host", "192.168.1.20"])
        .assert()
        .success()
        .stderr(predicate::str::contains("APP_URL=http://192.168.1.20:8080 npm run dev:schedule"))
        .stderr(predicate::str::contains("dev:ssr").not())
        .stderr(predicate::str::contains("npm run dev:server").count(1));

    cli(root)
        .args(["dev", "android", "--dry-run", "--host", "192.168.1.20", "--port", "9000", "--no-server"])
        .assert()
        .success()
        .stderr(predicate::str::contains("npm run").not())
        .stderr(predicate::str::contains(tauri_in_build_dir("android dev --config")))
        // The window opens the LAN URL itself. A `devUrl` would make Tauri proxy every page through
        // its own protocol, where Android and iOS drop Set-Cookie, so sessions and CSRF broke.
        .stderr(predicate::str::contains(r#""url":"http://192.168.1.20:9000/""#))
        .stderr(predicate::str::contains("devUrl").not());
}

#[test]
fn dev_tunnel_serves_built_assets_at_the_tunnel_address() {
    let app = laravel_app();
    let root = app.path();
    init(root);

    // A tunnel reaches only the server's port, so Vite builds into public/build instead of serving.
    cli(root)
        .args(["dev", "android", "--dry-run", "--tunnel"])
        .assert()
        .success()
        // The tunnel runs on this computer, so the server doesn't listen on the network.
        .stderr(predicate::str::contains("SERVER_HOST=127.0.0.1 SERVER_PORT=8080"))
        // The tunnel holds idle connections longer than the server's 75 seconds.
        .stderr(predicate::str::contains("APP_URL='https://<tunnel address>' SERVER_IDLE_TIMEOUT=0 npm run dev:server"))
        .stderr(predicate::str::contains("npm run build -- --watch"))
        .stderr(predicate::str::contains("dev:vite").not())
        .stderr(predicate::str::contains(r#""url":"https://<tunnel address>/""#));

    cli(root)
        .args(["dev", "--tunnel", "--host", "192.168.1.20"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("cannot be used with"));
}

#[test]
fn production_and_development_profiles_set_the_server_url_a_build_loads() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let path = root.join("lairport.toml");
    let config = std::fs::read_to_string(&path).unwrap().replace("https://acme.com", "http://localhost:8000");
    std::fs::write(&path, &config).unwrap();
    let home = TempDir::new().unwrap();
    let lairport = |args: &[&str]| {
        let mut command = cli(root);
        crate::home(command.args(args), home.path());
        command
    };

    // A cloud build of a localhost app is a development build, which picks its server on the phone.
    lairport(&["build", "android", "--cloud"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("so this is a development build, which picks its server on the phone"))
        .stderr(predicate::str::contains("build::local_server_url").not());
    // A store build still needs the production server, and a development build never goes to a store.
    lairport(&["build", "android", "--cloud", "--aab"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("build::local_server_url"))
        .stderr(predicate::str::contains("lairport profiles set production --url"));
    lairport(&["build", "android", "--dry-run", "--profile", "development"]).assert().success();
    lairport(&["build", "android", "--dry-run", "--release", "--profile", "development"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("build::development_for_stores"));
    // A local build of a localhost app names the development build first.
    lairport(&["build", "android", "--dry-run"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("build::local_server_url"))
        .stderr(predicate::str::contains("lairport build android --profile development"));

    // The address development builds offer you first goes in .env, for you alone, with no sign-in.
    lairport(&["profiles", "set", "development", "--url", "https://mine.acme.dev/"]).assert().success();
    // --cloud only adds the dashboard's copy of that address; other profiles already live somewhere.
    lairport(&["profiles", "set", "staging", "--url", "https://staging.acme.com", "--cloud"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("profiles::cloud_is_for_development"));
    assert!(std::fs::read_to_string(root.join(".env")).unwrap().contains("LAIRPORT_DEV_URL=https://mine.acme.dev\n"));
    lairport(&["dev", "--dry-run"])
        .assert()
        .success()
        .stderr(predicate::str::contains("APP_URL=https://mine.acme.dev SERVER_IDLE_TIMEOUT=0 npm run dev:server"));

    // production is lairport.toml itself: --url rewrites server.url, and nothing else is set there.
    lairport(&["profiles", "set", "production", "--url", "http://localhost:9000"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("profiles::bad_url"));
    lairport(&["profiles", "set", "production", "app.id=com.acme.other"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("the production profile is lairport.toml itself"));
    lairport(&["profiles", "set", "production", "--url", "https://acme.com"]).assert().success();
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("url = \"https://acme.com\""), "{saved}");
    lairport(&["build", "android", "--dry-run"]).assert().success();
}

#[test]
fn dev_url_uses_your_own_tunnel_and_builds_may_load_it() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let path = root.join("lairport.toml");
    let config = std::fs::read_to_string(&path).unwrap();

    // Your own tunnel's lasting address works like a quick tunnel's, without starting one.
    cli(root)
        .args(["dev", "android", "--dry-run", "--url", "https://dev.acme.com/"])
        .assert()
        .success()
        .stderr(predicate::str::contains("SERVER_HOST=127.0.0.1 SERVER_PORT=8080"))
        .stderr(predicate::str::contains("APP_URL=https://dev.acme.com SERVER_IDLE_TIMEOUT=0 npm run dev:server"))
        .stderr(predicate::str::contains("npm run build -- --watch"))
        .stderr(predicate::str::contains(r#""url":"https://dev.acme.com/""#));
    cli(root)
        .args(["dev", "--dry-run", "--url", "http://localhost:8000"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("dev::invalid_url"));
    cli(root)
        .args(["dev", "--url", "https://dev.acme.com", "--tunnel"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("cannot be used with"));

    // [dev] url does the same, and --tunnel still opens a quick tunnel instead.
    std::fs::write(&path, format!("{config}\n[dev]\nurl = \"https://dev.acme.com\"\n")).unwrap();
    cli(root)
        .args(["dev", "--dry-run"])
        .assert()
        .success()
        .stderr(predicate::str::contains("APP_URL=https://dev.acme.com SERVER_IDLE_TIMEOUT=0 npm run dev:server"));
    cli(root)
        .args(["dev", "--dry-run", "--tunnel"])
        .assert()
        .success()
        // The tunnel holds idle connections longer than the server's 75 seconds.
        .stderr(predicate::str::contains(
            "APP_URL='https://<tunnel address>' SERVER_IDLE_TIMEOUT=0 npm run dev:server",
        ));

    // A profile may load it in a build, store builds included, because the address doesn't change.
    std::fs::write(
        &path,
        format!("{config}\n[dev]\nurl = \"https://dev.acme.com\"\n\n[profiles.tunnel]\nserver.url = \"https://dev.acme.com\"\n"),
    )
    .unwrap();
    cli(root)
        .args(["build", "android", "--dry-run", "--profile", "tunnel"])
        .assert()
        .success()
        .stderr(predicate::str::contains("quick tunnel").not());
    cli(root)
        .args(["build", "android", "--release", "--dry-run", "--profile", "tunnel"])
        .assert()
        .stderr(predicate::str::contains("tunnel_server_url").not());

    std::fs::write(&path, format!("{config}\n[dev]\nurl = \"https://dev.acme.com/admin\"\n")).unwrap();
    cli(root)
        .args(["dev", "--dry-run"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("`dev.url` must be an origin, without a path"));
}

#[test]
fn dev_runs_the_apps_own_package_manager_and_an_optional_queue() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    std::fs::write(root.join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\n").unwrap();
    // An app without queued jobs may drop dev:queue.
    std::fs::write(root.join("package.json"), r#"{ "scripts": { "dev:server": "cargo run", "dev:vite": "vp dev" } }"#)
        .unwrap();

    cli(root)
        .args(["dev", "--dry-run", "--host", "192.168.1.20"])
        .assert()
        .success()
        .stderr(predicate::str::contains("APP_URL=http://192.168.1.20:8080 pnpm run dev:server"))
        // pnpm passes on what follows the script; npm's `--` would reach Vite as an argument.
        .stderr(predicate::str::contains("pnpm run dev:vite --host 192.168.1.20 --port 5173 --strictPort"))
        .stderr(predicate::str::contains(" npm run").not())
        .stderr(predicate::str::contains("dev:queue").not());

    // A tunnel and a named device go together: pages come through the tunnel.
    cli(root)
        .args(["dev", "android", "--dry-run", "--tunnel", "--device", "Pixel 9"])
        .assert()
        .stderr(predicate::str::contains("cannot be used with").not());
}

/// One of the checks `doctor` makes of the project, by its name.
fn doctor_check(root: &Path, name: &str) -> serde_json::Value {
    check(&project_checks(root), name).clone()
}

#[test]
fn config_check_reports_every_broken_profile() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let path = root.join("lairport.toml");
    let source = std::fs::read_to_string(&path).unwrap();
    let broken = "\n[profiles.staging]\napp.id = \"not an id\"\nserver.url = \"staging\"\n\n[profiles.demo]\napp.id = \"demo\"\n";
    std::fs::write(&path, source + broken).unwrap();

    let line = std::fs::read_to_string(&path).unwrap().lines().position(|line| line.contains("not an id")).unwrap() + 1;
    for args in [&["config", "check"][..], &["sync", "--check"]] {
        cli(root)
            .args(args)
            .assert()
            .code(1)
            .stderr(predicate::str::contains("lairport.toml has 3 problems"))
            .stderr(predicate::str::contains(format!("[lairport.toml:{line}:")))
            .stderr(predicate::str::contains("profile `staging`: `not an id`"))
            .stderr(predicate::str::contains("profile `staging`: `staging` is not a URL"))
            .stderr(predicate::str::contains("profile `demo`: `demo`"));
    }
    let check = doctor_check(root, "lairport.toml");
    assert_eq!(check["status"], "fail");
    for key in ["profiles.staging.app.id", "profiles.staging.server.url", "profiles.demo.app.id"] {
        assert!(check["detail"].as_str().unwrap().contains(key), "{check}");
    }
    assert_eq!(doctor_check(root, "Native files")["status"], "ok", "the other checks still run");

    // The file itself is fine, so another command goes on.
    cli(root).arg("sync").assert().success();
}

#[test]
fn config_check_lists_custom_plugins() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let path = root.join("lairport.toml");
    let source = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, source + "\n[plugins.custom.hello]\nversion = \"2\"\n").unwrap();

    cli(root).args(["config", "check"]).assert().success().stderr(predicate::str::contains(", hello\n"));
    let output = cli(root).args(["config", "check", "--json"]).output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(report["plugins"].as_array().unwrap().contains(&"hello".into()), "{report}");
}

#[test]
fn config_check_names_each_plugin_once() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    // `transfer` is two crates.
    edit_config(root, "[plugins]\n", "[plugins]\ntransfer = true\n");
    let output = cli(root).args(["config", "check"]).output().unwrap();
    let text = String::from_utf8(output.stderr).unwrap();
    assert_eq!(text.matches("transfer").count(), 1, "{text}");
    let output = cli(root).args(["config", "check", "--json"]).output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let plugins = report["plugins"].as_array().unwrap();
    assert_eq!(plugins.iter().filter(|plugin| **plugin == "transfer").count(), 1, "{plugins:?}");
}

/// The major and minor parts of this CLI's version.
fn minor() -> String {
    env!("CARGO_PKG_VERSION").rsplitn(2, '.').last().unwrap().to_owned()
}

#[test]
fn sync_check_fails_on_version_skew() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let report = |code: i32| -> serde_json::Value {
        let output = cli(root).args(["sync", "--check", "--json"]).output().unwrap();
        assert_eq!(output.status.code(), Some(code));
        serde_json::from_slice(&output.stdout).unwrap()
    };
    assert_eq!(report(0)["version_skew"], serde_json::json!([]));

    std::fs::write(root.join("Cargo.lock"), locked("lairport-laravel", "0.1.4")).unwrap();
    let sentence = format!("lairport-laravel is 0.1, and this CLI is {}. Run `", minor());
    cli(root)
        .args(["sync", "--check"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("Native files are up to date."))
        .stderr(predicate::str::contains(&sentence))
        .stderr(predicate::str::contains("may be the cause").not());
    let found = report(1);
    assert_eq!(found["out_of_date"], serde_json::json!([]));
    assert_eq!(
        found["version_skew"],
        serde_json::json!([{ "name": "lairport-laravel", "found": "0.1.4", "wanted": env!("CARGO_PKG_VERSION") }])
    );
    // Lairport Cloud may build with another version than the app's.
    cli(root)
        .args(["sync", "--check"])
        .env("LAIRPORT_SKIP_VERSION_CHECK", "1")
        .assert()
        .success()
        .stderr(predicate::str::contains(&sentence));

    // Only a newer CLI can work with a newer server.
    std::fs::write(root.join("Cargo.lock"), locked("lairport-laravel", "99.0.0")).unwrap();
    cli(root)
        .args(["sync", "--check"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("Run `cargo install lairport --version 99.0.0 --locked`."));

    // The version that made the files can be why one is out of date.
    std::fs::remove_file(root.join("Cargo.lock")).unwrap();
    std::fs::write(root.join(VERSION_FILE), "0.1.0\n").unwrap();
    cli(root).args(["sync", "--check"]).assert().code(1).stderr(predicate::str::contains(concat!(
        "Lairport 0.1.0 made your native files, and this is ",
        env!("CARGO_PKG_VERSION"),
        ", which may be the cause."
    )));
}

#[test]
fn doctor_names_version_skew() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    assert_eq!(doctor_check(root, "Lairport versions")["status"], "ok");

    age(root, &library("0.12"), "^0.12.0");
    std::fs::write(root.join("Cargo.lock"), locked("lairport-laravel", "0.12.2")).unwrap();
    let check = doctor_check(root, "Lairport versions");
    assert_eq!(check["status"], "warn");
    assert_eq!(check["fix"], "lairport upgrade");
    let minor = minor();
    assert_eq!(
        check["detail"],
        format!("lairport-laravel is 0.12, and this CLI is {minor}; @lairport/core is 0.12, and this CLI is {minor}")
    );
}

#[test]
fn doctor_names_an_old_plugin_crate() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    assert_eq!(doctor_check(root, "Plugin versions")["status"], "ok");

    // Cargo.toml asks for the version this CLI needs, and Cargo.lock is behind.
    let name = plugin("haptics").crate_name;
    std::fs::write(root.join("Cargo.lock"), locked(name, "0.0.1")).unwrap();
    let check = doctor_check(root, "Plugin versions");
    assert_eq!(check["status"], "warn");
    assert!(check["detail"].as_str().unwrap().starts_with(&format!("{name} is 0.0, and this CLI needs ")), "{check}");
    assert_eq!(check["fix"], format!("cargo update -p {name}"));
}

/// What `doctor` says about the app's native screens, one line for each.
fn native_screens(root: &Path) -> Vec<serde_json::Value> {
    project_checks(root).into_iter().filter(|check| check["name"] == "Native screens").collect()
}

const NATIVE_RULE: &str = "\n[[rules]]\npatterns = [\"^/receipts$\"]\npresentation = \"native\"\n";

#[test]
fn a_native_rule_without_screens_warns() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    assert!(native_screens(root).is_empty(), "the app has nothing native");

    let toml = root.join("lairport.toml");
    let source = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, format!("{source}{NATIVE_RULE}")).unwrap();
    let checks = native_screens(root);
    assert_eq!(checks.len(), 2, "{checks:?}");
    for (check, file) in checks.iter().zip(["ios/Screens/Screens.swift", "android/screens/Screens.kt"]) {
        assert_eq!(check["status"], "warn");
        assert_eq!(check["detail"], format!("lairport.toml opens pages natively, but apps/native/{file} is missing"));
        assert_eq!(check["fix"], "lairport install native-screens");
    }

    cli(root).args(["install", "native-screens"]).assert().success();
    let checks = native_screens(root);
    assert_eq!((checks.len(), &checks[0]["status"]), (1, &"ok".into()), "{checks:?}");
    // The navigator is Lairport's, in files that sync writes again.
    for file in ["ios/Screens/Screens.swift", "android/screens/Screens.kt"] {
        let registry = std::fs::read_to_string(root.join("apps/native").join(file)).unwrap();
        assert!(!registry.contains("NativeNavigator"), "{registry}");
    }

    // This app never gets a rule for a later version.
    let rule = format!("{source}{NATIVE_RULE}minimum_version = \"99.0.0\"\n");
    std::fs::write(&toml, rule).unwrap();
    let checks = native_screens(root);
    assert_eq!(checks.len(), 1, "{checks:?}");
    let detail = checks[0]["detail"].as_str().unwrap();
    assert!(detail.starts_with("a native rule asks for version 99.0.0, but app.version is "), "{detail}");
}

#[test]
fn screens_on_one_phone_without_a_rule_warn() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let toml = root.join("lairport.toml");
    let source = std::fs::read_to_string(&toml).unwrap();
    let ios = ("ios/Screens/Screens.swift", "[\"Receipts/Show\": screen(Receipt.self) { _, _ in Show() }]\n");
    let android = ("android/screens/Screens.kt", "mapOf(\"Receipts/Show\" to screen<Receipt> { _, _ -> Show() })\n");
    let native = root.join("apps/native");
    for ((file, text), (missing, _)) in [(ios, android), (android, ios)] {
        std::fs::write(&toml, &source).unwrap();
        std::fs::create_dir_all(native.join(file).parent().unwrap()).unwrap();
        std::fs::write(native.join(file), text).unwrap();
        let checks = native_screens(root);
        assert_eq!(checks.len(), 2, "{checks:?}");
        assert!(checks.iter().all(|check| check["status"] == "warn"), "{checks:?}");
        assert_eq!(checks[0]["detail"], format!("the other phone has screens, but apps/native/{missing} is missing"));
        assert_eq!(checks[0]["fix"], "lairport install native-screens");
        assert_eq!(checks[1]["detail"], "lairport.toml has no native rule, so every page opens as a web page");

        // A rule for a later version, which this app skips, doesn't hide the missing file.
        std::fs::write(&toml, format!("{source}{NATIVE_RULE}minimum_version = \"99.0.0\"\n")).unwrap();
        let checks = native_screens(root);
        assert_eq!(checks.len(), 2, "{checks:?}");
        assert!(checks[0]["detail"].as_str().unwrap().ends_with(&format!("{missing} is missing")), "{checks:?}");
        std::fs::remove_file(native.join(file)).unwrap();
    }
}

#[test]
fn doctor_checks_each_native_screen() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let toml = root.join("lairport.toml");
    std::fs::write(&toml, std::fs::read_to_string(&toml).unwrap() + NATIVE_RULE).unwrap();
    cli(root).args(["install", "native-screens"]).assert().success();
    let native = root.join("apps/native");
    std::fs::write(
        native.join("ios/Screens/Screens.swift"),
        "[\n    \"Receipts/Show\": screen(ReceiptProps.self) { props, navigator in ReceiptScreen() },\n    \"Receipts/Index\": screen(ListProps.self) { _, _ in ListScreen() },\n]\n",
    )
    .unwrap();
    std::fs::write(
        native.join("android/screens/Screens.kt"),
        "mapOf(\n    \"Receipts/Index\" to screen<ListProps> { props, navigator -> ListScreen() },\n    // \"Receipts/Show\" to screen<ReceiptProps> { props, navigator -> ReceiptScreen() },\n)\n",
    )
    .unwrap();
    let pages = root.join("resources/js/pages/Receipts");
    std::fs::create_dir_all(&pages).unwrap();
    std::fs::write(pages.join("Show.tsx"), "").unwrap();
    let details = || {
        let checks = native_screens(root);
        checks.iter().map(|check| check["detail"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(
        details(),
        [
            "Receipts/Show has a screen on iOS but not on Android, where it opens as a web page",
            "Receipts/Index has a screen but no page in resources/js/pages, which browsers and older apps need",
        ]
    );

    std::fs::write(pages.join("Index.vue"), "").unwrap();
    let kotlin = std::fs::read_to_string(native.join("android/screens/Screens.kt")).unwrap();
    std::fs::write(native.join("android/screens/Screens.kt"), kotlin.replace("// ", "")).unwrap();
    assert_eq!(details(), ["2 screens, each on iOS and Android"]);

    // The packages the screens need, and the command that brings each.
    let package = root.join("package.json");
    let asks = |core: &str, inertia: &str| {
        let mut json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&package).unwrap()).unwrap();
        json["dependencies"] = serde_json::json!({ "@lairport/core": core, "@inertiajs/react": inertia });
        std::fs::write(&package, json.to_string()).unwrap();
    };
    let core = root.join("node_modules/@lairport/core");
    std::fs::create_dir_all(&core).unwrap();
    std::fs::write(core.join("package.json"), r#"{ "version": "0.13.1" }"#).unwrap();
    let old_core = "native screens need @lairport/core 0.14 or newer, and node_modules has 0.13.1";
    asks("^0.13.1", "^2.1.0");
    assert_eq!(details(), ["native screens need Inertia 3, and package.json has 2.x", old_core]);
    assert_eq!(native_screens(root)[1]["fix"], "lairport upgrade");
    asks("^0.14.0", "^3.8.0");
    assert_eq!(details(), [old_core]);
    assert_eq!(native_screens(root)[0]["fix"], "npm install");
    std::fs::write(core.join("package.json"), r#"{ "version": "0.14.0" }"#).unwrap();
    assert_eq!(details(), ["2 screens, each on iOS and Android"]);
}

#[test]
fn the_native_kits_rules_screens_and_pages_agree() {
    let app = laravel_app();
    let root = app.path();
    std::fs::create_dir_all(root.join("resources/js/pages")).unwrap();
    cli(root).args(["init", "--yes", "--no-install", "--starter-kit=native"]).assert().success();
    let checks = native_screens(root);
    assert_eq!((checks.len(), &checks[0]["status"]), (1, &"ok".into()), "{checks:?}");
}

#[test]
fn doctor_json_reports_project_checks() {
    let app = laravel_app();
    let root = app.path();
    init(root);

    let output = cli(root).args(["doctor", "--json", "--platform", "android"]).output().unwrap();
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("doctor --json prints JSON on stdout");
    let status = |name: &str| {
        report["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|check| check["name"] == name)
            .map(|check| check["status"].clone())
    };
    assert_eq!(status("lairport.toml"), Some("ok".into()));
    assert_eq!(status("Cargo workspace"), Some("ok".into()));
    assert_eq!(status("Native files"), Some("ok".into()));
    assert_eq!(status("Xcode"), None, "--platform android skips iOS checks");
    assert_eq!(output.status.code(), Some(if report["ok"] == true { 0 } else { 1 }));
}

#[test]
fn init_and_doctor_check_the_apps_laravel_rust_version() {
    let app = laravel_app();
    let root = app.path();
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    std::fs::write(root.join("Cargo.toml"), manifest.replace("version = \"0.5\"", "version = \"0.1\"")).unwrap();

    cli(root)
        .args(["init", "--yes", "--no-install", "--id", "com.acme.app", "--url", "https://acme.com"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "this app uses laravel-rust 0.1, and lairport works with 0.2, 0.3, 0.4 and 0.5",
        ))
        .stderr(predicate::str::contains("laravel-rust = \"0.5\""))
        .stderr(predicate::str::contains("cargo update -p laravel-rust"));
    assert!(!root.join("lairport.toml").exists(), "init writes nothing for a 0.1 app");

    // After lairport joined a 0.1 app, its lock holds both versions; the app's own is the old one.
    let package = |version: &str| format!("[[package]]\nname = \"laravel-rust\"\nversion = \"{version}\"\n\n");
    std::fs::write(root.join("Cargo.lock"), format!("version = 4\n\n{}{}", package("0.2.0"), package("0.1.4")))
        .unwrap();
    let output = cli(root).args(["doctor", "--json", "--platform", "android"]).output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let check = report["checks"].as_array().unwrap().iter().find(|check| check["name"] == "laravel-rust").unwrap();
    assert_eq!(check["status"], "fail");
    assert_eq!(check["detail"], "0.1.4; lairport works with 0.2, 0.3, 0.4 and 0.5");
    assert_eq!(output.status.code(), Some(1));

    std::fs::write(root.join("Cargo.lock"), format!("version = 4\n\n{}", package("0.2.0"))).unwrap();
    let output = cli(root).args(["doctor", "--json", "--platform", "android"]).output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let check = report["checks"].as_array().unwrap().iter().find(|check| check["name"] == "laravel-rust").unwrap();
    assert_eq!(check["status"], "ok");
    assert_eq!(check["detail"], "0.2.0");

    // An app made before laravel-rust 0.5 keeps working without an upgrade.
    std::fs::write(root.join("Cargo.lock"), format!("version = 4\n\n{}", package("0.4.0"))).unwrap();
    let output = cli(root).args(["doctor", "--json", "--platform", "android"]).output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let check = report["checks"].as_array().unwrap().iter().find(|check| check["name"] == "laravel-rust").unwrap();
    assert_eq!(check["status"], "ok");
    assert_eq!(check["detail"], "0.4.0");

    // A 0.3 app whose lock still pins lairport to 0.2, as `init` left it before 0.8.1.
    std::fs::write(root.join("Cargo.lock"), format!("version = 4\n\n{}{}", package("0.3.0"), package("0.2.0")))
        .unwrap();
    let output = cli(root).args(["doctor", "--json", "--platform", "android"]).output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let check = report["checks"].as_array().unwrap().iter().find(|check| check["name"] == "laravel-rust").unwrap();
    assert_eq!(check["status"], "fail");
    assert_eq!(check["detail"], "0.3.0 and 0.2.0 in Cargo.lock, so the server won't compile");
    assert_eq!(check["fix"], "cargo update -p lairport-laravel");

    // A laravel-rust that came out after this lairport: the app's lairport-laravel accepts it, or
    // the lock would hold two versions, so only the CLI needs updating.
    std::fs::write(root.join("Cargo.lock"), format!("version = 4\n\n{}", package("0.6.0"))).unwrap();
    let output = cli(root).args(["doctor", "--json", "--platform", "android"]).output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let check = report["checks"].as_array().unwrap().iter().find(|check| check["name"] == "laravel-rust").unwrap();
    assert_eq!(check["status"], "warn");
    assert_eq!(check["detail"], "0.6.0, newer than this lairport was tested with (0.2, 0.3, 0.4 and 0.5)");

    // init says so and goes on, as the lairport-laravel it adds takes any version below 1.0.
    std::fs::remove_file(root.join("Cargo.lock")).unwrap();
    std::fs::write(root.join("Cargo.toml"), manifest.replace("version = \"0.5\"", "version = \"0.6\"")).unwrap();
    cli(root)
        .args(["init", "--yes", "--no-install", "--id", "com.acme.app", "--url", "https://acme.com"])
        .assert()
        .success()
        .stderr(predicate::str::contains(
            "This app uses laravel-rust 0.6, which this Lairport hasn't been tested with. If the server doesn't compile, set `laravel-rust = \"0.5\"` in Cargo.toml.",
        ));
    assert!(root.join("lairport.toml").exists());
}

#[test]
#[cfg(unix)]
fn a_lock_with_two_laravel_rust_versions_is_repaired() {
    use std::os::unix::fs::PermissionsExt;
    let app = laravel_app();
    let root = app.path();
    init(root);
    let package = |name: &str, version: &str| {
        format!(
            "[[package]]\nname = \"{name}\"\nversion = \"{version}\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n\n"
        )
    };
    let one = format!(
        "version = 4\n\n{}{}",
        package("lairport-laravel", env!("CARGO_PKG_VERSION")),
        package("laravel-rust", "0.5.0")
    );
    let two = format!("{one}{}", package("laravel-rust", "0.6.0"));
    let lock = || std::fs::read_to_string(root.join("Cargo.lock")).unwrap();
    let ran = || std::fs::read_to_string(root.join("commands.log")).unwrap_or_default();

    let bin = TempDir::new().unwrap();
    let cargo = |script: &str| {
        let path = bin.path().join("cargo");
        std::fs::write(&path, format!("#!/bin/sh\necho \"cargo $*\" >> commands.log\n{script}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    let path = format!("{}:{}", bin.path().display(), std::env::var("PATH").unwrap());
    let run = |args: &[&str]| {
        std::fs::write(root.join("Cargo.lock"), &two).unwrap();
        std::fs::remove_file(root.join("commands.log")).ok();
        cli(root).args(args).env("PATH", &path).assert()
    };
    let init = ["init", "--force", "--yes", "--no-install", "--id", "com.acme.app", "--url", "https://acme.com"];
    let repair = "cargo update -p lairport-laravel";

    std::fs::write(root.join("one.lock"), &one).unwrap();
    cargo("cp one.lock Cargo.lock");
    for args in [&init[..], &["sync"], &["upgrade", "--no-install"]] {
        run(args).success().stderr(predicate::str::contains("Cargo.lock has one laravel-rust again, 0.5.0."));
        assert_eq!(ran(), format!("{repair}\n"), "{args:?}");
        assert_eq!(lock(), one, "{args:?}");
    }

    // The checks and dry runs only name the command.
    for args in [&[&init[..], &["--dry-run"]].concat()[..], &["sync", "--check"], &["upgrade", "--dry-run"]] {
        run(args).success().stderr(predicate::str::contains(repair));
        assert_eq!(ran(), "", "{args:?}");
        assert_eq!(lock(), two, "{args:?}");
    }

    // Offline, the rest of the work still counts.
    cargo("echo 'no network' >&2; exit 101");
    run(&["sync"]).success().stderr(predicate::str::contains("no network")).stderr(predicate::str::contains(
        "Cargo.lock still has laravel-rust 0.5.0 and 0.6.0, so the server won't compile.",
    ));

    // Cargo refuses to update a crate the lock doesn't have yet.
    std::fs::write(root.join("Cargo.lock"), two.replace("lairport-laravel", "other")).unwrap();
    std::fs::remove_file(root.join("commands.log")).ok();
    cli(root).arg("sync").env("PATH", &path).assert().success();
    assert_eq!(ran(), "");
}

#[test]
fn commands_outside_a_project_explain_how_to_start() {
    let dir = TempDir::new().unwrap();
    cli(dir.path())
        .args(["config", "check"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("is not inside a Laravel Rust"))
        .stderr(predicate::str::contains("project::not_found"));
}

/// The CLI reference, JSON Schema, and plugin table in docs/reference are generated. The docs site imports them,
/// so this fails when they drift. Regenerate with `UPDATE_DOCS=1 cargo test -p lairport`.
#[test]
fn generated_docs_are_up_to_date() {
    let docs = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/reference");
    let cli = clap_markdown::help_markdown::<lairport::Cli>();
    let mut schema = serde_json::to_string_pretty(&lairport_config::json_schema()).unwrap();
    schema.push('\n');

    let mut stale = Vec::new();
    let plugins = lairport_config::plugins_reference();
    for (name, contents) in [("cli.md", cli), ("lairport.schema.json", schema), ("plugins.md", plugins)] {
        let path = docs.join(name);
        if std::env::var_os("UPDATE_DOCS").is_some() {
            std::fs::create_dir_all(&docs).unwrap();
            std::fs::write(&path, contents).unwrap();
        } else if std::fs::read_to_string(&path).ok().as_deref() != Some(contents.as_str()) {
            stale.push(name);
        }
    }
    assert!(stale.is_empty(), "docs/reference/{stale:?} are out of date; run `UPDATE_DOCS=1 cargo test -p lairport`");
}

/// The guides name every plugin: the table of plugins and the status page each `[plugins]` key, and
/// the licensing page each free plugin in `plugins/`.
#[test]
fn plugin_docs_match_the_registry() {
    let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    // Neither the published crate nor the public repository has the guides.
    if !repository.join("docs-site").exists() {
        return;
    }
    let page = |name: &str| std::fs::read_to_string(repository.join("docs-site/src/content/docs").join(name)).unwrap();
    let (table, status, licensing) = (page("native-plugins.mdx"), page("status.mdx"), page("licensing.mdx"));

    let mut missing = Vec::new();
    for key in lairport_config::PLUGINS.iter().map(|plugin| plugin.key) {
        if !table.lines().any(|line| line.starts_with(&format!("| `{key}` |"))) {
            missing.push(format!("native-plugins.mdx has no row for `{key}`"));
        }
        if !status.contains(&format!("`{key}`")) {
            missing.push(format!("status.mdx doesn't name `{key}`"));
        }
    }
    for folder in std::fs::read_dir(repository.join("plugins")).unwrap().map(|entry| entry.unwrap().path()) {
        let name = folder.file_name().unwrap().to_str().unwrap();
        if folder.join("Cargo.toml").exists() && !licensing.contains(&format!("`{name}`")) {
            missing.push(format!("licensing.mdx doesn't name `{name}`"));
        }
    }
    missing.sort();
    missing.dedup();
    assert!(missing.is_empty(), "in docs-site/src/content/docs:\n{}", missing.join("\n"));
}

#[test]
fn build_dry_run_prepares_the_native_project_then_builds() {
    let app = laravel_app();
    let root = app.path();
    init(root);

    // The build dir is the app's resolved path: on macOS the temp folder /var is /private/var.
    let resolved = if cfg!(target_os = "macos") { root.canonicalize().unwrap() } else { root.to_path_buf() };
    cli(root)
        .args(["build", "android", "--dry-run", "--aab"])
        .assert()
        .success()
        // Each app builds in its own Cargo build dir; the skeleton's shared one skips Tauri's
        // build script for the second app on a machine, so TauriActivity.kt goes missing.
        .stderr(predicate::str::contains(format!(
            "cd apps/native && CARGO_BUILD_BUILD_DIR={} {}",
            printed(&resolved.join("target").join("mobile-build")),
            tauri("android init --ci")
        )))
        .stderr(predicate::str::contains(tauri("icon")))
        .stderr(predicate::str::contains(tauri_in_build_dir("android build --aab")));

    // An Android project generated for `cargo tauri` makes Gradle call cargo, which fails where
    // only @tauri-apps/cli is installed, so it is recreated.
    stamp(root, "android", serde_json::json!({ "tauri": "2.13.0", "app_id": "com.acme.app" }));
    let task = root.join("apps/native/gen/android/buildSrc/src/main/kotlin");
    std::fs::create_dir_all(&task).unwrap();
    std::fs::write(task.join("BuildTask.kt"), "        val executable = \"\"\"cargo\"\"\";\n").unwrap();
    let activity = root.join("apps/native/gen/android/app/src/main/java/com/acme/app");
    std::fs::create_dir_all(&activity).unwrap();
    std::fs::write(activity.join("MainActivity.kt"), "class MainActivity : TauriActivity()\n").unwrap();
    cli(root)
        .args(["build", "android", "--dry-run", "--aab"])
        .assert()
        .success()
        .stderr(predicate::str::contains("remove apps/native/gen/android, which calls another Tauri CLI"))
        .stderr(predicate::str::contains(tauri("android init --ci")));
    std::fs::write(task.join("BuildTask.kt"), "        val executable = \"\"\"node\"\"\";\n").unwrap();
    cli(root)
        .args(["build", "android", "--dry-run", "--aab"])
        .assert()
        .success()
        .stderr(predicate::str::contains("calls another Tauri CLI").not())
        .stderr(predicate::str::contains("android init").not());

    // A project that has not added @tauri-apps/cli keeps using a global `cargo tauri`.
    std::fs::write(root.join("package.json"), r#"{ "scripts": { "dev:server": "cargo run" } }"#).unwrap();
    cli(root)
        .args(["build", "android", "--dry-run", "--aab"])
        .assert()
        .success()
        .stderr(predicate::str::contains(format!("{BUILD_DIR_END} cargo tauri android build --aab")));
}

#[test]
fn build_explains_flags_and_settings_that_cannot_work() {
    let app = laravel_app();
    let root = app.path();
    init(root);

    cli(root)
        .args(["build", "ios", "--dry-run"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("must be signed by an Apple developer team"))
        .stderr(predicate::str::contains("--simulator"));
    cli(root)
        .args(["build", "android", "--simulator", "--dry-run"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("--simulator is for iOS"));
    cli(root).args(["build", "ios", "--simulator", "--dry-run"]).assert().success();

    let path = root.join("lairport.toml");
    let local = std::fs::read_to_string(&path).unwrap().replace("https://acme.com", "http://localhost:8000");
    std::fs::write(&path, local).unwrap();
    cli(root)
        .args(["build", "android", "--dry-run"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("which a phone cannot reach"));
    cli(root).args(["build", "android", "--debug", "--dry-run"]).assert().success();

    // A quick tunnel's address dies with `lairport dev`: fine for a few hours of testing, so a
    // warning, but a store build would break for everyone, so that is refused. Expose's too.
    let tunnel = std::fs::read_to_string(&path)
        .unwrap()
        .replace("http://localhost:8000", "https://calm-river.trycloudflare.com");
    std::fs::write(&path, &tunnel).unwrap();
    for platform in ["android", "desktop"] {
        cli(root)
            .args(["build", platform, "--dry-run"])
            .assert()
            .success()
            .stderr(predicate::str::contains("a quick tunnel: this build stops working when `lairport dev` stops"));
    }
    for store in [["build", "android", "--aab"], ["build", "android", "--release"]] {
        cli(root)
            .args(store)
            .arg("--dry-run")
            .assert()
            .code(1)
            .stderr(predicate::str::contains("build::tunnel_server_url"))
            .stderr(predicate::str::contains("a store build would break for everyone"));
    }
    std::fs::write(&path, tunnel.replace("calm-river.trycloudflare.com", "acme.sharedwithexpose.com")).unwrap();
    cli(root)
        .args(["build", "android", "--release", "--dry-run"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("build::tunnel_server_url"));
    cli(root)
        .args(["build", "android", "--debug", "--dry-run"])
        .assert()
        .success()
        .stderr(predicate::str::contains("quick tunnel").not());

    // A profile's server.url is the one checked, and an unknown profile names the ones there are.
    let profiled = tunnel.replace("https://calm-river.trycloudflare.com", "https://acme.com")
        + "\n[profiles.tunnel]\nserver.url = \"https://calm-river.trycloudflare.com\"\n";
    std::fs::write(&path, profiled).unwrap();
    cli(root).args(["build", "android", "--dry-run"]).assert().success();
    cli(root)
        .args(["build", "android", "--release", "--dry-run", "--profile", "tunnel"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("build::tunnel_server_url"));
    cli(root)
        .args(["build", "android", "--dry-run", "--profile", "tunel"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("there is no profile named `tunel`"))
        .stderr(predicate::str::contains("did you mean `tunnel`?"));
}

#[test]
fn a_development_build_makes_only_an_apk() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let build = |args: &[&str]| {
        let mut command = cli(root);
        command.args(["build", "android", "--profile", "development"]).args(args);
        command
    };

    build(&["--dry-run"])
        .assert()
        .success()
        .stderr(predicate::str::contains(tauri("android build --apk --ci")))
        .stderr(predicate::str::contains("--aab").not());
    // Flags you pass on yourself are not repeated, which Tauri would refuse.
    build(&["--dry-run", "--", "--apk"]).assert().success().stderr(predicate::str::contains("--apk").count(1));
    // Other builds still make both.
    cli(root)
        .args(["build", "android", "--dry-run"])
        .assert()
        .success()
        .stderr(predicate::str::contains(tauri("android build --ci")));

    // --submit sends the build to Google Play, so it is a store build like --aab.
    build(&["--cloud", "--submit"]).assert().code(1).stderr(predicate::str::contains("build::development_for_stores"));
}

#[test]
fn a_store_build_refuses_a_private_server() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let path = root.join("lairport.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    let build = |url: &str, args: &[&str]| {
        std::fs::write(&path, config.replace("https://acme.com", url)).unwrap();
        let mut command = cli(root);
        command.args(["build", "android"]).args(args);
        command
    };

    for url in ["https://192.168.1.20", "http://[::1]:8000", "https://acme.test"] {
        for store in [&["--release", "--dry-run"][..], &["--aab", "--dry-run"], &["--cloud", "--submit"]] {
            build(url, store)
                .assert()
                .code(1)
                .stderr(predicate::str::contains("build::local_server_url"))
                .stderr(predicate::str::contains("lairport profiles set production --url"));
        }
    }
    // A company's server on its own network works for the people on it, so other builds go on.
    build("https://192.168.1.20", &["--dry-run"])
        .assert()
        .success()
        .stderr(predicate::str::contains("which only devices on its own network can reach"));
    build("http://[::1]:8000", &["--dry-run"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("build::local_server_url"));
    build("http://[::1]:8000", &["--debug", "--dry-run"]).assert().success();

    // A profile from the dashboard may have its own server.url, which the cloud checks.
    build("http://localhost:8000", &["--cloud", "--submit", "--profile", "qa"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("build::local_server_url").not())
        .stderr(predicate::str::contains("development build").not());
    build("https://calm-river.trycloudflare.com/", &["--cloud", "--submit", "--profile", "qa"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("build::tunnel_server_url").not());
}

#[test]
fn a_profiles_own_private_server_is_the_one_to_change() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let path = root.join("lairport.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    let write = |url: &str| {
        let text = format!("{config}\n[profiles.staging]\nserver.url = \"{url}\"\n");
        std::fs::write(&path, &text).unwrap();
        text
    };
    let store = [&["--aab", "--dry-run"][..], &["--cloud", "--submit"]];

    for url in ["https://192.168.1.20", "http://localhost:8000"] {
        let text = write(url);
        for args in store {
            cli(root)
                .args(["build", "android", "--profile", "staging"])
                .args(args)
                .assert()
                .code(1)
                .stderr(predicate::str::contains("build::local_server_url"))
                .stderr(predicate::str::contains(format!("profiles.staging.server.url is {url}")))
                .stderr(predicate::str::contains("lairport config set profiles.staging.server.url"))
                .stderr(predicate::str::contains("profiles set production").not())
                .stderr(predicate::str::contains("--profile staging").not());
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    }
    write("https://calm-river.trycloudflare.com");
    for args in store {
        cli(root)
            .args(["build", "android", "--profile", "staging"])
            .args(args)
            .assert()
            .code(1)
            .stderr(predicate::str::contains("build::tunnel_server_url"))
            .stderr(predicate::str::contains("set profiles.staging.server.url in lairport.toml"));
    }

    // The command the help gives works.
    cli(root).args(["config", "set", "profiles.staging.server.url", "https://staging.acme.com"]).assert().success();
    cli(root).args(["build", "android", "--aab", "--dry-run", "--profile", "staging"]).assert().success();
}

#[test]
fn build_ios_no_sign_needs_no_team_id() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    cli(root)
        .args(["build", "ios", "--release", "--dry-run"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("build::no_team_id"));
    cli(root)
        .args(["build", "ios", "--release", "--dry-run", "--", "--no-sign"])
        .assert()
        .success()
        .stderr(predicate::str::contains(tauri("ios build --export-method app-store-connect --ci --no-sign")));
}

#[test]
fn a_server_url_with_a_password_is_refused() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let env = std::fs::read_to_string(root.join(".env")).unwrap();
    let url = "https://taylor:hunter2@dev.acme.com";
    let refused = |args: &[&str], from: &str| {
        cli(root)
            .args(args)
            .assert()
            .code(1)
            .stderr(predicate::str::contains("project::url_credentials"))
            .stderr(predicate::str::contains(format!("{from} cannot hold a user name or password")))
            .stderr(predicate::str::contains("hunter2").not())
            .stdout(predicate::str::contains("hunter2").not());
    };

    refused(&["profiles", "set", "production", "--url", url], "--url");
    refused(&["profiles", "set", "development", "--url", url], "--url");
    refused(&["dev", "--dry-run", "--url", url], "--url");
    assert_eq!(std::fs::read_to_string(root.join(".env")).unwrap(), env);

    std::fs::write(root.join(".env"), format!("{env}LAIRPORT_DEV_URL={url}\n")).unwrap();
    refused(&["dev", "--dry-run"], "LAIRPORT_DEV_URL");
    refused(&["dev", "--dry-run", "--host", "192.168.1.20"], "LAIRPORT_DEV_URL");
    refused(&["build", "android", "--dry-run", "--profile", "development"], "LAIRPORT_DEV_URL");
    // The command that sets the address still runs, to replace it.
    cli(root).args(["profiles", "set", "development", "--url", "https://dev.acme.com"]).assert().success();
    cli(root).args(["dev", "--dry-run"]).assert().success();
}

#[test]
fn set_env_keeps_a_file_it_cannot_read() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let env = root.join(".env");
    // "Café" as Latin-1 writes it, which is not UTF-8.
    let bytes = b"APP_KEY=base64:c2VjcmV0\nAPP_NAME=\"Caf\xE9\"\n";
    std::fs::write(&env, bytes).unwrap();

    cli(root)
        .args(["profiles", "set", "development", "--url", "https://dev.acme.com"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("project::cannot_read"))
        .stderr(predicate::str::contains("save it as UTF-8"));
    assert_eq!(std::fs::read(&env).unwrap(), bytes);

    // No file at all is an empty one.
    std::fs::remove_file(&env).unwrap();
    cli(root).args(["profiles", "set", "development", "--url", "https://dev.acme.com"]).assert().success();
    assert_eq!(std::fs::read_to_string(&env).unwrap(), "LAIRPORT_DEV_URL=https://dev.acme.com\n");
}

#[test]
fn config_set_refuses_a_bad_profile_value() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let path = root.join("lairport.toml");
    let set = |key: &str, value: &str| cli(root).args(["config", "set", key, value]).assert();
    let before = std::fs::read(&path).unwrap();

    set("profiles.staging.app.id", "bad-id").code(1).stderr(predicate::str::contains("bad-id"));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    set("app.id", "bad-id").code(1);
    assert_eq!(std::fs::read(&path).unwrap(), before);

    // Another profile's bad value does not stop you from setting this one's, or from fixing it.
    let source = String::from_utf8(before).unwrap();
    std::fs::write(&path, format!("{source}\n[profiles.beta]\napp.id = \"bad-id\"\n")).unwrap();
    set("profiles.staging.app.id", "com.acme.staging").success();
    set("profiles.beta.app.id", "com.acme.beta").success();
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("com.acme.staging") && saved.contains("com.acme.beta"), "{saved}");
}

#[test]
fn config_set_on_broken_toml_names_the_file() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let path = root.join("lairport.toml");
    let broken = std::fs::read_to_string(&path).unwrap() + "\n[header\n";
    std::fs::write(&path, &broken).unwrap();

    for args in
        [&["config", "set", "app.name", "Acme"][..], &["profiles", "set", "production", "--url", "https://acme.com"]]
    {
        cli(root)
            .args(args)
            .assert()
            .code(1)
            .stderr(predicate::str::contains("lairport_toml::syntax"))
            .stderr(predicate::str::contains("lairport.toml:"));
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
}

#[test]
fn a_missing_notes_file_says_what_to_check() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    cli(root)
        .args(["submit", "android", "--notes-file", "missing.md", "--dry-run"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("submit::no_notes_file"))
        .stderr(predicate::str::contains("check the path"));
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_written_is_named_with_a_fix() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    // A file where the folder goes, which stops every user, root included.
    std::fs::write(root.join("blocked"), "").unwrap();
    let home = root.join("blocked/home");
    let mut command = cli(root);
    crate::home(&mut command, &home)
        .args(["credentials", "android", "create"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("project::cannot_write"))
        .stderr(predicate::str::contains("blocked/home"))
        .stderr(predicate::str::contains("writable for your user"));
}

/// An error turned into a report as it is has no code, no file, and no fix.
#[test]
fn no_error_is_shown_as_the_system_words_it() {
    fn scan(dir: &Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                scan(&path, found);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                let source = std::fs::read_to_string(&path).unwrap();
                let lines = source.lines().enumerate().filter(|(_, line)| line.contains("into_diagnostic()"));
                found.extend(lines.map(|(at, _)| format!("{}:{}", path.display(), at + 1)));
            }
        }
    }
    let mut found = Vec::new();
    scan(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut found);
    assert!(
        found.is_empty(),
        "use `ui::answer` for a prompt, `project::cannot_read` or `project::cannot_write` for a file, or `miette!` \
         with a code and a help: {found:#?}"
    );
}

#[cfg(unix)]
#[test]
fn a_symlinked_env_stays_a_link() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let app = laravel_app();
    let root = app.path();
    init(root);
    let shared = tempfile::tempdir().unwrap();
    let target = shared.path().join("acme.env");
    let env = root.join(".env");
    std::fs::rename(&env, &target).unwrap();
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o640)).unwrap();
    symlink(&target, &env).unwrap();

    cli(root).args(["profiles", "set", "development", "--url", "https://dev.acme.com"]).assert().success();
    assert_eq!(std::fs::read_link(&env).unwrap(), target);
    let saved = std::fs::read_to_string(&target).unwrap();
    assert!(
        saved.starts_with("APP_NAME=Acme\n") && saved.contains("LAIRPORT_DEV_URL=https://dev.acme.com\n"),
        "{saved}"
    );
    assert_eq!(std::fs::metadata(&target).unwrap().permissions().mode() & 0o777, 0o640);
    assert_eq!(std::fs::read_dir(shared.path()).unwrap().count(), 1, "no temporary file is left");
}

#[test]
fn release_builds_target_the_stores() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let android = |args: &[&str]| {
        let mut command = cli(root);
        home(command.args(["build", "android", "--release", "--dry-run"]).args(args), root);
        command
    };

    // Google Play rejects unsigned bundles, so a missing upload key fails before the build.
    android(&[])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("Android release builds must be signed with an upload key"))
        .stderr(predicate::str::contains("~/.lairport/keystores/com.acme.app.properties"));
    let keys = root.join(".lairport/keystores");
    std::fs::create_dir_all(&keys).unwrap();
    let missing = if cfg!(windows) { r"C:\nowhere\upload.jks" } else { "/nowhere/upload.jks" };
    let no_password = key_properties(Path::new(missing)).replace("storePassword=secret\n", "");
    std::fs::write(keys.join("com.acme.app.properties"), no_password).unwrap();
    android(&[])
        .assert()
        .code(1)
        .stderr(predicate::str::contains(format!("the upload keystore {missing} does not exist")));
    android(&[])
        .env("ANDROID_KEYSTORE", root.join("Cargo.toml"))
        .assert()
        .code(1)
        .stderr(predicate::str::contains("the upload key is missing its storePassword"));
    std::fs::write(keys.join("com.acme.app.properties"), key_properties(&root.join("Cargo.toml"))).unwrap();

    android(&["--build-number", "42"])
        .assert()
        .success()
        // Windows has no file mode to warn about.
        .stderr(
            predicate::str::contains("chmod 600 ~/.lairport/keystores/com.acme.app.properties")
                .count(usize::from(cfg!(unix))),
        )
        .stderr(predicate::str::contains(
            tauri(r#"android build --aab --target aarch64 --target armv7 --config '{"bundle":{"android":{"versionCode":42}}}'"#),
        ));

    let path = root.join("lairport.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{config}\n[release]\nandroid_targets = [\"aarch64\"]\n")).unwrap();
    android(&[])
        .assert()
        .success()
        .stderr(predicate::str::contains(tauri("android build --aab --target aarch64 --ci")));
    // A target passed on to Tauri that the list has too is named once.
    android(&["--", "--target", "aarch64"])
        .assert()
        .success()
        .stderr(predicate::str::contains(tauri("android build --aab --ci --target aarch64")));

    cli(root)
        .args(["build", "ios", "--release", "--dry-run"])
        .env("APPLE_DEVELOPMENT_TEAM", "ABCDE12345")
        .assert()
        .success()
        .stderr(predicate::str::contains(tauri("ios build --export-method app-store-connect")));

    cli(root)
        .args(["build", "ios", "--release", "--simulator", "--dry-run"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("cannot be used with"));
    cli(root)
        .args(["build", "android", "--build-number", "0", "--dry-run"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("1..=2100000000"));
}

#[cfg(unix)]
#[test]
fn a_failing_tauri_cli_is_not_reported_as_missing() {
    use std::os::unix::fs::PermissionsExt;

    let app = laravel_app();
    let root = app.path();
    init(root);

    // init added @tauri-apps/cli, but npm install has not run.
    cli(root)
        .args(["build", "android", "--debug"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("@tauri-apps/cli is in package.json but not installed"))
        .stderr(predicate::str::contains("run `npm install`"));

    // Installed, but broken: say what it printed instead of "not installed".
    let bin = root.join("node_modules/.bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(
        bin.join("tauri"),
        "#!/bin/sh\necho 'Blocking waiting for file lock on package cache' >&2\nexit 101\n",
    )
    .unwrap();
    std::fs::set_permissions(bin.join("tauri"), std::fs::Permissions::from_mode(0o755)).unwrap();
    cli(root)
        .args(["build", "android", "--debug"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains(
            "the Tauri CLI is installed but `tauri --version` failed: Blocking waiting for file lock on package cache",
        ))
        .stderr(predicate::str::contains("not installed").not());
    cli(root)
        .args(["doctor", "--platform", "android"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("installed, but `tauri --version` failed: Blocking waiting"));
}

#[test]
fn doctor_finds_emulators_hidden_under_xdg_config_home() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    // avdmanager writes to $XDG_CONFIG_HOME/.android/avd when XDG_CONFIG_HOME is set, but the
    // emulator and Tauri only look in ~/.android/avd unless ANDROID_AVD_HOME says otherwise.
    let xdg = root.join("xdg");
    std::fs::create_dir_all(xdg.join(".android/avd")).unwrap();
    std::fs::write(xdg.join(".android/avd/lrm_test.ini"), "").unwrap();
    let doctor = |avd_home: Option<&std::path::Path>| {
        let mut command = cli(root);
        home(command.args(["doctor", "--platform", "android"]), root).env("XDG_CONFIG_HOME", &xdg);
        if let Some(dir) = avd_home {
            command.env("ANDROID_AVD_HOME", dir);
        }
        command
    };

    doctor(None)
        .assert()
        .stderr(predicate::str::contains(format!(
            "Emulators  1 emulator in {}, where the emulator does not look",
            xdg.join(".android/avd").display()
        )))
        .stderr(predicate::str::contains(format!("export ANDROID_AVD_HOME={}", xdg.join(".android/avd").display())));
    doctor(Some(&xdg.join(".android/avd")))
        .assert()
        .stderr(predicate::str::contains(format!("Emulators  1 emulator ({})", xdg.join(".android/avd").display())));
}

#[test]
fn doctor_reports_the_native_build_folder_and_fix_never_deletes_it() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let dir = root.join("target/mobile-build");
    std::fs::create_dir_all(dir.join("debug")).unwrap();
    std::fs::write(dir.join("debug/small"), vec![0u8; 1024]).unwrap();
    cli(root)
        .args(["doctor", "--platform", "android"])
        .assert()
        .stderr(predicate::str::contains("Native build folder  0.0 GB in target/mobile-build"))
        .stderr(predicate::str::contains("delete target/mobile-build").not());

    // A sparse file reports its full length without using the disk.
    let big = std::fs::File::create(dir.join("debug/big")).unwrap();
    big.set_len(11 * 1024 * 1024 * 1024).unwrap();
    cli(root)
        .args(["doctor", "--platform", "android"])
        .assert()
        .stderr(predicate::str::contains("Native build folder  11.8 GB in target/mobile-build"))
        .stderr(predicate::str::contains("delete target/mobile-build to free the space"));
    // Other checks (no Android SDK here) may still fail, so only the folder is asserted.
    let fixed = cli(root).args(["doctor", "--platform", "android", "--fix", "--yes", "--json"]).output().unwrap();
    assert!(dir.join("debug/big").exists(), "--fix never deletes a build");
    let report: serde_json::Value = serde_json::from_slice(&fixed.stdout).expect("--fix --json prints JSON on stdout");
    assert!(report["fixes"].is_array(), "--fix runs under --json and reports its fixes: {report}");
}

/// Sends the command's own requests to a proxy that isn't there, and keeps Cargo offline.
fn without_internet(command: &mut Command) -> &mut Command {
    command.env("ALL_PROXY", "http://127.0.0.1:9").env("CARGO_NET_OFFLINE", "true")
}

/// `doctor` with `args`, on a machine whose shell writes each fix to `fixes.log` and runs none.
/// Returns its JSON and what the shell was asked to run.
#[cfg(unix)]
fn doctor_with_a_recording_shell(root: &Path, args: &[&str]) -> (serde_json::Value, String) {
    let log = root.join("fixes.log");
    fake_program(&root.join("bin/sh"), &format!("echo \"$2\" >> '{}'\n", log.display()));
    let sdkmanager = root.join("sdk/cmdline-tools/latest/bin/sdkmanager");
    fake_program(&sdkmanager, "exit 1\n");
    let mut command = cli(root);
    home(command.args(["doctor", "--json", "--platform", "android"]).args(args), &root.join("home"))
        .env("PATH", root.join("bin"))
        .env("ANDROID_HOME", root.join("sdk"));
    let output = without_internet(&mut command).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    (serde_json::from_slice(&output.stdout).unwrap(), std::fs::read_to_string(log).unwrap_or_default())
}

#[cfg(unix)]
#[test]
fn doctor_fix_without_a_terminal_needs_yes() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let toml = root.join("lairport.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, text.replace("com.acme.app", "com.acme.other")).unwrap();
    let tauri = root.join("apps/native/tauri.conf.json");
    let before = std::fs::read_to_string(&tauri).unwrap();

    let (report, ran) = doctor_with_a_recording_shell(root, &["--fix"]);
    assert_eq!(report["error"]["code"], "doctor::needs_yes", "{report}");
    let commands: Vec<&str> =
        report["fixes"].as_array().unwrap().iter().map(|fix| fix["command"].as_str().unwrap()).collect();
    assert!(commands.contains(&"lairport sync"), "{commands:?}");
    let help = report["error"]["help"].as_str().unwrap();
    assert!(help.starts_with("add `--yes` to run them") && commands.iter().all(|fix| help.contains(fix)), "{help}");
    assert!(report["checks"].is_array(), "the checks are still reported");
    assert_eq!(ran, "", "nothing runs");
    assert_eq!(std::fs::read_to_string(&tauri).unwrap(), before, "sync did not run");

    let (report, ran) = doctor_with_a_recording_shell(root, &["--fix", "--yes"]);
    assert!(report["error"].is_null(), "{report}");
    assert!(ran.contains("ndk;"), "--yes runs the fixes: {ran}");
    assert!(std::fs::read_to_string(&tauri).unwrap().contains("com.acme.other"), "--yes runs sync");
}

/// The commands doctor leaves to the developer, which must not be among the fixes it ran.
#[cfg(unix)]
fn left_to_the_developer(report: &serde_json::Value) -> Vec<String> {
    let commands = |list: &serde_json::Value| -> Vec<String> {
        list.as_array().unwrap().iter().map(|each| each["command"].as_str().unwrap().to_owned()).collect()
    };
    let (manual, ran) = (commands(&report["next_steps"]), commands(&report["fixes"]));
    assert!(manual.iter().all(|command| !ran.contains(command)), "{report}");
    manual
}

#[cfg(unix)]
#[test]
fn doctor_fix_never_creates_credentials() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let (report, ran) = doctor_with_a_recording_shell(root, &["--release", "--fix", "--yes"]);
    let manual = left_to_the_developer(&report);
    for command in ["lairport credentials android create", "lairport credentials android setup"] {
        assert!(manual.iter().any(|each| each == command), "{manual:?}");
    }
    assert!(!ran.contains("credentials"), "{ran}");
    assert!(!root.join("home/.lairport").exists(), "no key was made");
}

#[cfg(unix)]
#[test]
fn doctor_fix_never_accepts_licenses_or_runs_init() {
    let app = laravel_app();
    let root = app.path();
    let (report, ran) = doctor_with_a_recording_shell(root, &["--fix", "--yes"]);
    let manual = left_to_the_developer(&report);
    assert!(manual.iter().any(|command| command == "lairport init"), "{manual:?}");
    assert!(manual.iter().any(|command| command.ends_with("sdkmanager\" --licenses")), "{manual:?}");
    assert!(ran.contains("ndk;"), "the other fixes run: {ran}");
    assert!(!ran.contains("--licenses"), "{ran}");
    assert!(!root.join("lairport.toml").exists(), "init did not run");
}

#[cfg(unix)]
#[test]
fn doctor_checks_the_java_that_gradle_uses() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let jdk = root.join("jdk");
    let java = |version: &str| {
        fake_program(
            &jdk.join("bin/java"),
            &format!("echo 'Picked up JAVA_TOOL_OPTIONS: -Xmx2g' >&2\necho '{version}' >&2\n"),
        )
    };
    let check = |name: &str, dir: &Path| {
        let mut command = cli(root);
        command.args(["doctor", "--json", "--platform", "android"]).env_remove("JAVA_HOME").env(name, dir);
        let output = command.output().unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let check = report["checks"].as_array().unwrap().iter().find(|check| check["name"] == "JDK").unwrap().clone();
        (check["status"].as_str().unwrap().to_owned(), check["detail"].as_str().unwrap().to_owned())
    };

    java(r#"openjdk version "11.0.2" 2019-01-15"#);
    for (name, dir) in [("JAVA_HOME", jdk.clone()), ("PATH", jdk.join("bin"))] {
        let (status, detail) = check(name, &dir);
        assert_eq!(status, "fail");
        assert!(detail.contains("11.0.2") && detail.contains(&jdk.join("bin/java").display().to_string()), "{detail}");
    }

    java(r#"openjdk version "17.0.12" 2024-07-16"#);
    let found = r#"openjdk version "17.0.12" 2024-07-16"#.to_owned();
    assert_eq!(check("JAVA_HOME", &jdk), ("ok".to_owned(), found));
    java("a JDK of its own kind");
    assert_eq!(check("JAVA_HOME", &jdk).0, "ok", "an unreadable version passes");

    // Gradle stops at a JAVA_HOME without Java, even with another Java on PATH.
    let (status, detail) = check("JAVA_HOME", &root.join("gone"));
    assert_eq!(status, "fail");
    assert!(detail.contains("which has no bin/java"), "{detail}");
}

#[cfg(unix)]
#[test]
fn dev_android_reaches_a_connected_phone_over_usb() {
    use std::os::unix::fs::PermissionsExt;

    let app = laravel_app();
    let root = app.path();
    init(root);
    let tools = root.join("sdk/platform-tools");
    std::fs::create_dir_all(&tools).unwrap();
    let adb = tools.join("adb");
    std::fs::write(
        &adb,
        r#"#!/bin/sh
case "$*" in
  devices) printf 'List of devices attached\nZY22J64W7V\tdevice\n' ;;
  "-s ZY22J64W7V shell getprop ro.product.model") echo 'moto g play - 2024' ;;
  *) exit 1 ;;
esac
"#,
    )
    .unwrap();
    std::fs::set_permissions(&adb, std::fs::Permissions::from_mode(0o755)).unwrap();
    let dev = |extra: &[&str]| {
        let mut command = cli(root);
        command
            .args(["dev", "android", "--dry-run"])
            .args(extra)
            .env("ANDROID_HOME", root.join("sdk"))
            .env_remove("BROADCAST_CONNECTION");
        command
    };

    // One phone plugged in: no --device or --host needed. Its own 127.0.0.1 ports are forwarded
    // here, which works on Wi-Fi that isolates devices and is a secure context for camera APIs.
    dev(&[])
        .assert()
        .success()
        .stderr(predicate::str::contains(format!("{} -s ZY22J64W7V reverse tcp:8080 tcp:8080", adb.display())))
        .stderr(predicate::str::contains("reverse tcp:5173 tcp:5173"))
        .stderr(predicate::str::contains(
            "SERVER_HOST=127.0.0.1 SERVER_PORT=8080 APP_URL=http://127.0.0.1:8080 npm run dev:server",
        ))
        .stderr(predicate::str::contains("npm run dev:vite -- --host 127.0.0.1 --port 5173"))
        // With one device, Tauri takes it without matching a name, which can miss a phone.
        .stderr(predicate::str::contains("tauri android dev --config"))
        .stderr(predicate::str::contains(r#""url":"http://127.0.0.1:8080/""#));

    // --host keeps the network path for when the cable is only for installing.
    dev(&["--host", "192.168.1.20"])
        .assert()
        .success()
        .stderr(predicate::str::contains("reverse").not())
        .stderr(predicate::str::contains(r#""url":"http://192.168.1.20:8080/""#));

    // A local Reverb: dev starts it, forwards the port Echo connects to onto the one it listens
    // on, and points Echo at the address the phone uses instead of its own localhost.
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        manifest.replace(r#"["database-postgres"]"#, r#"["database-postgres", "reverb"]"#),
    )
    .unwrap();
    let env = std::fs::read_to_string(root.join(".env")).unwrap();
    let reverb = "BROADCAST_CONNECTION=reverb\nREVERB_HOST=localhost\nREVERB_PORT=6001\nREVERB_SERVER_PORT=6002\n";
    std::fs::write(root.join(".env"), format!("{env}{reverb}")).unwrap();
    dev(&[])
        .assert()
        .success()
        .stderr(predicate::str::contains("-s ZY22J64W7V reverse tcp:6001 tcp:6002"))
        .stderr(predicate::str::contains("cargo run --quiet -- reverb:start --host 127.0.0.1 --port 6002"))
        .stderr(predicate::str::contains("VITE_REVERB_HOST=127.0.0.1 npm run dev:vite"));
    dev(&["--host", "192.168.1.20"])
        .assert()
        .success()
        .stderr(predicate::str::contains("cargo run --quiet -- reverb:start --host 0.0.0.0 --port 6002"))
        .stderr(predicate::str::contains("VITE_REVERB_HOST=192.168.1.20 npm run dev:vite"));

    // The app's own dev:reverb script hears the address to listen on the way Reverb reads it.
    let package = std::fs::read_to_string(root.join("package.json")).unwrap();
    let mut with_reverb: serde_json::Value = serde_json::from_str(&package).unwrap();
    with_reverb["scripts"]["dev:reverb"] = "cargo run -- reverb:start".into();
    std::fs::write(root.join("package.json"), with_reverb.to_string()).unwrap();
    for (extra, listens_on) in [(&[][..], "127.0.0.1"), (&["--host", "192.168.1.20"], "0.0.0.0")] {
        dev(extra)
            .assert()
            .success()
            .stderr(predicate::str::contains(format!("REVERB_SERVER_HOST={listens_on} npm run dev:reverb")));
    }
    std::fs::write(root.join("package.json"), package).unwrap();

    // Without the `reverb` feature there is no Reverb to start or forward to, so dev says so.
    std::fs::write(root.join("Cargo.toml"), &manifest).unwrap();
    dev(&[])
        .assert()
        .success()
        .stderr(predicate::str::contains("missing its `reverb` feature"))
        .stderr(predicate::str::contains("tcp:6001").not())
        .stderr(predicate::str::contains("reverb:start").not());
    std::fs::write(
        root.join("Cargo.toml"),
        manifest.replace(r#"["database-postgres"]"#, r#"["database-postgres", "reverb"]"#),
    )
    .unwrap();

    // A remote Reverb, such as Laravel Cloud's, is left alone.
    std::fs::write(root.join(".env"), format!("{env}{}", reverb.replace("localhost", "ws.acme.com"))).unwrap();
    dev(&[])
        .assert()
        .success()
        .stderr(predicate::str::contains("reverb").not())
        .stderr(predicate::str::contains("tcp:6001").not());

    // The app's `dev` script may still start one here, which listens as widely as the server does,
    // unless pages connect to it over the network.
    with_reverb["scripts"]["dev"] = r#"concurrently "npm run dev:server" "npm run dev:reverb""#.into();
    std::fs::write(root.join("package.json"), with_reverb.to_string()).unwrap();
    for (reverb_host, extra, listens_on) in [
        ("acme.test", &[][..], Some("127.0.0.1")),
        ("acme.test", &["--host", "192.168.1.20"], Some("0.0.0.0")),
        ("192.168.1.20", &[], None),
        ("studio.local", &[], None),
    ] {
        std::fs::write(root.join(".env"), format!("{env}{}", reverb.replace("localhost", reverb_host))).unwrap();
        let output = dev(extra).assert().success().get_output().stderr.clone();
        let output = String::from_utf8(output).unwrap();
        let script = output.lines().find(|line| line.contains("npm run dev:reverb")).expect("dev runs the script");
        match listens_on {
            Some(address) => assert!(script.contains(&format!("REVERB_SERVER_HOST={address} ")), "{script}"),
            None => assert!(!script.contains("REVERB_SERVER_HOST"), "{script}"),
        }
    }
}

#[cfg(unix)]
#[test]
fn a_stuck_adb_does_not_hang_devices() {
    use std::os::unix::fs::PermissionsExt;

    let app = tempfile::tempdir().unwrap();
    let tools = app.path().join("sdk/platform-tools");
    std::fs::create_dir_all(&tools).unwrap();
    let adb = tools.join("adb");
    std::fs::write(&adb, "#!/bin/sh\nexec sleep 60\n").unwrap();
    std::fs::set_permissions(&adb, std::fs::Permissions::from_mode(0o755)).unwrap();

    cli(app.path())
        .arg("devices")
        .env("ANDROID_HOME", app.path().join("sdk"))
        // On a Mac, the real Xcode's lists may take longer than the limit by themselves.
        .env("LAIRPORT_XCRUN", fake_xcrun(app.path(), &[], &[]))
        .timeout(std::time::Duration::from_secs(15))
        .assert()
        .success()
        .stdout(predicate::str::contains("desktop"))
        .stderr(
            predicate::str::contains(format!("adb is not answering. Run `{} kill-server`", adb.display())).count(1),
        );
}

#[cfg(unix)]
#[test]
fn a_stuck_simctl_is_said_once() {
    let app = tempfile::tempdir().unwrap();
    let xcrun = app.path().join("xcrun");
    fake_program(&xcrun, "case \"$1\" in simctl) exec sleep 90 ;; esac\n");
    cli(app.path())
        .arg("devices")
        .env("ANDROID_HOME", app.path().join("sdk"))
        .env("LAIRPORT_XCRUN", &xcrun)
        .timeout(std::time::Duration::from_secs(60))
        .assert()
        .success()
        .stderr(predicate::str::contains("Xcode is not answering, so simulators are not listed.").count(1));
}

#[cfg(unix)]
#[test]
fn completing_a_device_prints_no_warning_when_adb_and_xcode_are_stuck() {
    let app = tempfile::tempdir().unwrap();
    let xcrun = app.path().join("xcrun");
    fake_program(&xcrun, "exec sleep 90\n");
    fake_program(&app.path().join("sdk/platform-tools/adb"), "exec sleep 90\n");
    cli(app.path())
        .args(["--", "lairport", "dev", "android", "--device", ""])
        .envs([("COMPLETE", "bash"), ("_CLAP_COMPLETE_INDEX", "4"), ("_CLAP_COMPLETE_COMP_TYPE", "9")])
        .env("ANDROID_HOME", app.path().join("sdk"))
        .env("LAIRPORT_XCRUN", &xcrun)
        .timeout(std::time::Duration::from_secs(40))
        .assert()
        .success()
        .stdout(predicate::str::contains("emulator"))
        .stderr("");
}

#[cfg(unix)]
#[test]
fn dev_shows_the_lines_after_one_that_is_not_utf8() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let mut package: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("package.json")).unwrap()).unwrap();
    package["scripts"]["dev:server"] = "sleep 20".into();
    // The shell ignores the --host and --port that dev adds.
    package["scripts"]["dev:vite"] = "sh -c 'sleep 20' vite".into();
    package["scripts"]["dev:queue"] = r"printf 'caf\351\nafter\n'; sleep 1".into();
    std::fs::write(root.join("package.json"), package.to_string()).unwrap();
    cli(root)
        .args(["dev", "--host", "127.0.0.1", "--port", "18081"])
        .env("APP_KEY", "base64:test")
        .timeout(std::time::Duration::from_secs(30))
        .assert()
        .stderr(predicate::str::contains("│ caf\u{fffd}\n"))
        .stderr(predicate::str::contains("│ after\n"));
}

#[cfg(unix)]
#[test]
fn a_failed_dev_process_is_an_error_with_its_last_lines_and_log() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let mut package: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("package.json")).unwrap()).unwrap();
    package["scripts"]["dev:server"] = "sleep 20".into();
    package["scripts"]["dev:vite"] = "sh -c 'sleep 20' vite".into();
    package["scripts"]["dev:queue"] = "echo 'error: no queue table'; exit 3".into();
    std::fs::write(root.join("package.json"), package.to_string()).unwrap();
    let output = cli(root)
        .args(["dev", "--host", "127.0.0.1", "--port", "18086", "--json"])
        .env("APP_KEY", "base64:test")
        .timeout(std::time::Duration::from_secs(30))
        .assert()
        .code(1)
        .stderr(predicate::str::contains("dev::process_failed"))
        .get_output()
        .stdout
        .clone();
    let report: serde_json::Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(report["error"]["code"], "dev::process_failed");
    assert_eq!(report["error"]["message"], "queue stopped (exit status: 3)");
    assert_eq!(report["error_lines"][0], "error: no queue table", "{report:#}");
    assert_eq!(report["log"], "target/lairport/logs/dev-queue.log");
    let log = |name: &str| std::fs::read_to_string(root.join(format!("target/lairport/logs/dev-{name}.log"))).unwrap();
    assert!(log("queue").contains("\nerror: no queue table\n"), "{}", log("queue"));
    assert!(log("server").starts_with("$ SERVER_HOST=127.0.0.1 ") && log("vite").contains("dev:vite"));
}

#[cfg(unix)]
#[test]
fn a_failed_dev_process_hides_passwords_and_blames_no_old_line() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    // The other tests that start dev use the default port.
    let config = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    std::fs::write(root.join("lairport.toml"), format!("{config}\n[dev]\nvite_port = 5188\n")).unwrap();
    let mut package: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("package.json")).unwrap()).unwrap();
    package["scripts"]["dev:server"] = "sleep 20".into();
    package["scripts"]["dev:vite"] = "sh -c 'sleep 20' vite".into();
    package["scripts"]["dev:queue"] = "sh queue.sh".into();
    std::fs::write(root.join("package.json"), package.to_string()).unwrap();
    // The key in the last line crosses the place where a long line is cut.
    let script = format!(
        "echo '    Finished `dev` profile in 2s'\necho '     Running `target/debug/queue`'\n\
         echo \"[7] Couldn't connect to server, trying again\"\n\
         echo 'error: mail hunter2hunter2 db c2VjcmV0cGFzcw=='\necho 'error: {}base64:{}'\nexit 3\n",
        "x".repeat(250),
        "k".repeat(44)
    );
    std::fs::write(root.join("queue.sh"), script).unwrap();
    let output = cli(root)
        .args(["dev", "--host", "127.0.0.1", "--port", "18089", "--json"])
        .env("APP_KEY", format!("base64:{}", "k".repeat(44)))
        .env("SMTP_PASS", "hunter2hunter2")
        .env("DATABASE_URL", "postgres://me:c2VjcmV0cGFzcw==@db/app")
        .timeout(std::time::Duration::from_secs(30))
        .assert()
        .code(1)
        .get_output()
        .stdout
        .clone();
    let report: serde_json::Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(report["error"]["message"], "queue stopped (exit status: 3)");
    assert_eq!(report["error_lines"][0], "error: mail *** db ***", "{report:#}");
    assert_eq!(report["error_lines"][1], format!("error: {}***", "x".repeat(250)));
    let log = std::fs::read_to_string(root.join("target/lairport/logs/dev-queue.log")).unwrap();
    assert!(log.contains("\nerror: mail *** db ***\n"), "{log}");
}

#[cfg(unix)]
#[test]
fn dev_android_asks_which_device_when_several_are_connected() {
    use std::os::unix::fs::PermissionsExt;

    let app = laravel_app();
    let root = app.path();
    init(root);
    let tools = root.join("sdk/platform-tools");
    std::fs::create_dir_all(&tools).unwrap();
    std::fs::write(
        tools.join("adb"),
        r#"#!/bin/sh
case "$*" in
  devices) printf 'List of devices attached\nZY22J64W7V\tdevice\nemulator-5554\tdevice\nR58N\toffline\n' ;;
  "-s ZY22J64W7V shell getprop ro.product.model") echo 'moto g play - 2024' ;;
  "-s ZY22J64W7V shell dumpsys bluetooth_manager") printf 'Bluetooth Status\n  Name:          Nothing Phone (4a) Pro\nMedia\n    Player name: <>\n  Name: Nothing Phone (4a) Pro\n' ;;
  "-s emulator-5554 emu avd name") printf 'lrm_test\r\nOK\r\n' ;;
  *) exit 1 ;;
esac
"#,
    )
    .unwrap();
    std::fs::set_permissions(tools.join("adb"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let dev = |extra: &[&str]| {
        let mut command = cli(root);
        command
            .args(["dev", "android", "--dry-run"])
            .args(extra)
            .env("ANDROID_HOME", root.join("sdk"))
            .env_remove("BROADCAST_CONNECTION");
        command
    };

    // Without a device, Tauri prompts for one, and dev's piped output turned that into an
    // endless loop that filled the disk. Offline devices do not count.
    dev(&[])
        .assert()
        .code(1)
        .stderr(predicate::str::contains(
            "2 Android devices are connected: 'moto g play - 2024' (ZY22J64W7V), lrm_test (emulator-5554)",
        ))
        .stderr(predicate::str::contains("--device 'moto g play - 2024'"));
    // Part of a name, in any case, picks the one device it matches.
    dev(&["--device", "MOTO"])
        .assert()
        .success()
        .stderr(predicate::str::contains("-s ZY22J64W7V reverse tcp:8080 tcp:8080"));
    // A part both names share lists them instead of guessing.
    dev(&["--device", "t"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("dev::ambiguous_device"))
        .stderr(predicate::str::contains("`t` matches 2 devices"));
    dev(&["--device", "Pixel 9"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("no connected device is called `Pixel 9`"));
    // A serial maps to the name Tauri gives the device: for a phone, what follows the first
    // case-sensitive `name: ` in `dumpsys bluetooth_manager` (on some phones a media player's
    // `<>`, not the model), and for an emulator, its AVD.
    dev(&["--device", "ZY22J64W7V"])
        .assert()
        .success()
        .stderr(predicate::str::contains("tauri android dev '<>' --config"));
    dev(&["--device", "lrm_test"])
        .assert()
        .success()
        .stderr(predicate::str::contains("-s emulator-5554 reverse tcp:8080 tcp:8080"))
        .stderr(predicate::str::contains("tauri android dev lrm_test --config"));
}

/// The `--config` that `lairport dev` with these arguments passes to Tauri, from a dry run.
fn dev_overrides(root: &Path, args: &[&str]) -> serde_json::Value {
    let output = cli(root).arg("dev").args(args).arg("--dry-run").env_remove("BROADCAST_CONNECTION").output().unwrap();
    let text = String::from_utf8(output.stderr).unwrap();
    let config = text.split_once("--config '").unwrap_or_else(|| panic!("no --config in {text}")).1;
    serde_json::from_str(config.split_once("'\n").unwrap().0).unwrap()
}

/// Writes a stand-in for Xcode's `xcrun`, for `LAIRPORT_XCRUN`, which lists these connected iPhones
/// and these simulators, by name, UDID, and state. An iPhone isn't paired when its UDID starts with
/// `UNPAIRED`. It notes each call in `xcrun.log` beside it.
#[cfg(unix)]
fn fake_xcrun(root: &Path, phones: &[(&str, &str)], simulators: &[(&str, &str, &str)]) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let phones: Vec<serde_json::Value> = phones
        .iter()
        .map(|(name, udid)| {
            serde_json::json!({
                "connectionProperties": {
                    "pairingState": if udid.starts_with("UNPAIRED") { "unpaired" } else { "paired" },
                    "tunnelState": "connected",
                },
                "deviceProperties": { "name": name, "osVersionNumber": "26.1" },
                "hardwareProperties": { "platform": "iOS", "udid": udid },
                "visibilityClass": "default",
            })
        })
        .collect();
    let simulators: Vec<serde_json::Value> = simulators
        .iter()
        .map(|(name, udid, state)| serde_json::json!({ "name": name, "udid": udid, "state": state }))
        .collect();
    let dir = root.join("xcode");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("phones.json"), serde_json::json!({ "result": { "devices": phones } }).to_string())
        .unwrap();
    std::fs::write(
        dir.join("simulators.json"),
        serde_json::json!({ "devices": { "com.apple.CoreSimulator.SimRuntime.iOS-26-1": simulators } }).to_string(),
    )
    .unwrap();
    let xcrun = dir.join("xcrun");
    std::fs::write(
        &xcrun,
        r#"#!/bin/sh
here=$(dirname "$0")
echo "$*" >> "$here/xcrun.log"
case "$*" in
  "devicectl list devices --json-output "*) cp "$here/phones.json" "$5" ;;
  "simctl list devices available --json") cat "$here/simulators.json" ;;
  *) exit 1 ;;
esac
"#,
    )
    .unwrap();
    std::fs::set_permissions(&xcrun, std::fs::Permissions::from_mode(0o755)).unwrap();
    xcrun
}

/// `lairport dev ios --dry-run` with these iPhones and simulators, and more arguments.
#[cfg(unix)]
fn dev_ios(
    phones: &[(&str, &str)],
    simulators: &[(&str, &str, &str)],
    extra: &[&str],
) -> (TempDir, assert_cmd::assert::Assert) {
    let app = laravel_app();
    let root = app.path();
    init(root);
    // A set address, so the test needs no network.
    let config = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    let config = if config.contains("\n[dev]\n") {
        config.replace("\n[dev]\n", "\n[dev]\nhost = \"192.168.1.20\"\n")
    } else {
        format!("{config}\n[dev]\nhost = \"192.168.1.20\"\n")
    };
    std::fs::write(root.join("lairport.toml"), config).unwrap();
    let assert = cli(root)
        .args(["dev", "ios", "--dry-run"])
        .args(extra)
        .env("LAIRPORT_XCRUN", fake_xcrun(root, phones, simulators))
        .env_remove("BROADCAST_CONNECTION")
        .assert();
    let calls = std::fs::read_to_string(root.join("xcode/xcrun.log")).unwrap();
    assert!(!calls.contains("boot"), "a dry run boots nothing: {calls}");
    (app, assert)
}

#[cfg(unix)]
const SIMULATORS: [(&str, &str, &str); 3] =
    [("iPhone 17", "SIM-1", "Shutdown"), ("iPhone 17 Pro", "SIM-2", "Shutdown"), ("iPad mini", "SIM-3", "Shutdown")];

#[cfg(unix)]
#[test]
fn dev_ios_starts_a_simulator_when_no_iphone_is_connected() {
    let (_app, one) = dev_ios(&[], &[("iPhone 17", "SIM-1", "Shutdown")], &[]);
    one.success()
        .stderr(predicate::str::contains("  start the iPhone 17 simulator\n"))
        .stderr(predicate::str::contains("tauri ios dev 'iPhone 17' --config"))
        .stderr(predicate::str::contains("App URL: http://127.0.0.1:8080"));
    // Without a terminal, the newest iPhone. Tauri would ask, and dev cannot answer it.
    for extra in [&[][..], &["--device", "simulator"]] {
        let (_app, several) = dev_ios(&[], &SIMULATORS, extra);
        several.success().stderr(predicate::str::contains("tauri ios dev 'iPhone 17 Pro' --config"));
    }
    let booted = [SIMULATORS[1], ("iPhone 17", "SIM-1", "Booted")];
    let (_app, running) = dev_ios(&[], &booted, &[]);
    running
        .success()
        .stderr(predicate::str::contains("tauri ios dev 'iPhone 17' --config"))
        .stderr(predicate::str::contains("start the").not());
    let (_app, none) = dev_ios(&[], &[], &[]);
    none.code(1).stderr(predicate::str::contains("dev::no_simulator"));
}

#[cfg(unix)]
#[test]
fn dev_ios_uses_the_connected_iphone_or_asks_which() {
    let jane = ("Jane\u{2019}s iPhone", "00008110-AA");
    let (_app, one) = dev_ios(&[jane], &SIMULATORS, &[]);
    one.success()
        .stderr(predicate::str::contains("tauri ios dev 'Jane\u{2019}s iPhone' --config"))
        .stderr(predicate::str::contains("App URL: http://192.168.1.20:8080"));
    let (_app, simulator) = dev_ios(&[jane], &SIMULATORS, &["--device", "simulator"]);
    simulator
        .success()
        .stderr(predicate::str::contains("tauri ios dev 'iPhone 17 Pro' --config"))
        .stderr(predicate::str::contains("App URL: http://127.0.0.1:8080"));
    let (_app, two) = dev_ios(&[("Sam's iPhone", "00008110-BB"), jane], &SIMULATORS, &[]);
    two.code(1)
        .stderr(predicate::str::contains("dev::several_devices"))
        .stderr(predicate::str::contains(
            "2 iPhones are connected: \"Sam's iPhone\" (00008110-BB), 'Jane\u{2019}s iPhone' (00008110-AA)",
        ))
        .stderr(predicate::str::contains("--device \"Sam's iPhone\""));
}

#[test]
fn dev_ios_lets_an_iphone_load_the_app_over_the_network() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let network = dev_overrides(root, &["ios", "--host", "192.168.1.20"]);
    let path = Path::new(network["bundle"]["iOS"]["infoPlist"].as_str().unwrap());
    assert!(path.is_absolute() && path.ends_with("target/mobile-build/dev-ios.plist"), "{path:?}");
    assert!(!path.exists(), "a dry run writes nothing");

    // This computer's own addresses and https need no exception, and only iOS has the setting.
    for private in [
        &["ios", "--host", "127.0.0.1"][..],
        &["ios", "--tunnel"],
        &["ios", "--url", "https://dev.acme.com"],
        &["android", "--host", "192.168.1.20"],
    ] {
        assert!(dev_overrides(root, private).get("bundle").is_none(), "{private:?}");
    }
}

#[cfg(unix)]
#[test]
fn dev_ios_over_the_network_needs_a_tauri_that_reads_the_plist() {
    use std::os::unix::fs::PermissionsExt;

    let app = laravel_app();
    let root = app.path();
    init(root);
    let bin = root.join("node_modules/.bin");
    std::fs::create_dir_all(&bin).unwrap();
    let install = |version: &str| {
        let tauri = bin.join("tauri");
        std::fs::write(&tauri, format!("#!/bin/sh\necho 'tauri-cli {version}'\n")).unwrap();
        std::fs::set_permissions(&tauri, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    let lock = |version: &str| {
        let text = format!("version = 4\n\n[[package]]\nname = \"tauri-utils\"\nversion = \"{version}\"\n");
        std::fs::write(root.join("Cargo.lock"), text).unwrap();
    };
    let dev = |host: &str| {
        cli(root).args(["dev", "ios", "--dry-run", "--host", host]).env_remove("BROADCAST_CONNECTION").assert()
    };

    install("2.8.4");
    dev("192.168.1.20")
        .code(1)
        .stderr(predicate::str::contains("dev::old_tauri"))
        .stderr(predicate::str::contains("needs Tauri CLI 2.9 or later; this app has 2.8.4"))
        .stderr(predicate::str::contains("npm install --save-dev @tauri-apps/cli@^2"));
    dev("127.0.0.1").success();

    install("2.9.0");
    lock("2.7.0");
    dev("192.168.1.20")
        .code(1)
        .stderr(predicate::str::contains("dev::old_tauri"))
        .stderr(predicate::str::contains("needs tauri-utils 2.8 or later; this app has 2.7.0"))
        .stderr(predicate::str::contains("cargo update -p tauri-utils"));
    lock("2.8.0");
    dev("192.168.1.20").success();
}

#[test]
fn dev_opens_the_window_and_uses_the_capabilities_of_a_build() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let read = |file: &str| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(root.join("apps/native").join(file)).unwrap()).unwrap()
    };
    let os = std::env::consts::OS;
    let check = |platform: &str, names: &[&str]| {
        let config = dev_overrides(root, &[platform, "--host", "127.0.0.1"]);
        let capabilities = config["app"]["security"]["capabilities"].as_array().unwrap();
        let (files, own): (Vec<_>, Vec<_>) = capabilities.iter().cloned().partition(serde_json::Value::is_string);
        assert_eq!(serde_json::json!(files), read("tauri.conf.json")["app"]["security"]["capabilities"]);
        for name in names {
            assert!(files.iter().any(|file| file == name), "{name}: {files:?}");
        }
        assert_eq!(own.len(), 1, "one capability for the one system dev builds: {own:?}");
        assert_eq!(own[0]["platforms"].as_array().unwrap().len(), 1);
        assert_eq!(own[0]["remote"]["urls"], serde_json::json!(["http://127.0.0.1:8080/*"]));

        // `--config` replaces the list of windows, so it must hold all of the build's window.
        let file = match platform {
            "ios" => "tauri.ios.conf.json".to_owned(),
            "desktop" => format!("tauri.{os}.conf.json"),
            _ => "tauri.conf.json".to_owned(),
        };
        let mut window = read(&file)["app"]["windows"][0].clone();
        window["url"] = "http://127.0.0.1:8080/".into();
        assert_eq!(config["app"]["windows"][0], window, "{platform}");
        own[0].clone()
    };

    check("ios", &["mobile", "desktop"]);
    let ios = dev_overrides(root, &["ios", "--host", "127.0.0.1"]);
    assert!(ios["app"]["windows"][0]["userAgent"].as_str().unwrap().contains("(ios;"), "{ios}");
    check("android", &["mobile", "desktop"]);
    let desktop = dev_overrides(root, &["desktop"]);
    assert_eq!(desktop["app"]["windows"][0]["create"], false);
    check("desktop", &["mobile", "desktop"]);

    // Touch ID is only on macOS, which has a file of its own, and the connect page has one too.
    let toml = root.join("lairport.toml");
    let config = std::fs::read_to_string(&toml).unwrap();
    let config = config.replace(
        "[plugins]\n",
        "[permissions]\nbiometrics = \"Open the app with Touch ID.\"\n\n[plugins]\nbiometric = true\n",
    );
    let config = config.replace("[server]\n", "[server]\npreview = true\n");
    std::fs::write(&toml, config).unwrap();
    cli(root).arg("sync").assert().success();
    let own = check("desktop", &["mobile", "desktop", "macos", "connect"]).to_string();
    assert_eq!(own.contains("biometric"), os == "macos", "{own}");
}

#[cfg(unix)]
#[test]
fn dev_ios_finds_a_device_by_part_of_its_name_in_any_case() {
    let phones = [("Jane\u{2019}s iPhone", "00008110-AA")];
    // The straight apostrophe people type for the curly one iOS writes.
    for wanted in ["JANE'S IPHONE", "jane", "00008110-AA"] {
        let (_app, phone) = dev_ios(&phones, &SIMULATORS, &["--device", wanted]);
        phone
            .success()
            .stderr(predicate::str::contains("tauri ios dev 'Jane\u{2019}s iPhone' --config"))
            .stderr(predicate::str::contains("App URL: http://192.168.1.20:8080"));
    }
    let (_app, simulator) = dev_ios(&phones, &SIMULATORS, &["--device", "iphone 17"]);
    simulator
        .success()
        .stderr(predicate::str::contains("tauri ios dev 'iPhone 17' --config"))
        .stderr(predicate::str::contains("App URL: http://127.0.0.1:8080"));
    let (_app, several) = dev_ios(&phones, &SIMULATORS, &["--device", "iphone"]);
    several
        .code(1)
        .stderr(predicate::str::contains("dev::ambiguous_device"))
        .stderr(predicate::str::contains("`iphone` matches 3 devices"));
    let (_app, unknown) = dev_ios(&phones, &SIMULATORS, &["--device", "Pixel 9"]);
    unknown
        .code(1)
        .stderr(predicate::str::contains("dev::unknown_device"))
        .stderr(predicate::str::contains("no iPhone or simulator is called `Pixel 9`"))
        .stderr(predicate::str::contains("'iPad mini' (SIM-3)"));
}

#[cfg(unix)]
#[test]
fn dev_ios_stops_when_tauri_would_take_an_iphone_for_the_simulator() {
    let (_app, taken) = dev_ios(&[("Jane's iPhone 17", "00008110-AA")], &SIMULATORS, &["--device", "iPhone 17"]);
    taken.code(1).stderr(predicate::str::contains("dev::devices_share_a_name"));
}

#[cfg(unix)]
#[test]
fn dev_ios_uses_the_simulator_tauri_takes_when_two_share_a_name() {
    // One model on two iOS versions. Tauri takes the lower UDID, and dev starts and watches the same one.
    let twins = [("iPhone 17 Pro", "SIM-1", "Shutdown"), ("iPhone 17 Pro", "SIM-2", "Booted")];
    let warning =
        "Tauri gets only a name, and opens iPhone 17 Pro (iOS 26.1, SIM-1) rather than iPhone 17 Pro (iOS 26.1, SIM-2)";
    let (_app, plain) = dev_ios(&[], &twins, &[]);
    plain
        .success()
        .stderr(predicate::str::contains(warning))
        .stderr(predicate::str::contains("  start the iPhone 17 Pro simulator\n"))
        .stderr(predicate::str::contains("tauri ios dev 'iPhone 17 Pro' --config"));
    let (_app, first) = dev_ios(&[], &twins, &["--device", "SIM-1"]);
    first.success().stderr(predicate::str::contains("Tauri gets only a name").not());
    let (_app, second) = dev_ios(&[], &twins, &["--device", "SIM-2"]);
    second
        .code(1)
        .stderr(predicate::str::contains("dev::devices_share_a_name"))
        .stderr(predicate::str::contains("xcrun simctl rename SIM-2 \"iPhone 17 Pro iOS 26.1\""));
}

#[cfg(unix)]
#[test]
fn dev_ios_says_when_an_iphone_is_not_paired() {
    let new = ("New iPhone", "UNPAIRED-1");
    let (_app, named) = dev_ios(&[new], &SIMULATORS, &["--device", "New iPhone"]);
    named
        .code(1)
        .stderr(predicate::str::contains("dev::iphone_not_paired"))
        .stderr(predicate::str::contains("tap Trust"));
    // Tauri would pair and take this one for the simulator.
    let jane = ("Jane's iPhone 17", "UNPAIRED-2");
    let (_app, taken) = dev_ios(&[jane], &SIMULATORS, &["--device", "iPhone 17"]);
    taken.code(1).stderr(predicate::str::contains("dev::devices_share_a_name"));
    let (_app, unknown) = dev_ios(&[new], &SIMULATORS, &["--device", "Pixel 9"]);
    unknown
        .code(1)
        .stderr(predicate::str::contains("dev::unknown_device"))
        .stderr(predicate::str::contains("New iPhone").not());
    let (_app, plain) = dev_ios(&[new], &SIMULATORS, &[]);
    plain.success().stderr(predicate::str::contains("tauri ios dev 'iPhone 17 Pro' --config"));
}

#[cfg(unix)]
#[test]
fn dev_ios_suggests_only_a_device_that_works() {
    // Every new iPhone is called iPhone, and Tauri can't tell two of them apart by ID either.
    let twins = [("iPhone", "00008110-AA"), ("iPhone", "00008110-BB")];
    for (extra, code) in [(&[][..], "dev::several_devices"), (&["--device", "iPhone"], "dev::ambiguous_device")] {
        let (_app, same) = dev_ios(&twins, &[], extra);
        same.code(1)
            .stderr(predicate::str::contains(code))
            .stderr(predicate::str::contains("disconnect the others"))
            .stderr(predicate::str::contains("--device").not());
    }
    let (_app, one) = dev_ios(&[("iPhone", "00008110-AA"), ("Jane's iPhone", "00008110-BB")], &[], &[]);
    one.code(1).stderr(predicate::str::contains("such as `--device \"Jane's iPhone\"`"));
}

#[cfg(unix)]
#[test]
fn a_connected_iphone_is_listed_and_refused_where_only_a_simulator_works() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let xcrun = fake_xcrun(root, &[("Jane\u{2019}s iPhone", "00008110-AA")], &SIMULATORS);
    // An adb of its own, so a phone on the machine that runs the tests is left alone.
    fake_program(&root.join("sdk/platform-tools/adb"), "echo 'List of devices attached'\n");
    let run = |args: &[&str]| {
        cli(root).args(args).env("LAIRPORT_XCRUN", &xcrun).env("ANDROID_HOME", root.join("sdk")).assert()
    };

    let output = run(&["devices", "--json"]).success().get_output().stdout.clone();
    let listed: serde_json::Value = serde_json::from_slice(&output).unwrap();
    let phone = listed["devices"].as_array().unwrap().iter().find(|device| device["id"] == "00008110-AA").unwrap();
    assert_eq!(
        *phone,
        serde_json::json!({
            "platform": "ios", "id": "00008110-AA", "name": "Jane\u{2019}s iPhone", "kind": "phone",
            "state": "connected", "os": "iOS 26.1",
        })
    );

    for (args, code) in [
        (["screenshot", "ios", "--device", "jane's iphone"], "screenshot::needs_simulator"),
        (["verify", "ios", "--device", "00008110-AA"], "verify::needs_simulator"),
    ] {
        run(&args).code(1).stderr(predicate::str::contains(code));
    }
    // With no --device, the iPhone is no choice for a screenshot, and it says so.
    for args in [&["screenshot"][..], &["screenshot", "ios"]] {
        run(args)
            .code(1)
            .stderr(predicate::str::contains("screenshot::needs_simulator"))
            .stderr(predicate::str::contains("Jane\u{2019}s iPhone is not a simulator"))
            .stderr(predicate::str::contains("lairport dev ios --device simulator"));
    }
    run(&["screenshot", "android"]).code(1).stderr(predicate::str::contains("screenshot::no_device"));
}

#[test]
fn deep_links_bring_serde_json_for_tauris_generated_context() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    // An app made before the template listed serde_json, as with 0.1.1.
    let manifest = root.join("apps/native/Cargo.toml");
    let old = std::fs::read_to_string(&manifest).unwrap().replace(
        "# tauri::generate_context! calls serde_json when tauri.conf.json has plugin settings, such as\n# the deep links sync writes.\nserde_json = \"1\"\n",
        "",
    );
    // And before build.rs linked the iOS plugin with tauri-utils, as with 0.1.2.
    let old = old.replace(
        "# Builds and links ios/LairportPlugin.swift on iOS.\ntauri-utils = { version = \"2\", features = [\"build-2\"] }\n",
        "",
    );
    std::fs::write(&manifest, &old).unwrap();
    assert!(!old.contains("serde_json") && !old.contains("tauri-utils"));

    // Deep links put plugin settings in tauri.conf.json, which generate_context! reads with serde_json.
    let mobile = root.join("lairport.toml");
    let config = std::fs::read_to_string(&mobile).unwrap();
    std::fs::write(&mobile, format!("{config}\n[deep_links]\nschemes = [\"acme\"]\n")).unwrap();
    cli(root).args(["sync"]).assert().success();
    let synced = std::fs::read_to_string(&manifest).unwrap();
    let dependencies = synced.split("\n[dependencies]\n").nth(1).unwrap().split("\n[").next().unwrap();
    assert!(dependencies.contains("serde_json = \"1\"\n"), "{synced}");
    assert!(synced.contains("tauri-utils = { version = \"2\", features = [\"build-2\"] }"), "{synced}");
    // On the desktop, a link that starts the app again reaches the window already open.
    assert!(
        synced.contains("tauri-plugin-single-instance = { version = \"2\", features = [\"deep-link\"] }"),
        "{synced}"
    );
    cli(root).args(["sync", "--check"]).assert().success();
}

#[test]
fn plugins_that_also_run_on_the_desktop_move_out_of_the_phone_table() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    // An app made before the desktop app had every plugin in the phone table, with a version of its own.
    let manifest = root.join("apps/native/Cargo.toml");
    let old = std::fs::read_to_string(&manifest)
        .unwrap()
        .replace(&plugin_line("opener"), "")
        .replace(&plugin_line("haptics"), &format!("{}tauri-plugin-opener = \"=2.99.0\"\n", plugin_line("haptics")));
    std::fs::write(&manifest, &old).unwrap();

    cli(root).args(["sync"]).assert().success();
    let synced = std::fs::read_to_string(&manifest).unwrap();
    let section = |header: &str| synced.split(header).nth(1).unwrap().split("\n[").next().unwrap().to_owned();
    let everywhere = section("\n[dependencies]\n");
    let phones = section("[target.'cfg(any(target_os = \"android\", target_os = \"ios\"))'.dependencies]");
    let desktop = section("[target.'cfg(not(any(target_os = \"android\", target_os = \"ios\")))'.dependencies]");
    assert!(everywhere.contains("tauri-plugin-opener = \"=2.99.0\""), "keeps a newer version: {synced}");
    assert!(phones.contains("tauri-plugin-haptics = ") && !phones.contains("opener"), "{synced}");
    assert!(desktop.contains("tauri-plugin-single-instance = \"2\""), "{synced}");
    cli(root).args(["sync", "--check"]).assert().success();
}

#[test]
fn a_macos_release_stops_before_the_build_without_a_developer_id() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let build = |args: &[&str]| {
        let mut command = cli(root);
        command.args(["build", "desktop", "--dry-run"]).args(args);
        for name in ["APPLE_SIGNING_IDENTITY", "APPLE_CERTIFICATE", "APPLE_ID", "APPLE_API_KEY", "APPLE_API_ISSUER"] {
            command.env_remove(name);
        }
        command
    };
    build(&[]).assert().success();
    let release = build(&["--release"]).assert();
    if !cfg!(target_os = "macos") {
        release.success();
        return;
    }
    release.failure().stderr(predicate::str::contains("build::ad_hoc_signature"));
    build(&["--release"])
        .env("APPLE_SIGNING_IDENTITY", "Developer ID Application: Acme (ABCDE12345)")
        .assert()
        .failure()
        .stderr(predicate::str::contains("build::not_notarized"));
}

#[test]
fn the_desktop_app_runs_and_builds_with_the_same_commands() {
    let app = laravel_app();
    let root = app.path();
    init(root);

    // The desktop app runs on this computer, so dev serves on the loopback address, which is a
    // secure context for the camera and microphone, rather than on the LAN.
    cli(root)
        .args(["dev", "desktop", "--dry-run"])
        .assert()
        .success()
        .stderr(predicate::str::contains("APP_URL=http://127.0.0.1:8080 npm run dev:server"))
        .stderr(predicate::str::contains(tauri_in_build_dir("dev --config")))
        .stderr(predicate::str::contains(r#""url":"http://127.0.0.1:8080/","width":1200"#))
        .stderr(predicate::str::contains("init").not());
    cli(root)
        .args(["dev", "desktop", "--device", "Pixel 9", "--dry-run"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("--device picks a phone"));

    cli(root)
        .args(["build", "desktop", "--dry-run"])
        .assert()
        .success()
        .stderr(predicate::str::contains(tauri("icon")))
        .stderr(predicate::str::contains("--output icons --png 256 --png 512"))
        .stderr(predicate::str::contains(tauri_in_build_dir("build")))
        .stderr(predicate::str::contains("desktop build").not())
        .stderr(predicate::str::contains("init --ci").not());
    cli(root)
        .args(["build", "desktop", "--apk", "--dry-run"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("are for phones"));
    cli(root)
        .args(["submit", "desktop", "--dry-run"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("desktop apps are not uploaded to a store"));
}

#[cfg(unix)]
#[test]
fn doctor_finds_rustup_when_cargo_bin_is_not_on_path() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    // rustup installed Rust, but this shell never sourced ~/.cargo/env.
    std::fs::create_dir_all(root.join(".cargo/bin")).unwrap();
    std::fs::write(root.join(".cargo/bin/rustc"), "").unwrap();
    home(cli(root).args(["doctor", "--platform", "android"]), root)
        .env("PATH", "/nonexistent")
        .env_remove("CARGO_HOME")
        .assert()
        .code(1)
        .stderr(predicate::str::contains(format!("installed in {}/.cargo/bin, which is not on PATH", root.display())))
        .stderr(predicate::str::contains(r#"run `. "$HOME/.cargo/env"`"#))
        .stderr(predicate::str::contains("rustup.rs").not());
}

// Its stand-in rustc and rustup are shell scripts.
#[cfg(unix)]
#[test]
fn doctor_catches_a_system_rustc_ahead_of_rustup() {
    use std::os::unix::fs::PermissionsExt;

    let app = laravel_app();
    let root = app.path();
    init(root);
    // A distribution's rustc first on PATH, with rustup installed behind it, as on Arch.
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let script = |name: &str, body: &str| {
        std::fs::write(bin.join(name), format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    script(
        "rustc",
        r#"case "$*" in "--print sysroot") echo /usr ;; *) echo 'rustc 1.99.0 (Arch Linux rust 1:1.99.0-1)' ;; esac"#,
    );
    script(
        "rustup",
        r#"case "$*" in "--version") echo 'rustup 1.29.0' ;; *) printf 'aarch64-linux-android\n' ;; esac"#,
    );
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());

    home(cli(root).args(["doctor", "--platform", "android"]), root)
        .env("PATH", &path)
        .env_remove("RUSTUP_HOME")
        .env_remove("CARGO_HOME")
        .assert()
        .code(1)
        .stderr(predicate::str::contains("rustc  /usr is not a rustup toolchain, so it has no phone targets"))
        .stderr(predicate::str::contains(format!(
            "put {}/.cargo/bin before other directories on PATH",
            root.display()
        )));

    script(
        "rustc",
        &format!(
            r#"case "$*" in "--print sysroot") echo {}/.rustup/toolchains/stable-x86_64-unknown-linux-gnu ;; *) echo 'rustc 1.99.0' ;; esac"#,
            root.display()
        ),
    );
    home(cli(root).args(["doctor", "--platform", "android"]), root)
        .env("PATH", &path)
        .env_remove("RUSTUP_HOME")
        .assert()
        .stderr(predicate::str::contains("is not a rustup toolchain").not());
}

#[cfg(unix)]
#[test]
fn credentials_android_setup_makes_the_service_account_and_waits_for_the_play_invite() {
    use std::os::unix::fs::PermissionsExt;

    let app = laravel_app();
    let root = app.path();
    init(root);
    let home = root.join("home");
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let key = std::process::Command::new("openssl")
        .args(["genpkey", "-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:2048"])
        .output()
        .expect("openssl generates the test key");
    let account = serde_json::json!({
        "client_email": "lairport-submit@acme-play.iam.gserviceaccount.com",
        "private_key": String::from_utf8(key.stdout).unwrap(),
        "token_uri": "https://oauth2.googleapis.com/token",
    });
    std::fs::write(root.join("downloaded-key.json"), account.to_string()).unwrap();
    // A stand-in for gcloud: it logs each command, and `keys create` writes the key Google returns.
    let log = root.join("gcloud.log");
    std::fs::write(
        bin.join("gcloud"),
        format!(
            r#"#!/bin/sh
echo "$*" >> {log}
case "$*" in
  "config get-value account") echo dev@acme.com ;;
  *"keys create"*) cp {key} "$5" ;;
esac
"#,
            log = log.display(),
            key = root.join("downloaded-key.json").display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(bin.join("gcloud"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let mut server = mockito::Server::new();
    let google = server.url();
    let run = || {
        let mut command = cli(root);
        crate::home(command.args(["credentials", "android", "setup", "--project", "acme-play"]), &home)
            .env("PATH", &path)
            .env("LAIRPORT_GOOGLE_API", &google);
        command
    };
    let token = server.mock("POST", "/token").with_body(r#"{"access_token":"ya29.token"}"#).expect(3).create();
    let edits = "/androidpublisher/v3/applications/com.acme.app/edits";

    // Until the developer invites the account, Play answers 403 and setup says how to invite it.
    let refused = server
        .mock("POST", edits)
        .with_status(403)
        .with_body(r#"{"error":{"message":"The caller does not have permission"}}"#)
        .create();
    run()
        .assert()
        .code(1)
        .stderr(predicate::str::contains("Saved the key of lairport-submit@acme-play.iam.gserviceaccount.com"))
        .stderr(predicate::str::contains("Invite new users"))
        .stderr(predicate::str::contains("run `lairport credentials android setup` again"));
    let commands = std::fs::read_to_string(&log).unwrap();
    assert!(!commands.contains("projects create"), "--project reuses the project: {commands}");
    assert!(commands.contains("services enable androidpublisher.googleapis.com --project acme-play"));
    assert!(commands.contains("keys create"));
    let saved = home.join(".lairport/google-play.json");
    assert_eq!(std::fs::metadata(&saved).unwrap().permissions().mode() & 0o777, 0o600);
    refused.remove();

    // Play answers 404 for an app it doesn't have; the fix is creating it, not an invite.
    let missing = server
        .mock("POST", edits)
        .with_status(404)
        .with_body(r#"{"error":{"message":"Package not found: com.acme.app."}}"#)
        .create();
    run()
        .assert()
        .code(1)
        .stderr(predicate::str::contains("Google Play has no app with the package name com.acme.app yet"))
        .stderr(predicate::str::contains("credentials::play_app_missing"));
    missing.remove();

    // Once invited, a second run keeps the key, makes nothing new in Google Cloud, and passes.
    let allowed = server.mock("POST", edits).with_body(r#"{"id":"edit-1"}"#).create();
    let discarded = server.mock("DELETE", format!("{edits}/edit-1").as_str()).with_body("").create();
    run()
        .assert()
        .success()
        .stderr(predicate::str::contains("lairport-submit@acme-play.iam.gserviceaccount.com can release com.acme.app"));
    assert_eq!(std::fs::read_to_string(&log).unwrap(), commands);
    for mock in [token, allowed, discarded] {
        mock.assert();
    }
}

#[test]
fn credentials_android_setup_separate_keeps_an_apps_own_key_beside_the_shared_one() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let home = root.join("home");
    let shared = home.join(".lairport/google-play.json");
    let own = home.join(".lairport/google-play/com.acme.app.json");
    std::fs::create_dir_all(own.parent().unwrap()).unwrap();
    std::fs::write(&shared, "{}").unwrap();
    let setup = |args: &[&str]| {
        let mut command = cli(root);
        crate::home(command.args(["credentials", "android", "setup", "--dry-run"]).args(args), &home);
        command
    };

    // An app on another Play developer account gets its own key; the shared one stays as it is.
    setup(&["--separate", "--project", "other-play"])
        .assert()
        .success()
        .stderr(predicate::str::contains(format!("keys create {}", own.display())));
    assert_eq!(std::fs::read_to_string(&shared).unwrap(), "{}");

    // Once the app has its own key, every later run uses it without the flag.
    std::fs::write(&own, "{}").unwrap();
    setup(&[])
        .assert()
        .success()
        .stderr(predicate::str::contains(format!("check the service account in {} can reach", own.display())));
}

#[cfg(unix)]
#[test]
fn credentials_android_create_makes_the_key_release_builds_use() {
    use std::os::unix::fs::PermissionsExt;

    let app = laravel_app();
    let root = app.path();
    init(root);
    let home = root.join("home");
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    // A stand-in for the JDK's keytool: it writes the keystore, and fails if the password is not
    // in its environment or shows up in its arguments, where `ps` would show it.
    std::fs::write(
        bin.join("keytool"),
        r#"#!/bin/sh
[ -n "$LAIRPORT_KEYSTORE_PASSWORD" ] || exit 3
case "$*" in *"$LAIRPORT_KEYSTORE_PASSWORD"*) exit 4 ;; esac
while [ $# -gt 0 ]; do [ "$1" = -keystore ] && echo key > "$2"; shift; done
"#,
    )
    .unwrap();
    std::fs::set_permissions(bin.join("keytool"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let run = |args: &[&str]| {
        let mut command = cli(root);
        crate::home(command.args(args), &home).env("PATH", &path).env_remove("JAVA_HOME");
        command
    };

    run(&["build", "android", "--release", "--dry-run"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("run `lairport credentials android create`"));

    run(&["credentials", "android", "create"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Created the upload key for com.acme.app"));
    let keys = home.join(".lairport/keystores");
    let properties = std::fs::read_to_string(keys.join("com.acme.app.properties")).unwrap();
    assert!(properties.contains(&format!("storeFile={}", keys.join("com.acme.app.jks").display())));
    assert!(properties.contains("keyAlias=upload\n"));
    let password = properties.lines().find_map(|line| line.strip_prefix("storePassword=")).unwrap();
    assert_eq!(password.len(), 32);
    let mode = |file: &str| std::fs::metadata(keys.join(file)).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode("com.acme.app.properties"), mode("com.acme.app.jks")), (0o600, 0o600));

    // Release builds find it; a second key is refused, since Play pins the first one.
    run(&["build", "android", "--release", "--dry-run"]).assert().success();
    run(&["credentials", "android", "create"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("com.acme.app already has an upload key"));
    assert_eq!(std::fs::read_to_string(keys.join("com.acme.app.properties")).unwrap(), properties);

    // An app that opens other servers, such as Lairport Preview, still goes to the stores with its own.
    let path = root.join("lairport.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, config.replace("start_path = \"/\"", "start_path = \"/\"\npreview = true")).unwrap();
    run(&["build", "android", "--release", "--dry-run"]).assert().success();
    let local = config.replace("https://acme.com", "http://localhost:8000");
    std::fs::write(&path, local.replace("start_path = \"/\"", "start_path = \"/\"\npreview = true")).unwrap();
    run(&["build", "android", "--release", "--dry-run"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("build::local_server_url"));
}

#[cfg(unix)]
#[test]
fn credentials_android_create_never_leaves_half_a_key() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let home = root.join("home");
    let keys = home.join(".lairport/keystores");
    let (keystore, properties) = (keys.join("com.acme.app.jks"), keys.join("com.acme.app.properties"));
    let bin = root.join("bin");
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let create = || {
        let mut command = cli(root);
        crate::home(command.args(["credentials", "android", "create"]), &home)
            .env("PATH", &path)
            .env_remove("JAVA_HOME");
        command
    };
    let files = || std::fs::read_dir(&keys).unwrap().count();
    // The password file is there before keytool starts, and the key is not under its own name yet.
    let write = format!(
        "[ -s '{}' ] || exit 3\nwhile [ $# -gt 0 ]; do [ \"$1\" = -keystore ] && file=$2; shift; done\n\
         case \"$file\" in *.jks) exit 4 ;; esac\necho key > \"$file\"\n",
        properties.display()
    );

    fake_program(&bin.join("keytool"), &format!("{write}echo 'keytool error' >&2\nexit 1\n"));
    create().assert().code(1).stderr(
        predicate::str::contains("credentials::keytool_failed").and(predicate::str::contains("(exit status: 1)")),
    );
    assert_eq!(files(), 0, "a failing keytool left a file");

    let pid = root.join("keytool.pid");
    fake_program(&bin.join("keytool"), &format!("{write}echo $$ > '{}'\nexec sleep 300\n", pid.display()));
    let mut child = in_background(&create()).spawn().unwrap();
    let keytool = process_id(&pid);
    assert_eq!(files(), 2);
    assert_eq!(interrupt(&mut child, libc::SIGINT), Some(130));
    // SAFETY: the fake keytool this test started, which only a terminal's Ctrl+C reaches.
    unsafe { libc::kill(keytool, libc::SIGKILL) };
    assert_eq!(files(), 0, "an interrupt left a file");

    // Half a key from an older version, or a lost password file, is never replaced or removed.
    for (found, missing) in [(&keystore, &properties), (&properties, &keystore)] {
        std::fs::write(found, "half").unwrap();
        let name = |path: &Path| path.file_name().unwrap().to_str().unwrap().to_owned();
        create().assert().code(1).stderr(
            predicate::str::contains("credentials::incomplete")
                .and(predicate::str::contains(name(found)))
                .and(predicate::str::contains(name(missing))),
        );
        assert_eq!(std::fs::read_to_string(found).unwrap(), "half");
        assert_eq!(files(), 1);
        std::fs::remove_file(found).unwrap();
    }

    // The key can be anywhere storeFile says, and is only half there when that file is missing.
    let elsewhere = root.join("secure/upload.jks");
    std::fs::write(&properties, format!("storeFile={}\n", elsewhere.display())).unwrap();
    let says = |code: &str| {
        let text = predicate::str::contains(code.to_owned());
        create().assert().code(1).stderr(text.and(predicate::str::contains("secure/upload.jks")));
    };
    says("credentials::incomplete");
    std::fs::create_dir_all(elsewhere.parent().unwrap()).unwrap();
    std::fs::write(&elsewhere, "key").unwrap();
    says("credentials::exists");
    std::fs::write(&properties, "storeFile=../../../../../secure/upload.jks\n").unwrap();
    std::fs::create_dir_all(root.join("apps/native/gen/android/app")).unwrap();
    says("credentials::exists");
    std::fs::remove_file(&properties).unwrap();

    // One a killed run left behind doesn't stop the next.
    std::fs::write(keys.join("com.acme.app.jks.tmp"), "old").unwrap();
    fake_program(&bin.join("keytool"), &write);
    create().assert().success();
    assert_eq!(std::fs::read_to_string(&keystore).unwrap(), "key\n");
    assert_eq!(files(), 2);
}

#[test]
fn verify_never_deletes_a_folder_it_did_not_write() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let notes = root.join("docs/browser/keep.md");
    std::fs::create_dir_all(notes.parent().unwrap()).unwrap();
    std::fs::write(&notes, "keep").unwrap();
    cli(root)
        .args(["verify", "browser", "--output", "docs"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("verify::output_not_empty"))
        .stderr(predicate::str::contains("docs/browser"));
    assert_eq!(std::fs::read_to_string(&notes).unwrap(), "keep");
}

#[test]
fn verify_names_the_skill_it_updates() {
    const SKILL: &str = ".claude/skills/building-native-apps/SKILL.md";
    let app = laravel_app();
    let root = app.path();
    init(root);
    std::fs::write(root.join(SKILL), "my rules").unwrap();
    // This folder stops `verify` after it updates the native files.
    std::fs::create_dir_all(root.join("docs/browser")).unwrap();
    std::fs::write(root.join("docs/browser/keep.md"), "keep").unwrap();
    cli(root)
        .args(["verify", "browser", "--output", "docs"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains(format!("Updated 1 file: {SKILL}.")));
    assert_ne!(std::fs::read_to_string(root.join(SKILL)).unwrap(), "my rules");
}

#[test]
fn verify_picks_the_tab_the_app_picks() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    // Prints the cases of the config crate's own test that verify gets wrong, and the bad patterns.
    let script = r#"
        import { readFileSync } from 'node:fs';
        const { parameters, readRules, ruleFor, tabOf } = await import('./verify/navigation.mjs');
        const cases = JSON.parse(readFileSync('../config/tests/tabs.json', 'utf8'));
        const wrong = cases.flatMap(({ tabs, pages }) =>
            Object.entries(pages).filter(([page, tab]) => tabOf(tabs, page) !== tab).map(([page]) => page));
        const unreadable = [];
        const rules = readRules([
            { patterns: ['(?i)^/a', '^/settings'], properties: { header: false } },
            { patterns: ['^/settings$'], properties: { presentation: 'modal' } },
        ], (pattern) => unreadable.push(pattern));
        const values = parameters('/{household}/lists', '/sunny-house/lists/7');
        console.log(JSON.stringify([cases.length, wrong, unreadable, ruleFor(rules, '/settings'), ruleFor(rules, '/a'), values]));
    "#;
    let output = std::process::Command::new("node")
        .args(["--input-type=module", "--eval", script])
        .current_dir(folder)
        .output()
        .expect("node runs");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let found: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_ne!(found[0], 0);
    let rest = serde_json::json!([
        [], ["(?i)^/a"], { "header": false, "presentation": "modal" }, {}, { "household": "sunny-house" }
    ]);
    assert_eq!(found.as_array().unwrap()[1..], rest.as_array().unwrap()[..]);
}

/// `lairport verify browser` with a login, where `node` and the other programs come from `bin`.
#[cfg(unix)]
fn verify_with_login(root: &Path, bin: &Path) -> Command {
    fake_program(&bin.join("chrome"), "exec sleep 300\n");
    let mut command = cli(root);
    command
        .args(["verify", "browser", "--login", "taylor@example.com"])
        .env("LAIRPORT_VERIFY_PASSWORD", "correct-horse")
        .env("CHROME_PATH", bin.join("chrome"))
        .env("PATH", format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()));
    command
}

#[cfg(unix)]
#[test]
fn verify_keeps_the_password_off_the_disk() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let (bin, pid, seen) = (root.join("bin"), root.join("node.pid"), root.join("seen"));
    fake_program(
        &bin.join("node"),
        &format!(
            "[ \"$1\" = --version ] && {{ echo v22.0.0; exit; }}\ncp \"$2\" '{seen}.json'\n\
             echo \"$LAIRPORT_VERIFY_PASSWORD\" > '{seen}.env'\necho $$ > '{pid}'\nexec sleep 300\n",
            seen = seen.display(),
            pid = pid.display()
        ),
    );
    let settings = root.join("target/lairport/verify-runner/settings.json");
    let out = root.join("target/lairport/verify/browser");
    let verify = verify_with_login(root, &bin);

    let mut child = in_background(&verify).spawn().unwrap();
    let node = process_id(&pid);
    let copy = std::fs::read_to_string(seen.with_extension("json")).unwrap();
    assert!(copy.contains("taylor@example.com") && !copy.contains("correct-horse"), "{copy}");
    assert_eq!(std::fs::read_to_string(seen.with_extension("env")).unwrap(), "correct-horse\n");
    assert!(settings.exists());
    assert_eq!(interrupt(&mut child, libc::SIGINT), Some(130));
    assert!(!settings.exists(), "an interrupt left settings.json");
    assert!(!runs(node), "an interrupt left the runner going");

    // The interrupted run marked its folder, so the next one replaces it. That one's runner fails.
    std::fs::write(out.join("old.png"), "old").unwrap();
    fake_program(&bin.join("node"), "[ \"$1\" = --version ] && { echo v22.0.0; exit; }\nexit 1\n");
    let mut verify = verify_with_login(root, &bin);
    verify.assert().code(1).stderr(predicate::str::contains("verify::runner_failed"));
    assert!(!out.join("old.png").exists());
    assert!(!settings.exists());

    // So does one after an interrupted 0.13 run, which left files and no marker.
    std::fs::remove_file(out.join(".lairport-verify")).unwrap();
    std::fs::write(out.join("server.log"), "old").unwrap();
    verify.assert().code(1).stderr(predicate::str::contains("verify::runner_failed"));
    assert!(!out.join("server.log").exists());

    // Settings an older version left, with the password, go before anything can fail.
    std::fs::write(&settings, "correct-horse").unwrap();
    fake_program(&bin.join("node"), "exit 1\n");
    verify.assert().code(1).stderr(predicate::str::contains("verify::no_node"));
    assert!(!settings.exists(), "a password from an older version stayed");
}

#[cfg(unix)]
#[test]
fn verify_browser_does_not_claim_header_actions() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let config = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    std::fs::write(root.join("lairport.toml"), format!("{config}\n[header]\n")).unwrap();
    let (bin, seen) = (root.join("bin"), root.join("seen.json"));
    fake_program(
        &bin.join("node"),
        &format!("[ \"$1\" = --version ] && {{ echo v22.0.0; exit; }}\ncp \"$2\" '{}'\nexit 1\n", seen.display()),
    );
    verify_with_login(root, &bin).assert().code(1);
    let settings: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&seen).unwrap()).unwrap();
    let agent = settings["userAgent"].as_str().unwrap();
    assert!(agent.contains("(android; header; ") && !agent.contains("actions"), "{agent}");
}

/// The runner itself, on a real Node: an interrupt stops the build or the server it started, and
/// neither inherits the password.
#[cfg(unix)]
#[test]
fn an_interrupt_stops_what_verify_started() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let bin = root.join("bin");
    // Hot assets are only used while Vite answers, so verify runs `npm run build` first.
    std::fs::write(root.join("package.json"), r#"{ "scripts": { "build": "vite build" } }"#).unwrap();
    let waits = |pid: &Path| {
        format!("echo \"[$LAIRPORT_VERIFY_PASSWORD]\" > '{0}.env'\necho $$ > '{0}'\nexec sleep 300\n", pid.display())
    };
    let (build, server) = (root.join("build.pid"), root.join("server.pid"));
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    fake_program(
        &bin.join("cargo"),
        &format!("[ \"$1 $2\" = 'run --quiet' ] || exec '{cargo}' \"$@\"\n{}", waits(&server)),
    );
    let mut verify = verify_with_login(root, &bin);
    verify.args(["--port", "18431"]);

    for (npm, pid) in [(waits(&build), &build), ("exit 0\n".to_owned(), &server)] {
        fake_program(&bin.join("npm"), &npm);
        let mut child = in_background(&verify).spawn().unwrap();
        let started = process_id(pid);
        assert_eq!(std::fs::read_to_string(format!("{}.env", pid.display())).unwrap(), "[]\n");
        assert_eq!(interrupt(&mut child, libc::SIGTERM), Some(130));
        assert!(!runs(-started), "an interrupt left {} running", pid.display());
        assert!(!root.join("target/lairport/verify/browser/results.json").exists());
    }
}

/// A finished Android build as `lairport build android --release --build-number <number>` keeps it,
/// with its record changed by `change`. Returns the bundle's path.
fn kept_build(root: &Path, number: u32, bundle: &[u8], change: impl Fn(&mut serde_json::Value)) -> PathBuf {
    use sha2::Digest as _;

    let digest: String = sha2::Sha256::digest(bundle).iter().map(|byte| format!("{byte:02x}")).collect();
    let mut record = serde_json::json!({
        "file": "app.aab", "sha256": digest, "platform": "android", "app_id": "com.acme.app",
        "profile": "production", "server_url": "https://acme.com", "version": "1.0.0", "build": number,
        "store": true, "commit": null,
    });
    change(&mut record);
    let dir =
        root.join("target/lairport/builds").join(record["profile"].as_str().unwrap()).join(format!("1.0.0-{number}"));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(record["file"].as_str().unwrap());
    std::fs::write(&file, bundle).unwrap();
    std::fs::write(dir.join("lairport-build.json"), serde_json::json!([record]).to_string()).unwrap();
    // Later calls make newer files, also where the file system's clock is coarse.
    let time = std::time::SystemTime::now() + std::time::Duration::from_secs(number.into());
    std::fs::File::options().append(true).open(&file).unwrap().set_modified(time).unwrap();
    file
}

/// `lairport submit android --dry-run` with a service account key, which a dry run only reads.
fn submit_dry_run(root: &Path, args: &[&str]) -> Command {
    let key = root.join("google-play.json");
    let account = serde_json::json!({ "client_email": "a@b.iam.gserviceaccount.com", "private_key": "key", "token_uri": "https://oauth2.googleapis.com/token" });
    std::fs::write(&key, account.to_string()).unwrap();
    let mut command = cli(root);
    command.args(["submit", "android", "--dry-run"]).args(args).env("GOOGLE_APPLICATION_CREDENTIALS", key);
    command
}

/// Adds a staging profile with its own app ID and server.
fn add_staging_profile(root: &Path) {
    let path = root.join("lairport.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    let staging = "[profiles.staging]\napp.id = \"com.acme.staging\"\nserver.url = \"https://staging.acme.com\"\n";
    std::fs::write(path, format!("{config}\n{staging}")).unwrap();
}

fn staging_record(record: &mut serde_json::Value) {
    record["app_id"] = "com.acme.staging".into();
    record["profile"] = "staging".into();
    record["server_url"] = "https://staging.acme.com".into();
}

#[test]
fn submit_android_refuses_a_build_of_another_profile() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    add_staging_profile(root);
    let bundle = kept_build(root, 12, b"staging bundle", staging_record);

    submit_dry_run(root, &[])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("submit::no_build"))
        .stderr(predicate::str::contains("there is no production store build for Android in target/lairport/builds"))
        .stderr(predicate::str::contains("lairport build android --release"));
    submit_dry_run(root, &["--path", bundle.to_str().unwrap()])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("submit::bundle_mismatch"))
        .stderr(predicate::str::contains("app.aab was built for `com.acme.staging`, but this app is `com.acme.app`"))
        .stderr(predicate::str::contains("--profile staging"));

    // A production build is picked, however much older it is.
    kept_build(root, 11, b"production bundle", |_| {});
    submit_dry_run(root, &[])
        .assert()
        .success()
        .stderr(predicate::str::contains("target/lairport/builds/production/1.0.0-11/app.aab"));
}

#[test]
fn submit_android_names_the_media_declaration() {
    const ASKS: &str = "Google Play asks you to declare why the app plays media in the background";
    let app = laravel_app();
    let root = app.path();
    init(root);
    kept_build(root, 11, b"production bundle", |_| {});
    submit_dry_run(root, &[]).assert().success().stderr(predicate::str::contains(ASKS).not());
    cli(root).args(["config", "set", "plugins.media", "true"]).assert().success();
    submit_dry_run(root, &[]).assert().success().stderr(predicate::str::contains(ASKS));
}

#[test]
fn submit_with_that_profile_uploads_it() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    add_staging_profile(root);
    kept_build(root, 11, b"production bundle", |_| {});
    kept_build(root, 12, b"staging bundle", |record| {
        staging_record(record);
        record["commit"] = "0a1b2c3d4e5f".into();
    });
    let git = |args: &[&str]| {
        let run = std::process::Command::new("git")
            .args(["-c", "user.name=Acme", "-c", "user.email=acme@example.com", "-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(root)
            .output()
            .unwrap();
        assert!(run.status.success(), "{run:?}");
    };
    git(&["init", "--quiet"]);
    git(&["commit", "--quiet", "--allow-empty", "--message", "First"]);

    submit_dry_run(root, &["--profile", "staging"])
        .assert()
        .success()
        .stderr(predicate::str::contains(
            "upload target/lairport/builds/staging/1.0.0-12/app.aab to the internal track of com.acme.staging",
        ))
        .stderr(predicate::str::contains("app ID com.acme.staging"))
        .stderr(predicate::str::contains("profile staging"))
        .stderr(predicate::str::contains("server https://staging.acme.com"))
        .stderr(predicate::str::contains("version 1.0.0 (build 12)"))
        .stderr(predicate::str::contains("commit 0a1b2c3d4e5f"))
        .stderr(predicate::str::contains("This build is from commit 0a1b2c3, and your checkout is at"))
        .stderr(predicate::str::contains("Your checkout has uncommitted changes"));
}

#[test]
fn submit_and_credentials_use_the_profiles_app_id() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    add_staging_profile(root);
    let home = root.join("home");
    save_play_key(&home);
    let keys = home.join(".lairport/keystores");
    let run = |args: &[&str]| {
        let mut command = cli(root);
        crate::home(command.args(args), &home).env_remove("APPLE_API_KEY");
        command
    };
    let staging = "The app ID is com.acme.staging, from the staging profile.";

    run(&["credentials", "android", "create", "--dry-run"])
        .assert()
        .success()
        .stderr(predicate::str::contains("The app ID is com.acme.app, from the production profile."))
        .stderr(predicate::str::contains("com.acme.app.properties"));
    run(&["credentials", "android", "create", "--profile", "staging", "--dry-run"])
        .assert()
        .success()
        .stderr(predicate::str::contains(staging))
        .stderr(predicate::str::contains("com.acme.staging.properties"));
    run(&["build", "android", "--release", "--profile", "staging", "--dry-run"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("run `lairport credentials android create --profile staging`"));
    kept_build(root, 11, b"staging bundle", staging_record);
    let mut without_key = cli(root);
    crate::home(without_key.args(["submit", "android", "--profile", "staging"]), &root.join("no-keys"))
        .assert()
        .code(1)
        .stderr(predicate::str::contains("submit::no_service_account"))
        .stderr(predicate::str::contains("run `lairport credentials android setup --profile staging`"));
    run(&["credentials", "android", "setup", "--profile", "staging", "--dry-run"])
        .assert()
        .success()
        .stderr(predicate::str::contains(staging))
        .stderr(predicate::str::contains("can reach com.acme.staging"));
    run(&["credentials", "ios", "check", "--profile", "staging"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains(staging));
    run(&["credentials", "android", "create", "--profile", "stagign", "--dry-run"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("there is no profile named `stagign`"))
        .stderr(predicate::str::contains("did you mean `staging`?"));

    std::fs::create_dir_all(&keys).unwrap();
    let keystore = keys.join("com.acme.staging.jks");
    std::fs::write(&keystore, "key").unwrap();
    std::fs::write(keys.join("com.acme.staging.properties"), key_properties(&keystore)).unwrap();
    let mut server = mockito::Server::new();
    let sent = ["android", "google-play"].map(|kind| {
        let path = format!("/v1/projects/com.acme.staging/credentials/{kind}");
        server.mock("PUT", path.as_str()).with_body("{}").create()
    });
    run(&["credentials", "android", "push", "--profile", "staging"])
        .env("LAIRPORT_CLOUD_URL", server.url())
        .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
        .assert()
        .success()
        .stderr(predicate::str::contains("for com.acme.staging to Lairport Cloud"));
    for mock in sent {
        mock.assert();
    }

    kept_build(root, 12, b"staging bundle", staging_record);
    run(&["submit", "android", "--profile", "staging", "--dry-run"])
        .assert()
        .success()
        .stderr(predicate::str::contains("track of com.acme.staging on Google Play"));
}

#[test]
fn doctor_release_checks_the_profiles_app() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    add_staging_profile(root);
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let doctor = |args: &[&str]| {
        let mut command = cli(root);
        crate::home(command.args(["doctor", "--json", "--platform", "android"]).args(args), &home);
        without_internet(&mut command).output().unwrap()
    };
    let output = doctor(&["--release", "--profile", "staging"]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let check = |name: &str| report["checks"].as_array().unwrap().iter().find(|check| check["name"] == name).unwrap();
    assert_eq!(check("App ID")["detail"], "com.acme.staging, from the staging profile");
    assert_eq!(check("server.url")["detail"], "https://staging.acme.com");
    assert_eq!(check("Android upload key")["fix"], "lairport credentials android create --profile staging");

    let unknown = doctor(&["--release", "--profile", "stagign"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&unknown.stdout).contains("there is no profile named `stagign`"), "{unknown:?}");
    assert_eq!(doctor(&["--profile", "staging"]).status.code(), Some(2));
}

#[test]
fn a_403_on_production_names_the_permission() {
    let app = laravel_app();
    let root = app.path();
    let mut server = mockito::Server::new();
    let mut submit = play_submission(root, &mut server, b"signed bundle");
    play_upload(&mut server, "e");
    server.mock("PUT", "/session").with_body(r#"{"versionCode":7}"#).create();
    server
        .mock("PUT", "/androidpublisher/v3/applications/com.acme.app/edits/e/tracks/production")
        .with_status(403)
        .with_body(r#"{"error":{"message":"The caller does not have permission"}}"#)
        .create();
    let permission = "Release to production, exclude devices, and use Play App Signing";
    submit
        .args(["--track", "production", "--force"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("Release to testing tracks"))
        .stderr(predicate::str::contains(permission));

    // Setup asks for it only when the app's releases go there.
    std::fs::remove_dir_all(root.join("home")).unwrap();
    let setup = || {
        let mut command = cli(root);
        home(command.args(["credentials", "android", "setup", "--dry-run"]), &root.join("home"));
        command.assert().success()
    };
    setup()
        .stderr(predicate::str::contains("in Play Console with Release to testing tracks, then check"))
        .stderr(predicate::str::contains(permission).not());
    cli(root).args(["config", "set", "release.play_track", "production"]).assert().success();
    setup().stderr(predicate::str::contains(format!("with Release to testing tracks and {permission}, then check")));
}

#[test]
fn submit_refuses_a_changed_file() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let bundle = kept_build(root, 7, b"signed bundle", |_| {});
    std::fs::write(&bundle, b"another bundle").unwrap();
    for args in [&[][..], &["--path", bundle.to_str().unwrap()]] {
        submit_dry_run(root, args)
            .assert()
            .code(1)
            .stderr(predicate::str::contains("submit::bundle_mismatch"))
            .stderr(predicate::str::contains("app.aab changed after it was built"));
    }
}

#[test]
fn submit_refuses_a_build_that_is_not_for_the_stores() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let bundle = kept_build(root, 7, b"debug bundle", |record| record["store"] = false.into());
    submit_dry_run(root, &[])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("submit::not_a_store_build"))
        .stderr(predicate::str::contains("build 7 is a debug build"));
    submit_dry_run(root, &["--path", bundle.to_str().unwrap()])
        .assert()
        .success()
        .stderr(predicate::str::contains("Build 7 is a debug build. You named it with --path"));
    // server.url may end in a slash, and the reason is still the tunnel.
    kept_build(root, 7, b"tunnel bundle", |record| {
        record["server_url"] = "https://a-b.trycloudflare.com/".into();
        record["store"] = false.into();
    });
    submit_dry_run(root, &[])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("build 7 loads https://a-b.trycloudflare.com/, a quick tunnel"));

    kept_build(root, 8, b"development bundle", |record| {
        record["profile"] = "development".into();
        record["store"] = false.into();
    });
    submit_dry_run(root, &["--profile", "development"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("build 8 is a development build, which picks its server on the phone"))
        .stderr(predicate::str::contains("run `lairport build android --release`"));
}

#[test]
fn submit_path_without_a_record_warns() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let bundle = root.join("app.aab");
    std::fs::write(&bundle, b"signed elsewhere").unwrap();
    submit_dry_run(root, &["--path", bundle.to_str().unwrap()]).assert().success().stderr(predicate::str::contains(
        "Lairport has no record of this file, so it can't tell which server it loads.",
    ));
}

/// The bytes of a signed .ipa with version 1.2.0 (build 42), whose profile has these keys.
fn signed_ipa(profile: serde_json::Value) -> Vec<u8> {
    let info = serde_json::json!({
        "CFBundleIdentifier": "com.acme.app", "CFBundleShortVersionString": "1.2.0", "CFBundleVersion": "42",
        "DTPlatformVersion": "26.1",
    });
    let (mut binary, mut xml) = (Vec::new(), Vec::new());
    plist::to_writer_binary(&mut binary, &info).unwrap();
    plist::to_writer_xml(&mut xml, &profile).unwrap();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [("Info.plist", binary), ("PrivacyInfo.xcprivacy", vec![]), ("embedded.mobileprovision", xml)]
    {
        zip.start_file(format!("Payload/Acme.app/{name}"), zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut zip, &bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn submit_ios_dry_run_checks_the_ipa_and_prints_the_upload() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let path = root.join("lairport.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{config}\n[release]\ntestflight_groups = [\"Team\"]\n")).unwrap();
    let submit = |args: &[&str]| {
        let mut command = cli(root);
        command
            .args(["submit", "ios", "--dry-run"])
            .args(args)
            .env("APPLE_API_KEY", "KEY1234567")
            .env("APPLE_API_ISSUER", "issuer-uuid");
        command.assert()
    };
    let store = signed_ipa(serde_json::json!({ "Entitlements": {} }));
    kept_build(root, 42, &store, |record| {
        record["file"] = "Acme.ipa".into();
        record["platform"] = "ios".into();
        record["version"] = "1.2.0".into();
    });
    submit(&[])
        .success()
        .stderr(predicate::str::contains("altool --upload-app --type ios --file"))
        .stderr(predicate::str::contains("server https://acme.com"))
        .stderr(predicate::str::contains("version 1.2.0 (build 42)"))
        .stderr(predicate::str::contains("add build 42 to Team on TestFlight"))
        .stderr(predicate::str::contains("ITSAppUsesNonExemptEncryption = false"));
    submit(&["--no-wait"]).success().stderr(predicate::str::contains("on TestFlight").not());

    let elsewhere = root.join("Elsewhere.ipa");
    let elsewhere = |bytes: &[u8]| {
        std::fs::write(&elsewhere, bytes).unwrap();
        submit(&["--path", elsewhere.to_str().unwrap()])
    };
    elsewhere(&store).success().stderr(predicate::str::contains("version 1.2.0 (build 42)"));
    elsewhere(&signed_ipa(serde_json::json!({ "Entitlements": {}, "ProvisionedDevices": ["00008110"] })))
        .code(1)
        .stderr(predicate::str::contains("submit::not_a_store_build"))
        .stderr(predicate::str::contains("`Elsewhere.ipa` is not signed for the App Store"));
    elsewhere(b"not an app").code(1).stderr(predicate::str::contains("submit::unreadable_ipa"));
}

#[test]
fn submit_android_refuses_no_wait() {
    let app = laravel_app();
    init(app.path());
    submit_dry_run(app.path(), &["--no-wait"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("submit::no_wait_ios_only"));
}

#[cfg(unix)]
#[test]
fn a_finished_android_build_is_kept_with_its_record() {
    use std::os::unix::fs::PermissionsExt;

    let app = laravel_app();
    let root = app.path();
    init(root);
    add_staging_profile(root);
    // A Tauri CLI that only writes the files Gradle would, and like Gradle leaves the bundle of an
    // earlier build alone when nothing in it changed.
    let bin = root.join("node_modules/.bin");
    std::fs::create_dir_all(&bin).unwrap();
    let script = r#"#!/bin/sh
out=gen/android/app/build/outputs
case "$*" in
  "android init"*) mkdir -p gen/android/app/src/main/java/com/acme/app gen/android/app/src/main/java/com/acme/staging
    for id in app staging; do
      printf 'class MainActivity : TauriActivity() {\n    super.onCreate(savedInstanceState)\n}\n' > gen/android/app/src/main/java/com/acme/$id/MainActivity.kt
    done
    {project} ;;
  "android build --debug"*) mkdir -p $out/apk/universal/debug; echo debug > $out/apk/universal/debug/app-universal-debug.apk ;;
  "android build"*) mkdir -p $out/bundle/universalRelease
    [ -e $out/bundle/universalRelease/app-universal-release.aab ] || echo bundle > $out/bundle/universalRelease/app-universal-release.aab ;;
esac
"#
    .replace("{project}", ANDROID_PROJECT);
    std::fs::write(bin.join("tauri"), script).unwrap();
    std::fs::set_permissions(bin.join("tauri"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let sdk = root.join("sdk");
    std::fs::create_dir_all(sdk.join("platform-tools")).unwrap();
    let build = |args: &[&str]| {
        cli(root).args(["build", "android"]).args(args).env("ANDROID_HOME", &sdk).assert().success();
    };
    let records = |dir: &str| -> serde_json::Value {
        let path = root.join("target/lairport/builds").join(dir).join("lairport-build.json");
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    };

    build(&["--aab"]);
    let production = records("production/1.0.0-1");
    assert_eq!(production[0]["file"], "app-universal-release.aab");
    assert_eq!(production[0]["app_id"], "com.acme.app");
    assert_eq!(production[0]["server_url"], "https://acme.com");
    assert_eq!(production[0]["store"], true);
    assert!(root.join("target/lairport/builds/production/1.0.0-1/app-universal-release.aab").exists());
    assert!(
        root.join("apps/native/gen/android/app/build/outputs/bundle/universalRelease/app-universal-release.aab")
            .exists(),
        "the original stays"
    );

    // A second file of the same version joins the first, and a debug build is not for the stores.
    build(&["--debug", "--apk"]);
    let both = records("production/1.0.0-1");
    assert_eq!(both[0], production[0]);
    assert_eq!(both[1]["file"], "app-universal-debug.apk");
    assert_eq!(both[1]["store"], false);

    build(&["--aab", "--profile", "staging", "--build-number", "5"]);
    let staging = records("staging/1.0.0-5");
    assert_eq!(staging[0]["profile"], "staging");
    assert_eq!(staging[0]["app_id"], "com.acme.staging");
    assert_eq!(staging[0]["build"], 5);

    submit_dry_run(root, &[])
        .assert()
        .success()
        .stderr(predicate::str::contains("production/1.0.0-1/app-universal-release.aab to the internal track"));

    // Without the kept copies, a build that Gradle has nothing to do for keeps its bundle again.
    std::fs::remove_dir_all(root.join("target/lairport/builds")).unwrap();
    build(&["--aab"]);
    assert_eq!(records("production/1.0.0-1")[0]["sha256"], production[0]["sha256"]);

    // The record says whether the commit is all of the build. What the build itself writes for
    // another profile doesn't count.
    std::fs::write(root.join(".gitignore"), "/target\n/sdk\n/node_modules\n/google-play.json\n").unwrap();
    git(root, &["init", "--quiet"]);
    git(root, &["add", "--all"]);
    git(root, &["commit", "--quiet", "--message", "First"]);
    build(&["--aab", "--profile", "staging", "--build-number", "6"]);
    let clean = records("staging/1.0.0-6");
    assert_eq!((&clean[0]["commit"], &clean[0]["dirty"]), (&revision(root, "HEAD").into(), &false.into()));
    std::fs::write(root.join("notes.md"), "").unwrap();
    build(&["--aab", "--build-number", "7"]);
    assert_eq!(records("production/1.0.0-7")[0]["dirty"], true);
}

/// Shell lines that write the files of Tauri's Android project that Lairport adds to, apart from
/// `MainActivity.kt`, as `tauri android init` does from `apps/native`.
#[cfg(unix)]
const ANDROID_PROJECT: &str = r#"
    app=gen/android/app
    mkdir -p $app/src/main/res/values
    printf '<manifest xmlns:android="http://schemas.android.com/apk/res/android">\n    <application\n        android:label="native">\n        <activity\n            android:configChanges="orientation"\n            android:name=".MainActivity">\n        </activity>\n    </application>\n</manifest>\n' > $app/src/main/AndroidManifest.xml
    printf '<resources>\n    <string name="app_name">native</string>\n    <string name="main_activity_title">native</string>\n</resources>\n' > $app/src/main/res/values/strings.xml
    echo 'android { }' > $app/build.gradle.kts
    printf 'buildscript {\n    dependencies {\n        classpath("com.android.tools.build:gradle:9.5.2")\n    }\n}\n' > gen/android/build.gradle.kts
"#;

/// A committed app with a Tauri CLI that makes the Android project for the app ID it is given, writes
/// an .aab, and changes Cargo.lock as Cargo would. Then it runs `then`, from `apps/native`.
#[cfg(unix)]
fn committed_app_with_a_tauri_that(then: &str) -> TempDir {
    use std::os::unix::fs::PermissionsExt;

    let app = laravel_app();
    let root = app.path();
    init(root);
    add_staging_profile(root);
    std::fs::write(root.join("Cargo.lock"), "version = 4\n").unwrap();
    std::fs::write(root.join(".gitignore"), "/target\n/node_modules\n/sdk\n").unwrap();
    std::fs::create_dir_all(root.join("sdk/platform-tools")).unwrap();
    let bin = root.join("node_modules/.bin");
    std::fs::create_dir_all(&bin).unwrap();
    let script = format!(
        r#"#!/bin/sh
out=gen/android/app/build/outputs/bundle/universalRelease
case "$*" in
  "android init"*)
    main=gen/android/app/src/main/java/$(sed -n 's/.*"identifier": "\(.*\)".*/\1/p' tauri.conf.json | tr . /)
    mkdir -p $main && printf 'class MainActivity : TauriActivity() {{\n    super.onCreate(savedInstanceState)\n}}\n' > $main/MainActivity.kt
    {ANDROID_PROJECT} ;;
  icon*) echo small > icons/icon.png; echo small > icons/32x32.png ;;
  "android build"*)
    mkdir -p $out && cp tauri.conf.json $out/app-universal-release.aab
    echo '# Changed by Cargo.' >> ../../Cargo.lock
    {then} ;;
esac
"#
    );
    std::fs::write(bin.join("tauri"), script).unwrap();
    std::fs::set_permissions(bin.join("tauri"), std::fs::Permissions::from_mode(0o755)).unwrap();
    git(root, &["init", "--quiet"]);
    git(root, &["add", "."]);
    git(root, &["commit", "--quiet", "--message", "Start"]);
    app
}

/// What `git status --porcelain` lists.
#[cfg(unix)]
fn git_status(root: &Path) -> String {
    let status = std::process::Command::new("git").args(["status", "--porcelain"]).current_dir(root).output().unwrap();
    assert!(status.status.success(), "{status:?}");
    String::from_utf8(status.stdout).unwrap()
}

#[cfg(unix)]
const PUT_BACK: &str = "Put the native files back to lairport.toml's own values.";

#[test]
fn install_push_notifications_says_once_where_the_firebase_file_goes() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    cli(root)
        .args(["install", "push-notifications"])
        .assert()
        .success()
        .stderr(predicate::str::contains("google-services.json").count(2))
        .stderr(predicate::str::contains(
            "google-services.json at resources/native/google-services.json to work on Android. Download it from your Android app in the Firebase console.",
        ));
}

#[cfg(unix)]
#[test]
fn commands_that_sync_show_each_warning_once() {
    const WARNING: &str = "Push notifications need your Firebase project's google-services.json";
    // `init` syncs again for each plugin.
    let app = laravel_app();
    let root = app.path();
    cli(root)
        .args(["init", "--yes", "--no-install", "--id", "com.acme.app", "--url", "https://acme.com"])
        .args(["--with", "push-notifications,camera"])
        .assert()
        .success()
        .stderr(predicate::str::contains(WARNING).count(1));
    let output = dev_until(
        root,
        cli(root).args(["dev", "--no-server", "--host", "127.0.0.1", "--port", "18437"]),
        "Press Ctrl+C to stop.",
    );
    assert_eq!(output.matches(WARNING).count(), 1, "{output}");
    cli(root).args(["install", "offline"]).assert().success().stderr(predicate::str::contains(WARNING).count(1));

    // `build` syncs before and after it makes the native project.
    let app = committed_app_with_a_tauri_that("true");
    let root = app.path();
    edit_config(root, "[plugins]\n", "[plugins]\npush-notifications = true\n");
    edit_config(root, "[server]\n", "[permissions]\nnotifications = true\n\n[server]\n");
    cli(root)
        .args(["build", "android", "--aab"])
        .env("ANDROID_HOME", root.join("sdk"))
        .assert()
        .success()
        .stderr(predicate::str::contains(WARNING).count(1));
}

#[cfg(unix)]
#[test]
fn a_profile_build_leaves_the_tracked_files_as_they_were() {
    let app = committed_app_with_a_tauri_that("[ ! -e ../../target/fail ]");
    let root = app.path();
    let build = |args: &[&str]| {
        let mut command = cli(root);
        command.args(["build", "android", "--aab"]).args(args).env("ANDROID_HOME", root.join("sdk"));
        command.assert()
    };
    let builds = root.join("target/lairport/builds");

    // Cargo's change to Cargo.lock stays after a production build, whose files are the committed ones.
    build(&[]).success().stderr(predicate::str::contains(PUT_BACK).not());
    assert_eq!(git_status(root), " M Cargo.lock\n");
    git(root, &["commit", "--quiet", "--all", "--message", "Lock"]);
    let production = builds.join("production/1.0.0-1/app-universal-release.aab");
    assert!(production.exists());

    build(&["--profile", "staging"])
        .success()
        .stderr(predicate::str::contains(
            "was made for another app.id. Recreating it; it is generated from lairport.toml. Your finished builds stay in target/lairport/builds.",
        ))
        .stderr(predicate::str::contains("apps/native/gen/android still holds the profile's app"))
        .stderr(predicate::str::contains(PUT_BACK));
    assert_eq!(git_status(root), "");
    let staging = std::fs::read_to_string(builds.join("staging/1.0.0-1/app-universal-release.aab")).unwrap();
    assert!(staging.contains("com.acme.staging"), "the build itself had the profile's values: {staging}");
    assert!(production.exists(), "the earlier build is still there");
    // The Android project is staging's until the next build makes it again, and `sync` doesn't mix the two.
    let strings = root.join("apps/native/gen/android/app/src/main/res/values/strings.xml");
    let gradle = root.join("apps/native/gen/android/app/build.gradle.kts");
    let staging_project = [&strings, &gradle].map(|path| std::fs::read_to_string(path).unwrap());
    for args in [&["sync", "--check"][..], &["sync"]] {
        cli(root)
            .args(args)
            .assert()
            .success()
            .stderr(predicate::str::contains("apps/native/gen/android was made for another app.id"));
    }
    assert_eq!([&strings, &gradle].map(|path| std::fs::read_to_string(path).unwrap()), staging_project);

    // A development build adds a plugin crate and a connect page of its own.
    let connect = root.join("apps/native/connect/index.html");
    assert!(!connect.exists());
    cli(root)
        .args(["build", "android", "--profile", "development"])
        .env("ANDROID_HOME", root.join("sdk"))
        .assert()
        .success();
    assert_eq!(git_status(root), "");
    assert!(!connect.exists());

    std::fs::write(root.join("target/fail"), "").unwrap();
    build(&["--profile", "staging"])
        .failure()
        .stderr(predicate::str::contains("process::failed"))
        .stderr(predicate::str::contains("The full output is in target/lairport/logs/build-android.log"))
        .stderr(predicate::str::contains(PUT_BACK));
    assert!(root.join("target/lairport/logs/build-android.log").exists());
    assert_eq!(git_status(root), "");
    cli(root).args(["sync", "--check"]).assert().success();
}

#[cfg(unix)]
#[test]
fn a_profile_build_with_the_same_app_id_leaves_the_android_project_in_sync() {
    let app = committed_app_with_a_tauri_that("[ ! -e ../../target/fail ]");
    let root = app.path();
    let config = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    let config = config.replace("app.id = \"com.acme.staging\"", "app.name = \"Acme Staging\"");
    std::fs::write(root.join("lairport.toml"), config).unwrap();
    git(root, &["commit", "--quiet", "--all", "--message", "Same ID"]);
    let strings = root.join("apps/native/gen/android/app/src/main/res/values/strings.xml");
    for fails in [false, true] {
        if fails {
            std::fs::write(root.join("target/fail"), "").unwrap();
        }
        let build = cli(root)
            .args(["build", "android", "--aab", "--profile", "staging"])
            .env("ANDROID_HOME", root.join("sdk"))
            .assert()
            .stderr(predicate::str::contains(PUT_BACK))
            .stderr(predicate::str::contains("still holds the profile's app").not());
        assert_eq!(build.get_output().status.success(), !fails);
        let strings = std::fs::read_to_string(&strings).unwrap();
        assert!(strings.contains("app_name") && !strings.contains("Staging"), "{strings}");
        cli(root).args(["sync", "--check"]).assert().success().stderr(predicate::str::contains("another app.id").not());
        assert_eq!(git_status(root), "");
    }
}

#[cfg(unix)]
#[test]
fn a_profile_build_keeps_your_own_edits() {
    // An edit made while Tauri builds, to a file that has the profile's values by then.
    let app = committed_app_with_a_tauri_that("echo >> tauri.conf.json");
    let root = app.path();
    let edit = |path: &str| {
        let path = root.join(path);
        let text = std::fs::read_to_string(&path).unwrap() + "# Mine.\n";
        std::fs::write(&path, &text).unwrap();
        (path, text)
    };
    let edits = [edit("apps/native/Cargo.toml"), edit("Cargo.toml"), edit("Cargo.lock")];
    cli(root)
        .args(["build", "android", "--profile", "development"])
        .env("ANDROID_HOME", root.join("sdk"))
        .assert()
        .success()
        .stderr(predicate::str::contains("apps/native/tauri.conf.json changed during the build"));
    for (path, text) in edits {
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "{}", path.display());
    }
    assert!(std::fs::read_to_string(root.join("apps/native/tauri.conf.json")).unwrap().ends_with("\n\n"));
}

#[cfg(unix)]
#[test]
fn an_interrupted_profile_build_puts_the_files_back_too() {
    for signal in ["INT", "TERM"] {
        let app = committed_app_with_a_tauri_that("echo $$ > ../../target/building; exec sleep 60");
        let root = app.path();
        std::fs::create_dir_all(root.join("target")).unwrap();
        let mut command = std::process::Command::new(assert_cmd::cargo::cargo_bin("lairport"));
        command
            .args(["build", "android", "--profile", "staging"])
            .current_dir(root)
            .env("ANDROID_HOME", root.join("sdk"))
            .env("NO_COLOR", "1")
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped());
        let build = command.spawn().unwrap();
        let building = root.join("target/building");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !std::fs::read_to_string(&building).is_ok_and(|pid| pid.ends_with('\n')) {
            assert!(std::time::Instant::now() < deadline, "the build never started");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(git_status(root).contains("apps/native/tauri.conf.json"));

        let kill = |args: &[&str]| std::process::Command::new("kill").args(args).output().unwrap().status.success();
        assert!(kill(&[&format!("-{signal}"), &build.id().to_string()]));
        let output = build.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(130), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(PUT_BACK), "{output:?}");
        assert_eq!(git_status(root), "");
        let tauri = std::fs::read_to_string(&building).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while kill(&["-0", tauri.trim()]) {
            assert!(std::time::Instant::now() < deadline, "the Tauri CLI still runs");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

/// Saves a service account key in `home`, like the one Google Cloud Console downloads.
fn save_play_key(home: &Path) {
    let key = std::process::Command::new("openssl")
        .args(["genpkey", "-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:2048"])
        .output()
        .expect("openssl generates the test key");
    let account = serde_json::json!({
        "type": "service_account",
        "client_email": "release@acme.iam.gserviceaccount.com",
        "private_key": String::from_utf8(key.stdout).unwrap(),
        "token_uri": "https://oauth2.googleapis.com/token",
    });
    std::fs::create_dir_all(home.join(".lairport")).unwrap();
    std::fs::write(home.join(".lairport/google-play.json"), account.to_string()).unwrap();
}

/// Google Play's answer to the start of a resumable upload to `edit`: where to send the bundle.
fn play_upload(server: &mut mockito::ServerGuard, edit: &str) -> mockito::Mock {
    let path = format!("/upload/androidpublisher/v3/applications/com.acme.app/edits/{edit}/bundles");
    let session = format!("{}/session", server.url());
    server
        .mock("POST", path.as_str())
        .match_query(mockito::Matcher::UrlEncoded("uploadType".into(), "resumable".into()))
        .with_header("location", &session)
        .create()
}

/// `lairport submit android` for an app with the store build 7, `bundle`, and a Play that signs in and
/// starts the edit `e`.
fn play_submission(root: &Path, server: &mut mockito::ServerGuard, bundle: &[u8]) -> Command {
    init(root);
    let home = root.join("home");
    save_play_key(&home);
    kept_build(root, 7, bundle, |_| {});
    server.mock("POST", "/token").with_body(r#"{"access_token":"t"}"#).create();
    server.mock("POST", "/androidpublisher/v3/applications/com.acme.app/edits").with_body(r#"{"id":"e"}"#).create();
    let mut command = cli(root);
    crate::home(command.args(["submit", "android"]), &home)
        .env("LAIRPORT_GOOGLE_API", server.url())
        .env("LAIRPORT_CLOUD_SECOND_MS", "1");
    command
}

/// Google Play with these version codes in its bundles, and one lower one in an APK. Each lookup
/// signs in and opens the edit `e`, and `lookups` of them are expected to delete it.
fn play_with_bundles(server: &mut mockito::ServerGuard, codes: &[u64], lookups: usize) -> mockito::Mock {
    let api = "/androidpublisher/v3/applications/com.acme.app/edits";
    let bundles: Vec<_> = codes.iter().map(|code| serde_json::json!({ "versionCode": code })).collect();
    server.mock("POST", "/token").with_body(r#"{"access_token":"t"}"#).create();
    server.mock("POST", api).with_body(r#"{"id":"e"}"#).create();
    server
        .mock("GET", format!("{api}/e/bundles").as_str())
        .with_body(serde_json::json!({ "bundles": bundles }).to_string())
        .create();
    server.mock("GET", format!("{api}/e/apks").as_str()).with_body(r#"{"apks":[{"versionCode":3}]}"#).create();
    server.mock("DELETE", format!("{api}/e").as_str()).expect(lookups).create()
}

/// Saves an App Store Connect key in `home`, and returns the variables that name it.
fn save_apple_key(home: &Path) -> [(&'static str, &'static str); 2] {
    let keys = home.join(".appstoreconnect/private_keys");
    std::fs::create_dir_all(&keys).unwrap();
    let key = std::process::Command::new("openssl")
        .args(["genpkey", "-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256"])
        .output()
        .expect("openssl generates the test key");
    std::fs::write(keys.join("AuthKey_KEY1234567.p8"), key.stdout).unwrap();
    [("APPLE_API_KEY", "KEY1234567"), ("APPLE_API_ISSUER", "issuer-uuid")]
}

#[test]
fn build_number_auto_is_one_above_the_stores_highest() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let home = root.join("home");
    save_play_key(&home);
    let apple = save_apple_key(&home);
    let auto = |platform: &str, server: &str| {
        let mut command = cli(root);
        crate::home(command.args(["build", platform, "--build-number", "auto", "--dry-run"]), &home)
            .env("LAIRPORT_GOOGLE_API", server)
            .env("LAIRPORT_APPLE_API", server)
            .env("APPLE_DEVELOPMENT_TEAM", "ABCDE12345")
            .envs(apple);
        command.assert()
    };

    let mut server = mockito::Server::new();
    let deleted = play_with_bundles(&mut server, &[7, 41], 2);
    auto("android", &server.url())
        .success()
        .stderr(predicate::str::contains("Reading the highest build number from Google Play..."))
        .stderr(predicate::str::contains(r#"{"bundle":{"android":{"versionCode":42}}}"#));
    // app.build wins when it is higher.
    cli(root).args(["config", "set", "app.build", "50"]).assert().success();
    auto("android", &server.url()).success().stderr(predicate::str::contains(r#""versionCode":50"#));
    deleted.assert();

    // App Store Connect answers in pages, and a build number may have dots.
    server
        .mock("GET", "/v1/apps")
        .match_query(mockito::Matcher::UrlEncoded("filter[bundleId]".into(), "com.acme.app".into()))
        .with_body(r#"{"data":[{"id":"app-1","attributes":{"bundleId":"com.acme.app","name":"Acme"}}]}"#)
        .create();
    let next = format!("{}/v1/builds?cursor=2", server.url());
    server
        .mock("GET", "/v1/builds")
        .match_query(mockito::Matcher::AllOf(vec![
            mockito::Matcher::UrlEncoded("filter[app]".into(), "app-1".into()),
            mockito::Matcher::UrlEncoded("filter[preReleaseVersion.platform]".into(), "IOS".into()),
        ]))
        .with_body(
            serde_json::json!({ "data": [{ "attributes": { "version": "9" } }], "links": { "next": next } })
                .to_string(),
        )
        .create();
    server
        .mock("GET", "/v1/builds")
        .match_query(mockito::Matcher::UrlEncoded("cursor".into(), "2".into()))
        .with_body(r#"{"data":[{"attributes":{"version":"120.4"}}],"links":{}}"#)
        .create();
    auto("ios", &server.url())
        .success()
        .stderr(predicate::str::contains("from App Store Connect"))
        .stderr(predicate::str::contains(r#""bundleVersion":"121""#));

    let mut full = mockito::Server::new();
    play_with_bundles(&mut full, &[2_100_000_000], 1);
    auto("android", &full.url()).code(1).stderr(predicate::str::contains("build::no_higher_number"));

    auto("desktop", &server.url())
        .code(1)
        .stderr(predicate::str::contains("build::invalid_flags"))
        .stderr(predicate::str::contains("drop --build-number, or pass a number"));
}

#[cfg(unix)]
#[test]
fn a_build_uses_and_records_the_number_it_looked_up() {
    let app = committed_app_with_a_tauri_that("true");
    let root = app.path();
    let home = root.join("home");
    save_play_key(&home);
    let mut server = mockito::Server::new();
    let deleted = play_with_bundles(&mut server, &[41], 1);
    let mut command = cli(root);
    crate::home(command.args(["build", "android", "--aab", "--build-number", "auto"]), &home)
        .env("LAIRPORT_GOOGLE_API", server.url())
        .env("ANDROID_HOME", root.join("sdk"))
        .assert()
        .success()
        .stderr(predicate::str::contains("(build 42)"));
    assert!(root.join("target/lairport/builds/production/1.0.0-42/lairport-build.json").exists());
    deleted.assert();
}

#[cfg(unix)]
#[test]
fn a_failed_lookup_stops_the_build() {
    let app = committed_app_with_a_tauri_that("touch built");
    let root = app.path();
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let mut server = mockito::Server::new();
    let url = server.url();
    let build = || {
        let mut command = cli(root);
        crate::home(command.args(["build", "android", "--aab", "--build-number", "auto"]), &home)
            .env("LAIRPORT_GOOGLE_API", &url)
            .env("LAIRPORT_CLOUD_SECOND_MS", "1")
            .env("ANDROID_HOME", root.join("sdk"));
        command
            .assert()
            .code(1)
            .stderr(predicate::str::contains("build::number_lookup_failed"))
            .stderr(predicate::str::contains("cannot read the highest build number from Google Play"))
            .stderr(predicate::str::contains("--build-number 42"))
    };

    build().stderr(predicate::str::contains("lairport credentials android setup"));

    // Half an answer is not enough, and the edit still goes away.
    save_play_key(&home);
    let api = "/androidpublisher/v3/applications/com.acme.app/edits";
    server.mock("POST", "/token").with_body(r#"{"access_token":"t"}"#).create();
    server.mock("POST", api).with_body(r#"{"id":"e"}"#).create();
    server.mock("GET", format!("{api}/e/bundles").as_str()).with_body(r#"{"bundles":[{"versionCode":7}]}"#).create();
    server.mock("GET", format!("{api}/e/apks").as_str()).with_status(503).create();
    let deleted = server.mock("DELETE", format!("{api}/e").as_str()).create();
    build().stderr(predicate::str::contains("503"));
    deleted.assert();
    assert!(!root.join("apps/native/built").exists(), "the build itself never starts");
}

#[cfg(unix)]
#[test]
fn a_release_build_warns_about_a_number_the_store_has() {
    let app = committed_app_with_a_tauri_that("true");
    let root = app.path();
    let home = root.join("home");
    save_play_key(&home);
    let keys = home.join(".lairport/keystores");
    std::fs::create_dir_all(&keys).unwrap();
    std::fs::write(keys.join("com.acme.app.properties"), key_properties(&root.join("Cargo.toml"))).unwrap();
    let mut server = mockito::Server::new();
    play_with_bundles(&mut server, &[41], 3);
    let url = server.url();
    let build = |args: &[&str]| {
        let mut command = cli(root);
        crate::home(command.args(["build", "android"]).args(args), &home)
            .env("LAIRPORT_GOOGLE_API", &url)
            .env("ANDROID_HOME", root.join("sdk"));
        command.assert().success()
    };
    let taken = "Google Play already has build 41. Pass `--build-number auto`, or set `build = 42` under [app] in lairport.toml.";
    build(&["--release"]).stderr(predicate::str::contains(format!("This is build 1, but {taken}")));
    build(&["--release", "--build-number", "41"]).stderr(predicate::str::contains(taken));
    build(&["--release", "--build-number", "42"]).stderr(predicate::str::contains("already has build").not());
    build(&["--aab"]).stderr(predicate::str::contains("already has build").not());

    // After the last number there is no next one to suggest.
    server.reset();
    play_with_bundles(&mut server, &[2_100_000_000], 1);
    build(&["--release"])
        .stderr(predicate::str::contains("already has build 2100000000, and build numbers end at 2100000000."))
        .stderr(predicate::str::contains("publish the app under a new app.id"))
        .stderr(predicate::str::contains("--build-number auto").not());
}

#[test]
fn doctor_suggests_a_new_version_after_the_last_build_number() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    // With a server of this machine, nothing here asks the internet.
    cli(root).args(["config", "set", "server.url", "http://localhost:8000"]).assert().success();
    let home = root.join("home");
    let apple = save_apple_key(&home);
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/v1/apps")
        .match_query(mockito::Matcher::Any)
        .with_body(r#"{"data":[{"id":"app-1","attributes":{"bundleId":"com.acme.app","name":"Acme"}}]}"#)
        .create();
    server
        .mock("GET", "/v1/builds")
        .match_query(mockito::Matcher::Any)
        .with_body(r#"{"data":[{"attributes":{"version":"202612231200"}}],"links":{}}"#)
        .create();
    let mut command = cli(root);
    crate::home(command.args(["doctor", "--json", "--release", "--platform", "ios"]), &home)
        .env("LAIRPORT_APPLE_API", server.url())
        .envs(apple);
    let output = command.output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let number = check(report["checks"].as_array().unwrap(), "Build number");
    assert_eq!(number["status"], "warn");
    assert_eq!(
        number["detail"],
        "app.build is 1, but App Store Connect already has build 202612231200, and build numbers end at 2100000000"
    );
    assert!(number["hint"].as_str().unwrap().starts_with("raise app.version in lairport.toml"), "{number}");
}

#[test]
fn a_cloud_build_picks_its_own_number_for_auto() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    lock_packages(root);
    let mut server = mockito::Server::new();
    let projects = |credentials: &str| {
        format!(r#"[{{"app_id":"com.acme.app","credentials":[{{"kind":"android-upload-key"}}{credentials}]}}]"#)
    };
    server.mock("GET", "/v1/projects").with_body(projects("")).create();
    let asked = server
        .mock("POST", "/v1/builds")
        .match_body(mockito::Matcher::PartialJson(serde_json::json!({ "build_number": null })))
        .with_status(422)
        .with_body(r#"{"error":"test","message":"The request arrived."}"#)
        .expect(4)
        .create();
    let url = server.url();
    let build = |args: &[&str]| {
        let built = cloud_build(root, &url).args(args).assert().code(1);
        built.stderr(predicate::str::contains("The request arrived."))
    };
    // The cloud reads Google Play only for a bundle, and only with a service account.
    build(&["--build-number", "auto"]).stderr(predicate::str::contains("only for a bundle, not for an APK"));
    build(&["--release", "--build-number", "auto"])
        .stderr(predicate::str::contains("has no Google Play service account for com.acme.app"))
        .stderr(predicate::str::contains("lairport credentials android push"));
    build(&["--release"]).stderr(predicate::str::contains("highest build number").not());
    server.mock("GET", "/v1/projects").with_body(projects(r#",{"kind":"play-service-account"}"#)).create();
    build(&["--release", "--build-number", "auto"]).stderr(predicate::str::contains("highest build number").not());
    asked.assert();
}

#[test]
fn submit_android_resumes_an_interrupted_upload() {
    let app = laravel_app();
    let mut server = mockito::Server::new();
    // Two and a half parts of 8 MiB, with different bytes in each.
    let bundle: Vec<u8> = (0..20u32 << 20).map(|at| (at >> 18) as u8).collect();
    let mut command = play_submission(app.path(), &mut server, &bundle);
    let part = |server: &mut mockito::ServerGuard, range: &str, sent: std::ops::Range<usize>| {
        server
            .mock("PUT", "/session")
            .match_header("content-range", format!("bytes {range}/20971520").as_str())
            .match_header("content-length", sent.len().to_string().as_str())
            .match_body(bundle[sent].to_vec())
    };
    let mocks = [
        server
            .mock("POST", "/upload/androidpublisher/v3/applications/com.acme.app/edits/e/bundles?uploadType=resumable")
            .match_header("x-upload-content-length", "20971520")
            .with_header("location", &format!("{}/session", server.url()))
            .create(),
        part(&mut server, "0-8388607", 0..8388608).with_status(308).with_header("range", "bytes=0-8388607").create(),
        part(&mut server, "8388608-16777215", 8388608..16777216).with_status(503).create(),
        // The network stays away for a while.
        part(&mut server, "*", 0..0).with_status(503).expect(4).create(),
        // Half of the part that failed had arrived.
        part(&mut server, "*", 0..0).with_status(308).with_header("range", "bytes=0-12582911").create(),
        part(&mut server, "12582912-20971519", 12582912..20971520).with_body(r#"{"versionCode":7}"#).create(),
        server
            .mock("PUT", "/androidpublisher/v3/applications/com.acme.app/edits/e/tracks/internal")
            .with_body("{}")
            .create(),
        server.mock("POST", "/androidpublisher/v3/applications/com.acme.app/edits/e:commit").with_body("{}").create(),
    ];
    command
        .assert()
        .success()
        .stderr(predicate::str::contains("Uploaded 40%.").count(1))
        .stderr(predicate::str::contains("Uploaded 100%.").count(1))
        .stderr(predicate::str::contains("Uploaded Acme version code 7 to the internal track"));
    for mock in mocks {
        mock.assert();
    }
}

#[test]
fn an_upload_that_cannot_go_on_deletes_the_edit() {
    let app = laravel_app();
    let mut server = mockito::Server::new();
    let mut command = play_submission(app.path(), &mut server, b"signed bundle");
    play_upload(&mut server, "e");
    let refused = server.mock("PUT", "/session").with_status(503).expect(7).create();
    let deleted = server.mock("DELETE", "/androidpublisher/v3/applications/com.acme.app/edits/e").create();
    command
        .assert()
        .code(1)
        .stderr(predicate::str::contains("play::upload_stopped"))
        .stderr(predicate::str::contains("Google Play answered 503"))
        .stderr(predicate::str::contains("run the same command again"));
    refused.assert();
    deleted.assert();
}

#[test]
fn a_failed_track_update_deletes_the_edit() {
    let app = laravel_app();
    let mut server = mockito::Server::new();
    let mut command = play_submission(app.path(), &mut server, b"signed bundle");
    play_upload(&mut server, "e");
    server.mock("PUT", "/session").with_body(r#"{"versionCode":7}"#).create();
    let edit = "/androidpublisher/v3/applications/com.acme.app/edits/e";
    server
        .mock("PUT", format!("{edit}/tracks/internal").as_str())
        .with_status(400)
        .with_body(r#"{"error":{"message":"Release notes are too long."}}"#)
        .create();
    let deleted = server.mock("DELETE", edit).create();
    let commit = server.mock("POST", format!("{edit}:commit").as_str()).expect(0).create();
    command.assert().code(1).stderr(predicate::str::contains("Release notes are too long."));
    deleted.assert();
    commit.assert();
}

#[test]
fn play_calls_are_tried_again_but_a_commit_is_not() {
    let app = laravel_app();
    let mut server = mockito::Server::new();
    let edit = "/androidpublisher/v3/applications/com.acme.app/edits/e";
    // Created first, so they answer before the working ones do.
    let busy = [
        server.mock("POST", "/token").with_status(503).expect(1).create(),
        server.mock("POST", "/androidpublisher/v3/applications/com.acme.app/edits").with_status(429).expect(2).create(),
        server.mock("PUT", format!("{edit}/tracks/internal").as_str()).with_status(503).expect(2).create(),
    ];
    let mut command = play_submission(app.path(), &mut server, b"signed bundle");
    play_upload(&mut server, "e");
    server.mock("PUT", "/session").with_body(r#"{"versionCode":7}"#).create();
    server.mock("PUT", format!("{edit}/tracks/internal").as_str()).with_body("{}").create();
    let commit = server.mock("POST", format!("{edit}:commit").as_str()).with_status(503).expect(1).create();
    // The release may be out, so its edit stays.
    let deleted = server.mock("DELETE", edit).expect(0).create();
    command
        .assert()
        .code(1)
        .stderr(predicate::str::contains("play::commit_unknown"))
        .stderr(predicate::str::contains("Google Play did not say whether it took the release: it answered 503"))
        .stderr(predicate::str::contains("the release may be out"));
    for mock in busy {
        mock.assert();
    }
    commit.assert();
    deleted.assert();
}

#[test]
fn submit_android_signs_in_again_before_its_token_ends() {
    let app = laravel_app();
    let mut server = mockito::Server::new();
    let edit = "/androidpublisher/v3/applications/com.acme.app/edits/e";
    // Each token ends in a minute, so each request that needs one gets the next.
    let signed_in = std::sync::atomic::AtomicU32::new(0);
    server
        .mock("POST", "/token")
        .with_body_from_request(move |_| {
            let token = signed_in.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            format!(r#"{{"access_token":"t{token}","expires_in":60}}"#).into()
        })
        .expect(5)
        .create();
    let mut command = play_submission(app.path(), &mut server, b"signed bundle");
    play_upload(&mut server, "e");
    server.mock("PUT", "/session").with_body(r#"{"versionCode":7}"#).create();
    // After the sign-in, the edit, and the start of the upload.
    let after =
        [("PUT", "/tracks/internal", "Bearer t4"), ("POST", ":commit", "Bearer t5")].map(|(method, to, token)| {
            let path = format!("{edit}{to}");
            server.mock(method, path.as_str()).match_header("authorization", token).with_body("{}").create()
        });
    command.assert().success();
    for mock in after {
        mock.assert();
    }
}

#[test]
fn submit_android_uploads_the_newest_bundle_to_the_track() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let home = root.join("home");
    kept_build(root, 6, b"older bundle", |_| {});
    kept_build(root, 7, b"signed bundle", |_| {});
    let run = |server: &str| {
        let mut command = cli(root);
        crate::home(command.args(["submit", "android"]), &home).env("LAIRPORT_GOOGLE_API", server);
        command
    };

    run("http://127.0.0.1:9")
        .assert()
        .code(1)
        .stderr(predicate::str::contains("Google Play needs a service account"))
        .stderr(predicate::str::contains("~/.lairport/google-play.json"));

    save_play_key(&home);

    let mut server = mockito::Server::new();
    let api = "/androidpublisher/v3/applications/com.acme.app";
    let mocks = [
        server
            .mock("POST", "/token")
            .match_body(mockito::Matcher::Regex(
                "grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer&assertion=ey".into(),
            ))
            .with_body(r#"{"access_token":"ya29.token"}"#)
            .create(),
        server
            .mock("POST", format!("{api}/edits").as_str())
            .match_header("authorization", "Bearer ya29.token")
            .with_body(r#"{"id":"edit-1"}"#)
            .create(),
        play_upload(&mut server, "edit-1"),
        server
            .mock("PUT", "/session")
            .match_header("content-range", "bytes 0-12/13")
            .match_body("signed bundle")
            .with_body(r#"{"versionCode":7}"#)
            .create(),
        server
            .mock("PUT", format!("{api}/edits/edit-1/tracks/beta").as_str())
            .match_body(mockito::Matcher::Json(serde_json::json!({
                "track": "beta",
                "releases": [{ "versionCodes": ["7"], "status": "completed" }],
            })))
            .with_body("{}")
            .create(),
        server.mock("POST", format!("{api}/edits/edit-1:commit").as_str()).with_body("{}").create(),
    ];
    run(&server.url())
        .arg("--track")
        .arg("beta")
        .assert()
        .success()
        .stderr(predicate::str::contains("Signing in to Google Play as release@acme.iam.gserviceaccount.com"))
        .stderr(predicate::str::contains("Uploaded 100%."))
        .stderr(predicate::str::contains("Uploaded Acme version code 7 to the beta track on Google Play."));
    for mock in mocks {
        mock.assert();
    }

    // After a rejected review, Play refuses to send changes for review from the API and asks for
    // changesNotSentForReview; the commit is retried with it once (catalog SUB-08).
    let mut server = mockito::Server::new();
    server.mock("POST", "/token").with_body(r#"{"access_token":"t"}"#).create();
    server.mock("POST", format!("{api}/edits").as_str()).with_body(r#"{"id":"e"}"#).create();
    play_upload(&mut server, "e");
    server.mock("PUT", "/session").with_body(r#"{"versionCode":8}"#).create();
    server.mock("PUT", format!("{api}/edits/e/tracks/internal").as_str()).with_body("{}").create();
    let refused = server
        .mock("POST", format!("{api}/edits/e:commit").as_str())
        .match_query(mockito::Matcher::Missing)
        .with_status(400)
        .with_body(r#"{"error":{"code":400,"message":"Changes cannot be sent for review automatically. Please set the query parameter changesNotSentForReview to true."}}"#)
        .create();
    let retried = server
        .mock("POST", format!("{api}/edits/e:commit").as_str())
        .match_query(mockito::Matcher::UrlEncoded("changesNotSentForReview".into(), "true".into()))
        .with_body("{}")
        .create();
    run(&server.url())
        .assert()
        .success()
        .stderr(predicate::str::contains("Uploaded Acme version code 8 to the internal track"))
        .stderr(predicate::str::contains("Send it from Play Console"));
    refused.assert();
    retried.assert();

    // A staged rollout with notes, which go out in the store listing's own language.
    let mut server = mockito::Server::new();
    server.mock("POST", "/token").with_body(r#"{"access_token":"t"}"#).create();
    server.mock("POST", format!("{api}/edits").as_str()).with_body(r#"{"id":"e"}"#).create();
    play_upload(&mut server, "e");
    server.mock("PUT", "/session").with_body(r#"{"versionCode":9}"#).create();
    server.mock("GET", format!("{api}/edits/e/details").as_str()).with_body(r#"{"defaultLanguage":"fr-FR"}"#).create();
    let staged = server
        .mock("PUT", format!("{api}/edits/e/tracks/production").as_str())
        .match_body(mockito::Matcher::Json(serde_json::json!({
            "track": "production",
            "releases": [{
                "versionCodes": ["9"],
                "status": "inProgress",
                "userFraction": 0.2,
                "releaseNotes": [{ "language": "fr-FR", "text": "Plus rapide." }],
            }],
        })))
        .with_body("{}")
        .create();
    server.mock("POST", format!("{api}/edits/e:commit").as_str()).with_body("{}").create();
    run(&server.url())
        .args(["--track", "production", "--rollout", "20%", "--notes", "Plus rapide.", "--force"])
        .assert()
        .success()
        .stderr(predicate::str::contains(
            "version code 9 to the production track on Google Play, rolling out to 20% of users.",
        ));
    staged.assert();

    // The API cannot create apps, so a missing one says where to create it.
    let mut server = mockito::Server::new();
    server.mock("POST", "/token").with_body(r#"{"access_token":"t"}"#).create();
    server
        .mock("POST", format!("{api}/edits").as_str())
        .with_status(404)
        .with_body(r#"{"error":{"code":404,"message":"Package not found: com.acme.app."}}"#)
        .create();
    run(&server.url())
        .assert()
        .code(1)
        .stderr(predicate::str::contains("Google Play could not start an edit (404 Not Found): Package not found"))
        .stderr(predicate::str::contains("create the app in Play Console"));

    // Play's bare FAILED_PRECONDITION, as on a first production release without production access.
    let mut server = mockito::Server::new();
    server.mock("POST", "/token").with_body(r#"{"access_token":"t"}"#).create();
    server
        .mock("POST", format!("{api}/edits").as_str())
        .with_status(400)
        .with_body(r#"{"error":{"code":400,"message":"Precondition check failed.","status":"FAILED_PRECONDITION"}}"#)
        .create();
    run(&server.url())
        .args(["--track", "production", "--force"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("Apply for production"));
}

#[test]
fn credentials_ios_check_signs_in_and_checks_the_app_record() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let home = root.join("home");
    let keys = home.join(".appstoreconnect/private_keys");
    std::fs::create_dir_all(&keys).unwrap();
    let run = |server: &str| {
        let mut command = cli(root);
        crate::home(command.args(["credentials", "ios", "check"]), &home)
            .env("LAIRPORT_APPLE_API", server)
            .env("LAIRPORT_CLOUD_SECOND_MS", "1")
            .env("APPLE_API_KEY", "KEY1234567")
            .env("APPLE_API_ISSUER", "issuer-uuid");
        command
    };

    run("http://127.0.0.1:9")
        .assert()
        .code(1)
        .stderr(predicate::str::contains("the private key for KEY1234567 is not at"))
        .stderr(predicate::str::contains("AuthKey_KEY1234567.p8"));

    // A P-256 key in PKCS#8, like the .p8 App Store Connect downloads.
    let openssl = |args: &[&str], input: &[u8]| {
        use std::io::Write;
        let mut child = std::process::Command::new("openssl")
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .expect("openssl runs");
        child.stdin.take().unwrap().write_all(input).unwrap();
        child.wait_with_output().unwrap().stdout
    };
    let private = openssl(&["genpkey", "-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256"], b"");
    let public = openssl(&["pkey", "-pubout"], &private);
    std::fs::write(keys.join("AuthKey_KEY1234567.p8"), &private).unwrap();

    let mut server = mockito::Server::new();
    let token = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let seen = token.clone();
    // App Store Connect is busy at first, and is asked again.
    let busy = server.mock("GET", "/v1/bundleIds").match_query(mockito::Matcher::Any).with_status(503).create();
    let bundles = server
        .mock("GET", "/v1/bundleIds")
        .match_query(mockito::Matcher::UrlEncoded("filter[identifier]".into(), "com.acme.app".into()))
        .with_body_from_request(move |request| {
            *seen.lock().unwrap() = request.header("authorization")[0].to_str().unwrap().to_owned();
            // The filter also returns identifiers that start with the app's.
            br#"{"data":[{"attributes":{"identifier":"com.acme.app.widget","seedId":"ZZZZZ99999"}},
                         {"attributes":{"identifier":"com.acme.app","seedId":"ABCDE12345"}}]}"#
                .to_vec()
        })
        .expect(2)
        .create();
    let apps = server
        .mock("GET", "/v1/apps")
        .match_query(mockito::Matcher::UrlEncoded("filter[bundleId]".into(), "com.acme.app".into()))
        .with_body(r#"{"data":[]}"#)
        .create();

    // Without a team ID or an app record: the team ID to copy, and where to create the app.
    run(&server.url())
        .assert()
        .code(1)
        .stderr(predicate::str::contains("The key KEY1234567 works."))
        .stderr(predicate::str::contains("com.acme.app is registered to team ABCDE12345."))
        .stderr(predicate::str::contains("Add team_id = \"ABCDE12345\" under [ios]"))
        .stderr(predicate::str::contains("App Store Connect has no app for com.acme.app."));

    // The token is the ES256 JWT App Store Connect expects, signed by the .p8.
    let bearer = token.lock().unwrap().clone();
    let jwt = bearer.strip_prefix("Bearer ").unwrap();
    let header = jsonwebtoken::decode_header(jwt).unwrap();
    assert_eq!((header.alg, header.kid.as_deref()), (jsonwebtoken::Algorithm::ES256, Some("KEY1234567")));
    let mut validation = jsonwebtoken::Validation::new(jsonwebtoken::Algorithm::ES256);
    validation.set_audience(&["appstoreconnect-v1"]);
    validation.set_issuer(&["issuer-uuid"]);
    let claims = jsonwebtoken::decode::<serde_json::Value>(
        jwt,
        &jsonwebtoken::DecodingKey::from_ec_pem(&public).unwrap(),
        &validation,
    )
    .unwrap()
    .claims;
    assert!(claims["exp"].as_u64().unwrap() - claims["iat"].as_u64().unwrap() <= 1200);

    // A team ID in lairport.toml that is not the bundle ID's team is named, with the right one.
    let toml = root.join("lairport.toml");
    let config = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, config.replace("[ios]\n", "[ios]\nteam_id = \"FGHIJ67890\"\n")).unwrap();
    apps.remove();
    server
        .mock("GET", "/v1/apps")
        .match_query(mockito::Matcher::Any)
        .with_body(r#"{"data":[{"attributes":{"bundleId":"com.acme.app","name":"Acme"}}]}"#)
        .create();
    run(&server.url())
        .assert()
        .code(1)
        .stderr(predicate::str::contains(
            "com.acme.app belongs to team ABCDE12345, but ios.team_id in lairport.toml is FGHIJ67890.",
        ))
        .stderr(predicate::str::contains("App Store Connect has the app Acme"));
    busy.assert();
    bundles.assert();

    // A key App Store Connect rejects says what to check.
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/v1/bundleIds")
        .match_query(mockito::Matcher::Any)
        .with_status(401)
        .with_body(r#"{"errors":[{"status":"401","detail":"Provide a properly configured and signed bearer token."}]}"#)
        .create();
    run(&server.url())
        .assert()
        .code(1)
        .stderr(predicate::str::contains("App Store Connect could not read bundle IDs (401 Unauthorized)"))
        .stderr(predicate::str::contains("APPLE_API_ISSUER is the issuer ID"));
}

#[test]
fn doctor_release_checks_what_the_stores_need() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let release = |name: &str| {
        let mut command = cli(root);
        crate::home(command.args(["doctor", "--json", "--release", "--platform", "android"]), &home);
        let output = without_internet(&mut command).output().unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        report["checks"].as_array().unwrap().iter().find(|check| check["name"] == name).cloned()
    };

    let key = release("Android upload key").unwrap();
    assert_eq!(key["status"], "fail");
    assert_eq!(key["fix"], "lairport credentials android create");
    let account = release("Google Play service account").unwrap();
    assert_eq!(account["status"], "fail");
    assert!(account["hint"].as_str().unwrap().contains("google-play.json"));
    assert_eq!(release("server.url").unwrap()["status"], "ok");
    assert_eq!(release("Apple team"), None, "--platform android skips iOS release checks");

    // Google Play rejects targets below API 36.
    let gradle = root.join("apps/native/gen/android/app/build.gradle.kts");
    std::fs::create_dir_all(gradle.parent().unwrap()).unwrap();
    std::fs::write(&gradle, "android {\n    defaultConfig {\n        targetSdk = 34\n    }\n}\n").unwrap();
    assert!(
        release("Android targetSdk").unwrap()["detail"].as_str().unwrap().contains("34, but Google Play requires 36")
    );
    let hint = release("Android targetSdk").unwrap()["hint"].as_str().unwrap().to_owned();
    assert!(hint.contains("set `target_sdk = 36` under [android]"), "{hint}");
    // `android.target_sdk` overrides the template's value, and doctor reads the one that wins.
    let mobile = root.join("lairport.toml");
    let config = std::fs::read_to_string(&mobile).unwrap();
    std::fs::write(&mobile, format!("{config}\n[android]\ntarget_sdk = 36\n")).unwrap();
    cli(root).arg("sync").assert().success();
    assert!(std::fs::read_to_string(&gradle).unwrap().contains("defaultConfig { targetSdk = 36 }"));
    assert_eq!(release("Android targetSdk").unwrap()["status"], "ok");
    std::fs::write(&mobile, config).unwrap();
    std::fs::write(&gradle, "android {\n    defaultConfig {\n        targetSdk = 36\n    }\n}\n").unwrap();
    assert_eq!(release("Android targetSdk").unwrap()["status"], "ok");

    let keys = home.join(".lairport/keystores");
    std::fs::create_dir_all(&keys).unwrap();
    std::fs::write(keys.join("com.acme.app.jks"), "key").unwrap();
    std::fs::write(keys.join("com.acme.app.properties"), key_properties(&keys.join("com.acme.app.jks"))).unwrap();
    std::fs::write(
        home.join(".lairport/google-play.json"),
        r#"{"client_email":"release@acme.iam.gserviceaccount.com","private_key":"-----BEGIN PRIVATE KEY-----","token_uri":"https://oauth2.googleapis.com/token"}"#,
    )
    .unwrap();
    assert_eq!(release("Android upload key").unwrap()["status"], "ok");
    assert_eq!(release("Google Play service account").unwrap()["detail"], "release@acme.iam.gserviceaccount.com");

    // Release builds load server.url, so a local one fails.
    let toml = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    std::fs::write(root.join("lairport.toml"), toml.replace("https://acme.com", "http://localhost:8000")).unwrap();
    assert_eq!(release("server.url").unwrap()["status"], "fail");
    std::fs::write(root.join("lairport.toml"), toml.replace("https://acme.com", "https://192.168.1.20")).unwrap();
    assert_eq!(release("server.url").unwrap()["status"], "fail");

    // The build number, which only the key that `submit` uses can check. The URL above is local, so
    // nothing here asks the internet.
    let unread = release("Build number").unwrap();
    assert_eq!(unread["status"], "warn");
    assert!(unread["detail"].as_str().unwrap().contains("not checked in Google Play"), "{unread}");
    save_play_key(&home);
    let build_number = |codes: &[u64]| {
        let mut server = mockito::Server::new();
        let deleted = play_with_bundles(&mut server, codes, 1);
        let mut command = cli(root);
        crate::home(command.args(["doctor", "--json", "--release", "--platform", "android"]), &home)
            .env("LAIRPORT_GOOGLE_API", server.url());
        let output = command.output().unwrap();
        deleted.assert();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        check(report["checks"].as_array().unwrap(), "Build number").clone()
    };
    let taken = build_number(&[7]);
    assert_eq!(taken["status"], "warn");
    assert_eq!(taken["detail"], "app.build is 1, but Google Play already has build 7; the next free one is 8");
    assert!(taken["hint"].as_str().unwrap().contains("set `build = 8` under [app] in lairport.toml"), "{taken}");
    cli(root).args(["config", "set", "app.build", "8"]).assert().success();
    assert_eq!(build_number(&[7])["detail"], "8 is free in Google Play");

    // `media` plays in a foreground service, which has a form in Play Console.
    assert_eq!(release("Foreground service declaration"), None);
    cli(root).args(["config", "set", "plugins.media", "true"]).assert().success();
    let declaration = release("Foreground service declaration").unwrap();
    assert_eq!(declaration["status"], "warn");
    assert!(declaration["hint"].as_str().unwrap().contains("media/#releasing-to-google-play"), "{declaration}");

    // iOS: what App Store Connect refuses or holds.
    let ios = |name: &str| {
        let mut command = cli(root);
        crate::home(command.args(["doctor", "--json", "--release", "--platform", "ios"]), &home);
        let output = without_internet(&mut command).output().unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        report["checks"].as_array().unwrap().iter().find(|check| check["name"] == name).cloned()
    };
    assert_eq!(ios("Foreground service declaration"), None);
    assert_eq!(ios("Privacy manifest").unwrap()["status"], "ok");
    std::fs::remove_file(root.join("apps/native/PrivacyInfo.xcprivacy")).unwrap();
    let manifest = ios("Privacy manifest").unwrap();
    assert_eq!((&manifest["status"], &manifest["fix"]), (&"fail".into(), &"lairport sync".into()));

    let compliance = ios("Export compliance").unwrap();
    assert_eq!(compliance["status"], "warn");
    assert!(compliance["hint"].as_str().unwrap().contains("`ITSAppUsesNonExemptEncryption = false`"), "{compliance}");
    let toml = std::fs::read_to_string(&mobile).unwrap();
    std::fs::write(&mobile, format!("{toml}\n[ios.info_plist]\nITSAppUsesNonExemptEncryption = false\n")).unwrap();
    assert_eq!(ios("Export compliance").unwrap()["status"], "ok");

    assert_eq!(ios("App ID capabilities"), None);
    let toml = std::fs::read_to_string(&mobile).unwrap();
    std::fs::write(&mobile, format!("{toml}\n[deep_links]\nhosts = [\"acme.com\"]\n")).unwrap();
    let capabilities = ios("App ID capabilities").unwrap();
    assert_eq!(capabilities["status"], "warn");
    assert_eq!(capabilities["detail"], "com.acme.app needs Associated Domains");
}

#[cfg(unix)]
#[test]
fn doctor_release_warns_about_app_review() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let checks = |method: &str| {
        let routes = serde_json::json!([
            { "methods": ["GET", "HEAD"], "uri": "/", "handler": "app::home" },
            { "methods": [method], "uri": "/settings/profile", "handler": "app::profile" },
        ]);
        fake_program(&root.join("bin/cargo"), &format!("echo '{routes}'\n"));
        let mut command = cli(root);
        command.args(["doctor", "--json", "--release", "--platform", "ios"]).env("PATH", root.join("bin"));
        let output = without_internet(&mut command).output().unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        report["checks"].as_array().unwrap().clone()
    };

    let without = checks("PATCH");
    let deletion = check(&without, "Account deletion");
    assert_eq!(deletion["status"], "warn");
    assert!(deletion["detail"].as_str().unwrap().contains("guideline 5.1.1(v)"), "{deletion}");
    assert!(!without.iter().any(|check| check["name"] == "Sign in options"), "the app has no oauth");

    let toml = root.join("lairport.toml");
    let source = std::fs::read_to_string(&toml).unwrap() + "\n[deep_links]\nschemes = [\"acme\"]\n";
    std::fs::write(&toml, source).unwrap();
    cli(root).args(["config", "set", "plugins.oauth", "true"]).assert().success();
    let with = checks("DELETE");
    assert_eq!(check(&with, "Account deletion")["detail"], "DELETE /settings/profile");
    let sign_in = check(&with, "Sign in options");
    assert_eq!(sign_in["status"], "warn");
    assert!(sign_in["detail"].as_str().unwrap().contains("guideline 4.8"), "{sign_in}");
}

#[test]
fn doctor_names_an_unpinned_custom_plugin() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let toml = root.join("lairport.toml");
    let source = std::fs::read_to_string(&toml).unwrap();
    let named = |plugins: &str| {
        std::fs::write(&toml, format!("{source}\n{plugins}")).unwrap();
        project_checks(root).into_iter().find(|check| check["name"] == "Community plugins")
    };

    assert_eq!(named(""), None);
    assert_eq!(named("[plugins.custom.mine]\npath = \"plugins/mine\"\n"), None, "your own code");
    let pinned = "[plugins.custom.hello]\nversion = \"=1.0.0\"\n\n[plugins.custom.other]\ngit = \"https://github.com/acme/other\"\nrev = \"4f2a91c\"\n";
    assert_eq!(named(pinned).unwrap()["status"], "ok");

    let loose = "[plugins.custom.hello]\nversion = \"1.0\"\n\n[plugins.custom.other]\ngit = \"https://github.com/acme/other\"\ntag = \"v1\"\n";
    let warned = named(loose).unwrap();
    assert_eq!(warned["status"], "warn");
    assert_eq!(
        warned["detail"],
        "tauri-plugin-hello 1.0 also takes releases you haven't tested; tauri-plugin-other uses the tag v1, which its author can move"
    );
    std::fs::write(root.join("Cargo.lock"), "[[package]]\nname = \"tauri-plugin-hello\"\nversion = \"1.0.3\"\n")
        .unwrap();
    let hint = named(loose).unwrap()["hint"].as_str().unwrap().to_owned();
    assert!(hint.contains("set `version = \"=1.0.3\"` under [plugins.custom.hello]"), "{hint}");
    assert!(hint.contains("as `rev`, under [plugins.custom.other]"), "{hint}");
}

#[test]
fn doctor_warns_about_tailwind_on_old_iphones() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let minimum = |version: &str| {
        cli(root).args(["config", "set", "ios.minimum_version", version]).assert().success();
        project_checks(root).into_iter().find(|check| check["name"] == "iOS minimum version")
    };
    assert_eq!(minimum("15.0"), None, "the app has no Tailwind CSS");

    let package = std::fs::read_to_string(root.join("package.json")).unwrap();
    let with = |version: &str| {
        let mut package: serde_json::Value = serde_json::from_str(&package).unwrap();
        package["devDependencies"]["tailwindcss"] = version.into();
        std::fs::write(root.join("package.json"), package.to_string()).unwrap();
    };
    with("^3.4.0");
    assert_eq!(minimum("15.0"), None);
    with("^4.3.0");
    let warned = minimum("16.3").unwrap();
    assert_eq!(warned["status"], "warn");
    assert!(warned["hint"].as_str().unwrap().contains("set `minimum_version = \"16.4\"` under [ios]"), "{warned}");
    assert_eq!(minimum("16.4"), None);
}

// Its stand-in rustc is a shell script.
#[cfg(unix)]
#[test]
fn doctor_names_an_old_rust() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let rust = |version: &str| {
        fake_program(&root.join("bin/rustc"), &format!("echo 'rustc {version} (4a4ef493e 2026-03-02)'\n"));
        let mut command = cli(root);
        command.args(["doctor", "--json", "--platform", "android"]).env("PATH", root.join("bin"));
        let report: serde_json::Value = serde_json::from_slice(&command.output().unwrap().stdout).unwrap();
        check(report["checks"].as_array().unwrap(), "Rust version").clone()
    };
    let old = rust("1.94.0");
    assert_eq!(old["status"], "fail");
    assert_eq!(old["detail"], "1.94.0, but your app needs Rust 1.99 or newer");
    assert!(old["hint"].as_str().unwrap().contains("rustup update"), "{old}");
    assert_eq!(rust("1.99.0")["status"], "ok");
    assert_eq!(rust("1.101.0-nightly")["status"], "ok");
}

#[cfg(unix)]
#[test]
fn doctor_release_checks_that_each_app_path_has_a_route() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let toml = root.join("lairport.toml");
    let tabs = "\n[[tabs]]\ntitle = \"Home\"\npath = \"/\"\nicon = \"home\"\n\n[[tabs]]\ntitle = \"Lists\"\npath = \"/home/lists\"\nicon = \"list\"\n";
    std::fs::write(&toml, std::fs::read_to_string(&toml).unwrap() + tabs).unwrap();
    let app_paths = |cargo: &str| {
        fake_program(&root.join("bin/cargo"), cargo);
        let mut command = cli(root);
        command.args(["doctor", "--json", "--release", "--platform", "android"]).env("PATH", root.join("bin"));
        let output = without_internet(&mut command).output().unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        check(report["checks"].as_array().unwrap(), "App paths").clone()
    };
    let routes = |uris: &[&str]| {
        let routes: Vec<_> = uris
            .iter()
            .map(|uri| serde_json::json!({ "methods": ["GET", "HEAD"], "uri": uri, "domain": null, "handler": "app::page", "middleware": [] }))
            .collect();
        format!(
            "[ \"$*\" = 'run -- route:list --json' ] || exit 1\necho 'a log line'\necho '{}'\n",
            serde_json::Value::from(routes)
        )
    };

    assert_eq!(app_paths(&routes(&["/", "/{household}/lists"]))["status"], "ok");

    let warned = app_paths(&routes(&["/", "/lists"]));
    assert_eq!(warned["status"], "warn");
    assert_eq!(warned["detail"], "no GET route on acme.com for /home/lists (tab)");
    assert!(warned["hint"].as_str().unwrap().contains("correct the path in lairport.toml"), "{warned}");

    let skipped = app_paths("exit 101\n");
    assert_eq!(skipped["status"], "warn");
    assert_eq!(skipped["detail"], "not checked, because the app doesn't build or start");
}

/// Cargo can't choose between the members of a virtual workspace, so doctor names the server's.
#[cfg(unix)]
#[test]
fn doctor_runs_the_server_of_a_virtual_workspace() {
    let (_dir, _, root, _) = app_shaped(Shape::Virtual);
    std::fs::write(root.join(".env"), "APP_KEY=\n").unwrap();
    let checks = |cargo: &str| {
        fake_program(&root.join("bin/cargo"), cargo);
        let mut command = cli(&root);
        command.args(["doctor", "--json", "--release", "--platform", "android"]).env("PATH", root.join("bin"));
        let output = without_internet(&mut command).output().unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        report["checks"].as_array().unwrap().clone()
    };
    let works = checks(
        "[ \"$*\" = 'run --manifest-path server/Cargo.toml -- route:list --json' ] || exit 101\n\
         echo '[{\"methods\":[\"GET\"],\"uri\":\"/\",\"domain\":null,\"handler\":\"app::page\"}]'\n",
    );
    assert_eq!(check(&works, "App paths")["status"], "ok", "{works:?}");
    let key = "cargo run --manifest-path server/Cargo.toml -- key:generate";
    assert_eq!(check(&works, "APP_KEY")["fix"], key);

    let broken = checks("exit 101\n");
    let hint = "run `cargo run --manifest-path server/Cargo.toml -- route:list` to see why";
    assert_eq!(check(&broken, "App paths")["hint"], hint);
}

/// What a running `dev` for `platform` leaves on disk: its marker, with process groups by ID and
/// start time, and its lock file, which the caller locks.
fn dev_marker(root: &Path, platform: &str, pid: u32, groups: &[(u32, String)]) -> (PathBuf, std::fs::File) {
    let dir = root.join("target/mobile-build");
    std::fs::create_dir_all(&dir).unwrap();
    let boot = if cfg!(target_os = "macos") {
        let output = std::process::Command::new("sysctl").args(["-n", "kern.bootsessionuuid"]).output().unwrap();
        String::from_utf8(output.stdout).unwrap()
    } else {
        std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap_or_default()
    };
    let groups: Vec<_> =
        groups.iter().map(|(id, started)| serde_json::json!({ "id": id, "started": started })).collect();
    let run = serde_json::json!({ "boot": boot.trim(), "pid": pid, "started": "1", "groups": groups });
    let marker = dir.join(format!("lairport-dev-{platform}.pid"));
    std::fs::write(&marker, run.to_string()).unwrap();
    (marker, std::fs::File::create(dir.join(format!("lairport-dev-{platform}.lock"))).unwrap())
}

#[test]
fn a_second_dev_for_the_same_platform_stops() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let (marker, lock) = dev_marker(root, "android", 4321, &[]);
    let before = std::fs::read(&marker).unwrap();
    fs4::FileExt::lock(&lock).unwrap();

    cli(root)
        .args(["dev", "android", "--no-server"])
        .timeout(std::time::Duration::from_secs(20))
        .assert()
        .code(1)
        .stderr(predicate::str::contains("dev::already_running"))
        .stderr(predicate::str::contains("lairport dev (process 4321) is already running the app"))
        .stderr(predicate::str::contains("stop it with Ctrl+C in its terminal, then run dev again"));
    assert_eq!(std::fs::read(&marker).unwrap(), before, "the first dev keeps its marker");

    // A dry run starts nothing, so it needs no lock.
    cli(root)
        .args(["dev", "android", "--no-server", "--dry-run"])
        .timeout(std::time::Duration::from_secs(20))
        .assert()
        .stderr(predicate::str::contains("already running the app").not());
}

#[cfg(unix)]
#[test]
fn build_stops_at_once_while_dev_runs_the_app() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    // Tauri's dev loop holds Cargo's build lock, so a build alongside it used to wait forever.
    let (_, lock) = dev_marker(root, "android", std::process::id(), &[]);
    fs4::FileExt::lock(&lock).unwrap();
    cli(root)
        .args(["build", "android", "--debug"])
        .timeout(std::time::Duration::from_secs(20))
        .assert()
        .code(1)
        .stderr(predicate::str::contains(format!("lairport dev (process {}) is running the app", std::process::id())))
        .stderr(predicate::str::contains("stop it with Ctrl+C"));
    cli(root)
        .args(["build", "ios", "--simulator"])
        .timeout(std::time::Duration::from_secs(20))
        .assert()
        .stderr(predicate::str::contains("is running the app").not());

    // A dev that crashed left its marker behind, but not its lock, so build goes ahead, even when
    // another process has its ID now.
    fs4::FileExt::unlock(&lock).unwrap();
    cli(root)
        .args(["build", "android", "--debug"])
        .timeout(std::time::Duration::from_secs(20))
        .assert()
        .stderr(predicate::str::contains("is running the app").not());
}

#[cfg(unix)]
#[test]
fn a_killed_dev_leaves_nothing_that_blocks_build_or_dev() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    // What `kill -9` on dev leaves: its marker, a free lock, and a live process group it
    // started, as Tauri's dev loop holding the build lock would be. The group leader exits at once
    // and its sleep is adopted by init, as a killed dev's children are.
    let mut leader = std::process::Command::new("sh");
    leader.args(["-c", "sleep 300 > /dev/null 2>&1 &"]);
    std::os::unix::process::CommandExt::process_group(&mut leader, 0);
    let mut leader = leader.spawn().unwrap();
    let group = leader.id();
    leader.wait().unwrap();
    let group_alive = || {
        std::process::Command::new("kill")
            .args(["-0", "--", &format!("-{group}")])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success()
    };
    assert!(group_alive());
    let (marker, _) = dev_marker(root, "android", std::process::id(), &[(group, "1".to_owned())]);

    cli(root)
        .args(["build", "android", "--debug"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("a lairport dev that was killed left its processes running"))
        .stderr(predicate::str::contains(format!("kill -- -{group}")));
    assert!(group_alive(), "build only says what to stop");

    // The next dev stops them first; its own server then exits at once, ending the run.
    let mut package: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("package.json")).unwrap()).unwrap();
    for script in ["dev:server", "dev:queue", "dev:vite"] {
        package["scripts"][script] = "sh -c 'sleep 300' stub".into();
    }
    package["scripts"]["dev:server"] = "cp target/mobile-build/lairport-dev-web.pid dev.json".into();
    std::fs::write(root.join("package.json"), package.to_string()).unwrap();
    cli(root)
        .args(["dev", "--host", "127.0.0.1", "--port", "18080"])
        .env("APP_KEY", "base64:test")
        .timeout(std::time::Duration::from_secs(30))
        .assert()
        .stderr(predicate::str::contains("Stopped the processes an earlier lairport dev left running."));
    assert!(!group_alive(), "the orphaned group was stopped");
    assert!(!marker.exists());
    let run = std::fs::read_to_string(root.join("dev.json")).unwrap();
    let run: serde_json::Value = serde_json::from_str(&run).unwrap();
    assert_eq!(run["ports"], serde_json::json!([18080, 5173]), "the marker names the ports dev serves on");
}

/// The process groups in the marker of `lairport dev`.
#[cfg(unix)]
fn dev_groups(root: &Path) -> Vec<i32> {
    let run = std::fs::read_to_string(root.join("target/mobile-build/lairport-dev-web.pid")).unwrap_or_default();
    let run: serde_json::Value = serde_json::from_str(&run).unwrap_or_default();
    let groups = run["groups"].as_array().cloned().unwrap_or_default();
    groups.iter().map(|group| group["id"].as_i64().unwrap() as i32).collect()
}

/// `command` ready to start in the background, to interrupt it.
#[cfg(unix)]
fn in_background(command: &Command) -> std::process::Command {
    let mut background = std::process::Command::new(command.get_program());
    background.args(command.get_args()).current_dir(command.get_current_dir().unwrap());
    for (name, value) in command.get_envs() {
        match value {
            Some(value) => background.env(name, value),
            None => background.env_remove(name),
        };
    }
    background.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null());
    background.stderr(std::process::Stdio::null());
    background
}

/// Writes a shell script a test runs in place of a real program.
#[cfg(unix)]
fn fake_program(path: &Path, script: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, format!("#!/bin/sh\n{script}")).unwrap();
    std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
}

/// Waits up to `seconds` for `done`, and returns whether it happened.
#[cfg(unix)]
fn within(seconds: u64, mut done: impl FnMut() -> bool) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    while !done() {
        if std::time::Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    true
}

/// Whether a process, or with a negative ID a process group, still runs.
#[cfg(unix)]
fn runs(id: i32) -> bool {
    // SAFETY: signal 0 only checks that it exists.
    unsafe { libc::kill(id, 0) == 0 }
}

/// Sends `signal` to `child` alone, and returns the code it exits with.
#[cfg(unix)]
fn interrupt(child: &mut std::process::Child, signal: i32) -> Option<i32> {
    // SAFETY: the child is not waited for yet, so its ID is its own.
    unsafe { libc::kill(child.id() as i32, signal) };
    let mut status = None;
    if !within(20, || {
        status = child.try_wait().unwrap();
        status.is_some()
    }) {
        child.kill().unwrap();
        panic!("the command goes on after signal {signal}");
    }
    status.unwrap().code()
}

/// The process ID a fake program wrote to `path` as it started.
#[cfg(unix)]
fn process_id(path: &Path) -> i32 {
    let read = || std::fs::read_to_string(path).ok()?.trim().parse().ok();
    assert!(within(30, || read().is_some()), "{} was never written", path.display());
    read().unwrap()
}

#[cfg(unix)]
#[test]
fn an_interrupt_while_the_emulator_boots_stops_it() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let pid = root.join("emulator.pid");
    std::fs::create_dir_all(root.join("avd")).unwrap();
    std::fs::write(root.join("avd/pixel.ini"), "").unwrap();
    let emulator = format!("echo $$ > '{0}.new' && mv '{0}.new' '{0}'\nexec sleep 300\n", pid.display());
    fake_program(&root.join("sdk/emulator/emulator"), &emulator);
    let adb = root.join("sdk/platform-tools/adb");
    let mut dev = cli(root);
    dev.args(["dev", "android", "--device", "emulator", "--no-server"])
        .env("ANDROID_HOME", root.join("sdk"))
        .env("ANDROID_AVD_HOME", root.join("avd"));

    // Until adb lists it, only a signal reaches the emulator.
    fake_program(&adb, "echo 'List of devices attached'\n");
    for signal in [libc::SIGINT, libc::SIGTERM] {
        let mut child = in_background(&dev).spawn().unwrap();
        let emulator = process_id(&pid);
        assert_eq!(interrupt(&mut child, signal), Some(130));
        assert!(!runs(-emulator), "signal {signal} left the emulator running");
        std::fs::remove_file(&pid).unwrap();
    }

    // Once it does, the emulator is asked to stop, which saves its state.
    let log = root.join("adb.log");
    fake_program(
        &adb,
        &format!(
            "echo \"$*\" >> '{log}'\ncase \"$*\" in\n  \
             devices) echo 'List of devices attached'; [ ! -e '{pid}' ] || printf 'emulator-5554\\tdevice\\n' ;;\n  \
             '-s emulator-5554 emu kill') kill $(cat '{pid}') ;;\nesac\n",
            log = log.display(),
            pid = pid.display()
        ),
    );
    let calls = || std::fs::read_to_string(&log).unwrap_or_default();
    let mut child = in_background(&dev).spawn().unwrap();
    let emulator = process_id(&pid);
    assert!(within(30, || calls().contains("sys.boot_completed")), "adb never listed the emulator: {}", calls());
    assert_eq!(interrupt(&mut child, libc::SIGINT), Some(130));
    assert!(calls().contains("-s emulator-5554 emu kill"), "{}", calls());
    assert!(within(5, || !runs(-emulator)));
}

#[cfg(unix)]
#[test]
fn an_interrupt_while_the_tunnel_opens_stops_it() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let pid = root.join("tunnel.pid");
    fake_program(
        &root.join("bin/cloudflared"),
        &format!(
            "[ \"$1\" != --version ] || exit 0\necho $$ > '{0}.new' && mv '{0}.new' '{0}'\nexec sleep 300\n",
            pid.display()
        ),
    );
    let path = format!("{}:{}", root.join("bin").display(), std::env::var("PATH").unwrap());
    let mut dev = cli(root);
    dev.args(["dev", "--no-server", "--tunnel", "cloudflared"]).env("PATH", path);

    let mut child = in_background(&dev).spawn().unwrap();
    let tunnel = process_id(&pid);
    // Marked before it has an address, so a dev killed here leaves nothing the next one can't stop.
    assert!(within(10, || dev_groups(root) == [tunnel]), "the marker names {:?}", dev_groups(root));
    assert_eq!(interrupt(&mut child, libc::SIGTERM), Some(130));
    assert!(!runs(-tunnel), "the tunnel still runs");
}

/// `lairport dev --tunnel` with a cloudflared that opens a tunnel and then runs `after`, and
/// scripts that run until they are stopped.
#[cfg(unix)]
fn dev_through_a_tunnel(root: &Path, port: &str, after: &str) -> Command {
    let mut package: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("package.json")).unwrap()).unwrap();
    for script in ["dev:server", "dev:queue", "build"] {
        // The shell ignores the --watch that dev adds.
        package["scripts"][script] = "sh -c 'sleep 300' stub".into();
    }
    std::fs::write(root.join("package.json"), package.to_string()).unwrap();
    fake_program(
        &root.join("bin/cloudflared"),
        &format!(
            "[ \"$1\" != --version ] || exit 0\n\
             echo 'INF |  https://calm-river.trycloudflare.com  |'\n\
             echo 'INF Registered tunnel connection connIndex=0'\n{after}\n"
        ),
    );
    let path = format!("{}:{}", root.join("bin").display(), std::env::var("PATH").unwrap());
    let mut dev = cli(root);
    dev.args(["dev", "--tunnel", "cloudflared", "--port", port]).env("PATH", path).env("APP_KEY", "base64:test");
    dev
}

#[cfg(unix)]
#[test]
fn dev_stops_when_its_tunnel_exits() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    // An exit without an error ends the public address too.
    for (after, status) in [("sleep 1; exit 3", "exit status: 3"), ("sleep 1", "exit status: 0")] {
        dev_through_a_tunnel(root, "18084", after)
            .timeout(std::time::Duration::from_secs(60))
            .assert()
            .code(1)
            .stderr(predicate::str::contains(format!("The cloudflared tunnel exited with {status}.")));
    }
    assert!(!root.join("target/mobile-build/lairport-dev-web.pid").exists());
}

#[cfg(unix)]
#[test]
fn the_next_dev_stops_the_tunnel_of_a_killed_one() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let mut killed = in_background(&dev_through_a_tunnel(root, "18085", "exec sleep 300")).spawn().unwrap();
    let started = within(30, || dev_groups(root).len() == 4);
    killed.kill().unwrap();
    killed.wait().unwrap();
    let groups = dev_groups(root);
    let left = groups.iter().filter(|group| runs(-**group)).count();

    let next = dev_through_a_tunnel(root, "18085", "exit 3").timeout(std::time::Duration::from_secs(60)).assert();
    let stopped = !groups.iter().any(|group| runs(-group));
    for group in &groups {
        // SAFETY: a group this test started, which is gone when the test passes.
        unsafe { libc::kill(-group, libc::SIGKILL) };
    }
    assert!(started && left == 4, "the tunnel and three scripts ran: {groups:?}");
    next.code(1).stderr(predicate::str::contains("Stopped the processes an earlier lairport dev left running."));
    assert!(stopped, "some of {groups:?} still run");
}

#[cfg(unix)]
#[test]
fn dev_warns_when_your_own_tunnel_does_not_answer_and_goes_on() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let mut dev = cli(root);
    // `.invalid` never resolves.
    dev.args(["dev", "--no-server", "--port", "18086", "--url", "https://dev.acme.invalid"]);
    let log = root.join("dev.log");
    let mut child = in_background(&dev).stderr(std::fs::File::create(&log).unwrap()).spawn().unwrap();
    let output = || std::fs::read_to_string(&log).unwrap();
    let warned = within(60, || output().contains("Your tunnel at https://dev.acme.invalid"));
    std::thread::sleep(std::time::Duration::from_millis(600));
    let goes_on = child.try_wait().unwrap().is_none();
    let code = interrupt(&mut child, libc::SIGINT);
    assert!(warned, "{}", output());
    assert!(output().contains("forwards to port 18086"), "{}", output());
    assert!(goes_on, "{}", output());
    assert_eq!(code, Some(0));
}

#[cfg(unix)]
#[test]
fn an_interrupt_while_ports_are_forwarded_removes_them() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    fake_program(&root.join("node_modules/.bin/tauri"), "mkdir -p gen/android\necho 'tauri-cli 2.9.0'\n");
    let log = root.join("adb.log");
    // The second forward hangs, as on a phone that was just unplugged.
    fake_program(
        &root.join("sdk/platform-tools/adb"),
        &format!(
            "echo \"$*\" >> '{}'\ncase \"$*\" in\n  \
             devices) printf 'List of devices attached\\nZY22J64W7V\\tdevice\\n' ;;\n  \
             *' reverse tcp:5173 tcp:5173') exec sleep 300 ;;\nesac\n",
            log.display()
        ),
    );
    let mut dev = cli(root);
    dev.args(["dev", "android", "--no-server"])
        .env("ANDROID_HOME", root.join("sdk"))
        .env_remove("BROADCAST_CONNECTION");

    let calls = || std::fs::read_to_string(&log).unwrap_or_default();
    let mut child = in_background(&dev).spawn().unwrap();
    assert!(within(30, || calls().contains("reverse tcp:5173 tcp:5173")), "no forward was set: {}", calls());
    assert_eq!(interrupt(&mut child, libc::SIGINT), Some(130));
    assert!(calls().contains("-s ZY22J64W7V reverse --remove tcp:8080"), "{}", calls());
}

#[cfg(unix)]
#[test]
fn a_stuck_or_refused_usb_forward_stops_dev_with_a_fix() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    fake_program(&root.join("node_modules/.bin/tauri"), "mkdir -p gen/android\necho 'tauri-cli 2.9.0'\n");
    for (reverse, why) in [
        ("exec sleep 300", "did not finish within 10 seconds"),
        ("echo 'adb: error: more than one device' >&2; exit 1", "adb: error: more than one device"),
    ] {
        fake_program(
            &root.join("sdk/platform-tools/adb"),
            &format!(
                "case \"$*\" in\n  devices) printf 'List of devices attached\\nZY22J64W7V\\tdevice\\n' ;;\n  \
                 *' reverse --remove '*) ;;\n  *' reverse tcp:'*) {reverse} ;;\nesac\n"
            ),
        );
        cli(root)
            .args(["dev", "android", "--no-server"])
            .env("ANDROID_HOME", root.join("sdk"))
            .env_remove("BROADCAST_CONNECTION")
            .timeout(std::time::Duration::from_secs(60))
            .assert()
            .code(1)
            .stderr(predicate::str::contains("dev::usb_forward_failed"))
            .stderr(predicate::str::contains(why))
            .stderr(predicate::str::contains("kill-server"));
    }
}

#[cfg(unix)]
#[test]
fn usb_forwards_come_back_after_a_reconnect() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    fake_program(
        &root.join("node_modules/.bin/tauri"),
        "case \"$*\" in *dev*) exec sleep 300 ;; esac\nmkdir -p gen/android\necho 'tauri-cli 2.9.0'\n",
    );
    // Keeps its forwards in a file, and fails while the phone is `away`.
    let (forwards, away) = (root.join("forwards"), root.join("away"));
    fake_program(
        &root.join("sdk/platform-tools/adb"),
        &format!(
            "if [ \"$1\" = devices ]; then printf 'List of devices attached\\nZY22J64W7V\\tdevice\\n'; exit; fi\n\
             if [ -e '{away}' ]; then echo \"adb: device '$2' not found\" >&2; exit 1; fi\n\
             case \"$3 $4\" in\n  \
             'reverse --list') cat '{forwards}' ;;\n  \
             'reverse --remove') sed -i.old \"/ $5 /d\" '{forwards}' ;;\n  \
             'reverse '*) echo \"UsbFfs $4 $5\" >> '{forwards}' ;;\nesac\n",
            away = away.display(),
            forwards = forwards.display()
        ),
    );
    let mut dev = cli(root);
    dev.args(["dev", "android", "--no-server"])
        .env("ANDROID_HOME", root.join("sdk"))
        .env_remove("BROADCAST_CONNECTION");
    let log = root.join("dev.log");
    let mut child = in_background(&dev).stderr(std::fs::File::create(&log).unwrap()).spawn().unwrap();
    let output = || std::fs::read_to_string(&log).unwrap();
    let set = || std::fs::read_to_string(&forwards).unwrap_or_default().lines().count() == 2;
    let restored = |times: usize| within(20, || output().matches("are forwarded again.").count() == times);

    let first = within(30, set);
    // As after `adb reverse --remove-all`, or a cable that was out for a moment.
    std::fs::write(&forwards, "").unwrap();
    let after_removal = restored(1) && set();
    std::fs::write(&away, "").unwrap();
    std::fs::write(&forwards, "").unwrap();
    let said = within(20, || output().contains("ZY22J64W7V disconnected. Reconnect it to go on."));
    // Another round, which says nothing new.
    std::thread::sleep(std::time::Duration::from_secs(4));
    std::fs::remove_file(&away).unwrap();
    let after_reconnect = restored(2) && set();
    let code = interrupt(&mut child, libc::SIGINT);

    assert!(first, "no forward was set: {}", output());
    assert!(after_removal, "{}", output());
    assert!(said, "{}", output());
    assert!(after_reconnect, "{}", output());
    assert_eq!(output().matches("disconnected.").count(), 1, "{}", output());
    assert_eq!(code, Some(0), "{}", output());
    assert_eq!(std::fs::read_to_string(&forwards).unwrap(), "", "the forwards are removed at the end");
}

/// `lairport dev <args> --no-server --dry-run` with a phone called `moto g play - 2024` on USB, an
/// iPhone called `Jane's iPhone`, and the simulators in [`SIMULATORS`].
#[cfg(unix)]
fn dev_beside_phones(root: &Path, args: &[&str]) -> assert_cmd::assert::Assert {
    fake_program(
        &root.join("sdk/platform-tools/adb"),
        "case \"$*\" in\n  \
         devices) printf 'List of devices attached\\nZY22J64W7V\\tdevice\\n' ;;\n  \
         *'getprop ro.product.model') echo 'moto g play - 2024' ;;\n  \
         *) exit 1 ;;\nesac\n",
    );
    cli(root)
        .arg("dev")
        .args(args)
        .args(["--no-server", "--dry-run"])
        .env("ANDROID_HOME", root.join("sdk"))
        .env("ANDROID_AVD_HOME", root.join("avds"))
        .env("LAIRPORT_XCRUN", fake_xcrun(root, &[("Jane's iPhone", "00008110-AA")], &SIMULATORS))
        .env_remove("CARGO_BUILD_BUILD_DIR")
        .env_remove("BROADCAST_CONNECTION")
        .assert()
}

#[cfg(unix)]
#[test]
fn dev_runs_several_platforms_at_one_address() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let config = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    std::fs::write(root.join("lairport.toml"), format!("{config}\n[dev]\nhost = \"192.168.1.20\"\n")).unwrap();
    let output = |args: &[&str]| {
        let assert = dev_beside_phones(root, args).success();
        String::from_utf8(assert.get_output().stderr.clone()).unwrap()
    };
    let build_dir = |platform: &str, args: &str| format!("/target/mobile-build/{platform} {}", tauri(args));

    let local = output(&["android", "desktop"]);
    assert!(local.contains(&build_dir("android", "android dev --config")), "{local}");
    assert!(local.contains(&build_dir("desktop", "dev --config")), "{local}");
    assert!(local.contains("App URL: http://127.0.0.1:8080"), "{local}");
    assert!(local.contains("-s ZY22J64W7V reverse tcp:8080 tcp:8080"), "{local}");
    assert_eq!(local.matches(r#""url":"http://127.0.0.1:8080/""#).count(), 2, "{local}");
    assert!(!local.contains("192.168.1.20"), "{local}");
    let simulator = output(&["ios", "android", "desktop", "--device", "simulator"]);
    assert_eq!(simulator.matches(r#""url":"http://127.0.0.1:8080/""#).count(), 3, "{simulator}");

    // An iPhone needs the network, so every app loads from there, and USB carries nothing.
    let network = output(&["ios", "android"]);
    assert_eq!(network.matches(r#""url":"http://192.168.1.20:8080/""#).count(), 2, "{network}");
    assert!(!network.contains("127.0.0.1"), "{network}");
    assert!(!network.contains(" reverse "), "{network}");

    // One platform keeps the build folder it had.
    let one = output(&["android"]);
    assert!(one.contains(&tauri_in_build_dir("android dev --config")), "{one}");
}

#[cfg(unix)]
#[test]
fn dev_gives_each_device_to_its_platform() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let dev = |args: &[&str]| dev_beside_phones(root, args);

    // In any order, and by part of a name.
    for devices in [["iphone 17 pro", "moto"], ["moto", "iphone 17 pro"]] {
        dev(&["ios", "android", "--device", devices[0], "--device", devices[1]])
            .success()
            .stderr(predicate::str::contains("tauri ios dev 'iPhone 17 Pro' --config"))
            .stderr(predicate::str::contains("-s ZY22J64W7V reverse tcp:8080 tcp:8080"));
    }
    // `p` is in both `iPhone` and `moto g play`, so the other name decides.
    dev(&["ios", "android", "--device", "play", "--device", "mini"])
        .success()
        .stderr(predicate::str::contains("tauri ios dev 'iPad mini' --config"));
    dev(&["ios", "android", "--device", "p"])
        .code(1)
        .stderr(predicate::str::contains("dev::ambiguous_device"))
        .stderr(predicate::str::contains("`p` matches a device for iOS and one for Android"));
    dev(&["ios", "android", "--device", "p", "--device", "iPad mini"])
        .success()
        .stderr(predicate::str::contains("tauri ios dev 'iPad mini' --config"));
    dev(&["ios", "android", "--device", "Pixel 9"])
        .code(1)
        .stderr(predicate::str::contains("dev::unknown_device"))
        .stderr(predicate::str::contains("lairport devices"));
    dev(&["ios", "android", "--device", "iPad mini", "--device", "iPhone 17"])
        .code(1)
        .stderr(predicate::str::contains("dev::too_many_devices"))
        .stderr(predicate::str::contains("`iPad mini` and `iPhone 17` are both for iOS"));
    dev(&["android", "desktop", "--device", "moto", "--device", "ZY22J64W7V"])
        .code(1)
        .stderr(predicate::str::contains("--device is given 2 times for Android"));

    dev(&["android", "desktop", "android"])
        .code(1)
        .stderr(predicate::str::contains("dev::repeated_platform"))
        .stderr(predicate::str::contains("`android` is given more than once"))
        .stderr(predicate::str::contains("run `lairport dev android desktop`"));
}

#[test]
fn port_in_use_by_another_dev_of_this_app_says_how_to_run_both() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = other.local_addr().unwrap().port().to_string();
    let (marker, lock) = dev_marker(root, "android", 4321, &[]);
    fs4::FileExt::lock(&lock).unwrap();
    let dev = |args: &[&str]| {
        cli(root)
            .arg("dev")
            .args(args)
            .args(["--port", &port])
            .timeout(std::time::Duration::from_secs(60))
            .assert()
            .code(1)
            .stderr(predicate::str::contains("dev::port_in_use"))
    };
    // That dev runs with --no-server, so stopping it would not free the port.
    dev(&["desktop"])
        .stderr(predicate::str::contains("or choose another port with --port"))
        .stderr(predicate::str::contains("already runs this app").not());

    let mut run: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&marker).unwrap()).unwrap();
    run["ports"] = serde_json::json!([other.local_addr().unwrap().port(), 5173]);
    std::fs::write(&marker, run.to_string()).unwrap();
    let running = "lairport dev (process 4321) already runs this app.";
    dev(&["desktop"])
        .stderr(predicate::str::contains(running))
        .stderr(predicate::str::contains("Stop it and run `lairport dev android desktop`, or add --no-server"));
    dev(&[])
        .stderr(predicate::str::contains(running))
        .stderr(predicate::str::contains("Stop it, or add --no-server to use its server"));
}

#[cfg(unix)]
#[test]
fn dev_starts_an_app_on_each_platform_and_says_when_each_runs() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    // Each platform's stand-in for Tauri writes a file when it starts, and stays.
    let seen = root.join("seen");
    std::fs::create_dir_all(&seen).unwrap();
    fake_program(
        &root.join("node_modules/.bin/tauri"),
        &format!(
            "case \"$*\" in\n  \
             'android dev'*) echo \"$CARGO_BUILD_BUILD_DIR\" > '{seen}/android'; exec sleep 300 ;;\n  \
             dev*) echo \"$CARGO_BUILD_BUILD_DIR\" > '{seen}/desktop'\n    \
             echo '    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.00s' >&2\n    \
             echo '     Running `target/debug/native`' >&2\n    \
             exec sleep 300 ;;\nesac\nmain=gen/android/app/src/main/java/com/acme/app\nmkdir -p $main\n\
             echo 'class MainActivity : TauriActivity() {{' > $main/MainActivity.kt\necho 'tauri-cli 2.13.0'\n",
            seen = seen.display()
        ),
    );
    // The phone gets the app once its Tauri has started.
    fake_program(
        &root.join("sdk/platform-tools/adb"),
        &format!(
            "case \"$*\" in\n  \
             devices) printf 'List of devices attached\\nZY22J64W7V\\tdevice\\n' ;;\n  \
             *'getprop ro.product.model') echo 'moto g play - 2024' ;;\n  \
             *'dumpsys package'*) [ -e '{seen}/android' ] && printf \"Package [$6]\\n versionCode=1 \\n pkgFlags=[ DEBUGGABLE ]\\n lastUpdateTime=now\\n\" ;;\n  \
             *pidof*) echo 77 ;;\nesac\nexit 0\n",
            seen = seen.display()
        ),
    );
    let mut dev = cli(root);
    dev.args(["dev", "android", "desktop", "--no-server", "--port", "18091"])
        .env("ANDROID_HOME", root.join("sdk"))
        .env_remove("CARGO_BUILD_BUILD_DIR")
        .env_remove("BROADCAST_CONNECTION");
    let output = dev_until(root, &dev, "Acme is running on moto g play - 2024.");
    if output.contains("native::desktop_prerequisites") {
        return;
    }
    assert!(output.contains("Acme is running on moto g play - 2024."), "{output}");
    assert!(output.contains("Acme is running in a window."), "{output}");
    let missing = "MainActivity.kt has no `super.onCreate(savedInstanceState)`, so Lairport can't add its lines there";
    assert_eq!(output.matches(missing).count(), 1, "a changed template warns once: {output}");
    assert_eq!(output.matches("Press Ctrl+C to stop.").count(), 1, "the addresses come once: {output}");
    for platform in ["android", "desktop"] {
        let dir = std::fs::read_to_string(seen.join(platform)).unwrap();
        assert!(dir.trim().ends_with(&format!("target/mobile-build/{platform}")), "{dir}");
        assert!(!root.join(format!("target/mobile-build/lairport-dev-{platform}.pid")).exists());
    }
}

/// Runs `dev` until its output has `last` or it exits, for at most 60 seconds, and returns the output.
#[cfg(unix)]
fn dev_until(root: &Path, dev: &Command, last: &str) -> String {
    let log = root.join("dev.log");
    let mut child = in_background(dev).stderr(std::fs::File::create(&log).unwrap()).spawn().unwrap();
    let output = || std::fs::read_to_string(&log).unwrap();
    within(60, || output().contains(last) || child.try_wait().unwrap().is_some());
    if child.try_wait().unwrap().is_none() {
        interrupt(&mut child, libc::SIGINT);
    }
    output()
}

#[cfg(unix)]
#[test]
fn dev_desktop_says_the_app_runs_only_once_cargo_starts_it() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    fake_program(
        &root.join("node_modules/.bin/tauri"),
        "case \"$*\" in dev*) ;; *) echo 'tauri-cli 2.13.0'; exit ;; esac\n\
         echo '     Running DevCommand (`cargo  run --no-default-features --color always --`)' >&2\n\
         sleep 2\n\
         echo '   Compiling native v0.1.0' >&2\n\
         echo '    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.00s' >&2\n\
         echo '     Running `target/debug/native`' >&2\n\
         exec sleep 300\n",
    );
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    drop(listener);
    let mut package: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("package.json")).unwrap()).unwrap();
    for script in ["dev:server", "dev:queue", "dev:vite"] {
        // The shell ignores the --host and --port that dev adds.
        package["scripts"][script] = "sh -c 'sleep 300' stub".into();
    }
    package["scripts"]["dev:server"] =
        "node -e 'require(\"net\").createServer().listen(process.env.SERVER_PORT, \"127.0.0.1\")'".into();
    std::fs::write(root.join("package.json"), package.to_string()).unwrap();

    let name = "Acme";
    let mut dev = cli(root);
    dev.args(["dev", "desktop", "--port", &port]).env("APP_KEY", "base64:test");
    let output = dev_until(root, &dev, "Press Ctrl+C to stop.");
    // Linux needs WebKitGTK for the desktop app, which not every machine that runs the tests has.
    if output.contains("native::desktop_prerequisites") {
        return;
    }
    let at = |text: &str| output.find(text).unwrap_or_else(|| panic!("no `{text}` in:\n{output}"));
    let waiting = at(&format!("The server is ready. {name} opens in a window once the build finishes."));
    assert!(waiting < at("Compiling native"), "{output}");
    assert!(at("Finished `dev`") < at(&format!("{name} is running in a window.")), "{output}");
    assert_eq!(output.matches("is running").count(), 1, "{output}");

    // Your own server may not run yet, so dev doesn't say that it is ready.
    let mut dev = cli(root);
    dev.args(["dev", "desktop", "--no-server", "--port", &port]);
    let output = dev_until(root, &dev, "Press Ctrl+C to stop.");
    assert!(output.contains(&format!("{name} opens in a window once the build finishes.")), "{output}");
    assert!(!output.contains("The server is ready."), "{output}");
}

#[cfg(unix)]
#[test]
fn dev_on_the_network_says_who_can_open_the_app() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let mut dev = cli(root);
    dev.args(["dev", "--no-server", "--host", "192.168.1.20", "--port", "18093"]);
    let output = dev_until(root, &dev, "Press Ctrl+C to stop.");
    assert!(
        output.contains("Anyone on this network can open the app and its frontend files while dev runs."),
        "{output}"
    );
}

#[cfg(unix)]
#[test]
fn dev_says_that_a_loopback_host_is_only_on_this_computer() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    for host in ["127.0.0.1", "localhost", "::1"] {
        let mut dev = cli(root);
        dev.args(["dev", "--no-server", "--host", host, "--port", "18094"]);
        let output = dev_until(root, &dev, "Press Ctrl+C to stop.");
        assert!(output.contains("is running on this computer."), "{host}: {output}");
        for network in ["on your network", "Anyone on this network", "firewall", "the same network", "Scan with"] {
            assert!(!output.contains(network), "{host}: {output}");
        }
    }
}

#[cfg(unix)]
#[test]
fn dev_prints_one_qr_code_and_a_link_for_preview_testers() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let mut dev = cli(root);
    dev.args(["dev", "--no-server", "--host", "192.168.1.20", "--port", "18087"]);
    let output = dev_until(root, &dev, "Press Ctrl+C to stop.");
    let blocks = |line: &str| line.contains(['\u{2580}', '\u{2584}', '\u{2588}']);
    let lines: Vec<&str> = output.lines().collect();
    let codes = lines.iter().enumerate().filter(|(at, line)| blocks(line) && !blocks(lines[at - 1])).count();
    assert_eq!(codes, 1, "{output}");
    assert!(
        output.contains(
            "invited tester of Lairport Preview, open this link on your Android phone: \
             https://preview.lairport.app/open?url=http%3A%2F%2F192.168.1.20%3A18087"
        ),
        "{output}"
    );
}

#[test]
fn port_in_use_on_127_0_0_1_stops_dev_and_names_the_program() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = other.local_addr().unwrap().port().to_string();
    let dev = cli(root).args(["dev", "--port", &port]).timeout(std::time::Duration::from_secs(60)).assert();
    let dev = dev
        .code(1)
        .stderr(predicate::str::contains("dev::port_in_use"))
        .stderr(predicate::str::contains(format!("port {port} for the Laravel Rust server is already in use")));
    // `ss` and `lsof` say who has it; Windows has neither.
    if cfg!(unix) {
        dev.stderr(predicate::str::contains(format!("(pid {})", std::process::id())));
    }
}

#[cfg(unix)]
#[test]
fn closing_the_terminal_stops_every_dev_process() {
    use std::os::fd::{FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;

    let app = laravel_app();
    let root = app.path();
    init(root);
    let mut package: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("package.json")).unwrap()).unwrap();
    for script in ["dev:server", "dev:queue", "dev:vite"] {
        // The shell ignores the --host and --port that dev adds. Silent, as output that nobody reads
        // would end it anyway.
        package["scripts"][script] = "sh -c 'sleep 300' stub".into();
    }
    std::fs::write(root.join("package.json"), package.to_string()).unwrap();
    let mut dev = cli(root);
    dev.args(["dev", "--host", "127.0.0.1", "--port", "18083"]).env("APP_KEY", "base64:test");

    let (mut terminal, mut inside) = (0, 0);
    let none = std::ptr::null_mut();
    // SAFETY: openpty writes both descriptors, and takes null for a name and settings it leaves out.
    let opened = unsafe { libc::openpty(&mut terminal, &mut inside, none, none.cast(), none.cast()) };
    assert_eq!(opened, 0);
    // SAFETY: openpty has just opened both, and nothing else owns them.
    let (terminal, inside_fd) = unsafe { (OwnedFd::from_raw_fd(terminal), OwnedFd::from_raw_fd(inside)) };
    // Tests on other threads start programs too, which must not keep this terminal open.
    // SAFETY: both descriptors are open.
    unsafe {
        libc::fcntl(std::os::fd::AsRawFd::as_raw_fd(&terminal), libc::F_SETFD, libc::FD_CLOEXEC);
        libc::fcntl(inside, libc::F_SETFD, libc::FD_CLOEXEC);
    }
    let mut dev = in_background(&dev);
    // SAFETY: login_tty makes only system calls that are safe between fork and exec.
    unsafe {
        dev.pre_exec(move || match libc::login_tty(inside) {
            0 => Ok(()),
            _ => Err(std::io::Error::last_os_error()),
        });
    }
    let mut child = dev.spawn().unwrap();
    drop(inside_fd);

    let marker = root.join("target/mobile-build/lairport-dev-web.pid");
    let started = within(30, || dev_groups(root).len() == 3);
    let groups = dev_groups(root);
    drop(terminal);

    let stopped = within(10, || child.try_wait().unwrap().is_some() && !groups.iter().any(|group| runs(-group)));
    for group in &groups {
        // SAFETY: a group this test started, which is gone when the test passes.
        unsafe { libc::kill(-group, libc::SIGKILL) };
    }
    let _ = child.kill();
    assert!(started, "dev started {groups:?}");
    assert!(stopped, "some of {groups:?} outlived the terminal");
    assert!(!marker.exists(), "the marker is gone");
}

#[test]
fn android_studios_default_sdk_works_without_android_home() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    // Android Studio's default folder, in LOCALAPPDATA on Windows, with an NDK in it (catalog DOC-01).
    let home = root.join("home");
    let sdk = home.join(if cfg!(target_os = "macos") { "Library/Android/sdk" } else { "Android/Sdk" });
    let ndk = sdk.join("ndk").join("29.0.13846066");
    std::fs::create_dir_all(&ndk).unwrap();

    crate::home(cli(root).args(["dev", "android", "--dry-run", "--host", "192.168.1.20"]), &home)
        .env("LOCALAPPDATA", &home)
        .assert()
        .success()
        .stderr(predicate::str::contains(format!("ANDROID_HOME={}", printed(&sdk))))
        .stderr(predicate::str::contains(format!("NDK_HOME={}", printed(&ndk))));
}

#[test]
fn changing_app_id_remakes_the_android_project() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    // An Android project made for the first app.id.
    let activity = root.join("apps/native/gen/android/app/src/main/java/com/acme/app/MainActivity.kt");
    std::fs::create_dir_all(activity.parent().unwrap()).unwrap();
    std::fs::write(&activity, "class MainActivity : TauriActivity()\n").unwrap();
    stamp(root, "android", serde_json::json!({ "tauri": "2.13.0", "app_id": "com.acme.app" }));
    let dry_run = || {
        let mut command = cli(root);
        command.args(["build", "android", "--debug", "--dry-run"]);
        command
    };
    dry_run().assert().success().stderr(predicate::str::contains("android init").not());

    // Its MainActivity.kt now sits under the old ID, where sync no longer looks (catalog SET-08).
    let toml = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    std::fs::write(root.join("lairport.toml"), toml.replace("com.acme.app", "com.acme.notes")).unwrap();
    dry_run()
        .assert()
        .success()
        .stderr(predicate::str::contains("remove apps/native/gen/android, which was made for another app.id"))
        .stderr(predicate::str::contains("android init --ci"));
}

#[cfg(unix)]
#[test]
fn a_tauri_upgrade_remakes_the_android_project() {
    use std::os::unix::fs::PermissionsExt;

    let app = laravel_app();
    let root = app.path();
    init(root);
    let bin = root.join("node_modules/.bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(root.join("sdk/platform-tools")).unwrap();
    let install = |version: &str| {
        let script = format!(
            r#"#!/bin/sh
main=gen/android/app/src/main/java/com/acme/app
case "$*" in
  --version) echo "tauri-cli {version}" ;;
  "android init"*) mkdir -p $main && printf 'class MainActivity : TauriActivity() {{\n    super.onCreate(savedInstanceState)\n}}\n' > $main/MainActivity.kt
    {ANDROID_PROJECT} ;;
  "android build"*) mkdir -p gen/android/app/build/outputs/apk/universal/debug
    echo debug > gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk ;;
esac
"#
        );
        std::fs::write(bin.join("tauri"), script).unwrap();
        std::fs::set_permissions(bin.join("tauri"), std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    let build = |args: &[&str]| {
        let mut command = cli(root);
        command.args(["build", "android", "--debug", "--apk"]).args(args).env("ANDROID_HOME", root.join("sdk"));
        command.assert().success()
    };
    let record = root.join("apps/native/gen/android/.lairport-project.json");
    let made_with = || std::fs::read_to_string(&record).unwrap();

    install("2.12.1");
    build(&[]);
    assert_eq!(made_with(), "{\"tauri\":\"2.12.1\",\"app_id\":\"com.acme.app\"}\n");
    build(&["--dry-run"]).stderr(predicate::str::contains("android init").not());

    install("2.13.0");
    build(&["--dry-run"])
        .stderr(predicate::str::contains("remove apps/native/gen/android, which was made by another Tauri CLI version"))
        .stderr(predicate::str::contains("android init --ci"));
    assert!(made_with().contains("2.12.1"), "--dry-run changes nothing");
    build(&[]).stderr(predicate::str::contains("was made by another Tauri CLI version. Recreating it"));
    assert!(made_with().contains("2.13.0"));

    // A project from a CLI that wrote no record is made again once.
    std::fs::remove_file(&record).unwrap();
    build(&[]).stderr(predicate::str::contains("does not say which Tauri CLI version made it"));
    build(&[]).stderr(predicate::str::contains("Recreating it").not());
}

#[test]
fn an_old_xcode_project_is_kept_aside() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let apple = xcode_project(root);
    std::fs::create_dir_all(apple.join("build")).unwrap();
    let dry_run = || cli(root).args(["build", "ios", "--dry-run", "--", "--no-sign"]).assert().success();
    dry_run()
        .stderr(predicate::str::contains(
            "move apps/native/gen/apple, which does not say which Tauri CLI version made it, to target/lairport/replaced",
        ))
        .stderr(predicate::str::contains("ios init --ci"))
        .stderr(predicate::str::contains("cd apps/native/gen/apple && xcodegen generate"));
    assert!(apple.exists());

    append(&apple.join("project.yml"), "# mine\n");
    cli(root)
        .args(["sync", "--fresh"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Moved apps/native/gen/apple to target/lairport/replaced/apple."));
    let kept = root.join("target/lairport/replaced/apple");
    assert!(std::fs::read_to_string(kept.join("project.yml")).unwrap().contains("# mine"));
    assert!(!apple.exists());
    assert!(!kept.join("build").exists(), "its build output is not kept");
    dry_run().stderr(predicate::str::contains("move apps/native/gen/apple").not());
}

#[test]
fn a_changed_project_yml_reaches_the_xcode_project() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let apple = xcode_project(root);
    let toml = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    let minimum =
        toml.lines().find_map(|line| line.strip_prefix("minimum_version = ")).map(|text| text.trim_matches('"'));
    let hash = |text: &[u8]| -> String {
        use sha2::Digest as _;
        sha2::Sha256::digest(text).iter().map(|byte| format!("{byte:02x}")).collect()
    };
    cli(root).arg("sync").assert().success();
    let project = hash(&std::fs::read(apple.join("project.yml")).unwrap());
    let made_with = serde_json::json!({
        "tauri": "2.13.0", "app_id": "com.acme.app", "minimum": minimum.unwrap_or("15.0"), "project": project,
    });
    stamp(root, "apple", made_with);
    std::fs::create_dir_all(apple.join("acme-app.xcodeproj")).unwrap();
    let pbxproj = apple.join("acme-app.xcodeproj/project.pbxproj");
    let dry_run = || cli(root).args(["build", "ios", "--dry-run", "--", "--no-sign"]).assert().success();

    std::fs::write(&pbxproj, "").unwrap();
    dry_run().stderr(predicate::str::contains("xcodegen generate"));
    std::fs::write(&pbxproj, "PrivacyInfo.xcprivacy in Resources").unwrap();
    dry_run().stderr(predicate::str::contains("xcodegen").not()).stderr(predicate::str::contains("ios init").not());

    std::fs::write(root.join("lairport.toml"), toml.replace("[ios]\n", "[ios]\nipad = false\n")).unwrap();
    dry_run().stderr(predicate::str::contains("xcodegen generate"));
    cli(root).arg("sync").assert().success();
    dry_run().stderr(predicate::str::contains("xcodegen generate"));
}

#[cfg(unix)]
#[test]
fn sync_fresh_removes_gen_and_keeps_tracked_files() {
    let app = committed_app_with_a_tauri_that("true");
    let root = app.path();
    for project in ["android/app/build", "apple/build"] {
        std::fs::create_dir_all(root.join("apps/native/gen").join(project)).unwrap();
    }
    let fresh = || {
        let mut command = cli(root);
        command.args(["sync", "--fresh"]);
        command
    };
    fresh().arg("--check").assert().code(2);

    let (_, lock) = dev_marker(root, "android", 4321, &[]);
    fs4::FileExt::lock(&lock).unwrap();
    fresh().assert().failure().stderr(predicate::str::contains("sync::dev_running"));
    assert!(root.join("apps/native/gen/apple").exists() && root.join("apps/native/gen/android").exists());
    drop(lock);

    fresh().assert().success().stderr(predicate::str::contains(
        "Removed apps/native/gen/android. The next `lairport dev android` or `lairport build android` makes it again.",
    ));
    assert!(!root.join("apps/native/gen/apple").exists() && !root.join("apps/native/gen/android").exists());
    assert_eq!(git_status(root), "");
}

#[test]
fn the_first_android_project_gets_the_insets_block() {
    let app = laravel_app();
    let root = app.path();
    cli(root)
        .args(["init", "--yes", "--no-install", "--name", "Field Notes", "--id", "test.acme.fieldnotes"])
        .args(["--url", "https://fieldnotes.acme.test"])
        .assert()
        .success();
    // What `tauri android init` (Tauri CLI 2.13) writes on the first build, after init's sync ran
    // with no Android project to patch.
    let activity = root.join("apps/native/gen/android/app/src/main/java/test/acme/fieldnotes/MainActivity.kt");
    std::fs::create_dir_all(activity.parent().unwrap()).unwrap();
    std::fs::write(
        &activity,
        "package test.acme.fieldnotes\n\nimport android.os.Bundle\nimport androidx.activity.enableEdgeToEdge\n\nclass MainActivity : TauriActivity() {\n  override fun onCreate(savedInstanceState: Bundle?) {\n    enableEdgeToEdge()\n    super.onCreate(savedInstanceState)\n  }\n}\n",
    )
    .unwrap();

    cli(root).arg("sync").assert().success();

    let patched = std::fs::read_to_string(&activity).unwrap();
    assert!(patched.contains("setOnApplyWindowInsetsListener"), "{patched}");
    assert!(activity.with_file_name("LairportPlugin.kt").exists());
    cli(root).args(["sync", "--check"]).assert().success();
}

#[cfg(unix)]
#[test]
fn a_changed_tauri_template_warns_and_stops_a_build() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    // A Tauri CLI whose MainActivity.kt calls `super.onCreate` in another way.
    fake_program(
        &root.join("node_modules/.bin/tauri"),
        &format!(
            "main=gen/android/app/src/main/java/com/acme/app\ncase \"$*\" in\n  \
             --version) echo 'tauri-cli 2.19.0' ;;\n  \
             'android init'*) mkdir -p $main\n    \
             printf 'class MainActivity : TauriActivity() {{\\n    super.onCreate(state)\\n}}\\n' > $main/MainActivity.kt\n    \
             {ANDROID_PROJECT} ;;\n  \
             'android build'*) touch built ;;\nesac\n"
        ),
    );
    std::fs::create_dir_all(root.join("sdk/platform-tools")).unwrap();
    cli(root)
        .args(["build", "android", "--debug"])
        .env("ANDROID_HOME", root.join("sdk"))
        .assert()
        .code(1)
        .stderr(predicate::str::contains("native::template_changed"))
        .stderr(predicate::str::contains("the Android project from tauri-cli 2.19.0"))
        .stderr(predicate::str::contains("com/acme/app/MainActivity.kt has no `super.onCreate(savedInstanceState)`"));
    assert!(!root.join("apps/native/built").exists(), "the build itself never starts");

    let missing = "MainActivity.kt has no `super.onCreate(savedInstanceState)`, so Lairport can't add its lines there";
    for args in [&["sync"][..], &["sync", "--check"]] {
        cli(root).args(args).assert().success().stderr(predicate::str::contains(missing).count(1));
    }
    let check = doctor_check(root, "Android project");
    assert_eq!(check["status"], "warn", "{check}");
    assert!(check["detail"].as_str().unwrap().contains("super.onCreate(savedInstanceState)"), "{check}");

    // A template that keeps MainActivity.kt in another folder is no other than a changed line.
    let main = root.join("apps/native/gen/android/app/src/main");
    std::fs::rename(main.join("java"), main.join("kotlin")).unwrap();
    let missing = "apps/native/gen/android has no `app/src/main/java/com/acme/app/MainActivity.kt`";
    for args in [&["sync"][..], &["sync", "--check"]] {
        cli(root).args(args).assert().success().stderr(predicate::str::contains(missing).count(1));
    }
}

#[cfg(unix)]
#[test]
fn a_build_stops_without_the_kotlin_plugin_that_screens_need() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    cli(root).args(["install", "native-screens"]).assert().success();
    fake_program(
        &root.join("node_modules/.bin/tauri"),
        &format!(
            "main=gen/android/app/src/main/java/com/acme/app\ncase \"$*\" in\n  \
             --version) echo 'tauri-cli 2.19.0' ;;\n  \
             'android init'*) mkdir -p $main\n    \
             printf 'class MainActivity : TauriActivity() {{\\n    super.onCreate(savedInstanceState)\\n}}\\n' > $main/MainActivity.kt\n    \
             {ANDROID_PROJECT} ;;\nesac\n"
        ),
    );
    std::fs::create_dir_all(root.join("sdk/platform-tools")).unwrap();
    cli(root)
        .args(["build", "android", "--debug"])
        .env("ANDROID_HOME", root.join("sdk"))
        .assert()
        .code(1)
        .stderr(predicate::str::contains("native::template_changed"))
        .stderr(predicate::str::contains("tauri-cli 2.19.0: apps/native/gen/android/build.gradle.kts has no `classpath(\"org.jetbrains.kotlin:kotlin-gradle-plugin:`"));
}

#[test]
fn sync_leaves_an_android_file_with_a_broken_block_alone() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let main = root.join("apps/native/gen/android/app/src/main");
    let manifest = main.join("AndroidManifest.xml");
    std::fs::create_dir_all(&main).unwrap();
    std::fs::write(&manifest, include_str!("../../config/tests/AndroidManifest.xml")).unwrap();
    edit_config(root, "[plugins]\n", "[android.meta_data]\n\"com.acme.KEY\" = \"1\"\n\n[plugins]\n");
    cli(root).arg("sync").assert().success();

    let synced = std::fs::read_to_string(&manifest).unwrap();
    let broken = synced.replacen("<!-- end lairport -->", "", 1);
    assert_ne!(synced, broken);
    std::fs::write(&manifest, &broken).unwrap();
    cli(root)
        .arg("sync")
        .assert()
        .code(1)
        .stderr(predicate::str::contains("sync::broken_block"))
        .stderr(predicate::str::contains("AndroidManifest.xml has lost the `end lairport` line"))
        .stderr(predicate::str::contains("delete apps/native/gen/android"));
    assert_eq!(std::fs::read_to_string(&manifest).unwrap(), broken);
}

#[test]
fn an_apps_own_android_entries_come_and_go_with_its_files() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let own = root.join("resources/native/android");
    std::fs::create_dir_all(&own).unwrap();

    // Without an Android project too, a file that can't go in stops `sync`.
    std::fs::write(own.join("manifest.xml"), "<manifest>\n<service>\n</manifest>\n").unwrap();
    cli(root)
        .arg("sync")
        .assert()
        .code(1)
        .stderr(predicate::str::contains("sync::invalid_android_manifest"))
        .stderr(predicate::str::contains("resources/native/android/manifest.xml is not a valid Android manifest"));
    std::fs::remove_file(own.join("manifest.xml")).unwrap();
    std::fs::write(own.join("build.gradle.kts"), "import com.acme.Sdk\n").unwrap();
    cli(root)
        .arg("sync")
        .assert()
        .code(1)
        .stderr(predicate::str::contains("sync::gradle_import"))
        .stderr(predicate::str::contains("resources/native/android/build.gradle.kts:1 imports `com.acme.Sdk`"));
    std::fs::remove_file(own.join("build.gradle.kts")).unwrap();

    let main = root.join("apps/native/gen/android/app/src/main");
    let (manifest, gradle) =
        (main.join("AndroidManifest.xml"), root.join("apps/native/gen/android/app/build.gradle.kts"));
    std::fs::create_dir_all(&main).unwrap();
    std::fs::write(&manifest, include_str!("../../config/tests/AndroidManifest.xml")).unwrap();
    std::fs::write(&gradle, "android {\n}\n").unwrap();
    cli(root).arg("sync").assert().success();
    let read = || [&manifest, &gradle].map(|path| std::fs::read_to_string(path).unwrap());
    let without = read();

    std::fs::write(
        own.join("manifest.xml"),
        r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android" xmlns:tools="http://schemas.android.com/tools">
    <uses-permission android:name="com.acme.READ" tools:node="replace" />
    <application>
        <service android:name=".Sync" android:exported="false" />
    </application>
</manifest>
"#,
    )
    .unwrap();
    std::fs::write(own.join("build.gradle.kts"), "dependencies {\n    implementation(\"com.acme:sdk:1.0.0\")\n}\n")
        .unwrap();
    cli(root).arg("sync").assert().success();
    cli(root).arg("sync").assert().success().stderr(predicate::str::contains("Native files are already up to date."));
    let [xml, kotlin] = read();
    let at = |text: &str| {
        assert_eq!(xml.matches(text).count(), 1, "{text}:\n{xml}");
        xml.find(text).unwrap()
    };
    let permission = r#"<uses-permission xmlns:tools="http://schemas.android.com/tools" android:name="com.acme.READ" tools:node="replace" />"#;
    assert!(at(permission) < at("<application") && at("<application") < at(r#"<service android:name=".Sync""#));
    assert_eq!(kotlin.matches("com.acme:sdk:1.0.0").count(), 1, "{kotlin}");

    std::fs::remove_dir_all(&own).unwrap();
    cli(root).arg("sync").assert().success();
    assert_eq!(read(), without);
}

#[test]
fn an_apps_own_offline_page_replaces_the_generated_one() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let generated = std::fs::read_to_string(root.join("apps/native/offline.html")).unwrap();
    assert!(generated.contains("will continue when you're connected again"));

    // [splash]'s colors reach the app's own page as CSS variables, before its own styles.
    let config = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    std::fs::write(
        root.join("lairport.toml"),
        format!("{config}\n[splash]\nbackground = \"#F5E6CC\"\ndark_background = \"#101820\"\n"),
    )
    .unwrap();
    let own = "<!doctype html>\n<HTML><Head><style>body { background: var(--lairport-background); }</style></Head><body><h1>Back soon</h1></body></HTML>";
    std::fs::write(root.join("resources/native/offline.html"), own).unwrap();
    cli(root).args(["sync", "--check"]).assert().failure();
    cli(root).args(["sync"]).assert().success();
    let bundled = std::fs::read_to_string(root.join("apps/native/offline.html")).unwrap();
    let colors = bundled.find("--lairport-background: #F5E6CC;").expect(&bundled);
    assert!(bundled.contains("--lairport-dark-background: #101820;"), "{bundled}");
    assert!(bundled.find("<Head>").unwrap() < colors && colors < bundled.find("<style>body").unwrap(), "{bundled}");
    assert!(bundled.contains("<h1>Back soon</h1>"));
    assert_eq!(
        std::fs::read_to_string(root.join("resources/native/offline.html")).unwrap(),
        own,
        "the app's own file stays as it is"
    );
    cli(root).args(["sync", "--check"]).assert().success();
}

#[test]
fn android_meta_data_fills_in_variables_from_the_environment_and_env() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    // The Android project as `cargo tauri android init` leaves it.
    let manifest = root.join("apps/native/gen/android/app/src/main/AndroidManifest.xml");
    std::fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    std::fs::write(&manifest, include_str!("../../config/tests/AndroidManifest.xml")).unwrap();
    let mobile = root.join("lairport.toml");
    let config = std::fs::read_to_string(&mobile).unwrap();
    std::fs::write(
        &mobile,
        format!("{config}\n[android.meta_data]\n\"com.google.android.geo.API_KEY\" = \"${{GOOGLE_MAPS_KEY}}\"\n"),
    )
    .unwrap();

    // Without the variable, only Android work stops. `sync` leaves the manifest alone, and writes the rest.
    let before = std::fs::read_to_string(&manifest).unwrap();
    cli(root)
        .arg("sync")
        .env_remove("GOOGLE_MAPS_KEY")
        .assert()
        .success()
        .stderr(predicate::str::contains(
            "`android.meta_data` in lairport.toml uses `GOOGLE_MAPS_KEY`, which is not set. The Android app won't build until you add `GOOGLE_MAPS_KEY=` to .env, or set it in the environment.",
        ));
    assert_eq!(std::fs::read_to_string(&manifest).unwrap(), before);
    cli(root).args(["sync", "--check"]).env_remove("GOOGLE_MAPS_KEY").assert().success();
    let doctor =
        cli(root).args(["doctor", "--json"]).env_remove("GOOGLE_MAPS_KEY").assert().get_output().stdout.clone();
    let doctor: serde_json::Value = serde_json::from_slice(&doctor).unwrap();
    let check = doctor["checks"].as_array().unwrap().iter().find(|check| check["name"] == "Android variables").unwrap();
    assert_eq!(check["status"], "warn", "{check}");
    // `verify` syncs too, and stops after it at this folder.
    std::fs::create_dir_all(root.join("docs/browser")).unwrap();
    std::fs::write(root.join("docs/browser/keep.md"), "keep").unwrap();
    cli(root)
        .args(["verify", "browser", "--output", "docs"])
        .env_remove("GOOGLE_MAPS_KEY")
        .assert()
        .code(1)
        .stderr(predicate::str::contains("uses `GOOGLE_MAPS_KEY`, which is not set.").count(1));
    cli(root)
        .args(["build", "android"])
        .env_remove("GOOGLE_MAPS_KEY")
        .assert()
        .failure()
        .stderr(predicate::str::contains("env::missing"))
        .stderr(predicate::str::contains(
            "`android.meta_data` in lairport.toml uses `GOOGLE_MAPS_KEY`, which is not set",
        ))
        .stderr(predicate::str::contains("add `GOOGLE_MAPS_KEY=` to .env"));
    assert_eq!(std::fs::read_to_string(&manifest).unwrap(), before);

    let env = std::fs::read_to_string(root.join(".env")).unwrap();
    std::fs::write(root.join(".env"), format!("{env}GOOGLE_MAPS_KEY=from-dotenv\n")).unwrap();
    cli(root).arg("sync").env_remove("GOOGLE_MAPS_KEY").assert().success();
    let written = std::fs::read_to_string(&manifest).unwrap();
    assert!(
        written.contains(r#"android:name="com.google.android.geo.API_KEY" android:value="from-dotenv""#),
        "{written}"
    );
    // Debug builds, which `dev android` loads over the Wi-Fi, ask for the local network; store builds don't.
    assert!(!written.contains("ACCESS_LOCAL_NETWORK"), "{written}");
    let debug =
        std::fs::read_to_string(root.join("apps/native/gen/android/app/src/debug/AndroidManifest.xml")).unwrap();
    assert!(debug.contains(r#"<uses-permission android:name="android.permission.ACCESS_LOCAL_NETWORK" />"#));

    // The environment wins over .env, as in Laravel, and the key never reaches a committed file.
    cli(root).arg("sync").env("GOOGLE_MAPS_KEY", "from-environment").assert().success();
    assert!(std::fs::read_to_string(&manifest).unwrap().contains(r#"android:value="from-environment""#));
    assert!(!std::fs::read_to_string(root.join("apps/native/Info.ios.plist")).unwrap().contains("from-"));
}

#[test]
fn suggested_tabs_have_the_prefix_of_their_group() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    std::fs::create_dir_all(root.join("src/routes")).unwrap();
    std::fs::write(
        root.join("src/routes/web.rs"),
        r#"route.get("/dashboard", dashboard::show);
// resource!(drafts);
/* route.get("/old", old::index); */
route.prefix("/admin").middleware(auth()).group(|route| {
    route.get("/login", sessions::create);
    route.prefix("reports").group(|route| {
        route.get("/", reports::index);
    });
    resource!(users);
});
route.prefix(PREFIX).group(|route| {
    resource!(secrets);
});
route.middleware(auth()).group(|route| {
    resource!(notes);
});
"#,
    )
    .unwrap();
    cli(root)
        .args(["install", "tabs"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Home /dashboard, Admin /admin/reports, Notes /notes"));
    let toml = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    assert_eq!(toml.matches("[[tabs]]\ntitle").count(), 3, "{toml}");
}

#[test]
fn install_adds_features_once_and_keeps_the_app_in_sync() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let mobile = || std::fs::read_to_string(root.join("lairport.toml")).unwrap();

    // Tabs come from the app's own pages: one per section, at the section's own route when it
    // has one, skipping auth pages, forms, and single records.
    std::fs::create_dir_all(root.join("src/routes")).unwrap();
    std::fs::write(
        root.join("src/routes/web.rs"),
        r#"route.get("/", welcome::show);
route.get("/login", sessions::create);
route.get("/{household}/lists", lists::index);
route.get("/{household}/lists/{list}", lists::show);
route.get("/notes/create", notes::create);
route.inertia("/notes", "notes/Index");
route.redirect("/settings", "/settings/profile");
route.get("/settings/profile", profile::edit);
route.get("/settings/password", passwords::edit);
"#,
    )
    .unwrap();
    cli(root)
        .args(["install", "tabs"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Lists /{household}/lists, Notes /notes, Settings /settings"));
    assert!(
        mobile().contains("[[tabs]]\ntitle = \"Lists\"\npath = \"/{household}/lists\"\nicon = \"list\""),
        "{}",
        mobile()
    );
    assert!(mobile().contains("title = \"Notes\"\npath = \"/notes\"\nicon = \"inbox\""), "{}", mobile());
    assert!(mobile().contains("# Each permission's text"), "comments are kept");
    assert!(!mobile().contains("# A native tab bar needs"), "the commented example goes: {}", mobile());
    cli(root).args(["sync", "--check"]).assert().success();
    cli(root).args(["install", "tabs"]).assert().success().stderr(predicate::str::contains("already has tabs"));
    assert_eq!(mobile().matches("[[tabs]]\ntitle").count(), 3, "installing again adds nothing");

    // A paid plugin: its [plugins] key, a Face ID reason, and where its crate comes from.
    cli(root)
        .args(["install", "biometric-login"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Added `biometric-login = true` to [plugins]"))
        .stderr(predicate::str::contains("is a paid plugin"));
    assert!(mobile().contains("biometric-login = true"));
    assert!(mobile().contains("biometrics = \"Sign you back in with Face ID.\""));
    cli(root).args(["sync", "--check"]).assert().success();

    // The camera takes two reasons: one for the camera, and one to save to the photo library.
    cli(root).args(["install", "camera"]).assert().success();
    assert!(mobile().contains("camera = \"Take photos and videos.\""), "{}", mobile());
    assert!(mobile().contains("save_photos = \"Save photos and videos to your library.\""), "{}", mobile());
    cli(root).args(["sync", "--check"]).assert().success();

    // The offline page to edit, which sync then bundles instead of its own.
    cli(root).args(["install", "offline-page"]).assert().success();
    let page = std::fs::read_to_string(root.join("resources/native/offline.html")).unwrap();
    assert!(page.contains("You're offline"));
    std::fs::write(root.join("resources/native/offline.html"), "<p>Ours</p>").unwrap();
    cli(root).arg("sync").assert().success();
    assert!(std::fs::read_to_string(root.join("apps/native/offline.html")).unwrap().ends_with("\n<p>Ours</p>"));
    cli(root)
        .args(["install", "offline-page"])
        .assert()
        .success()
        .stderr(predicate::str::contains("already has offline-page"));
    assert_eq!(std::fs::read_to_string(root.join("resources/native/offline.html")).unwrap(), "<p>Ours</p>");

    // Native screens: the two registries, empty, which the app compiles once they exist. No page
    // opens natively until the developer adds a rule.
    let before = mobile();
    cli(root)
        .args(["install", "native-screens"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Native screens are in alpha"))
        .stderr(predicate::str::contains("a `Decodable` struct in Swift and a `@Serializable` class in Kotlin"))
        .stderr(predicate::str::contains("presentation = \"native\""));
    let swift = std::fs::read_to_string(root.join("apps/native/ios/Screens/Screens.swift")).unwrap();
    let kotlin = std::fs::read_to_string(root.join("apps/native/android/screens/Screens.kt")).unwrap();
    for kit in ["Dashboard", "Login", "Register", "Profile", "Password", "Appearance"] {
        assert!(!swift.contains(&format!("{kit}Screen")) && !kotlin.contains(&format!("{kit}Screen")), "{kit}");
    }
    assert!(
        swift.contains("static let all: [String: NativeScreen] = [:]") && kotlin.contains("val screens = mapOf"),
        "{swift}{kotlin}"
    );
    assert_eq!(mobile(), before, "it adds no rule");
    let host = std::fs::read_to_string(root.join("apps/native/ios/LairportScreens.swift")).unwrap();
    assert!(host.contains("final class LairportScreens"), "{host}");
    for (folder, registry) in [("ios/Screens", "Screens.swift"), ("android/screens", "Screens.kt")] {
        let files = std::fs::read_dir(root.join("apps/native").join(folder)).unwrap();
        let files: Vec<_> = files.map(|file| file.unwrap().file_name()).collect();
        assert_eq!(files, [registry], "only the registry");
    }
    cli(root).args(["sync", "--check"]).assert().success();

    cli(root)
        .args(["install", "push-notifications"])
        .assert()
        .success()
        .stderr(predicate::str::contains("paid plugin").not());
    assert!(mobile().contains("push-notifications = true") && mobile().contains("notifications = true"));
    cli(root).args(["sync", "--check"]).assert().success();

    cli(root).args(["install", "biometrics"]).assert().failure().stderr(predicate::str::contains("biometric-login"));

    // Alone, install lists the library by group, without the plugins every app has.
    cli(root)
        .arg("install")
        .assert()
        .success()
        .stderr(predicate::str::contains("Sharing and links"))
        .stderr(predicate::str::contains("camera"))
        .stderr(predicate::str::contains("  os ").not());
}

#[test]
fn install_push_writes_the_server_files() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let read = |path: &str| std::fs::read_to_string(root.join(path)).unwrap();
    let push = || {
        let mut command = cli(root);
        command.args(["install", "push-notifications"]);
        command
    };
    let migrations = || -> Vec<String> {
        let Ok(files) = std::fs::read_dir(root.join("database/migrations")) else { return Vec::new() };
        files.map(|file| file.unwrap().file_name().into_string().unwrap()).collect()
    };
    let written = ["src/models/device.rs", "src/http/handlers/devices.rs", "src/listeners/forget_gone_device.rs"];

    // A dry run names the files, and writes none.
    let mut plan = push().arg("--dry-run").assert().success();
    for file in written {
        plan = plan.stderr(predicate::str::contains(format!("create {file}")));
        assert!(!root.join(file).exists(), "{file}");
    }
    plan.stderr(predicate::str::contains("_create_devices_table.rs"));
    assert!(migrations().is_empty());

    // The files the app lacks, and the lines for the files it has, which stay as they are.
    std::fs::create_dir_all(root.join("src/models")).unwrap();
    let user = "#[model]\npub struct User {\n    pub id: i64,\n    pub name: String,\n}\n";
    std::fs::write(root.join("src/models/user.rs"), user).unwrap();
    std::fs::write(root.join("src/models/mod.rs"), "mod user;\n").unwrap();
    push()
        .assert()
        .success()
        .stderr(predicate::str::contains("mod device;"))
        .stderr(predicate::str::contains("pub mod devices;"))
        .stderr(predicate::str::contains("mod forget_gone_device;"))
        .stderr(predicate::str::contains("route.post(\"/devices\", devices::store);"))
        .stderr(predicate::str::contains("push::Device::new(&device.token, device.platform.parse().ok()?)"))
        .stderr(predicate::str::contains("user.load(User::devices).await?"))
        .stderr(predicate::str::contains("When a user logs out, delete the phone's token"));
    let [migration] = &migrations()[..] else { panic!("{:?}", migrations()) };
    let time = migration.strip_suffix("_create_devices_table.rs").unwrap();
    assert!(time.len() == 17 && time.starts_with("20"), "{migration}");
    assert!(read(&format!("database/migrations/{migration}")).contains("table.foreign_id(\"user_id\")"));
    assert!(read(written[0]).contains("pub user_id: i64,"));
    assert!(read(written[1]).contains("one_of([\"android\", \"ios\"])"));
    assert!(read(written[2]).contains("Event<DeviceGone>"));
    assert_eq!(read("src/models/user.rs"), user);
    assert_eq!(read("src/models/mod.rs"), "mod user;\n");

    // A second run changes nothing, whatever the developer made of the files.
    std::fs::write(root.join(written[1]), "// Ours\n").unwrap();
    push().assert().success().stderr(predicate::str::contains("already has push-notifications"));
    assert_eq!(read(written[1]), "// Ours\n");
    assert_eq!(migrations(), std::slice::from_ref(migration));

    // The files follow the type of `User.id`, and the app's laravel-rust.
    let cargo = read("Cargo.toml");
    std::fs::write(root.join("Cargo.toml"), cargo.replace("version = \"0.5\"", "version = \"0.3\"")).unwrap();
    for (id, model, column) in [
        ("u64", "pub id: u64,\n    pub user_id: u64,", "foreign_id"),
        ("laravel::str::Uuid", "pub id: i64,\n    pub user_id: Uuid,", "foreign_uuid"),
    ] {
        std::fs::write(root.join("src/models/user.rs"), user.replace("i64", id)).unwrap();
        for file in written {
            std::fs::remove_file(root.join(file)).unwrap();
        }
        std::fs::remove_dir_all(root.join("database/migrations")).unwrap();
        push().assert().success();
        assert!(read(written[0]).contains(model), "{}", read(written[0]));
        assert!(read(written[1]).contains("one_of(\"android\", \"ios\")"), "{}", read(written[1]));
        let table = read(&format!("database/migrations/{}", migrations()[0]));
        assert!(table.contains(&format!("table.{column}(\"user_id\")")), "{table}");
    }

    // MySQL wants the integer type of `users.id`, which an `i32` in the model doesn't tell.
    std::fs::write(root.join("src/models/user.rs"), user.replace("i64", "i32")).unwrap();
    for (id, column) in [
        ("id()", "foreign_id(\"user_id\")"),
        ("big_increments(\"id\")", "foreign_id(\"user_id\")"),
        ("increments(\"id\")", "integer(\"user_id\").unsigned()"),
        ("medium_integer(\"id\").unsigned().auto_increment()", "medium_integer(\"user_id\").unsigned()"),
        ("integer(\"id\").auto_increment()", "integer(\"user_id\")"),
    ] {
        std::fs::remove_file(root.join(written[0])).unwrap();
        std::fs::remove_dir_all(root.join("database/migrations")).unwrap();
        let users = format!("tx.schema().create(\"users\", |table| {{\n    // The key.\n    table.{id};\n}}).await\n");
        append_to(root, "database/migrations/0001_01_01_000000_create_users_table.rs", &users);
        push().assert().success();
        assert!(read(written[0]).contains("pub user_id: i32,"), "{}", read(written[0]));
        let devices = migrations().into_iter().find(|name| name.ends_with("_create_devices_table.rs")).unwrap();
        let table = read(&format!("database/migrations/{devices}"));
        assert!(table.contains(&format!("table.{column}.constrained().cascade_on_delete();")), "{id}: {table}");
    }
}

#[test]
fn install_push_skips_the_server_files_without_a_database() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let cargo = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    std::fs::write(root.join("Cargo.toml"), cargo.replace("\"database-postgres\"", "\"redis\"")).unwrap();
    cli(root)
        .args(["install", "push-notifications", "--dry-run"])
        .assert()
        .success()
        .stderr(predicate::str::contains("skip the server files for push: this app has no database feature"));
    cli(root)
        .args(["install", "push-notifications"])
        .assert()
        .success()
        .stderr(predicate::str::contains("this app has no database feature"));
    assert!(!root.join("src/models").exists() && !root.join("database").exists());
}

#[test]
fn init_with_adds_features_and_suggests_the_tab_bar_otherwise() {
    let app = laravel_app();
    let root = app.path();
    cli(root)
        .args([
            "init",
            "--yes",
            "--no-install",
            "--id",
            "com.acme.app",
            "--url",
            "https://acme.com",
            "--with",
            "tabs,sqlite",
        ])
        .assert()
        .success()
        .stderr(predicate::str::contains("lairport install tabs").not());
    let mobile = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    assert!(mobile.contains("[[tabs]]") && mobile.contains("sqlite = true"), "{mobile}");

    let plain = laravel_app();
    cli(plain.path())
        .args(["init", "--yes", "--no-install", "--id", "com.acme.app", "--url", "https://acme.com"])
        .assert()
        .success()
        .stderr(predicate::str::contains("lairport install tabs"))
        .stderr(predicate::str::contains("Review this app for native features with the building-native-apps skill"));
}

#[test]
fn push_notifications_bring_their_crate_and_firebase_config() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let android = root.join("apps/native/gen/android");
    std::fs::create_dir_all(android.join("app")).unwrap();
    std::fs::write(android.join("build.gradle.kts"), "        classpath(\"com.android.tools.build:gradle:9.5.2\")\n")
        .unwrap();
    let mobile = root.join("lairport.toml");
    let config = std::fs::read_to_string(&mobile).unwrap();
    std::fs::write(
        &mobile,
        config.replace("[plugins]\n", "[plugins]\npush-notifications = true\n")
            + "\n[permissions]\nnotifications = true\n",
    )
    .unwrap();

    cli(root).arg("sync").assert().success().stderr(predicate::str::contains(
        "Push notifications need your Firebase project's google-services.json at resources/native/google-services.json",
    ));
    let cargo = std::fs::read_to_string(root.join("apps/native/Cargo.toml")).unwrap();
    let version = plugin("push-notifications").version;
    let line =
        format!("tauri-plugin-notifications = {{ version = \"{version}\", features = [\"push-notifications\"] }}");
    assert!(cargo.contains(&line), "{cargo}");
    assert!(std::fs::read_to_string(android.join("build.gradle.kts")).unwrap().contains("google-services:4.6.0"));
    let capability = std::fs::read_to_string(root.join("apps/native/capabilities/mobile.json")).unwrap();
    assert!(capability.contains("notifications:default"), "{capability}");

    // A Firebase file for another app is reported; the right one is copied into the Android project.
    std::fs::write(root.join("resources/native/google-services.json"), r#"{"package_name": "com.other.app"}"#).unwrap();
    cli(root)
        .arg("sync")
        .assert()
        .success()
        .stderr(predicate::str::contains("no Android app with the package name `com.acme.app`"));
    std::fs::write(root.join("resources/native/google-services.json"), r#"{"package_name": "com.acme.app"}"#).unwrap();
    cli(root).arg("sync").assert().success().stderr(predicate::str::contains("no Android app").not());
    assert!(std::fs::read_to_string(android.join("app/google-services.json")).unwrap().contains("com.acme.app"));
    cli(root).args(["sync", "--check"]).assert().success();
}

#[test]
fn sync_copies_android_assets_into_the_android_project() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    // Before the Android project exists, there is nowhere to copy them, and sync still succeeds.
    let assets = root.join("resources/native/android/assets");
    std::fs::create_dir_all(assets.join("fonts")).unwrap();
    std::fs::write(assets.join("adi-registration.properties"), "CSB7OBR75W6HUAAAAAAAAAAAAA\n").unwrap();
    std::fs::write(assets.join("fonts/brand.ttf"), [0u8, 1, 2]).unwrap();
    cli(root).arg("sync").assert().success();
    let copied = root.join("apps/native/gen/android/app/src/main/assets");
    assert!(!copied.exists());

    std::fs::create_dir_all(root.join("apps/native/gen/android/app")).unwrap();
    cli(root).args(["sync", "--check"]).assert().failure();
    cli(root).arg("sync").assert().success();
    assert_eq!(
        std::fs::read_to_string(copied.join("adi-registration.properties")).unwrap(),
        "CSB7OBR75W6HUAAAAAAAAAAAAA\n"
    );
    assert_eq!(std::fs::read(copied.join("fonts/brand.ttf")).unwrap(), [0u8, 1, 2]);
    cli(root).args(["sync", "--check"]).assert().success();

    // A changed asset is stale until sync copies it again.
    std::fs::write(assets.join("fonts/brand.ttf"), [9u8]).unwrap();
    cli(root).args(["sync", "--check"]).assert().failure();
    cli(root).arg("sync").assert().success();
    assert_eq!(std::fs::read(copied.join("fonts/brand.ttf")).unwrap(), [9u8]);

    // A deleted asset leaves the build, and files sync never copied stay.
    std::fs::write(copied.join("not-ours.txt"), "kept").unwrap();
    std::fs::remove_file(assets.join("adi-registration.properties")).unwrap();
    cli(root).args(["sync", "--check"]).assert().failure();
    cli(root).arg("sync").assert().success();
    assert!(!copied.join("adi-registration.properties").exists());
    assert!(copied.join("fonts/brand.ttf").exists());
    assert!(copied.join("not-ours.txt").exists());
    cli(root).args(["sync", "--check"]).assert().success();
}

#[test]
fn build_android_cloud_uploads_builds_and_downloads_the_signed_apk() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let home = TempDir::new().unwrap();
    let mut server = mockito::Server::new();
    let create = server
        .mock("POST", "/v1/builds")
        .match_header("authorization", "Bearer lrm_test")
        .match_body(mockito::Matcher::PartialJson(serde_json::json!({
            "app_id": "com.acme.app", "platform": "android", "format": "apk", "profile": null
        })))
        .with_body(r#"{"id":"b1","upload":{"size":1,"part_size":104857600,"parts":1}}"#)
        .create();
    let part = server.mock("PUT", "/v1/builds/b1/source/1").create();
    server.mock("POST", "/v1/builds/b1/start").with_body(r#"{"charged":[{"bucket":"monthly","credits":1}]}"#).create();
    server
        .mock("GET", "/v1/builds/b1/logs?from=0")
        .with_header("x-build-state", "succeeded")
        .with_header("x-next-offset", "16")
        .with_body("Built the APK.\n")
        .create();
    // No upload key in the cloud yet: the app's test key signs the APK, so it still installs.
    server
        .mock("GET", "/v1/projects")
        .with_body(r#"[{"app_id":"com.acme.app","repo":null,"credentials":[]},{"app_id":"com.other.app","credentials":[{"kind":"android-upload-key"}]}]"#)
        .create();
    server
        .mock("GET", "/v1/builds/b1")
        .with_body(r#"{"id":"b1","number":7,"signed":true,"signing":"test_key"}"#)
        .create();
    server.mock("GET", "/v1/builds/b1/artifact").with_body("APK BYTES").create();
    let install = server
        .mock("GET", "/v1/builds/b1/install")
        .with_body(r#"{"url":"https://cloud.test/v1/install/b1?expires=4102444800&sig=abc","expires_at":4102444800}"#)
        .create();
    let url = server.url();
    let lairport = |args: &[&str]| {
        let mut command = cli(root);
        crate::home(command.args(args), home.path()).env("LAIRPORT_CLOUD_URL", &url);
        command
    };

    // `init --no-install` added packages the lockfile doesn't have yet; the cloud's `npm ci` would fail.
    std::fs::write(root.join("package-lock.json"), r#"{"packages":{"":{}}}"#).unwrap();
    lairport(&["build", "android", "--cloud"])
        .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
        .assert()
        .failure()
        .stderr(predicate::str::contains("package-lock.json is out of date with package.json: @lairport/core"))
        .stderr(predicate::str::contains("run `npm install`"));
    lock_packages(root);
    // A path dependency outside the app isn't uploaded, so the build stops before it's charged.
    let manifest = root.join("apps/native/Cargo.toml");
    let original = std::fs::read_to_string(&manifest).unwrap();
    let outside = original.replacen("[dependencies]\n", "[dependencies]\nshared-ui = { path = \"../../../ui\" }\n", 1);
    std::fs::write(&manifest, outside).unwrap();
    lairport(&["build", "android", "--cloud"])
        .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
        .assert()
        .failure()
        .stderr(predicate::str::contains("cloud::path_outside_app"))
        .stderr(predicate::str::contains("shared-ui (../../../ui, in apps/native/Cargo.toml)"));
    std::fs::write(&manifest, original).unwrap();

    // A checkout on GitHub whose app isn't linked yet is told how to link it.
    for args in [&["init", "-q"][..], &["remote", "add", "origin", "https://github.com/acme/app.git"]] {
        assert!(std::process::Command::new("git").args(args).current_dir(root).status().unwrap().success());
    }

    lairport(&["build", "android", "--cloud"])
        .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
        .assert()
        .success()
        .stdout(predicate::str::contains("Built the APK."))
        .stderr(predicate::str::contains("Run `lairport link` to link com.acme.app to acme/app"))
        .stderr(predicate::str::contains("in beta").not())
        .stderr(predicate::str::contains(
            "Lairport Cloud has no upload key for com.acme.app. A test key signs this APK, so it installs on phones",
        ))
        .stderr(predicate::str::contains("lairport credentials android create --cloud"))
        .stderr(predicate::str::contains("using 1 credit"))
        .stderr(predicate::str::contains("Built target/mobile-cloud/build-7.apk, signed with a test key"))
        .stderr(predicate::str::contains("Scan with your Android phone's camera to install it:"))
        .stderr(predicate::str::contains("https://cloud.test/v1/install/b1?expires=4102444800&sig=abc"))
        .stderr(predicate::str::contains("Built and signed").not());
    create.assert();
    part.assert();
    install.assert();
    assert_eq!(std::fs::read_to_string(root.join("target/mobile-cloud/build-7.apk")).unwrap(), "APK BYTES");
    assert!(!root.join("target/mobile-cloud/source.tar.gz").exists(), "the upload is cleaned up");

    // With an upload key, nothing asks first; --json keeps stdout one document, with the install link.
    server
        .mock("GET", "/v1/projects")
        .with_body(r#"[{"app_id":"com.acme.app","credentials":[{"kind":"android-upload-key"}]}]"#)
        .create();
    server
        .mock("GET", "/v1/builds/b1")
        .with_body(r#"{"id":"b1","number":7,"signed":true,"signing":"upload_key"}"#)
        .create();
    // A profile the file doesn't define may be the dashboard's; the cloud lays it over the file.
    let profiled = server
        .mock("POST", "/v1/builds")
        .match_body(mockito::Matcher::PartialJson(
            serde_json::json!({ "app_id": "com.acme.app", "profile": "staging" }),
        ))
        .with_body(r#"{"id":"b1","upload":{"size":1,"part_size":104857600,"parts":1}}"#)
        .create();
    let output = lairport(&["build", "android", "--cloud", "--json", "--profile", "staging"])
        .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
        .assert()
        .success()
        .stderr(predicate::str::contains("no upload key").not())
        .stderr(predicate::str::contains("Scan with").not())
        .get_output()
        .stdout
        .clone();
    profiled.assert();
    let report: serde_json::Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(report["install"]["url"], "https://cloud.test/v1/install/b1?expires=4102444800&sig=abc");
    assert_eq!(report["artifacts"][0], "target/mobile-cloud/build-7.apk");
    assert_eq!(report["next_steps"][0]["command"], "adb install target/mobile-cloud/build-7.apk");

    // No credits left: the API's own message, and where to buy more.
    let mut broke = mockito::Server::new();
    broke
        .mock("POST", "/v1/builds")
        .with_body(r#"{"id":"b2","upload":{"size":1,"part_size":104857600,"parts":1}}"#)
        .create();
    broke.mock("PUT", "/v1/builds/b2/source/1").create();
    broke
        .mock("POST", "/v1/builds/b2/start")
        .with_status(402)
        .with_body(r#"{"error":"no_credits","message":"This account has no credits or bonus builds left this month. Buy a pack or upgrade the plan."}"#)
        .create();
    lairport(&["build", "android", "--cloud"])
        .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
        .env("LAIRPORT_CLOUD_URL", broke.url())
        .assert()
        .failure()
        .stderr(predicate::str::contains("cloud::no_credits"))
        .stderr(predicate::str::contains("no credits or bonus builds left this month"));

    lairport(&["build", "android", "--cloud"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("you are not signed in to Lairport Cloud"))
        .stderr(predicate::str::contains("lairport login"));

    // An app that already has a key in the cloud keeps it; the API says where to replace it.
    let keys = home.path().join(".lairport/keystores/com.acme.app");
    std::fs::create_dir_all(&keys).unwrap();
    std::fs::write(keys.join("upload.jks"), "KEY").unwrap();
    let key_file = home.path().join(
        lairport_config::Config::parse(&std::fs::read_to_string(root.join("lairport.toml")).unwrap(), "lairport.toml")
            .unwrap()
            .android_key_file(),
    );
    std::fs::create_dir_all(key_file.parent().unwrap()).unwrap();
    std::fs::write(&key_file, key_properties(&keys.join("upload.jks"))).unwrap();
    let mut vault = mockito::Server::new();
    vault
        .mock("PUT", "/v1/projects/com.acme.app/credentials/android")
        .with_status(409)
        .with_body(r#"{"error":"key_exists","message":"This app already has an upload key in Lairport Cloud. Replace it from the dashboard's Signing page."}"#)
        .create();
    lairport(&["credentials", "android", "push"])
        .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
        .env("LAIRPORT_CLOUD_URL", vault.url())
        .assert()
        .failure()
        .stderr(predicate::str::contains("cloud::key_exists"))
        .stderr(predicate::str::contains("Replace it from the dashboard's Signing page."));

    lairport(&["build", "ios", "--cloud"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("iOS cloud builds are coming soon"));
}

/// Writes a `package-lock.json` that matches `package.json`, as `npm install` would.
fn lock_packages(root: &Path) {
    let package: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("package.json")).unwrap()).unwrap();
    let locked = serde_json::json!({ "packages": { "": {
        "dependencies": package["dependencies"], "devDependencies": package["devDependencies"]
    } } });
    std::fs::write(root.join("package-lock.json"), locked.to_string()).unwrap();
}

/// Runs Git in the app, with a name and an email to commit with.
fn git(root: &Path, args: &[&str]) {
    let run = std::process::Command::new("git")
        .args(["-c", "user.name=Acme", "-c", "user.email=acme@example.com", "-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(run.status.success(), "{run:?}");
}

#[test]
fn a_cloud_dry_run_lists_files_and_uploads_nothing() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    std::fs::write(root.join(".gitignore"), "/target\n").unwrap();
    std::fs::write(root.join("notes.log"), "").unwrap();
    std::fs::write(root.join("upload.jks"), "").unwrap();
    git(root, &["init", "--quiet"]);
    std::fs::write(root.join(".git/info/exclude"), "*.log\n").unwrap();
    git(root, &["add", "--force", "notes.log", "upload.jks"]);
    let mut server = mockito::Server::new();
    let any = server.mock("GET", mockito::Matcher::Any).expect(0).create();
    let sent = server.mock("POST", mockito::Matcher::Any).expect(0).create();
    // It sends nothing, so it needs no sign-in.
    let list = |args: &[&str]| {
        let mut command = cli(root);
        command.args(["build", "android", "--cloud", "--dry-run"]).args(args);
        command.env("LAIRPORT_CLOUD_URL", server.url()).assert().success()
    };
    list(&[])
        .stderr(predicate::str::contains("lairport build would upload:"))
        .stderr(predicate::str::contains("\n  lairport.toml\n"))
        .stderr(predicate::str::contains("\n  notes.log\n"))
        .stderr(predicate::str::contains("Left upload.jks out of the upload, because it looks like a signing file"))
        .stderr(predicate::str::contains(" KB packed. Nothing was sent."));

    let output = list(&["--submit", "--json"]).get_output().stdout.clone();
    let report: serde_json::Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(report["dry_run"], true);
    assert!(report["steps"].as_array().unwrap().contains(&"notes.log".into()), "{report}");
    assert!(report["size"].as_u64().unwrap() > 0);
    let skipped: Vec<_> = report["skipped"].as_array().unwrap().iter().map(|file| &file["path"]).collect();
    assert!(skipped.contains(&&"upload.jks".into()), "{report}");
    assert!(!root.join("target/mobile-cloud").exists());
    any.assert();
    sent.assert();
}

#[test]
fn a_cloud_upload_says_when_git_cannot_list_the_files() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    std::fs::write(root.join(".gitignore"), "/target\n*.log\n").unwrap();
    std::fs::write(root.join("notes.log"), "").unwrap();
    let list = || {
        let mut command = cli(root);
        command.args(["build", "android", "--cloud", "--dry-run"]).assert().success()
    };
    let warning = "Git can't list the app's files";
    // Outside a checkout there is nothing to say.
    list().stderr(predicate::str::contains(warning).not());
    // Git refuses this folder, as it does a checkout that another user owns.
    std::fs::write(root.join(".git"), "gitdir: /nonexistent\n").unwrap();
    list()
        .stderr(predicate::str::contains(warning))
        .stderr(predicate::str::contains("It says: fatal: "))
        .stderr(predicate::str::contains("\n  notes.log\n").not());
}

#[test]
fn a_cloud_submit_from_a_dirty_checkout_needs_allow_dirty() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    lock_packages(root);
    std::fs::write(root.join(".gitignore"), "/target\n.env\n").unwrap();
    git(root, &["init", "--quiet"]);
    git(root, &["add", "."]);
    git(root, &["commit", "--quiet", "--message", "First"]);

    let mut server = mockito::Server::new();
    server
        .mock("GET", "/v1/projects")
        .with_body(
            r#"[{"app_id":"com.acme.app","credentials":[{"kind":"android-upload-key"},{"kind":"play-service-account"}]}]"#,
        )
        .create();
    let url = server.url();
    let build = |args: &[&str]| {
        let mut command = cli(root);
        command
            .args(["build", "android", "--cloud"])
            .args(args)
            .env("LAIRPORT_CLOUD_URL", &url)
            .env("LAIRPORT_CLOUD_TOKEN", "lrm_test");
        command
    };
    // The API answers each build with an error, so the test ends once it has read the request.
    let mut takes = |dirty: bool, times: usize| {
        server
            .mock("POST", "/v1/builds")
            .match_body(mockito::Matcher::PartialJson(
                serde_json::json!({ "git": { "message": "First", "dirty": dirty } }),
            ))
            .with_status(422)
            .with_body(r#"{"error":"test","message":"The request arrived."}"#)
            .expect(times)
            .create()
    };
    let arrived = predicate::str::contains("The request arrived.");
    let warned = predicate::str::contains("uncommitted changes");

    let clean = takes(false, 1);
    build(&["--submit"]).assert().code(1).stderr(arrived.clone()).stderr(warned.clone().not());
    clean.assert();

    // Both new files count, though Git shows only their folder by default.
    std::fs::create_dir(root.join("notes")).unwrap();
    std::fs::write(root.join("notes/one.md"), "").unwrap();
    std::fs::write(root.join("notes/two.md"), "").unwrap();
    std::fs::write(root.join("src/lib.rs"), "// Changed.\n").unwrap();
    let dirty = takes(true, 2);
    build(&["--submit"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("cloud::uncommitted_changes"))
        .stderr(predicate::str::contains("3 files have uncommitted changes"))
        .stderr(predicate::str::contains("pass `--allow-dirty` to submit them as they are"))
        .stderr(predicate::str::contains("Packing the app").not())
        .stderr(arrived.clone().not());
    let warning = "3 files have uncommitted changes, so this build won't match its commit.";
    build(&["--submit", "--allow-dirty"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains(warning))
        .stderr(arrived.clone());
    // A build that goes to no store only warns.
    build(&[]).assert().code(1).stderr(predicate::str::contains(warning)).stderr(arrived);
    dirty.assert();
}

#[test]
fn a_cloud_submit_needs_allow_dirty_when_git_cannot_read_the_checkout() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    lock_packages(root);
    // Git refuses this folder, as it does a checkout that another user owns.
    std::fs::write(root.join(".git"), "gitdir: /nonexistent\n").unwrap();
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/v1/projects")
        .with_body(
            r#"[{"app_id":"com.acme.app","credentials":[{"kind":"android-upload-key"},{"kind":"play-service-account"}]}]"#,
        )
        .create();
    let builds = server
        .mock("POST", "/v1/builds")
        .with_status(422)
        .with_body(r#"{"error":"test","message":"The request arrived."}"#)
        .expect(2)
        .create();
    let build = |args: &[&str]| {
        cli(root)
            .args(["build", "android", "--cloud"])
            .args(args)
            .env("LAIRPORT_CLOUD_URL", server.url())
            .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
            .assert()
            .code(1)
    };
    let warning = "so this build may not match its commit. It says: fatal: ";
    build(&["--submit"])
        .stderr(predicate::str::contains("cloud::git_failed"))
        .stderr(predicate::str::contains("have uncommitted changes: fatal: "))
        .stderr(predicate::str::contains("pass `--allow-dirty`"))
        .stderr(predicate::str::contains("The request arrived.").not());
    for args in [&["--submit", "--allow-dirty"][..], &[]] {
        build(args).stderr(predicate::str::contains(warning)).stderr(predicate::str::contains("The request arrived."));
    }
    builds.assert();
}

#[test]
fn an_interrupted_cloud_upload_resumes_only_at_the_same_commit() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    lock_packages(root);
    std::fs::write(root.join(".gitignore"), "/target\n.env\n").unwrap();
    git(root, &["init", "--quiet"]);
    git(root, &["commit", "--quiet", "--allow-empty", "--message", "First"]);
    let mut server = mockito::Server::new();
    server.mock("GET", "/v1/projects").with_body("[]").create();
    server
        .mock("GET", "/v1/builds/b1/source")
        .with_body(r#"{"state":"created","size":1,"part_size":104857600,"parts":1,"uploaded":[]}"#)
        .create();
    server.mock("PUT", "/v1/builds/b1/source/1").create();
    server.mock("POST", "/v1/builds/b1/start").with_status(422).with_body(r#"{"message":"Interrupted."}"#).create();
    let create = server
        .mock("POST", "/v1/builds")
        .with_body(r#"{"id":"b1","upload":{"size":1,"part_size":104857600,"parts":1}}"#)
        .expect(2)
        .create();
    let build = || {
        cli(root)
            .args(["build", "android", "--cloud"])
            .env("LAIRPORT_CLOUD_URL", server.url())
            .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
            .assert()
            .code(1)
            .stderr(predicate::str::contains("Interrupted."))
    };
    let resuming = predicate::str::contains("Resuming the upload");
    build().stderr(resuming.clone().not());
    build().stderr(resuming.clone());

    // The same files, now committed: the build the upload was for has the old commit.
    git(root, &["add", "."]);
    git(root, &["commit", "--quiet", "--message", "Second"]);
    build().stderr(resuming.not());
    create.assert();
}

#[test]
fn a_cloud_build_sends_its_lairport_version() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    lock_packages(root);
    let recorded = std::fs::read_to_string(root.join("apps/native/.lairport-version")).unwrap();
    let mut server = mockito::Server::new();
    server.mock("GET", "/v1/projects").with_body("[]").create();
    let message = "This app uses Lairport 0.14, and Lairport Cloud builds up to 0.13 so far. Build it on your machine, or try again later.";
    let mut build = |version: serde_json::Value| {
        let create = server
            .mock("POST", "/v1/builds")
            .match_body(mockito::Matcher::PartialJson(serde_json::json!({ "lairport_version": version })))
            .with_status(422)
            .with_body(serde_json::json!({ "error": "builder_too_old", "message": message }).to_string())
            .create();
        let output = cli(root)
            .args(["build", "android", "--cloud", "--json"])
            .env("LAIRPORT_CLOUD_URL", server.url())
            .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
            .assert()
            .code(1)
            .get_output()
            .stdout
            .clone();
        create.assert();
        assert!(String::from_utf8_lossy(&output).contains(message), "{}", String::from_utf8_lossy(&output));
    };
    build(recorded.trim().into());

    // An app from before Lairport 0.14 has no record.
    std::fs::remove_file(root.join("apps/native/.lairport-version")).unwrap();
    build(serde_json::Value::Null);
}

#[test]
fn a_build_without_a_version_file_names_the_locked_version() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    lock_packages(root);
    std::fs::remove_file(root.join("apps/native/.lairport-version")).unwrap();
    // The newest one, as builds from GitHub read it.
    let locked = ["0.9.2", "0.13.1"]
        .map(|version| format!("[[package]]\nname = \"lairport-laravel\"\nversion = \"{version}\"\n"));
    std::fs::write(root.join("Cargo.lock"), format!("version = 4\n\n{}", locked.join("\n"))).unwrap();
    let mut server = mockito::Server::new();
    server.mock("GET", "/v1/projects").with_body("[]").create();
    let create = server
        .mock("POST", "/v1/builds")
        .match_body(mockito::Matcher::PartialJson(serde_json::json!({ "lairport_version": "0.13.1" })))
        .with_status(422)
        .with_body(r#"{"error":"builder_too_old","message":"Try again later."}"#)
        .create();
    cloud_build(root, &server.url()).assert().code(1).stderr(predicate::str::contains("Try again later."));
    create.assert();
}

/// `lairport build android --cloud` against `url`, where a second of waiting takes a millisecond.
fn cloud_build(root: &Path, url: &str) -> Command {
    let mut command = cli(root);
    command
        .args(["build", "android", "--cloud"])
        .env("LAIRPORT_CLOUD_URL", url)
        .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
        .env("LAIRPORT_CLOUD_SECOND_MS", "1");
    command
}

/// A cloud that takes the build b1 and its upload. Each test adds how the build starts and ends.
fn cloud_with_an_upload() -> mockito::ServerGuard {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/v1/projects")
        .with_body(
            r#"[{"app_id":"com.acme.app","credentials":[{"kind":"android-upload-key"},{"kind":"play-service-account"}]}]"#,
        )
        .create();
    server
        .mock("POST", "/v1/builds")
        .with_body(r#"{"id":"b1","upload":{"size":1,"part_size":104857600,"parts":1}}"#)
        .expect(1)
        .create();
    server.mock("PUT", "/v1/builds/b1/source/1").create();
    server
}

/// Adds the log of the finished build b1.
fn finished_log(server: &mut mockito::ServerGuard, state: &str) {
    server
        .mock("GET", "/v1/builds/b1/logs?from=0")
        .with_header("x-build-state", state)
        .with_header("x-next-offset", "5")
        .with_body("Done\n")
        .create();
}

/// A body whose connection drops after its first bytes.
fn cut_short(body: &mut dyn std::io::Write) -> std::io::Result<()> {
    body.write_all(b"Half of")?;
    Err(std::io::Error::other("the connection dropped"))
}

#[test]
fn a_lost_start_reply_follows_the_same_build() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    lock_packages(root);
    let mut server = mockito::Server::new();
    server.mock("GET", "/v1/projects").with_body("[]").create();
    let create = server
        .mock("POST", "/v1/builds")
        .with_body(r#"{"id":"b1","upload":{"size":1,"part_size":104857600,"parts":1}}"#)
        .expect(1)
        .create();
    let part = server.mock("PUT", "/v1/builds/b1/source/1").expect(1).create();
    let start = server.mock("POST", "/v1/builds/b1/start").with_chunked_body(cut_short).expect(1).create();

    // The cloud stays out of reach after the reply is lost, so the first run ends without an answer.
    let down = server.mock("GET", "/v1/builds/b1").with_status(503).create();
    cloud_build(root, &server.url())
        .assert()
        .code(1)
        .stderr(predicate::str::contains("cloud::unreachable"))
        .stderr(predicate::str::contains("it answered 503"))
        .stderr(predicate::str::contains("never starts a second one"));
    down.remove();

    // Still out of reach: a new build could be a second one, so none is made.
    let down = server.mock("GET", "/v1/builds/b1/source").with_status(503).create();
    cloud_build(root, &server.url()).assert().code(1).stderr(predicate::str::contains("cloud::unreachable"));
    down.remove();

    server
        .mock("GET", "/v1/builds/b1/source")
        .with_body(r#"{"state":"building","size":1,"part_size":104857600,"parts":1,"uploaded":[1]}"#)
        .create();
    finished_log(&mut server, "succeeded");
    server.mock("GET", "/v1/builds/b1").with_body(r#"{"number":7,"signed":true,"signing":"upload_key"}"#).create();
    server.mock("GET", "/v1/builds/b1/artifact").with_body("APK BYTES").create();
    cloud_build(root, &server.url())
        .assert()
        .success()
        .stderr(predicate::str::contains("An earlier run already started this cloud build"))
        .stderr(predicate::str::contains("Uploading").not())
        .stderr(predicate::str::contains("Built and signed target/mobile-cloud/build-7.apk"));
    create.assert();
    part.assert();
    start.assert();
    assert!(!root.join("target/mobile-cloud/pending.json").exists(), "the next run makes a new build");
}

#[test]
fn a_start_is_sent_again_only_while_the_build_waits_for_it() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    lock_packages(root);
    let build = |server: &mockito::ServerGuard| cloud_build(root, &server.url()).arg("--no-wait").assert();

    // The first request never arrived, so the build still waits for it.
    let mut server = cloud_with_an_upload();
    server.mock("GET", "/v1/builds/b1").with_body(r#"{"state":"created"}"#).create();
    let lost = server.mock("POST", "/v1/builds/b1/start").with_status(502).expect(1).create();
    let again = server
        .mock("POST", "/v1/builds/b1/start")
        .with_body(r#"{"number":7,"state":"queued","charged":[{"bucket":"pack","credits":1}]}"#)
        .expect(1)
        .create();
    build(&server)
        .success()
        .stderr(predicate::str::contains("Queued the cloud build, using 1 credit."))
        .stderr(predicate::str::contains("lairport builds follow 7"));
    lost.assert();
    again.assert();

    // It did arrive, whether the lost reply or the next request says so.
    let queued = r#"{"state":"queued","charged":[{"bucket":"pack","credits":2}]}"#;
    for (status, body) in [(504, ""), (409, r#"{"error":"already_started","message":"The build is already queued."}"#)]
    {
        let mut server = cloud_with_an_upload();
        server.mock("GET", "/v1/builds/b1").with_body(queued).create();
        let start = server.mock("POST", "/v1/builds/b1/start").with_status(status).with_body(body).expect(1).create();
        build(&server).success().stderr(predicate::str::contains("Queued the cloud build, using 2 credits."));
        start.assert();
    }

    // The cloud couldn't queue it, so it ended the build.
    let mut server = cloud_with_an_upload();
    server
        .mock("GET", "/v1/builds/b1")
        .with_body(r#"{"state":"failed","error":"We couldn't queue the build. Start it again.","refunded":2}"#)
        .create();
    server.mock("POST", "/v1/builds/b1/start").with_status(503).expect(1).create();
    build(&server)
        .code(1)
        .stderr(predicate::str::contains("cloud::build_failed"))
        .stderr(predicate::str::contains("couldn't queue the build. Start it again. Its 2 credits were refunded."))
        .stderr(predicate::str::contains("Queued the cloud build").not());
}

#[test]
fn a_log_body_cut_short_is_read_again() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    lock_packages(root);
    let mut server = cloud_with_an_upload();
    server.mock("POST", "/v1/builds/b1/start").with_body(r#"{"state":"queued"}"#).create();
    let cut = server
        .mock("GET", "/v1/builds/b1/logs?from=0")
        .with_header("x-build-state", "succeeded")
        .with_header("x-next-offset", "5")
        .with_chunked_body(cut_short)
        .expect(1)
        .create();
    finished_log(&mut server, "succeeded");
    // The last read of the finished build survives a busy server too.
    server.mock("GET", "/v1/builds/b1").with_status(503).expect(1).create();
    server.mock("GET", "/v1/builds/b1").with_body(r#"{"number":7,"signed":true,"signing":"upload_key"}"#).create();
    server.mock("GET", "/v1/builds/b1/artifact").with_body("APK BYTES").create();

    cloud_build(root, &server.url())
        .assert()
        .success()
        .stdout(predicate::str::contains("Done\n"))
        .stdout(predicate::str::contains("Half of").not());
    cut.assert();
}

#[test]
fn a_failed_cloud_build_says_refunded_only_when_it_was() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    lock_packages(root);
    for (refunded, sentence) in
        [(0, None), (1, Some("Its 1 credit was refunded.")), (2, Some("Its 2 credits were refunded."))]
    {
        let mut server = cloud_with_an_upload();
        server
            .mock("POST", "/v1/builds/b1/start")
            .with_body(r#"{"state":"queued","charged":[{"bucket":"pack","credits":1}]}"#)
            .create();
        finished_log(&mut server, "failed");
        server
            .mock("GET", "/v1/builds/b1")
            .with_body(
                serde_json::json!({ "number": 7, "error": "The build exited with code 1.", "refunded": refunded })
                    .to_string(),
            )
            .create();
        let output = cloud_build(root, &server.url())
            .arg("--json")
            .assert()
            .code(1)
            .stderr(predicate::str::contains("Queued the cloud build, using 1 credit."))
            .get_output()
            .stdout
            .clone();
        let report: serde_json::Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(report["build"]["refunded"], refunded);
        let message = report["error"]["message"].as_str().unwrap();
        let ending = sentence.map(|sentence| format!(" {sentence}")).unwrap_or_default();
        assert_eq!(message, format!("the cloud build failed: The build exited with code 1.{ending}"));
        assert!(!report["messages"].to_string().contains("refund"), "{report}");
    }
}

/// `lairport submit android --build 8` against a cloud that takes the submission.
fn cloud_submission(root: &Path, server: &mut mockito::ServerGuard) -> Command {
    server
        .mock("GET", "/v1/builds")
        .match_query(mockito::Matcher::Any)
        .with_body(r#"[{"id":"b8","number":8}]"#)
        .create();
    // Read once before it is submitted.
    server.mock("GET", "/v1/builds/b8").with_body(r#"{"id":"b8","number":8}"#).expect(1).create();
    server.mock("POST", "/v1/builds/b8/submit").with_status(202).with_body("{}").expect(1).create();
    let mut command = cli(root);
    command
        .args(["submit", "android", "--build", "8"])
        .env("LAIRPORT_CLOUD_URL", server.url())
        .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
        .env("LAIRPORT_CLOUD_SECOND_MS", "1");
    command
}

#[test]
fn a_submission_poll_survives_a_503() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let mut server = mockito::Server::new();
    let mut submit = cloud_submission(root, &mut server);
    let busy = server.mock("GET", "/v1/builds/b8").with_status(503).expect(1).create();
    let cut = server.mock("GET", "/v1/builds/b8").with_chunked_body(cut_short).expect(1).create();
    server
        .mock("GET", "/v1/builds/b8")
        .with_body(r#"{"submissions":[{"state":"succeeded","track":"internal","version_code":8}]}"#)
        .create();
    submit.assert().success().stderr(predicate::str::contains("Sent Acme version code 8 to the internal track"));
    busy.assert();
    cut.assert();

    // A refusal ends it at once.
    let mut server = mockito::Server::new();
    let mut submit = cloud_submission(root, &mut server);
    let refused = server.mock("GET", "/v1/builds/b8").with_status(401).expect(1).create();
    submit.assert().code(1).stderr(predicate::str::contains("cloud::not_signed_in"));
    refused.assert();

    // A cloud that stays away doesn't stop the submission, so the error names its page.
    let mut server = mockito::Server::new();
    let mut submit = cloud_submission(root, &mut server);
    server.mock("GET", "/v1/builds/b8").with_status(503).create();
    submit
        .assert()
        .code(1)
        .stderr(predicate::str::contains("cloud::unreachable"))
        .stderr(predicate::str::contains("the submission goes on without you"))
        .stderr(predicate::str::contains("/apps/com.acme.app/submissions"));
}

#[test]
fn a_lost_submit_reply_does_not_submit_twice() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let failed = r#"{"id":"s1","state":"failed","track":"internal","error":"An old problem."}"#;
    let submit = |lost: &dyn Fn(mockito::Mock) -> mockito::Mock, after: String| {
        let mut server = mockito::Server::new();
        server
            .mock("GET", "/v1/builds")
            .match_query(mockito::Matcher::Any)
            .with_body(r#"[{"id":"b8","number":8}]"#)
            .create();
        let before = format!(r#"{{"id":"b8","number":8,"submissions":[{failed}]}}"#);
        server.mock("GET", "/v1/builds/b8").with_body(before).expect(1).create();
        let sent = lost(server.mock("POST", "/v1/builds/b8/submit")).expect(1).create();
        server.mock("GET", "/v1/builds/b8").with_body(after).create();
        let ended = cli(root)
            .args(["submit", "android", "--build", "8"])
            .env("LAIRPORT_CLOUD_URL", server.url())
            .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
            .env("LAIRPORT_CLOUD_SECOND_MS", "1")
            .assert();
        sent.assert();
        ended
    };
    let cut = |mock: mockito::Mock| mock.with_chunked_body(cut_short);
    let busy = |mock: mockito::Mock| mock.with_status(503);

    // The cloud took it, so the new submission is followed.
    let new = r#"{"id":"s2","state":"succeeded","track":"internal","version_code":8}"#;
    for lost in [&cut as &dyn Fn(mockito::Mock) -> mockito::Mock, &busy] {
        submit(lost, format!(r#"{{"id":"b8","number":8,"submissions":[{new},{failed}]}}"#))
            .success()
            .stderr(predicate::str::contains("Sent Acme version code 8 to the internal track"));
    }

    // Only the earlier submission is there, and its problem isn't this one's.
    submit(&cut, format!(r#"{{"id":"b8","number":8,"submissions":[{failed}]}}"#))
        .code(1)
        .stderr(predicate::str::contains("cloud::submit_unknown"))
        .stderr(predicate::str::contains("/apps/com.acme.app/submissions"))
        .stderr(predicate::str::contains("An old problem.").not());
}

#[test]
fn a_submission_still_pending_exits_with_3() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let mut server = mockito::Server::new();
    let mut submit = cloud_submission(root, &mut server);
    server
        .mock("GET", "/v1/builds/b8")
        .with_body(r#"{"number":8,"submissions":[{"state":"uploading","track":"internal"}]}"#)
        .create();
    let output = submit
        .arg("--json")
        .assert()
        .code(3)
        .stderr(predicate::str::contains("/apps/com.acme.app/submissions"))
        .get_output()
        .stdout
        .clone();
    let report: serde_json::Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(report["ok"], false);
    assert_eq!(report["submission"]["state"], "uploading");
    assert_eq!(report["next_steps"][0]["command"], "lairport builds follow 8");
}

/// `lairport builds <args>` against `server`, where a second of waiting takes a millisecond.
fn builds(root: &Path, server: &mockito::ServerGuard, args: &[&str]) -> assert_cmd::assert::Assert {
    cli(root)
        .arg("builds")
        .args(args)
        .env("LAIRPORT_CLOUD_URL", server.url())
        .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
        .env("LAIRPORT_CLOUD_SECOND_MS", "1")
        .assert()
}

/// A cloud with the finished Android build b7, number 7.
fn cloud_with_build_7() -> mockito::ServerGuard {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/v1/builds")
        .match_query(mockito::Matcher::Any)
        .with_body(r#"[{"id":"b7","number":7,"platform":"android","state":"succeeded"}]"#)
        .create();
    server
        .mock("GET", "/v1/builds/b7")
        .with_body(r#"{"id":"b7","number":7,"platform":"android","format":"aab","signed":true,"signing":"upload_key"}"#)
        .create();
    server
}

/// A cloud with an upload key for `key_for` only, which takes `builds` builds and returns b1 as an
/// unsigned AAB.
fn cloud_that_leaves_bundles_unsigned(key_for: &str, builds: usize) -> (mockito::ServerGuard, mockito::Mock) {
    let mut server = mockito::Server::new();
    let projects = serde_json::json!([{ "app_id": key_for, "credentials": [{ "kind": "android-upload-key" }] }]);
    server.mock("GET", "/v1/projects").with_body(projects.to_string()).create();
    let create = server
        .mock("POST", "/v1/builds")
        .match_body(mockito::Matcher::PartialJson(serde_json::json!({ "app_id": "com.acme.app", "format": "aab" })))
        .with_body(r#"{"id":"b1","upload":{"size":1,"part_size":104857600,"parts":1}}"#)
        .expect(builds)
        .create();
    server.mock("PUT", "/v1/builds/b1/source/1").create();
    server.mock("POST", "/v1/builds/b1/start").with_body(r#"{"state":"queued"}"#).create();
    finished_log(&mut server, "succeeded");
    server
        .mock("GET", "/v1/builds/b1")
        .with_body(r#"{"number":7,"app_id":"com.acme.app","format":"aab","signed":false}"#)
        .create();
    server.mock("GET", "/v1/builds/b1/artifact").with_body("AAB BYTES").create();
    (server, create)
}

#[test]
fn cloud_aab_without_a_key_stops_before_uploading() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    lock_packages(root);
    let (server, create) = cloud_that_leaves_bundles_unsigned("com.other.app", 0);
    for store in ["--aab", "--release"] {
        cloud_build(root, &server.url())
            .arg(store)
            .assert()
            .code(1)
            .stderr(predicate::str::contains("cloud::no_upload_key"))
            .stderr(predicate::str::contains("Lairport Cloud has none for com.acme.app"))
            .stderr(predicate::str::contains("lairport credentials android push"))
            .stderr(predicate::str::contains("--allow-unsigned"))
            .stderr(predicate::str::contains("Packing the app").not());
    }
    // Google Play never takes an unsigned bundle, so --submit doesn't offer the flag, or take it.
    cloud_build(root, &server.url())
        .args(["--submit", "--allow-dirty"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("cloud::no_upload_key"))
        .stderr(predicate::str::contains("--allow-unsigned").not());
    cloud_build(root, &server.url()).args(["--submit", "--allow-unsigned"]).assert().code(2);
    create.assert();
}

#[test]
fn allow_unsigned_builds_it() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    lock_packages(root);
    let (server, create) = cloud_that_leaves_bundles_unsigned("com.other.app", 1);
    cloud_build(root, &server.url())
        .args(["--aab", "--allow-unsigned"])
        .assert()
        .success()
        .stderr(predicate::str::contains("This AAB will be unsigned, so Google Play won't take it."))
        .stderr(predicate::str::contains("Built target/mobile-cloud/build-7-unsigned.aab, unsigned because"));
    create.assert();
    assert_eq!(cloud_downloads(root), ["build-7-unsigned.aab"]);

    cli(root)
        .args(["build", "android", "--aab", "--allow-unsigned"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--cloud"));
}

/// An .aab with what Tauri bundles of `tauri.conf.json`.
fn aab(app_id: &str, server: &str, number: u32) -> Vec<u8> {
    use std::io::Write as _;

    let config = serde_json::json!({
        "identifier": app_id, "version": "1.0.0", "build": { "frontendDist": format!("{server}/") },
        "bundle": { "android": { "versionCode": number } },
    });
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("base/assets/tauri.conf.json", zip::write::SimpleFileOptions::default()).unwrap();
    zip.write_all(config.to_string().as_bytes()).unwrap();
    zip.finish().unwrap().into_inner()
}

#[test]
fn a_cloud_aab_has_a_build_record() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    add_staging_profile(root);
    std::fs::write(root.join(".gitignore"), "*\n").unwrap();
    git(root, &["init", "--quiet"]);
    git(root, &["commit", "--quiet", "--allow-empty", "--message", "First"]);
    let commit = revision(root, "HEAD");
    let download_from = |dirty: serde_json::Value, profile: &str, signed: bool, bundle: Vec<u8>| {
        let mut server = mockito::Server::new();
        let build = serde_json::json!({
            "id": "b7", "number": 7, "state": "succeeded", "platform": "android", "format": "aab", "signed": signed,
            "signing": if signed { "upload_key" } else { "" }, "git": { "sha": commit, "dirty": dirty },
            "settings": { "profile": profile },
        });
        let list = serde_json::json!([build]).to_string();
        server.mock("GET", "/v1/builds").match_query(mockito::Matcher::Any).with_body(list).create();
        server.mock("GET", "/v1/builds/b7").with_body(build.to_string()).create();
        server.mock("GET", "/v1/builds/b7/artifact").with_body(bundle).create();
        builds(root, &server, &["download", "7"]).success()
    };
    let download = |profile: &str, signed: bool, bundle: Vec<u8>| download_from(false.into(), profile, signed, bundle);
    let no_record = "Lairport has no record of this file";

    // The cloud chose the build number, so only the bundle has it.
    let path = "target/mobile-cloud/build-7.aab";
    download("production", true, aab("com.acme.app", "https://acme.com", 42))
        .stderr(predicate::str::contains(format!("lairport submit android --path {path}")))
        .stderr(predicate::str::contains("--profile").not());
    submit_dry_run(root, &["--path", path])
        .assert()
        .success()
        .stderr(predicate::str::contains(no_record).not())
        .stderr(predicate::str::contains("so submit sends it anyway").not())
        .stderr(predicate::str::contains("profile production"))
        .stderr(predicate::str::contains("server https://acme.com"))
        .stderr(predicate::str::contains("version 1.0.0 (build 42)"))
        .stderr(predicate::str::contains(format!("commit {commit}")));

    // The suggested command names the profile, which submit asks for.
    download("staging", true, aab("com.acme.staging", "https://staging.acme.com", 43))
        .stderr(predicate::str::contains(format!("lairport submit android --path {path} --profile staging")));
    submit_dry_run(root, &["--path", path])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("submit::bundle_mismatch"));
    submit_dry_run(root, &["--path", path, "--profile", "staging"])
        .assert()
        .success()
        .stderr(predicate::str::contains(no_record).not())
        .stderr(predicate::str::contains("server https://staging.acme.com"));

    // Only the cloud can submit with a profile that only the dashboard has.
    download("qa", true, aab("com.acme.qa", "https://qa.acme.com", 44))
        .stderr(predicate::str::contains("lairport submit android --build 7"));

    download("production", false, aab("com.acme.app", "https://acme.com", 45));
    submit_dry_run(root, &["--path", "target/mobile-cloud/build-7-unsigned.aab"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Build 45 is unsigned, so Google Play won't take it."));

    // The checkout is clean and at the same commit, but whoever built it had changes. A build from
    // before 0.14 doesn't say.
    let warning = format!("This build had uncommitted changes, so it doesn't match commit {}.", &commit[..7]);
    download_from(true.into(), "production", true, aab("com.acme.app", "https://acme.com", 46));
    submit_dry_run(root, &["--path", path]).assert().success().stderr(predicate::str::contains(&warning));
    submit_dry_run(root, &["--path", path, "--tag"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("submit::cannot_tag"));
    download_from(serde_json::Value::Null, "production", true, aab("com.acme.app", "https://acme.com", 47));
    submit_dry_run(root, &["--path", path, "--tag"])
        .assert()
        .success()
        .stderr(predicate::str::contains("uncommitted changes").not());
}

#[test]
fn an_unsigned_cloud_aab_is_downloaded_then_fails() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    lock_packages(root);
    // The app had its key when the build started, and not when it was signed.
    let (server, create) = cloud_that_leaves_bundles_unsigned("com.acme.app", 1);
    let output = cloud_build(root, &server.url())
        .args(["--aab", "--json"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("lairport submit android").not())
        .get_output()
        .stdout
        .clone();
    create.assert();
    let report: serde_json::Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(report["ok"], false);
    assert_eq!(report["error"]["code"], "cloud::unsigned", "{report}");
    assert_eq!(report["artifacts"][0], "target/mobile-cloud/build-7-unsigned.aab");
    assert_eq!(cloud_downloads(root), ["build-7-unsigned.aab"]);
}

#[test]
fn the_key_check_uses_the_app_the_cloud_signs_for() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    lock_packages(root);
    add_staging_profile(root);
    // The cloud signs with the key of the app the profile makes, or else of lairport.toml's own.
    let staging = ["--aab", "--profile", "staging", "--no-wait"];
    for key_for in ["com.acme.staging", "com.acme.app"] {
        let (mut server, create) = cloud_that_leaves_bundles_unsigned(key_for, 0);
        let named = server
            .mock("POST", "/v1/builds")
            .match_body(mockito::Matcher::PartialJson(serde_json::json!({
                "app_id": "com.acme.app", "profile": "staging", "package_id": "com.acme.staging", "app_version": "1.0.0",
            })))
            .with_body(r#"{"id":"b1","upload":{"size":1,"part_size":104857600,"parts":1}}"#)
            .create();
        cloud_build(root, &server.url()).args(staging).assert().success();
        named.assert();
        create.assert();
    }

    let (server, create) = cloud_that_leaves_bundles_unsigned("com.other.app", 0);
    cloud_build(root, &server.url())
        .args(staging)
        .assert()
        .code(1)
        .stderr(predicate::str::contains("Lairport Cloud has none for com.acme.staging"))
        .stderr(predicate::str::contains("lairport credentials android push --profile staging"));
    create.assert();
}

/// A cloud with the main app's upload key, which takes one build that has the `expected` settings.
fn cloud_that_takes(expected: serde_json::Value) -> (mockito::ServerGuard, mockito::Mock) {
    let mut server = mockito::Server::new();
    let projects =
        r#"[{"app_id":"com.acme.app","credentials":[{"kind":"android-upload-key"},{"kind":"play-service-account"}]}]"#;
    server.mock("GET", "/v1/projects").with_body(projects).create();
    let created = server
        .mock("POST", "/v1/builds")
        .match_body(mockito::Matcher::PartialJson(expected))
        .with_body(r#"{"id":"b1","upload":{"size":1,"part_size":104857600,"parts":1}}"#)
        .create();
    server.mock("PUT", "/v1/builds/b1/source/1").create();
    server.mock("POST", "/v1/builds/b1/start").with_body(r#"{"state":"queued"}"#).create();
    (server, created)
}

#[test]
fn an_unsigned_build_of_a_profile_suggests_its_own_key() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    lock_packages(root);
    add_staging_profile(root);
    let (mut server, _created) = cloud_that_takes(serde_json::json!({ "profile": "staging" }));
    finished_log(&mut server, "succeeded");
    server.mock("GET", "/v1/builds/b1/artifact").with_body("AAB BYTES").create();
    server
        .mock("GET", "/v1/builds/b1")
        .with_body(
            r#"{"number":7,"app_id":"com.acme.app","package_id":"com.acme.staging","format":"aab","signed":false,"settings":{"profile":"staging"}}"#,
        )
        .create();
    cloud_build(root, &server.url())
        .args(["--aab", "--profile", "staging"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("the cloud has no upload key for com.acme.staging"))
        .stderr(predicate::str::contains("lairport credentials android push --profile staging"))
        .stderr(predicate::str::contains("lairport credentials android create --cloud --profile staging"));
}

/// Adds a profile with this app ID to lairport.toml.
fn add_profile(root: &Path, name: &str, app_id: &str) {
    let path = root.join("lairport.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    let profile = format!("[profiles.{name}]\napp.id = \"{app_id}\"\nserver.url = \"https://{name}.acme.com\"\n");
    std::fs::write(path, format!("{config}\n{profile}")).unwrap();
}

#[test]
fn a_cloud_build_has_the_dashboards_changes_to_its_profile() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    lock_packages(root);
    add_profile(root, "qa", "com.acme.qa");
    let (mut server, created) = cloud_that_takes(serde_json::json!({
        "profile": "qa", "package_id": "com.acme.qa2", "app_version": "2.0.0",
    }));
    server
        .mock("GET", "/v1/projects/com.acme.app/profiles")
        .with_body(
            r#"[{"name":"qa","overrides":[{"key":"app.id","value":"com.acme.qa2"},{"key":"app.version","value":"2.0.0"}]}]"#,
        )
        .create();
    cloud_build(root, &server.url())
        .args(["--profile", "qa", "--allow-dirty", "--submit=production"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("Acme 2.0.0 to everyone on Google Play"))
        .stderr(predicate::str::contains("app ID com.acme.qa2"));
    cloud_build(root, &server.url()).args(["--aab", "--profile", "qa", "--no-wait"]).assert().success();
    created.assert();
}

#[test]
fn a_cloud_build_leaves_the_app_id_out_when_only_the_cloud_knows_it() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    lock_packages(root);
    // The dashboard may set the app ID of a profile that lairport.toml doesn't have, and the cloud
    // takes only lowercase IDs.
    add_profile(root, "staging", "com.acme.appStaging");
    for profile in ["beta", "development", "staging"] {
        let (server, created) = cloud_that_takes(serde_json::json!({
            "profile": profile, "package_id": null, "app_version": "1.0.0",
        }));
        cloud_build(root, &server.url()).args(["--profile", profile, "--no-wait"]).assert().success();
        created.assert();
    }
    // Google Play would refuse it as the main app, so it stops before the upload.
    let server = cloud_with_an_upload();
    cloud_build(root, &server.url())
        .args(["--profile", "staging", "--allow-dirty", "--submit"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("cloud::uppercase_app_id"))
        .stderr(predicate::str::contains("profiles.staging.app.id"))
        .stderr(predicate::str::contains("Packing the app").not());
}

/// The names of the files in the app's folder of cloud downloads.
fn cloud_downloads(root: &Path) -> Vec<String> {
    let files = std::fs::read_dir(root.join("target/mobile-cloud")).unwrap();
    let mut names: Vec<String> = files.map(|file| file.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

#[test]
fn builds_download_leaves_no_partial_file() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let mut server = cloud_with_build_7();
    let cut = server.mock("GET", "/v1/builds/b7/artifact").with_chunked_body(cut_short).expect(3).create();
    builds(root, &server, &["download", "7"])
        .code(1)
        .stderr(predicate::str::contains("cloud::download_failed"))
        .stderr(predicate::str::contains("couldn't download build-7.aab"))
        .stderr(predicate::str::contains("run `lairport builds download 7`"));
    cut.assert();
    assert!(cloud_downloads(root).is_empty(), "{:?}", cloud_downloads(root));
    cut.remove();

    // A busy server and one broken download are tried again.
    let busy = server.mock("GET", "/v1/builds/b7/artifact").with_status(503).expect(1).create();
    let cut = server.mock("GET", "/v1/builds/b7/artifact").with_chunked_body(cut_short).expect(1).create();
    server.mock("GET", "/v1/builds/b7/artifact").with_body("AAB BYTES").create();
    builds(root, &server, &["download", "7"]).success();
    busy.assert();
    cut.assert();
    assert_eq!(cloud_downloads(root), ["build-7.aab"]);
    assert_eq!(std::fs::read_to_string(root.join("target/mobile-cloud/build-7.aab")).unwrap(), "AAB BYTES");

    // A later download that fails leaves the finished one alone, and a refusal isn't tried again.
    let mut server = cloud_with_build_7();
    let gone = server
        .mock("GET", "/v1/builds/b7/artifact")
        .with_status(404)
        .with_body(r#"{"error":"no_artifact","message":"The build has no artifact yet."}"#)
        .expect(1)
        .create();
    builds(root, &server, &["download", "7"])
        .code(1)
        .stderr(predicate::str::contains("The build has no artifact yet."));
    gone.assert();
    assert_eq!(cloud_downloads(root), ["build-7.aab"]);
}

#[test]
fn a_wrong_hash_is_refused() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let mut server = cloud_with_build_7();
    let wrong = server
        .mock("GET", "/v1/builds/b7/artifact")
        .with_header("x-sha256", &"0".repeat(64))
        .with_body("abc")
        .expect(3)
        .create();
    builds(root, &server, &["download", "7"])
        .code(1)
        .stderr(predicate::str::contains("cloud::download_failed"))
        .stderr(predicate::str::contains("SHA-256"));
    wrong.assert();
    assert!(cloud_downloads(root).is_empty(), "{:?}", cloud_downloads(root));

    wrong.remove();
    server
        .mock("GET", "/v1/builds/b7/artifact")
        .with_header("x-sha256", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        .with_body("abc")
        .create();
    builds(root, &server, &["download", "7"]).success();
    assert_eq!(cloud_downloads(root), ["build-7.aab"]);
}

#[test]
fn builds_lists_follows_and_downloads_by_number() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let mut server = mockito::Server::new();
    let of = |platform: Option<&str>| {
        let mut query = vec![mockito::Matcher::UrlEncoded("project".into(), "com.acme.app".into())];
        query.extend(platform.map(|name| mockito::Matcher::UrlEncoded("platform".into(), name.into())));
        mockito::Matcher::AllOf(query)
    };
    server
        .mock("GET", "/v1/builds")
        .match_query(of(None))
        .with_body(
            r#"[{"id":"b9","number":9,"platform":"android","state":"building","git_sha":"0a1b2c3d4e5f","created_at":1000},
                {"id":"b8","number":8,"platform":"android","state":"succeeded","git_sha":null,"created_at":900},
                {"id":"d7","number":7,"platform":"desktop","state":"succeeded","git_sha":null,"created_at":800},
                {"id":"b6","number":6,"platform":"android","state":"failed","error":"Out of memory.","refunded":1,"created_at":700},
                {"id":"b5","number":5,"platform":"android","state":"created","created_at":600},
                {"id":"i4","number":4,"platform":"ios","state":"succeeded","created_at":500}]"#,
        )
        .create();
    let empty = server.mock("GET", "/v1/builds").match_query(of(Some("desktop"))).with_body("[]").expect(1).create();

    // The list, and the same as JSON.
    builds(root, &server, &[])
        .success()
        .stdout(predicate::str::contains("  #9    android  building   0a1b2c3"))
        .stdout(predicate::str::contains("  #7    desktop  succeeded  -"));
    let output = builds(root, &server, &["--json"]).success().get_output().stdout.clone();
    let report: serde_json::Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(report["builds"][1]["number"], 8);
    builds(root, &server, &["--platform", "desktop"])
        .success()
        .stderr(predicate::str::contains("com.acme.app has no desktop cloud builds yet."));
    empty.assert();
    empty.remove();

    // Follow shows the log, downloads the bundle, and waits for its submission.
    server
        .mock("GET", "/v1/builds/b9/logs?from=0")
        .with_header("x-build-state", "succeeded")
        .with_header("x-next-offset", "5")
        .with_body("Done\n")
        .create();
    server
        .mock("GET", "/v1/builds/b9")
        .with_body(
            r#"{"number":9,"format":"aab","signed":true,"signing":"upload_key","settings":{"destination":"QA testers"},
                "submissions":[{"state":"succeeded","track":"alpha","destination":"QA testers","version_code":9}]}"#,
        )
        .create();
    server.mock("GET", "/v1/builds/b9/artifact").with_body("AAB").create();
    let output = builds(root, &server, &["follow", "9", "--json"])
        .success()
        .stderr(predicate::str::contains("Done\n"))
        .stderr(predicate::str::contains("Sent Acme version code 9 to QA testers"))
        .get_output()
        .stdout
        .clone();
    let report: serde_json::Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(report["artifacts"][0], "target/mobile-cloud/build-9.aab");
    assert_eq!(report["submission"]["state"], "succeeded");

    // Download fetches a finished build again, without its log.
    server
        .mock("GET", "/v1/builds/b8")
        .with_body(r#"{"number":8,"format":"apk","signed":true,"signing":"upload_key","settings":{"destination":null},"submissions":[]}"#)
        .create();
    server.mock("GET", "/v1/builds/b8/artifact").with_body("APK").create();
    server.mock("GET", "/v1/builds/b8/install").with_status(404).create();
    builds(root, &server, &["download", "8"])
        .success()
        .stderr(predicate::str::contains("adb install target/mobile-cloud/build-8.apk"));

    // New Windows builds have no .msi, but an older one still downloads.
    server
        .mock("GET", "/v1/builds/d7")
        .with_body(
            r#"{"number":7,"app_id":"com.acme.app","format":"linux,windows","settings":{"destination":null},"submissions":[],
                "artifacts":[{"name":"Acme_1.0.0_amd64.deb"},{"name":"Acme_1.0.0_x64_en-US.msi"}]}"#,
        )
        .create();
    server.mock("GET", "/v1/builds/d7/artifacts/Acme_1.0.0_amd64.deb").with_body("DEB").create();
    server.mock("GET", "/v1/builds/d7/artifacts/Acme_1.0.0_x64_en-US.msi").with_body("MSI").create();
    builds(root, &server, &["download", "7"]).success();
    let msi = root.join("target/mobile-cloud/build-7/Acme_1.0.0_x64_en-US.msi");
    assert_eq!(std::fs::read_to_string(msi).unwrap(), "MSI");

    // An iOS simulator build is a zipped .app, which needs no signing.
    server.mock("GET", "/v1/builds/i4").with_body(r#"{"number":4,"format":"simulator","signed":false}"#).create();
    server.mock("GET", "/v1/builds/i4/artifact").with_body("ZIP").create();
    builds(root, &server, &["download", "4"]).success().stderr(predicate::str::contains("upload key").not());
    assert_eq!(cloud_downloads(root), ["build-4-simulator.zip", "build-7", "build-8.apk", "build-9.aab"]);

    // Builds with nothing to download say why.
    for (args, code, text) in [
        (["download", "9"], "cloud::not_finished", "run `lairport builds follow 9`"),
        (["download", "6"], "cloud::build_failed", "Out of memory. Its 1 credit was refunded."),
        (["download", "5"], "cloud::not_started", "cloud build #5 hasn't started"),
        (["follow", "5"], "cloud::not_started", "cloud build #5 hasn't started"),
        (["follow", "3"], "cloud::no_such_build", "com.acme.app has no cloud build #3 among its latest 50"),
    ] {
        builds(root, &server, &args)
            .code(1)
            .stderr(predicate::str::contains(code))
            .stderr(predicate::str::contains(text));
    }
}

#[test]
fn build_desktop_cloud_downloads_every_installer_and_refuses_macos() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    lock_packages(root);
    let home = TempDir::new().unwrap();
    let mut server = mockito::Server::new();
    let create = server
        .mock("POST", "/v1/builds")
        .match_body(mockito::Matcher::PartialJson(serde_json::json!({
            "app_id": "com.acme.app", "platform": "desktop", "format": "windows"
        })))
        .with_body(r#"{"id":"d1","upload":{"size":1,"part_size":104857600,"parts":1}}"#)
        .create();
    server.mock("PUT", "/v1/builds/d1/source/1").create();
    server
        .mock("POST", "/v1/builds/d1/start")
        .with_body(r#"{"charged":[{"bucket":"plan:2026-12","credits":1}]}"#)
        .create();
    server
        .mock("GET", "/v1/builds/d1/logs?from=0")
        .with_header("x-build-state", "succeeded")
        .with_header("x-next-offset", "6")
        .with_body("Built\n")
        .create();
    // A name that would leave the download folder is skipped.
    server
        .mock("GET", "/v1/builds/d1")
        .with_body(
            r#"{"id":"d1","number":3,"app_id":"com.acme.app","platform":"desktop","artifacts":[
                {"name":"Acme_1.0.0_x64-setup.exe"},{"name":"Acme_1.0.0_x64_en-US.msi"},{"name":"../escape.exe"}]}"#,
        )
        .create();
    server.mock("GET", "/v1/builds/d1/artifacts/Acme_1.0.0_x64-setup.exe").with_body("EXE").create();
    server.mock("GET", "/v1/builds/d1/artifacts/Acme_1.0.0_x64_en-US.msi").with_body("MSI").create();
    let lairport = |args: &[&str]| {
        let mut command = cli(root);
        crate::home(command.args(args), home.path())
            .env("LAIRPORT_CLOUD_URL", server.url())
            .env("LAIRPORT_CLOUD_TOKEN", "lrm_test");
        command
    };

    lairport(&["build", "desktop", "--cloud", "--target", "windows"])
        .assert()
        .success()
        .stderr(predicate::str::contains("using 1 credit"))
        .stderr(predicate::str::contains("Built the installers"))
        .stderr(predicate::str::contains("The Windows installers are unsigned"))
        .stderr(predicate::str::contains("/apps/com.acme.app/signing"));
    create.assert();
    let dir = root.join("target/mobile-cloud/build-3");
    assert_eq!(std::fs::read_to_string(dir.join("Acme_1.0.0_x64-setup.exe")).unwrap(), "EXE");
    assert_eq!(std::fs::read_to_string(dir.join("Acme_1.0.0_x64_en-US.msi")).unwrap(), "MSI");
    assert!(!root.join("target/mobile-cloud/escape.exe").exists());

    // The cloud has no key to sign updates with.
    let toml = root.join("lairport.toml");
    let text = std::fs::read_to_string(&toml).unwrap().replacen("[plugins]\n", "[plugins]\nupdater = true\n", 1);
    std::fs::write(&toml, format!("{text}\n[updater]\npublic_key = \"a2V5\"\n")).unwrap();
    lairport(&["sync"]).assert().success();
    lairport(&["build", "desktop", "--cloud", "--target", "windows"])
        .assert()
        .success()
        .stderr(predicate::str::contains("makes the installers without update files"));

    lairport(&["build", "desktop", "--cloud", "--target", "macos"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("build::cloud_macos_soon"));
}

#[test]
fn submit_android_build_sends_that_cloud_build_to_a_destination_without_downloading_it() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let home = TempDir::new().unwrap();
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/v1/builds")
        .match_query(mockito::Matcher::AllOf(vec![
            mockito::Matcher::UrlEncoded("project".into(), "com.acme.app".into()),
            mockito::Matcher::UrlEncoded("platform".into(), "android".into()),
        ]))
        .with_body(r#"[{"id":"b9","number":9},{"id":"b8","number":8}]"#)
        .create();
    server
        .mock("GET", "/v1/projects/com.acme.app/destinations")
        .with_body(r#"[{"name":"QA testers","track":"alpha"}]"#)
        .create();
    let submit = server
        .mock("POST", "/v1/builds/b8/submit")
        .match_body(mockito::Matcher::Json(serde_json::json!({
            "destination": "QA testers",
            "rollout": 12.5,
            "notes": "Faster sync.",
        })))
        .with_status(202)
        .with_body("{}")
        .create();
    server
        .mock("GET", "/v1/builds/b8")
        .with_body(
            r#"{"id":"b8","submissions":[{"state":"succeeded","track":"alpha","destination":"QA testers","version_code":8,"release_status":"inProgress","rollout":0.125}]}"#,
        )
        .create();
    std::fs::write(root.join("notes.txt"), "  Faster sync.\n").unwrap();

    crate::home(&mut cli(root), home.path())
        .args([
            "submit",
            "android",
            "--build",
            "8",
            "--to",
            "QA testers",
            "--rollout",
            "12.5%",
            "--notes-file",
            "notes.txt",
        ])
        .env("LAIRPORT_CLOUD_URL", server.url())
        .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
        .assert()
        .success()
        .stderr(predicate::str::contains(
            "Sent Acme version code 8 to QA testers, the alpha track on Google Play, rolling out to 12.5% of users.",
        ));
    submit.assert();
}

#[test]
fn submit_android_build_dry_run_sends_nothing() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/v1/builds")
        .match_query(mockito::Matcher::Any)
        .with_body(
            r#"[{"id":"b8","number":8,"build_number":42,"git_sha":"0a1b2c3d"},
                {"id":"b7","number":7,"build_number":null,"git_sha":null}]"#,
        )
        .create();
    // As the API has it, only the build itself names its profile.
    server
        .mock("GET", "/v1/builds/b8")
        .with_body(r#"{"id":"b8","build_number":42,"git":{"sha":"0a1b2c3d"},"settings":{"profile":"staging"}}"#)
        .create();
    server
        .mock("GET", "/v1/builds/b7")
        .with_body(r#"{"id":"b7","build_number":null,"git":null,"settings":{"profile":null}}"#)
        .create();
    server
        .mock("GET", "/v1/projects/com.acme.app/destinations")
        .with_body(r#"[{"name":"QA testers","track":"alpha"}]"#)
        .create();
    let sent = server.mock("POST", mockito::Matcher::Any).expect(0).create();
    let submit = |args: &[&str]| {
        let mut command = cli(root);
        command
            .args(["submit", "android", "--dry-run", "--build"])
            .args(args)
            .env("LAIRPORT_CLOUD_URL", server.url())
            .env("LAIRPORT_CLOUD_TOKEN", "lrm_test");
        command
    };

    cli(root).args(["config", "set", "plugins.media", "true"]).assert().success();
    submit(&["8", "--to", "QA testers", "--rollout", "12.5%", "--notes", "Faster sync."])
        .assert()
        .success()
        .stderr(predicate::str::contains("lairport submit android would:"))
        .stderr(predicate::str::contains("send cloud build 8 of com.acme.app to QA testers on Google Play"))
        .stderr(predicate::str::contains("the alpha track"))
        .stderr(predicate::str::contains("version code 42"))
        .stderr(predicate::str::contains("profile staging"))
        .stderr(predicate::str::contains("commit 0a1b2c3d"))
        .stderr(predicate::str::contains("roll it out to 12.5% of users first"))
        .stderr(predicate::str::contains("with the release notes \"Faster sync.\""))
        .stderr(predicate::str::contains("Google Play asks you to declare why the app plays media"));
    submit(&["7"])
        .assert()
        .success()
        .stderr(predicate::str::contains("to internal on Google Play"))
        .stderr(predicate::str::contains("profile production"));
    submit(&["6"]).assert().code(1).stderr(predicate::str::contains("cloud::no_such_build"));
    sent.assert();
}

#[test]
fn promote_and_rollout_move_a_release_on_google_play_without_building() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let home = TempDir::new().unwrap();
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/v1/projects/com.acme.app/destinations")
        .with_body(r#"[{"name":"Google Play production","track":"production"}]"#)
        .create();
    server.mock("GET", "/v1/projects/com.acme.app/submissions").with_body("[]").create();
    let promote = server
        .mock("POST", "/v1/projects/com.acme.app/destinations/Google%20Play%20production/promote")
        .match_body(mockito::Matcher::Json(serde_json::json!({ "version_code": 42, "rollout": 10.0, "notes": null })))
        .with_status(201)
        .with_body(r#"{"kind":"promote","state":"succeeded","track":"production","version_code":42,"release_status":"inProgress"}"#)
        .create();
    let halt = server
        .mock("POST", "/v1/projects/com.acme.app/destinations/production/rollout")
        .match_body(mockito::Matcher::Json(serde_json::json!({ "action": "halt" })))
        .with_body(r#"{"version_code":42,"status":"halted","rollout":10}"#)
        .create();
    let widen = server
        .mock("POST", "/v1/projects/com.acme.app/destinations/production/rollout")
        .match_body(mockito::Matcher::Json(serde_json::json!({ "rollout": 50.0 })))
        .with_body(r#"{"version_code":42,"status":"inProgress","rollout":50}"#)
        .create();
    let lairport = |args: &[&str]| {
        let mut command = cli(root);
        crate::home(command.args(args), home.path())
            .env("LAIRPORT_CLOUD_URL", server.url())
            .env("LAIRPORT_CLOUD_TOKEN", "lrm_test");
        command
    };

    lairport(&["promote", "42", "--to", "Google Play production", "--rollout", "10", "--force"])
        .assert()
        .success()
        .stderr(predicate::str::contains(
            "Promoted version code 42 to the production track on Google Play, rolling out to 10% of users.",
        ))
        .stderr(predicate::str::contains("lairport rollout production 50%"));
    lairport(&["rollout", "production", "--halt"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Halted the rollout of version code 42 on production."));
    lairport(&["rollout", "production", "50%", "--force"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Version code 42 now rolls out to 50% of users on production."));
    for mock in [promote, halt, widen] {
        mock.assert();
    }

    // Refused before anything reaches Lairport Cloud.
    lairport(&["rollout", "production", "150%"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("isn't a percent of users"));
    lairport(&["rollout", "production"]).assert().code(2);
    lairport(&["build", "android", "--rollout", "10%"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("build::release_without_submit"));
    lairport(&["submit", "ios", "--notes", "New"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("submit::release_android_only"));
}

/// `lairport <args>` against a cloud with the Android build 8, an upload key, a Play service account,
/// and two saved destinations: Everyone, on the production track, and QA testers, on alpha.
fn cloud_with_destinations(root: &Path) -> (mockito::ServerGuard, impl Fn(&str, &[&str]) -> Command) {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/v1/projects/com.acme.app/destinations")
        .with_body(r#"[{"name":"QA testers","track":"alpha"},{"name":"Everyone","track":"production"}]"#)
        .create();
    server
        .mock("GET", "/v1/projects")
        .with_body(
            r#"[{"app_id":"com.acme.app","credentials":[{"kind":"android-upload-key"},{"kind":"play-service-account"}]}]"#,
        )
        .create();
    server
        .mock("GET", "/v1/builds")
        .match_query(mockito::Matcher::Any)
        .with_body(r#"[{"id":"b8","number":8,"build_number":42,"git_sha":"0a1b2c3d"}]"#)
        .create();
    server
        .mock("GET", "/v1/builds/b8")
        .with_body(r#"{"id":"b8","build_number":42,"git":{"sha":"0a1b2c3d"},"settings":{"profile":"staging"}}"#)
        .create();
    server
        .mock("GET", "/v1/projects/com.acme.app/submissions")
        .with_body(
            r#"[{"version_code":42,"state":"failed","profile":"qa"},
                {"version_code":42,"state":"succeeded","profile":"staging","package_id":"com.acme.staging","git_sha":"0a1b2c3d"},
                {"version_code":42,"state":"succeeded","profile":null,"package_id":"com.acme.app","git_sha":null}]"#,
        )
        .create();
    let root = root.to_owned();
    let run = move |url: &str, args: &[&str]| {
        let mut command = cli(&root);
        command.args(args).env("LAIRPORT_CLOUD_URL", url).env("LAIRPORT_CLOUD_TOKEN", "lrm_test");
        command
    };
    (server, run)
}

#[test]
fn production_needs_force_without_a_terminal() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    lock_packages(root);
    kept_build(root, 12, b"signed bundle", |_| {});
    let (mut server, run) = cloud_with_destinations(root);
    let sent = server.mock("POST", mockito::Matcher::Any).expect(0).create();
    let url = server.url();
    let start_smaller = "Add `--rollout 10%` to start with fewer people";

    // A saved destination on the production track counts as much as the track's own name.
    let everyone: [(&[&str], &str); 7] = [
        (&["submit", "android", "--build", "8", "--to", "production"], "Acme version code 42"),
        (&["submit", "android", "--build", "8", "--to", "Everyone"], "Acme version code 42"),
        (&["build", "android", "--cloud", "--allow-dirty", "--submit=production"], "Acme 1.0.0"),
        (
            &["build", "android", "--cloud", "--allow-dirty", "--submit=Everyone", "--build-number", "9"],
            "Acme 1.0.0 (build 9)",
        ),
        // Only the dashboard has the staging profile here, so its app goes by its ID.
        (&["promote", "42", "--to", "production"], "com.acme.staging version code 42"),
        (&["promote", "42", "--to", "Everyone"], "com.acme.staging version code 42"),
        (&["rollout", "Everyone", "--complete"], "Acme"),
    ];
    for (args, what) in everyone {
        let refused = run(&url, args)
            .assert()
            .code(1)
            .stderr(predicate::str::contains("submit::needs_force"))
            .stderr(predicate::str::contains(format!("this releases {what} to everyone on Google Play")))
            .stderr(predicate::str::contains("pass --force to release it without asking"))
            .stderr(predicate::str::contains("Packing the app").not());
        // `rollout` has no --rollout to add.
        refused.stderr(predicate::str::contains(start_smaller).count(usize::from(args[0] != "rollout")));
    }
    run(&url, &["submit", "android", "--build", "8", "--to", "production"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("profile staging"))
        .stderr(predicate::str::contains("commit 0a1b2c3d"));
    run(&url, &["promote", "42", "--to", "Everyone", "--rollout", "10%"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains(
            "this releases com.acme.staging version code 42 to 10% of users on Google Play",
        ))
        .stderr(predicate::str::contains(start_smaller).not());
    run(&url, &["rollout", "production", "50%"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("this releases Acme to 50% of users on Google Play"));
    run(&url, &["rollout", "production", "--resume"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("this releases Acme to more users on Google Play"));

    // From this machine, whether the flag or release.play_track names the track.
    let key = root.join("google-play.json");
    let account = serde_json::json!({ "client_email": "a@b.iam.gserviceaccount.com", "private_key": "key", "token_uri": "https://oauth2.googleapis.com/token" });
    std::fs::write(&key, account.to_string()).unwrap();
    let submit = |args: &[&str]| {
        let mut command = run(&url, &["submit", "android"]);
        command.args(args).env("GOOGLE_APPLICATION_CREDENTIALS", &key).env("LAIRPORT_GOOGLE_API", &url);
        command.assert().code(1)
    };
    let refused = "this releases Acme 1.0.0 (build 12) to everyone on Google Play";
    submit(&["--track", "production"])
        .stderr(predicate::str::contains("submit::needs_force"))
        .stderr(predicate::str::contains("server https://acme.com"))
        .stderr(predicate::str::contains("track production"))
        .stderr(predicate::str::contains(refused));
    cli(root).args(["config", "set", "release.play_track", "production"]).assert().success();
    submit(&[]).stderr(predicate::str::contains(refused));
    sent.assert();
}

#[test]
fn promote_sends_the_profile_only_when_named() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let (mut server, run) = cloud_with_destinations(root);
    let url = server.url();
    let path = "/v1/projects/com.acme.app/destinations/Everyone/promote";
    let promote = ["promote", "42", "--to", "Everyone", "--force"];
    let body = serde_json::json!({ "version_code": 42, "rollout": null, "notes": null });

    // The cloud's own message says which flag to add.
    let message = "Build #8 uses the staging profile. To release it anyway, name its profile with `--profile staging`.";
    let refused = server
        .mock("POST", path)
        .match_body(mockito::Matcher::Json(body.clone()))
        .with_status(422)
        .with_body(serde_json::json!({ "error": "profile_not_production", "message": message }).to_string())
        .create();
    run(&url, &promote)
        .assert()
        .code(1)
        .stderr(predicate::str::contains("cloud::profile_not_production"))
        .stderr(predicate::str::contains("name its profile with `--profile staging`"));
    refused.assert();

    let mut named = body;
    named["profile"] = "staging".into();
    let promoted = server
        .mock("POST", path)
        .match_body(mockito::Matcher::Json(named))
        .with_body(r#"{"track":"production","release_status":"completed"}"#)
        .create();
    run(&url, &[&promote[..], &["--profile", "staging"]].concat())
        .assert()
        .success()
        .stderr(predicate::str::contains("app ID com.acme.staging"))
        .stderr(predicate::str::contains("profile staging"))
        .stderr(predicate::str::contains("commit 0a1b2c3d"));
    promoted.assert();
    // The profile picks the release that the plan shows.
    run(&url, &["promote", "42", "--to", "Everyone", "--profile", "production", "--dry-run"])
        .assert()
        .success()
        .stderr(predicate::str::contains("app ID com.acme.app"))
        .stderr(predicate::str::contains("profile production"));

    // A rollout names the app that changed, when it isn't lairport.toml's own.
    let halted = server
        .mock("POST", "/v1/projects/com.acme.app/destinations/Everyone/rollout")
        .match_body(mockito::Matcher::Json(serde_json::json!({ "action": "halt", "profile": "staging" })))
        .with_body(r#"{"version_code":42,"status":"halted","rollout":10,"package_id":"com.acme.staging"}"#)
        .create();
    run(&url, &["rollout", "Everyone", "--halt", "--profile", "staging"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Halted the rollout of version code 42 of com.acme.staging on Everyone."))
        .stderr(predicate::str::contains("`lairport rollout Everyone --resume --profile staging` carries on"));
    halted.assert();
}

#[test]
fn promote_stops_when_the_version_code_was_never_sent_with_the_profile() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let (mut server, run) = cloud_with_destinations(root);
    let sent = server.mock("POST", mockito::Matcher::Any).expect(0).create();
    for more in [&[][..], &["--dry-run"]] {
        run(&server.url(), &[&["promote", "42", "--to", "beta", "--profile", "qa"], more].concat())
            .assert()
            .code(1)
            .stderr(predicate::str::contains("submit::bundle_mismatch"))
            .stderr(predicate::str::contains(
                "version code 42 was sent to Google Play with the `production` and `staging` profiles, not `qa`",
            ))
            .stderr(predicate::str::contains("pass `--profile staging`"));
    }
    // The list has only the latest submissions, so the cloud answers for an older one.
    run(&server.url(), &["promote", "7", "--to", "beta", "--profile", "qa", "--dry-run"])
        .assert()
        .success()
        .stderr(predicate::str::contains("The app's latest submissions don't have version code 7"))
        .stderr(predicate::str::contains("release version code 7 to beta on Google Play"));
    sent.assert();
}

#[test]
fn a_release_names_the_profiles_app() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    add_staging_profile(root);
    cli(root).args(["config", "set", "profiles.staging.app.name", "Acme Staging"]).assert().success();
    let (server, run) = cloud_with_destinations(root);
    let refused = |args: &[&str]| run(&server.url(), args).assert().code(1);
    refused(&["promote", "42", "--to", "production", "--profile", "staging"])
        .stderr(predicate::str::contains("release version code 42 of com.acme.staging to production"))
        .stderr(predicate::str::contains("this releases Acme Staging version code 42 to everyone"))
        .stderr(predicate::str::contains("com.acme.app").not());
    refused(&["submit", "android", "--build", "8", "--to", "production", "--profile", "staging"])
        .stderr(predicate::str::contains("send cloud build 8 of com.acme.staging to production"))
        .stderr(predicate::str::contains("this releases Acme Staging version code 42 to everyone"));
    refused(&["rollout", "production", "--complete", "--profile", "staging"])
        .stderr(predicate::str::contains("complete the rollout of com.acme.staging on production"))
        .stderr(predicate::str::contains("this releases Acme Staging to everyone"));
    // This machine doesn't know a profile that only the dashboard has, and says so rather than guess.
    refused(&["rollout", "production", "--complete", "--profile", "qa"])
        .stderr(predicate::str::contains("complete the rollout of the qa profile's app on production"));
}

#[test]
fn submit_build_sends_the_profile_only_when_named() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    add_staging_profile(root);
    let (mut server, run) = cloud_with_destinations(root);
    let url = server.url();
    let submit = ["submit", "android", "--build", "8", "--to", "Everyone", "--force"];
    // It stops here, so nothing waits for Google Play.
    let mut refuse = |body: serde_json::Value| {
        let refusal = r#"{"error":"profile_not_production","message":"Name its profile."}"#;
        let body = mockito::Matcher::Json(body);
        server.mock("POST", "/v1/builds/b8/submit").match_body(body).with_status(422).with_body(refusal).create()
    };
    let unnamed = refuse(serde_json::json!({ "destination": "Everyone", "rollout": null, "notes": null }));
    let named =
        refuse(serde_json::json!({ "destination": "Everyone", "rollout": null, "notes": null, "profile": "staging" }));
    for more in [&[][..], &["--profile", "staging"]] {
        run(&url, &[&submit[..], more].concat())
            .assert()
            .code(1)
            .stderr(predicate::str::contains("Submitting cloud build 8."))
            .stderr(predicate::str::contains("app ID com.acme.staging"))
            .stderr(predicate::str::contains("profile staging"))
            .stderr(predicate::str::contains("cloud::profile_not_production"));
    }
    unnamed.assert();
    named.assert();

    run(&url, &[&submit[..], &["--profile", "production"]].concat())
        .assert()
        .code(1)
        .stderr(predicate::str::contains("submit::bundle_mismatch"))
        .stderr(predicate::str::contains("cloud build 8 was built with the `staging` profile, not `production`"))
        .stderr(predicate::str::contains("pass `--profile staging`"));
}

#[test]
fn a_release_to_testers_never_asks() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let (mut server, run) = cloud_with_destinations(root);
    let promoted = server
        .mock("POST", "/v1/projects/com.acme.app/destinations/QA%20testers/promote")
        .with_body(r#"{"track":"alpha","release_status":"completed"}"#)
        .create();
    run(&server.url(), &["promote", "42", "--to", "QA testers"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Promoted version code 42 to the alpha track on Google Play."));
    promoted.assert();
}

#[test]
fn rollout_halt_never_asks() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let mut server = mockito::Server::new();
    // Stopping a bad release waits for nothing else, not even the track's name.
    let looked = server.mock("GET", mockito::Matcher::Any).expect(0).create();
    let halt = server
        .mock("POST", "/v1/projects/com.acme.app/destinations/Everyone/rollout")
        .match_body(mockito::Matcher::Json(serde_json::json!({ "action": "halt" })))
        .with_body(r#"{"version_code":42,"status":"halted","rollout":10}"#)
        .create();
    cli(root)
        .args(["rollout", "Everyone", "--halt"])
        .env("LAIRPORT_CLOUD_URL", server.url())
        .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
        .assert()
        .success()
        .stderr(predicate::str::contains("Halted the rollout of version code 42 on Everyone."));
    halt.assert();
    looked.assert();
}

#[test]
fn promote_dry_run_sends_nothing() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let (mut server, run) = cloud_with_destinations(root);
    let sent = server.mock("POST", mockito::Matcher::Any).expect(0).create();
    let url = server.url();
    run(&url, &["promote", "42", "--to", "Everyone", "--rollout", "10%", "--notes", "Faster sync.", "--dry-run"])
        .assert()
        .success()
        .stderr(predicate::str::contains("lairport promote would:"))
        .stderr(predicate::str::contains("release version code 42 of com.acme.staging to Everyone on Google Play"))
        .stderr(predicate::str::contains("the production track"))
        .stderr(predicate::str::contains("roll it out to 10% of users first"))
        .stderr(predicate::str::contains("with the release notes \"Faster sync.\""));
    for (change, step) in [
        ("50%", "change the rollout of com.acme.app on Everyone to 50% of users"),
        ("100%", "complete the rollout of com.acme.app on Everyone, which releases it to everyone"),
        ("--complete", "complete the rollout of com.acme.app on Everyone, which releases it to everyone"),
        ("--resume", "resume the rollout of com.acme.app on Everyone"),
        ("--halt", "halt the rollout of com.acme.app on Everyone"),
    ] {
        run(&url, &["rollout", "Everyone", change, "--dry-run"])
            .assert()
            .success()
            .stderr(predicate::str::contains("lairport rollout would:"))
            .stderr(predicate::str::contains(step));
    }
    run(&url, &["promote", "42", "--to", "QA", "--dry-run"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("cloud::no_such_destination"))
        .stderr(predicate::str::contains("com.acme.app has no destination named \"QA\""))
        .stderr(predicate::str::contains("lairport destinations"));
    sent.assert();
}

#[test]
fn login_saves_the_approved_token_where_cargo_reads_it_and_logout_forgets_it() {
    let home = TempDir::new().unwrap();
    let mut server = mockito::Server::new();
    server
        .mock("POST", "/v1/auth/device")
        .with_body(r#"{"device_code":"dev-1","user_code":"ABCD-EFGH","verification_uri":"https://app.test/device","interval":0,"expires_in":60}"#)
        .create();
    // Pending once, then approved, as when the developer takes a moment in the dashboard. Mockito
    // answers with the first mock still short of its expected calls.
    server
        .mock("POST", "/v1/auth/device/token")
        .match_body(mockito::Matcher::Json(serde_json::json!({ "device_code": "dev-1" })))
        .with_status(400)
        .with_body(r#"{"error":"authorization_pending"}"#)
        .expect(1)
        .create();
    server.mock("POST", "/v1/auth/device/token").with_body(r#"{"token":"lp_live_123","account":"Acme"}"#).create();
    let url = server.url();
    let lairport = |args: &[&str]| {
        let mut command = crate::lairport();
        crate::home(command.args(args), home.path()).env("LAIRPORT_CLOUD_URL", &url);
        command
    };

    lairport(&["login"])
        .assert()
        .success()
        .stderr(predicate::str::contains("ABCD-EFGH"))
        .stderr(predicate::str::contains("Signed in to Acme"));

    let saved = home.path().join(".lairport/cloud.json");
    let settings: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&saved).unwrap()).unwrap();
    assert_eq!(settings["token"], "lp_live_123");
    #[cfg(unix)]
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&saved).unwrap().permissions()) & 0o777,
        0o600
    );
    lairport(&["registry-token"]).assert().success().stdout("lp_live_123\n");

    let revoke = server
        .mock("DELETE", "/v1/tokens/current")
        .match_header("authorization", "Bearer lp_live_123")
        .with_status(204)
        .expect(1)
        .create();
    lairport(&["logout"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Signed out"))
        .stderr(predicate::str::contains("stays valid").not());
    revoke.assert();
    assert!(!saved.exists());
    lairport(&["registry-token"]).assert().failure().stderr(predicate::str::contains("lairport login"));
}

#[test]
fn login_saves_a_registry_token_and_revokes_the_old_sign_in() {
    let home = TempDir::new().unwrap();
    let saved = home.path().join(".lairport/cloud.json");
    let mut old_cloud = mockito::Server::new();
    let old = serde_json::json!({ "url": old_cloud.url(), "token": "lrm_old", "registry_token": "lrm_old_registry" });
    std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
    std::fs::write(&saved, old.to_string()).unwrap();
    let revokes = |server: &mut mockito::ServerGuard, token: &str| {
        server
            .mock("DELETE", "/v1/tokens/current")
            .match_header("authorization", format!("Bearer {token}").as_str())
            .with_body(r#"{"ok":true}"#)
            .expect(1)
            .create()
    };
    let old_revokes = ["lrm_old", "lrm_old_registry"].map(|token| revokes(&mut old_cloud, token));

    // The new sign-in is with another cloud, which must not see the old one's tokens.
    let mut server = mockito::Server::new();
    let leaked = server.mock("DELETE", "/v1/tokens/current").expect(0).create();
    let mut command = login(home.path(), &mut server);
    server
        .mock("POST", "/v1/auth/device/token")
        .with_body(r#"{"token":"lrm_new","registry_token":"lrm_new_registry","account":"Acme"}"#)
        .create();
    command.assert().success().stderr(predicate::str::contains("stays valid").not());
    old_revokes.iter().for_each(mockito::Mock::assert);
    leaked.assert();
    let settings: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&saved).unwrap()).unwrap();
    assert_eq!(settings["token"], "lrm_new");
    assert_eq!(settings["registry_token"], "lrm_new_registry");

    // Cargo gets the token that only downloads, unless the environment names one.
    let token = || {
        let mut command = lairport();
        crate::home(command.arg("registry-token"), home.path());
        command
    };
    token().assert().success().stdout("lrm_new_registry\n");
    token().env("LAIRPORT_CLOUD_TOKEN", "lrm_ci").assert().success().stdout("lrm_ci\n");

    leaked.remove();
    let new_revokes = ["lrm_new", "lrm_new_registry"].map(|token| revokes(&mut server, token));
    crate::home(lairport().arg("logout"), home.path()).assert().success();
    new_revokes.iter().for_each(mockito::Mock::assert);
    assert!(!saved.exists());
}

/// An older CLI or cloud saved one token, which does everything.
#[test]
fn an_older_sign_in_still_works() {
    let home = TempDir::new().unwrap();
    let saved = home.path().join(".lairport/cloud.json");
    let mut server = mockito::Server::new();
    let old = serde_json::json!({ "url": server.url(), "token": "lrm_old" });
    std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
    std::fs::write(&saved, old.to_string()).unwrap();
    crate::home(lairport().arg("registry-token"), home.path()).assert().success().stdout("lrm_old\n");

    // Signing in goes on when the old token can't be revoked.
    let revoke = server.mock("DELETE", "/v1/tokens/current").with_status(503).expect(1).create();
    let mut command = login(home.path(), &mut server);
    server.mock("POST", "/v1/auth/device/token").with_body(r#"{"token":"lrm_new","account":"Acme"}"#).create();
    command
        .assert()
        .success()
        .stderr(predicate::str::contains("stays valid until you revoke it in the dashboard").count(1))
        .stderr(predicate::str::contains("Signed in to Acme"));
    revoke.assert();
    crate::home(lairport().arg("registry-token"), home.path()).assert().success().stdout("lrm_new\n");
}

/// Cargo settings that come with an app can name any index, so the token goes only to Lairport's.
#[test]
fn registry_token_refuses_another_index() {
    let token = |index: &str| {
        let mut command = lairport();
        command
            .arg("registry-token")
            .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
            .env("CARGO_REGISTRY_INDEX_URL", index)
            .env("CARGO_REGISTRY_NAME_OPT", "lairport");
        command
    };
    for ours in ["sparse+https://registry.lairport.app/cargo/index/", "https://registry.lairport.app/cargo/index/"] {
        token(ours).assert().success().stdout("lrm_test\n");
    }

    let mirror = "sparse+https://mirror.example.com/index/";
    for index in [mirror, "sparse+https://registry.lairport.app.example.com/cargo/index/"] {
        token(index)
            .env("NO_COLOR", "1")
            .assert()
            .failure()
            .stdout("")
            .stderr(predicate::str::contains("paid::unknown_index"))
            .stderr(predicate::str::contains("LAIRPORT_REGISTRY_INDEX"));
    }
    token(mirror)
        .env("LAIRPORT_REGISTRY_INDEX", "https://mirror.example.com/index/")
        .assert()
        .success()
        .stdout("lrm_test\n");
}

/// `lairport login` against `server`, which hands out the code dev-1.
fn login(home: &Path, server: &mut mockito::ServerGuard) -> Command {
    server
        .mock("POST", "/v1/auth/device")
        .with_body(r#"{"device_code":"dev-1","user_code":"ABCD-EFGH","verification_uri":"https://app.test/device","interval":0,"expires_in":60}"#)
        .create();
    let mut command = lairport();
    crate::home(command.arg("login"), home).env("LAIRPORT_CLOUD_URL", server.url());
    command
}

#[test]
fn login_survives_a_server_error_while_it_waits() {
    let home = TempDir::new().unwrap();
    let saved = home.path().join(".lairport/cloud.json");
    let mut server = mockito::Server::new();
    let mut command = login(home.path(), &mut server);
    let busy = server.mock("POST", "/v1/auth/device/token").with_status(503).expect(2).create();
    let cut = server.mock("POST", "/v1/auth/device/token").with_chunked_body(cut_short).expect(1).create();
    let pending = server
        .mock("POST", "/v1/auth/device/token")
        .with_status(400)
        .with_body(r#"{"error":"authorization_pending"}"#)
        .expect(1)
        .create();
    server.mock("POST", "/v1/auth/device/token").with_body(r#"{"token":"lp_live_123","account":"Acme"}"#).create();
    command
        .assert()
        .success()
        .stderr(predicate::str::contains("Still waiting for you to approve the code...").count(1))
        .stderr(predicate::str::contains("Signed in to Acme"));
    for mock in [busy, cut, pending] {
        mock.assert();
    }
    assert!(std::fs::read_to_string(&saved).unwrap().contains("lp_live_123"));
    std::fs::remove_file(&saved).unwrap();

    // Answers that end the sign-in, and what they save: nothing.
    for (status, body, code, text) in [
        (200, r#"{"token":""}"#, "login::no_token", "Lairport Cloud sent no token"),
        (200, r#"{"account":"Acme"}"#, "login::no_token", "Lairport Cloud sent no token"),
        (422, r#"{"error":"bad","message":"This CLI is too old."}"#, "login::refused", "This CLI is too old"),
        (400, r#"{"error":"expired_token"}"#, "login::expired", "expired before it was approved"),
    ] {
        let mut server = mockito::Server::new();
        let mut command = login(home.path(), &mut server);
        server.mock("POST", "/v1/auth/device/token").with_status(status).with_body(body).create();
        command
            .assert()
            .code(1)
            .stderr(predicate::str::contains(code))
            .stderr(predicate::str::contains(text))
            .stderr(predicate::str::contains("run `lairport login` again"));
        assert!(!saved.exists(), "{body}");
    }

    // The cloud gives the token out once, so a lost answer can use the approval up.
    let mut server = mockito::Server::new();
    let mut command = login(home.path(), &mut server);
    server.mock("POST", "/v1/auth/device/token").with_chunked_body(cut_short).expect(1).create();
    server.mock("POST", "/v1/auth/device/token").with_status(400).with_body(r#"{"error":"expired_token"}"#).create();
    command
        .assert()
        .code(1)
        .stderr(predicate::str::contains("login::expired"))
        .stderr(predicate::str::contains("your approval may have been used"));
}

#[test]
fn profiles_and_environments_are_managed_from_the_cli() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let home = TempDir::new().unwrap();
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/v1/projects/com.acme.app/profiles")
        .with_body(r#"[{"name":"staging","overrides":[{"key":"app.name","value":"Acme Staging"}]}]"#)
        .create();
    let saved = server
        .mock("PUT", "/v1/projects/com.acme.app/profiles/staging")
        .expect(1)
        .match_body(mockito::Matcher::Json(serde_json::json!({ "overrides": [
            { "key": "app.name", "value": "Acme Staging" },
            { "key": "server.url", "value": "https://staging.acme.com" },
            { "key": "app.version", "value": "2.0.0" },
            { "key": "splash.background", "value": "#000000" }
        ] })))
        .create();
    // The built-in profile's old name, from 0.10 and before, changes staging.
    let renamed = server
        .mock("PUT", "/v1/projects/com.acme.app/profiles/staging")
        .match_body(mockito::Matcher::Json(serde_json::json!({ "overrides": [
            { "key": "app.name", "value": "Acme Staging" },
            { "key": "app.version", "value": "3.0.0" }
        ] })))
        .create();
    server.mock("GET", "/v1/projects/com.acme.app/environments").with_body("[]").create();
    let created = server
        .mock("POST", "/v1/projects/com.acme.app/environments")
        .match_body(mockito::Matcher::Json(serde_json::json!({ "name": "staging" })))
        .create();
    let secret = server
        .mock("PUT", "/v1/projects/com.acme.app/environments/staging/values/SENTRY_TOKEN")
        .match_body(mockito::Matcher::Json(serde_json::json!({ "value": "s3cr3t", "secret": true })))
        .create();
    let lairport = |args: &[&str]| {
        let mut command = cli(root);
        crate::home(command.args(args), home.path())
            .env("LAIRPORT_CLOUD_URL", server.url())
            .env("LAIRPORT_CLOUD_TOKEN", "lrm_test");
        command
    };

    // A key lairport.toml doesn't have is refused here, before anything is saved.
    lairport(&["profiles", "set", "staging", "server.urll=https://staging.acme.com"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("unknown key `profiles.staging.server.urll`"))
        .stderr(predicate::str::contains("did you mean `url`?"));
    // Merged into the dashboard's profile; app.version stays text, and a color is text too.
    lairport(&[
        "profiles",
        "set",
        "staging",
        "server.url=https://staging.acme.com",
        "app.version=2.0.0",
        "splash.background=#000000",
    ])
    .assert()
    .success()
    .stderr(predicate::str::contains("Saved the staging profile for com.acme.app."));
    saved.assert();
    lairport(&["profiles", "delete", "staging"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("pass --force to delete it without asking"));
    // The built-in profile's old name, from 0.10 and before, changes staging.
    lairport(&["profiles", "set", "preview", "app.version=3.0.0"])
        .assert()
        .success()
        .stderr(predicate::str::contains("The built-in preview profile is called staging now"));
    renamed.assert();

    lairport(&["environments", "set", "staging", "SENTRY_TOKEN", "--secret"])
        .write_stdin("s3cr3t\n")
        .assert()
        .success()
        .stderr(predicate::str::contains("Set the secrets SENTRY_TOKEN in staging."));
    created.assert();
    secret.assert();
    lairport(&["environments", "set", "staging", "API_URL"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("`API_URL` has no value"));
}

#[test]
fn profiles_set_keeps_text_values_as_text() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let home = TempDir::new().unwrap();
    let mut server = mockito::Server::new();
    server.mock("GET", "/v1/projects/com.acme.app/profiles").with_body("[]").create();
    // Text by the schema, however it looks, and a number where the schema has one.
    let saved = server
        .mock("PUT", "/v1/projects/com.acme.app/profiles/qa")
        .match_body(mockito::Matcher::Json(serde_json::json!({ "overrides": [
            { "key": "app.minimum_version", "value": "0.9.0" },
            { "key": "ios.app_store_id", "value": "123456789" },
            { "key": "server.next_url", "value": "https://next.acme.com" },
            { "key": "app.description", "value": "2048" },
            { "key": "ios.minimum_version", "value": "16.0" },
            { "key": "app.build", "value": 7 },
            { "key": "ios.ipad", "value": false }
        ] })))
        .create();
    crate::home(cli(root).args(["profiles", "set", "qa"]), home.path())
        .args(["app.minimum_version=0.9.0", "ios.app_store_id=123456789", "server.next_url=https://next.acme.com"])
        .args(["app.description=2048", "ios.minimum_version=16.0", "app.build=7", "ios.ipad=false"])
        .env("LAIRPORT_CLOUD_URL", server.url())
        .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
        .assert()
        .success();
    saved.assert();
}

#[cfg(unix)]
#[test]
fn link_checks_lairport_toml_before_it_writes_it() {
    use std::os::unix::fs::MetadataExt;

    let app = laravel_app();
    let root = app.path();
    init(root);
    let home = TempDir::new().unwrap();
    let mut server = mockito::Server::new();
    server
        .mock("PUT", "/v1/projects/com.acme.app/repo")
        .with_body(r#"{"app_id":"com.acme.app","repo":"acme/notes","ref":"main"}"#)
        .create();
    // A repo that lairport.toml doesn't take.
    server
        .mock("GET", "/v1/projects/com.acme.app/settings")
        .with_body(r#"{"cloud":{"repo":"not a repo","branch":"main"}}"#)
        .create();
    let file = root.join("lairport.toml");
    let state = || (std::fs::read_to_string(&file).unwrap(), std::fs::metadata(&file).unwrap().ino());
    let before = state();
    crate::home(cli(root).args(["link", "acme/notes"]), home.path())
        .env("LAIRPORT_CLOUD_URL", server.url())
        .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
        .assert()
        .code(1)
        .stderr(predicate::str::contains("not a repo"));
    assert!(state() == before, "link wrote the file before it checked it");
}

#[test]
fn link_names_the_origin_remotes_repo_and_explains_a_missing_github_app() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let home = TempDir::new().unwrap();
    let mut server = mockito::Server::new();
    let linked = server
        .mock("PUT", "/v1/projects/com.acme.app/repo")
        .match_body(mockito::Matcher::PartialJson(serde_json::json!({ "repo": "acme/notes" })))
        .with_body(r#"{"app_id":"com.acme.app","repo":"acme/notes","ref":"main"}"#)
        .expect(2)
        .create();
    server
        .mock("GET", "/v1/projects/com.acme.app/settings")
        .with_body(
            r#"{"cloud":{"repo":"acme/notes","branch":"main","environments":{"staging":{"variables":[],"secrets":["STRIPE_SECRET"]}},
                "automations":[{"name":"Staging builds","branch":"release/*","platform":"android","format":"apk","profile":"development","environment":null}]}}"#,
        )
        .create();
    server
        .mock("PUT", "/v1/projects/com.acme.app/repo")
        .match_body(mockito::Matcher::PartialJson(serde_json::json!({ "repo": "acme/private", "ref": "release" })))
        .with_status(403)
        .with_body(r#"{"error":"github_no_access","message":"The GitHub App can't read acme/private for you."}"#)
        .create();
    let url = server.url();
    let lairport = |args: &[&str]| {
        let mut command = cli(root);
        crate::home(command.args(args), home.path())
            .env("LAIRPORT_CLOUD_URL", &url)
            .env("LAIRPORT_CLOUD_TOKEN", "lrm_test");
        command
    };

    lairport(&["link"]).assert().failure().stderr(predicate::str::contains("no GitHub remote named origin"));
    let git = |args: &[&str]| {
        assert!(std::process::Command::new("git").args(args).current_dir(root).status().unwrap().success())
    };
    git(&["init", "-q"]);
    git(&["remote", "add", "origin", "git@github.com:acme/notes.git"]);
    lairport(&["link"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Linked com.acme.app to acme/notes, building its main branch."))
        .stderr(predicate::str::contains("Added [cloud] to lairport.toml."));
    // Written from what the cloud holds: names only, and no format an automation builds anyway.
    let written = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    assert!(
        written.ends_with(
            "[cloud]\nrepo = \"acme/notes\"\nbranch = \"main\"\n\n[[cloud.automations]]\nname = \"Staging builds\"\n\
             branch = \"release/*\"\nprofile = \"development\"\n\n[cloud.environments.staging]\nsecrets = [\"STRIPE_SECRET\"]\n"
        ),
        "{written}"
    );

    // With [cloud], link applies it, lists what only the cloud has, and never asks off a terminal.
    let applied = server
        .mock("PUT", "/v1/projects/com.acme.app/settings")
        .match_body(mockito::Matcher::PartialJson(serde_json::json!({
            "cloud": { "repo": "acme/notes", "environments": { "staging": { "secrets": ["STRIPE_SECRET"] } } }
        })))
        .with_body(
            r#"{"created":["the staging environment"],"changed":[],"removals":[],"only_in_cloud":["the automation Nightly"],
                "missing_values":[{"environment":"staging","name":"STRIPE_SECRET","secret":true}]}"#,
        )
        .create();
    lairport(&["link"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Created the staging environment from lairport.toml."))
        .stderr(predicate::str::contains(
            "Lairport Cloud also has the automation Nightly, which lairport.toml doesn't list.",
        ))
        .stderr(predicate::str::contains("STRIPE_SECRET in staging has no value yet."));
    applied.assert();
    linked.assert();
    lairport(&["link", "acme/private", "--branch", "release"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("can't read acme/private"))
        .stderr(predicate::str::contains("https://github.com/apps/lairport/installations/new"));
}

/// An app with `lairport-laravel` at `version` in its lock file, and a cloud that links it to
/// acme/notes and holds `settings`.
fn linked_app(version: &str, settings: &str) -> (TempDir, mockito::ServerGuard) {
    let app = laravel_app();
    init(app.path());
    std::fs::write(app.path().join("Cargo.lock"), locked("lairport-laravel", version)).unwrap();
    std::fs::write(app.path().join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\n").unwrap();
    let mut server = mockito::Server::new();
    server
        .mock("PUT", "/v1/projects/com.acme.app/repo")
        .with_body(r#"{"app_id":"com.acme.app","repo":"acme/notes","ref":"main"}"#)
        .create();
    server.mock("GET", "/v1/projects/com.acme.app/settings").with_body(settings).create();
    (app, server)
}

fn link(root: &Path, server: &mockito::ServerGuard) -> assert_cmd::assert::Assert {
    cli(root)
        .args(["link", "acme/notes"])
        .env("LAIRPORT_CLOUD_URL", server.url())
        .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
        .assert()
        .success()
}

/// Two automations in the cloud: one with paths, and one that builds every push.
const HELD_AUTOMATIONS: &str = r#"{"cloud":{"repo":"acme/notes","branch":"main","environments":{},"automations":[
    {"name":"Nightly","branch":"main","platform":"android","format":"apk","profile":null,"environment":null,
     "paths":["apps/native/**","lairport.toml"],"ignore_paths":["**/*.md"]},
    {"name":"Releases","branch":"release/*","platform":"android","format":"apk","profile":null,"environment":null,
     "paths":[],"ignore_paths":[]}]}}"#;

#[test]
fn link_writes_paths_for_a_0_14_app() {
    // Without [cloud], the file gets the paths the cloud holds, and no empty lists.
    let (app, server) = linked_app("0.14.0", HELD_AUTOMATIONS);
    let file = app.path().join("lairport.toml");
    let before = std::fs::read_to_string(&file).unwrap();
    link(app.path(), &server).stderr(predicate::str::contains(
        "Nightly builds when a push changes `apps/native/**`, `lairport.toml`, ignoring changes to `**/*.md`.",
    ));
    let written = std::fs::read_to_string(&file).unwrap();
    assert!(
        written.ends_with(
            "[[cloud.automations]]\nname = \"Nightly\"\nbranch = \"main\"\n\
             paths = [\"apps/native/**\", \"lairport.toml\"]\nignore_paths = [\"**/*.md\"]\n\n\
             [[cloud.automations]]\nname = \"Releases\"\nbranch = \"release/*\"\n"
        ),
        "{written}"
    );

    // With [cloud], an automation the cloud doesn't have starts with what the app is built from.
    // One it has, and one whose file says `paths = []`, keep what they have.
    let (app, mut server) = linked_app("0.14.0", HELD_AUTOMATIONS);
    let file = app.path().join("lairport.toml");
    let section = "\n[cloud]\nrepo = \"acme/notes\"\nbranch = \"main\"\n\n\
                   [[cloud.automations]]\nname = \"Releases\"\nbranch = \"release/*\"\n\n\
                   [[cloud.automations]]\nname = \"Every push\"\nbranch = \"main\"\npaths = []\n\n\
                   # Testers get this one.\n[[cloud.automations]]\nname = \"Staging\"\nbranch = \"staging\"\n";
    std::fs::write(&file, format!("{before}{section}")).unwrap();
    let paths = [
        "lairport.toml",
        "apps/native/**",
        "resources/native/**",
        "crates/**",
        ".cargo/**",
        "Cargo.toml",
        "Cargo.lock",
        "package.json",
        "lang/**",
        "pnpm-lock.yaml",
    ];
    let applied = server
        .mock("PUT", "/v1/projects/com.acme.app/settings")
        .match_body(mockito::Matcher::Json(serde_json::json!({ "cloud": {
            "repo": "acme/notes",
            "branch": "main",
            "automations": [
                { "name": "Releases", "branch": "release/*" },
                { "name": "Every push", "branch": "main", "paths": [] },
                { "name": "Staging", "branch": "staging", "paths": paths }
            ]
        } })))
        .with_body(r#"{"created":["the automation Staging"],"changed":[],"only_in_cloud":[],"missing_values":[]}"#)
        .expect(2)
        .create();
    link(app.path(), &server)
        .stderr(predicate::str::contains("Added `paths` to Staging in lairport.toml"))
        .stderr(predicate::str::contains("Staging builds when a push changes `lairport.toml`, `apps/native/**`"));
    let quoted = paths.map(|path| format!("\"{path}\"")).join(", ");
    let written = std::fs::read_to_string(&file).unwrap();
    assert_eq!(written, format!("{before}{section}paths = [{quoted}]\n"));

    // Linking again sends the same, and leaves the file alone.
    link(app.path(), &server).stderr(predicate::str::contains("Added `paths`").not());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), written);
    applied.assert();
}

#[test]
fn a_new_automation_watches_the_translations_and_the_icon() {
    let (app, mut server) = linked_app("0.14.0", r#"{"cloud":null}"#);
    let root = app.path();
    // A server in a folder of its own keeps its translations there.
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let (package, workspace) = manifest.split_once("[workspace]").unwrap();
    std::fs::create_dir_all(root.join("server")).unwrap();
    std::fs::write(root.join("server/Cargo.toml"), package).unwrap();
    let workspace = workspace.replacen("members = [", "members = [\"server\", ", 1);
    std::fs::write(root.join("Cargo.toml"), format!("[workspace]{workspace}")).unwrap();
    let file = root.join("lairport.toml");
    let section =
        "\n[cloud]\nrepo = \"acme/notes\"\n\n[[cloud.automations]]\nname = \"Staging\"\nbranch = \"staging\"\n";
    let before = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("icon.source = \"public/logo.png\"\n\n{before}{section}")).unwrap();
    server
        .mock("PUT", "/v1/projects/com.acme.app/settings")
        .with_body(r#"{"created":["the automation Staging"],"changed":[],"only_in_cloud":[],"missing_values":[]}"#)
        .create();
    link(root, &server);
    let written = std::fs::read_to_string(&file).unwrap();
    assert!(written.contains("\"server/lang/**\""), "{written}");
    // The icon can be outside resources/native.
    assert!(written.contains("\"public/logo.png\""), "{written}");
}

#[test]
fn link_leaves_paths_out_for_an_older_app() {
    let (app, server) = linked_app("0.13.1", HELD_AUTOMATIONS);
    let file = app.path().join("lairport.toml");
    let before = std::fs::read_to_string(&file).unwrap();
    link(app.path(), &server)
        .stderr(predicate::str::contains("The paths of Nightly are only in Lairport Cloud, and builds use them."))
        .stderr(predicate::str::contains("run `lairport upgrade`, then push"));
    let written = std::fs::read_to_string(&file).unwrap();
    assert!(written.contains("name = \"Nightly\""), "{written}");
    assert!(!written.contains("paths"), "{written}");

    // Nor does a new automation of the file get any.
    let (app, mut server) = linked_app("0.13.1", r#"{"cloud":null}"#);
    let file = app.path().join("lairport.toml");
    let text = format!(
        "{before}\n[cloud]\nrepo = \"acme/notes\"\nbranch = \"main\"\n\n[[cloud.automations]]\nname = \"Staging\"\nbranch = \"staging\"\n"
    );
    std::fs::write(&file, &text).unwrap();
    let applied = server
        .mock("PUT", "/v1/projects/com.acme.app/settings")
        .match_body(mockito::Matcher::Json(serde_json::json!({ "cloud": {
            "repo": "acme/notes", "branch": "main", "automations": [{ "name": "Staging", "branch": "staging" }]
        } })))
        .with_body(r#"{"created":["the automation Staging"],"changed":[],"only_in_cloud":[],"missing_values":[]}"#)
        .create();
    link(app.path(), &server);
    applied.assert();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
}

/// An agent run's changes.tar.gz as the cloud stores it: files/<path> and deleted.txt.
fn agent_changes(files: &[(&str, &str)], deleted: &str) -> Vec<u8> {
    let mut archive = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
    let mut add = |name: &str, contents: &[u8]| {
        let mut header = tar::Header::new_gnu();
        // Written raw, so a test can give a path tar itself would refuse.
        header.as_gnu_mut().unwrap().name[..name.len()].copy_from_slice(name.as_bytes());
        header.set_size(contents.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        archive.append(&header, contents).unwrap();
    };
    for (path, contents) in files {
        add(&format!("files/{path}"), contents.as_bytes());
    }
    add("deleted.txt", deleted.as_bytes());
    archive.into_inner().unwrap().finish().unwrap()
}

#[test]
fn agent_pull_writes_the_runs_changes_without_losing_uncommitted_work() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    std::fs::create_dir_all(root.join("resources/views")).unwrap();
    std::fs::write(root.join("resources/views/old.html"), "old").unwrap();
    std::fs::write(root.join("README.md"), "mine").unwrap();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(root)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    };
    git(&["init", "-q"]);
    git(&["add", "-A"]);
    git(&["commit", "-qm", "start"]);
    let head = std::process::Command::new("git").args(["rev-parse", "HEAD"]).current_dir(root).output().unwrap();
    let started = String::from_utf8(head.stdout).unwrap().trim().to_owned();

    let home = TempDir::new().unwrap();
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/v1/builds?project=com.acme.app&kind=agent&limit=50")
        .with_body(r#"[{"id":"run-apply","number":2,"kind":"apply"},{"id":"run-review","number":1,"kind":"suggest"},{"id":"run-bad","number":3,"kind":"apply"}]"#)
        .create();
    server
        .mock("GET", "/v1/builds/run-review")
        .with_body(r#"{"id":"run-review","number":1,"kind":"suggest","state":"succeeded"}"#)
        .create();
    for (id, number) in [("run-apply", 2), ("run-bad", 3)] {
        server
            .mock("GET", format!("/v1/builds/{id}").as_str())
            .with_body(format!(
                r#"{{"id":"{id}","number":{number},"kind":"apply","state":"succeeded","agent_ids":["offline-page"],"git":{{"sha":"{started}"}}}}"#
            ))
            .create();
    }
    server
        .mock("GET", "/v1/builds/run-apply/changes")
        .with_body(agent_changes(
            &[("README.md", "the agent's"), ("resources/native/offline.html", "<h1>Offline</h1>")],
            "resources/views/old.html\n",
        ))
        .create();
    server
        .mock("GET", "/v1/builds/run-bad/changes")
        .with_body(agent_changes(&[("ok.txt", "fine"), ("../outside.txt", "no")], ""))
        .create();
    let lairport = |args: &[&str]| {
        let mut command = cli(root);
        crate::home(command.args(args), home.path())
            .env("LAIRPORT_CLOUD_URL", server.url())
            .env("LAIRPORT_CLOUD_TOKEN", "lrm_test");
        command
    };

    lairport(&["agent", "pull", "1"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Agent #1 is a review, which changes no files"));
    lairport(&["agent", "pull", "3"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("../outside.txt, which is outside the app's directory"));
    assert!(!root.join("ok.txt").exists() && !root.parent().unwrap().join("outside.txt").exists());

    // An uncommitted edit to a file the agent replaces stops the pull before anything is written.
    std::fs::write(root.join("README.md"), "mine, edited").unwrap();
    lairport(&["agent", "pull", "2"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("would replace uncommitted work in README.md"));
    assert!(!root.join("resources/native/offline.html").exists());
    assert!(root.join("resources/views/old.html").exists());

    git(&["checkout", "README.md"]);
    let output = lairport(&["agent", "pull", "2", "--dry-run", "--json"]).output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["dry_run"], true);
    assert_eq!(
        report["steps"],
        serde_json::json!([
            "change README.md",
            "create resources/native/offline.html",
            "delete resources/views/old.html"
        ])
    );
    assert_eq!(report["written"], serde_json::json!(["README.md", "resources/native/offline.html"]));
    assert_eq!(report["deleted"], serde_json::json!(["resources/views/old.html"]));
    assert!(!root.join("resources/native/offline.html").exists(), "--dry-run writes nothing");

    lairport(&["agent", "pull", "2"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Pulled Agent #2 (offline-page): wrote 2 files and deleted 1 file."));
    assert_eq!(std::fs::read_to_string(root.join("README.md")).unwrap(), "the agent's");
    assert_eq!(std::fs::read_to_string(root.join("resources/native/offline.html")).unwrap(), "<h1>Offline</h1>");
    assert!(!root.join("resources/views/old.html").exists());
}

/// An app in a Git checkout, and a cloud that holds the agent runs a test gives it.
struct AgentRuns {
    app: TempDir,
    home: TempDir,
    server: mockito::ServerGuard,
}

impl AgentRuns {
    fn new() -> Self {
        let app = laravel_app();
        init(app.path());
        let runs = Self { app, home: TempDir::new().unwrap(), server: mockito::Server::new() };
        runs.git(&["init", "-q"]);
        runs
    }

    fn root(&self) -> &Path {
        self.app.path()
    }

    fn write(&self, file: &str, text: &str) {
        std::fs::create_dir_all(self.root().join(file).parent().unwrap()).unwrap();
        std::fs::write(self.root().join(file), text).unwrap();
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.root().join(file)).unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        let out = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(self.root())
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    /// Commits everything and returns the commit.
    fn commit(&self) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-qm", "work"]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn applied(&mut self, id: &str, app: &str, sha: &str, files: &[(&str, &str)], deleted: &str) {
        self.applied_from(id, app, serde_json::json!({ "sha": sha, "dirty": false }), files, deleted);
    }

    /// A run whose source is `git`, as the API describes it: null for an upload with no commit.
    fn applied_from(&mut self, id: &str, app: &str, git: serde_json::Value, files: &[(&str, &str)], deleted: &str) {
        self.server
            .mock("GET", format!("/v1/builds/{id}").as_str())
            .with_body(
                serde_json::json!({
                    "id": id, "app_id": app, "number": 2, "kind": "apply", "state": "succeeded",
                    "agent_ids": ["offline-page"], "git": git
                })
                .to_string(),
            )
            .create();
        self.server
            .mock("GET", format!("/v1/builds/{id}/changes").as_str())
            .with_body(agent_changes(files, deleted))
            .create();
    }

    fn pull(&self, args: &[&str]) -> Command {
        let mut command = cli(self.root());
        crate::home(command.args(["agent", "pull"]).args(args), self.home.path())
            .env("LAIRPORT_CLOUD_URL", self.server.url())
            .env("LAIRPORT_CLOUD_TOKEN", "lrm_test");
        command
    }
}

#[test]
fn agent_pull_refuses_git_folders_and_symlinked_parents() {
    let mut runs = AgentRuns::new();
    runs.write(".gitignore", "/target\n/local/\n");
    let sha = runs.commit();
    let outside = TempDir::new().unwrap();
    std::fs::write(outside.path().join("kept.txt"), "kept").unwrap();

    #[cfg_attr(not(unix), expect(unused_mut, reason = "only Unix adds the links"))]
    let mut unsafe_paths = vec![
        (".git/hooks/pre-commit", "is in Git's own folder"),
        (".GIT/hooks/pre-commit", "is in Git's own folder"),
        (".git. /config", "is in Git's own folder"),
        (".git::$INDEX_ALLOCATION/config", "is in Git's own folder"),
        ("vendor/GIT~1/config", "is in Git's own folder"),
    ];
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(outside.path(), runs.root().join("linked")).unwrap();
        symlink(outside.path().join("missing"), runs.root().join("dangling")).unwrap();
        symlink(".git", runs.root().join("hidden")).unwrap();
        symlink(outside.path().join("kept.txt"), runs.root().join("link.txt")).unwrap();
        unsafe_paths.extend([
            ("linked/new/kept.txt", "leaves the app's directory through a symbolic link"),
            ("linked/kept.txt", "leaves the app's directory through a symbolic link"),
            ("dangling/new.txt", "leaves the app's directory through a symbolic link"),
            ("hidden/hooks/pre-commit", "leaves the app's directory through a symbolic link"),
            ("link.txt", "is a symbolic link here"),
        ]);
    }
    for (index, (path, why)) in unsafe_paths.iter().enumerate() {
        let (write, delete) = (format!("write-{index}"), format!("delete-{index}"));
        runs.applied(&write, "com.acme.app", &sha, &[("ok.txt", "fine"), (path, "no")], "");
        runs.applied(&delete, "com.acme.app", &sha, &[("ok.txt", "fine")], &format!("{path}\n"));
        for id in [&write, &delete] {
            // --force never skips the path rules.
            runs.pull(&[id, "--force"])
                .assert()
                .failure()
                .stderr(predicate::str::contains("agent::unsafe_path"))
                .stderr(predicate::str::contains(*path))
                .stderr(predicate::str::contains(*why));
            assert!(!runs.root().join("ok.txt").exists(), "{path}: nothing is written");
        }
    }
    assert!(!runs.root().join(".git/hooks/pre-commit").exists());
    assert_eq!(std::fs::read_to_string(outside.path().join("kept.txt")).unwrap(), "kept");
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 1);

    // Git can't bring an ignored file back, so it counts as uncommitted work.
    runs.write("local/notes.txt", "mine");
    runs.applied("ignored", "com.acme.app", &sha, &[("local/notes.txt", "the agent's")], "");
    runs.pull(&["ignored"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("agent::uncommitted_changes"))
        .stderr(predicate::str::contains("local/notes.txt"));
    assert_eq!(runs.read("local/notes.txt"), "mine");
    runs.pull(&["ignored", "--force"]).assert().success();
    assert_eq!(runs.read("local/notes.txt"), "the agent's");
}

#[test]
fn agent_pull_merges_with_commits_made_since_the_run() {
    let lines = |first: &str, last: &str| format!("{first}\n2\n3\n4\n5\n6\n7\n8\n{last}\n");
    let mut runs = AgentRuns::new();
    runs.write("both.txt", &lines("1", "9"));
    runs.write("same.txt", "start\n");
    runs.write("old.txt", "old\n");
    runs.write("removed.txt", "start\n");
    let started = runs.commit();
    runs.write("both.txt", &lines("mine", "9"));
    std::fs::remove_file(runs.root().join("removed.txt")).unwrap();
    runs.commit();

    // Another app's run stops, whatever the flags.
    runs.applied("other", "com.acme.other", &started, &[("same.txt", "no\n")], "");
    runs.pull(&["other", "--force"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("agent::wrong_app"))
        .stderr(predicate::str::contains("com.acme.other"));

    // A conflict in one file writes none of them.
    let agents = lines("the agent's", "9");
    let clean = ("same.txt", "the agent's\n");
    runs.applied("conflict", "com.acme.app", &started, &[clean, ("both.txt", &agents)], "old.txt\n");
    runs.applied("gone", "com.acme.app", &started, &[clean, ("removed.txt", "the agent's\n")], "");
    runs.applied("deletes", "com.acme.app", &started, &[clean], "both.txt\n");
    for (id, file) in [("conflict", "both.txt"), ("gone", "removed.txt"), ("deletes", "both.txt")] {
        runs.pull(&[id])
            .assert()
            .failure()
            .stderr(predicate::str::contains("agent::changed_since"))
            .stderr(predicate::str::contains(file))
            .stderr(predicate::str::contains(format!("git switch -c agent-changes {}", &started[..7])));
        assert_eq!(runs.git(&["status", "--porcelain"]), "", "{id} writes nothing");
    }

    // A commit this checkout doesn't have.
    runs.applied("unknown", "com.acme.app", &"a".repeat(40), &[clean], "");
    runs.pull(&["unknown"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("agent::base_missing"))
        .stderr(predicate::str::contains("git fetch"));
    assert_eq!(runs.read("same.txt"), "start\n");

    // Changes to other lines merge, and a file unchanged since the run is replaced or deleted.
    let agents = lines("1", "the agent's");
    let files = [clean, ("both.txt", agents.as_str()), ("new.txt", "new\n")];
    runs.applied("clean", "com.acme.app", &started, &files, "old.txt\n");
    let output = runs.pull(&["clean", "--dry-run", "--json"]).output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        report["steps"],
        serde_json::json!(["change same.txt", "merge both.txt", "create new.txt", "delete old.txt"])
    );
    assert_eq!(report["merged"], serde_json::json!(["both.txt"]));
    assert_eq!(runs.git(&["status", "--porcelain"]), "", "--dry-run writes nothing");
    runs.pull(&["clean"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Merged the agent's changes with yours in both.txt."));
    assert_eq!(runs.read("both.txt"), lines("mine", "the agent's"));
    assert_eq!(runs.read("same.txt"), "the agent's\n");
    assert_eq!(runs.read("new.txt"), "new\n");
    assert!(!runs.root().join("old.txt").exists());

    // --force replaces the file, later commits included.
    runs.pull(&["clean", "--force"])
        .assert()
        .success()
        .stderr(predicate::str::contains("the agent's files replace yours"));
    assert_eq!(runs.read("both.txt"), agents);
}

#[test]
fn agent_pull_explains_a_run_that_started_from_uncommitted_changes() {
    let mut runs = AgentRuns::new();
    runs.write("notes.txt", "start\n");
    runs.write("other.txt", "start\n");
    let started = runs.commit();
    // Uploaded with these edits, which are committed afterwards.
    runs.write("notes.txt", "mine\n");
    runs.write("new.txt", "mine\n");
    runs.commit();

    let git = serde_json::json!({ "sha": started, "dirty": true });
    let files = [("notes.txt", "mine, and the agent's\n"), ("new.txt", "mine\nthe agent's\n")];
    runs.applied_from("dirty", "com.acme.app", git.clone(), &files, "");
    runs.pull(&["dirty"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("agent::changed_since"))
        .stderr(predicate::str::contains("uncommitted changes"))
        .stderr(predicate::str::contains("notes.txt, new.txt"))
        .stderr(predicate::str::contains("--force"))
        // A branch from the run's commit would meet the same conflict.
        .stderr(predicate::str::contains("git switch").not());
    assert_eq!(runs.git(&["status", "--porcelain"]), "");
    runs.pull(&["dirty", "--force"]).assert().success();
    assert_eq!(runs.read("notes.txt"), "mine, and the agent's\n");
    assert_eq!(runs.read("new.txt"), "mine\nthe agent's\n");

    // Files without such edits still merge.
    runs.commit();
    runs.applied_from("apart", "com.acme.app", git, &[("other.txt", "the agent's\n")], "");
    runs.pull(&["apart"]).assert().success();
    assert_eq!(runs.read("other.txt"), "the agent's\n");
}

#[test]
fn agent_pull_stops_for_a_run_with_no_commit_to_merge_from() {
    let mut runs = AgentRuns::new();
    runs.write("notes.txt", "mine\n");
    runs.write("old.txt", "mine\n");
    runs.commit();

    let none = serde_json::Value::Null;
    runs.applied_from("changes", "com.acme.app", none.clone(), &[("notes.txt", "the agent's\n")], "");
    runs.applied_from("deletes", "com.acme.app", none.clone(), &[("new.txt", "new\n")], "old.txt\n");
    for (id, file) in [("changes", "notes.txt"), ("deletes", "old.txt")] {
        for args in [vec![id], vec![id, "--dry-run"]] {
            runs.pull(&args)
                .assert()
                .failure()
                .stderr(predicate::str::contains("agent::base_missing"))
                .stderr(predicate::str::contains(file))
                .stderr(predicate::str::contains("--force"));
        }
        assert_eq!(runs.git(&["status", "--porcelain"]), "", "{id} writes nothing");
    }
    runs.pull(&["changes", "--force"]).assert().success();
    assert_eq!(runs.read("notes.txt"), "the agent's\n");

    // A run that only adds files, or whose files are here already, replaces nothing.
    runs.commit();
    let files = [("new.txt", "new\n"), ("notes.txt", "the agent's\n")];
    runs.applied_from("adds", "com.acme.app", none, &files, "");
    runs.pull(&["adds"]).assert().success();
    assert_eq!(runs.read("new.txt"), "new\n");
}

#[test]
fn agent_pull_merges_files_with_other_line_endings() {
    let lines = |first: &str, last: &str| format!("{first}\n2\n3\n4\n5\n6\n7\n8\n{last}\n");
    let crlf = |text: String| text.replace('\n', "\r\n");
    let mut runs = AgentRuns::new();
    runs.git(&["config", "core.autocrlf", "true"]);
    runs.git(&["config", "core.safecrlf", "false"]);
    runs.write("crlf.txt", &crlf(lines("1", "9")));
    runs.write("lf.txt", &lines("1", "9"));
    let started = runs.commit();
    runs.write("crlf.txt", &crlf(lines("mine", "9")));
    runs.write("lf.txt", &lines("mine", "9"));
    runs.commit();

    // GitHub gives the cloud LF files, and an upload from Windows gives it CRLF ones.
    let (unix, windows) = (lines("1", "the agent's"), crlf(lines("1", "the agent's")));
    runs.applied("merge", "com.acme.app", &started, &[("crlf.txt", &unix), ("lf.txt", &windows)], "");
    runs.pull(&["merge"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Merged the agent's changes with yours in crlf.txt, lf.txt."));
    assert_eq!(runs.read("crlf.txt"), crlf(lines("mine", "the agent's")));
    assert_eq!(runs.read("lf.txt"), lines("mine", "the agent's"));
}

#[test]
fn auth_status_shows_the_credits_and_bonus_builds_left() {
    let home = TempDir::new().unwrap();
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/v1/me")
        .match_header("authorization", "Bearer lrm_test")
        .with_body(
            r#"{"user":{"login":"meir"},"account":{"name":"Acme","plan":"starter"},
                "balance":{"period":"2026-12","credits":12,"bonusAndroid":2,"coupons":1,"pack":40,"couponsExpireAt":null}}"#,
        )
        .create();
    let status = |json: bool| {
        let mut command = lairport();
        crate::home(command.args(["auth", "status"]).args(json.then_some("--json")), home.path())
            .env("LAIRPORT_CLOUD_URL", server.url())
            .env("LAIRPORT_CLOUD_TOKEN", "lrm_test");
        command
    };

    status(false).assert().success().stderr(predicate::str::contains(
        "You have 12 plan credits and 3 bonus Android builds left this month, plus 40 pack credits.",
    ));
    let output = status(true).assert().success().get_output().stdout.clone();
    let report: serde_json::Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(
        report["credits"],
        serde_json::json!({ "period": "2026-12", "plan": 12, "bonus_builds": 3, "pack": 40 })
    );
}

#[test]
fn login_names_the_account() {
    let home = TempDir::new().unwrap();
    let mut server = mockito::Server::new();
    server.mock("POST", "/v1/auth/device/token").with_body(r#"{"token":"lrm_new","account":"Acme"}"#).create();
    login(home.path(), &mut server).assert().success().stderr(predicate::str::contains("Signed in to Acme."));

    let mut status = |me: &str| {
        server.mock("GET", "/v1/me").with_body(me).create();
        crate::home(lairport().args(["auth", "status"]), home.path())
            .env("LAIRPORT_CLOUD_URL", server.url())
            .assert()
            .success()
    };
    status(r#"{"user":{"login":"meir"},"account":{"name":"Acme","plan":"pro"},"balance":{}}"#)
        .stderr(predicate::str::contains("as meir, in the account Acme, on the Pro plan"));
    // Your own account has your name.
    status(r#"{"user":{"login":"meir"},"account":{"name":"meir","plan":"pro"},"balance":{}}"#)
        .stderr(predicate::str::contains("as meir, on the Pro plan"));
}

#[test]
fn a_build_in_another_account_shows_the_servers_help() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    std::fs::write(root.join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\n").unwrap();
    for (status, code, message) in [
        (
            409,
            "app_in_other_account",
            "com.acme.app is in Acme, and you're signed in to dana. Run `lairport login` and approve it for Acme.",
        ),
        (409, "other_account", "This build is in Acme. Switch to it to open the build."),
        (
            409,
            "linked_elsewhere",
            "Another Lairport Cloud account builds com.acme.app from acme/notes. Ask its owner to invite you on the Members page.",
        ),
        (403, "owner_required", "Only an owner of this account can do this. Ask meir."),
    ] {
        let mut server = mockito::Server::new();
        server.mock("GET", "/v1/projects").with_body("[]").create();
        server
            .mock("POST", "/v1/builds")
            .with_status(status)
            .with_body(serde_json::json!({ "error": code, "message": message }).to_string())
            .create();
        let output = cli(root)
            .args(["build", "android", "--cloud"])
            .env("LAIRPORT_CLOUD_URL", server.url())
            .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
            .assert()
            .code(1)
            .get_output()
            .stderr
            .clone();
        // The terminal's width wraps the message.
        let shown = String::from_utf8(output).unwrap().replace('│', " ");
        let shown = shown.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(shown.contains(&format!("cloud::{code}")), "{shown}");
        assert!(shown.contains(message), "{shown}");
    }
}

#[test]
fn login_refuses_a_plain_http_cloud_that_is_not_on_this_machine() {
    let home = TempDir::new().unwrap();
    crate::home(lairport().arg("login"), home.path())
        .env("LAIRPORT_CLOUD_URL", "http://cloud.example.com")
        .assert()
        .failure()
        .stderr(predicate::str::contains("login::insecure_url"))
        .stderr(predicate::str::contains("plain http is only for localhost"));
    // A cloud on this machine is fine over plain http, so the request goes out and fails to connect.
    for url in ["http://localhost:9", "http://[::1]:9", "http://cloud.localhost:9"] {
        crate::home(lairport().arg("login"), home.path())
            .env("LAIRPORT_CLOUD_URL", url)
            .assert()
            .failure()
            .stderr(predicate::str::contains("login::unreachable"));
    }
}

#[test]
fn logout_signs_out_when_the_cloud_cannot_revoke_the_token() {
    let home = TempDir::new().unwrap();
    let saved = home.path().join(".lairport/cloud.json");
    let mut server = mockito::Server::new();
    // An older cloud without the endpoint, and then no cloud at all.
    server.mock("DELETE", "/v1/tokens/current").with_status(404).create();
    for url in [server.url(), "http://127.0.0.1:9".to_owned()] {
        std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
        std::fs::write(&saved, serde_json::json!({ "url": url, "token": "lp_live_123" }).to_string()).unwrap();
        crate::home(lairport().arg("logout"), home.path())
            .assert()
            .success()
            .stderr(predicate::str::contains("Signed out"))
            .stderr(predicate::str::contains("stays valid until you revoke it in the dashboard"));
        assert!(!saved.exists());
    }
}

/// The `src/app.rs` of a `laravel new --rust` app, without the parts `init` doesn't read.
const SKELETON_APP: &str = "pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
}
";

#[test]
fn init_trusts_the_local_proxy_so_forms_work_through_a_tunnel() {
    for kit in [None, Some("--starter-kit=hybrid")] {
        let app = laravel_app();
        let root = app.path();
        std::fs::write(root.join("src/app.rs"), SKELETON_APP).unwrap();
        let init =
            |more: &[&str]| cli(root).args(["init", "--yes", "--no-install"]).args(kit).args(more).assert().success();

        init(&["--dry-run"])
            .stderr(predicate::str::contains("update src/app.rs: add NativeServiceProvider"))
            .stderr(predicate::str::contains("update src/app.rs: trust this machine's proxies in local"));
        assert_eq!(std::fs::read_to_string(root.join("src/app.rs")).unwrap(), SKELETON_APP);

        let output = init(&[]).stderr(predicate::str::contains("Trusted this machine's proxies in src/app.rs"));
        let app_rs = std::fs::read_to_string(root.join("src/app.rs")).unwrap();
        assert!(app_rs.contains("providers.add(lairport::NativeServiceProvider);"), "{app_rs}");
        assert!(app_rs.contains(".with_middleware(|middleware, config| {"), "{app_rs}");
        assert!(app_rs.contains(r#"middleware.trust_proxies(["127.0.0.1", "::1"]);"#), "{app_rs}");

        // Only a kit sends emails with links, so only a kit's next steps name the hosts.
        let stderr = String::from_utf8_lossy(&output.get_output().stderr).into_owned();
        assert_eq!(stderr.contains("[deep_links] hosts"), kit.is_some(), "{stderr}");

        // New apps start at the oldest iOS that Tailwind CSS 4 runs on.
        let mobile = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
        assert!(mobile.contains("minimum_version = \"16.4\""), "{mobile}");
        let conf = std::fs::read_to_string(root.join("apps/native/tauri.conf.json")).unwrap();
        assert!(conf.contains("\"minimumSystemVersion\": \"16.4\""), "{conf}");

        // Again with --force, it finds its own lines and changes nothing.
        cli(root).args(["init", "--yes", "--no-install", "--force"]).assert().success();
        assert_eq!(std::fs::read_to_string(root.join("src/app.rs")).unwrap(), app_rs);
    }

    // An app.rs of another shape stays as it is, and init prints what to add.
    let app = laravel_app();
    let own =
        "pub fn configure() -> ApplicationBuilder {\n    Application::configure().with_middleware(middleware)\n}\n";
    std::fs::write(app.path().join("src/app.rs"), own).unwrap();
    cli(app.path()).args(["init", "--yes", "--no-install"]).assert().success().stderr(predicate::str::contains(
        r#"Add `if config.app.env.is_local() { middleware.trust_proxies(["127.0.0.1", "::1"]); }` to your `.with_middleware(|middleware, config| ...)`"#,
    ));
    assert!(!std::fs::read_to_string(app.path().join("src/app.rs")).unwrap().contains("trust_proxies"));
}

#[test]
fn init_starter_kit_adds_the_content_security_policy() {
    // The font link of a `laravel new --rust` app, and an inline script of the developer's.
    let view = "<!DOCTYPE html>
<html lang=\"en\">
    <head>
        <link rel=\"stylesheet\" href=\"https://fonts.bunny.net/css?family=instrument-sans:400\">
        <script>let mine;</script>
    </head>
    <body>{{ inertia }}</body>
</html>
";
    let app_with = |app_rs: &str, view: &str| {
        let app = laravel_app();
        std::fs::create_dir_all(app.path().join("resources/views")).unwrap();
        std::fs::write(app.path().join("src/app.rs"), app_rs).unwrap();
        std::fs::write(app.path().join("resources/views/app.html"), view).unwrap();
        app
    };
    let files = |app: &TempDir| {
        ["src/app.rs", "resources/views/app.html"].map(|path| std::fs::read_to_string(app.path().join(path)).unwrap())
    };
    let init = |app: &TempDir, more: &[&str]| {
        cli(app.path()).args(["init", "--yes", "--no-install"]).args(more).assert().success()
    };

    for kit in ["--starter-kit=hybrid", "--starter-kit=native"] {
        let app = app_with(SKELETON_APP, view);
        init(&app, &[kit, "--dry-run"])
            .stderr(predicate::str::contains("update src/app.rs: send a content security policy"))
            .stderr(predicate::str::contains("update resources/views/app.html: fit it to the kit"));
        assert_eq!(files(&app), [SKELETON_APP, view]);

        init(&app, &[kit])
            .stderr(predicate::str::contains("Added a content security policy in src/app.rs"))
            .stderr(predicate::str::contains("src/app.rs did not match").not())
            .stderr(predicate::str::contains("app.html did not match").not());
        let written = files(&app);
        let [app_rs, page] = &written;
        let group = "middleware.web(|web| {\n                web.append(lairport::content_security_policy);\n                web.append(inertia";
        assert!(app_rs.contains(group) && app_rs.contains("NativeServiceProvider"), "{app_rs}");
        assert!(app_rs.contains("trust_proxies"), "{app_rs}");
        assert!(page.contains("<script nonce=\"{{ csp_nonce() }}\">let mine;</script>"), "{page}");
        assert_eq!(page.matches("<script").count(), page.matches("<script nonce=").count(), "{page}");
        assert!(!page.contains("onload="), "{page}");

        // Again with --force, both files stay as they are.
        init(&app, &["--force"]);
        assert_eq!(files(&app), written);
    }

    // Files of another shape stay as they are, and init prints what to add.
    let own_app = "pub fn configure() -> ApplicationBuilder {\n    configure_with(middleware)\n}\n";
    let own_view = "{% extends \"base.html\" %}\n<script>let mine;</script>\n";
    let app = app_with(own_app, own_view);
    init(&app, &["--starter-kit=hybrid"])
        .stderr(predicate::str::contains(
            "Add `web.append(lairport::content_security_policy);` to your `middleware.web(|web| ...)`",
        ))
        .stderr(predicate::str::contains("as `<script nonce=\"{{ csp_nonce() }}\">`"));
    assert_eq!(files(&app), [own_app, own_view]);

    // Without a kit, init leaves the policy to the developer.
    let app = app_with(SKELETON_APP, view);
    init(&app, &[]).stderr(predicate::str::contains("content security policy").not());
    let [app_rs, page] = files(&app);
    assert!(!app_rs.contains("content_security_policy"), "{app_rs}");
    assert_eq!(page, view);
}

#[test]
fn init_starter_kit_needs_laravel_rust_0_5() {
    let app = laravel_app();
    let root = app.path();
    let lock = |version: &str| {
        let lock = format!("version = 4\n\n[[package]]\nname = \"laravel-rust\"\nversion = \"{version}\"\n");
        std::fs::write(root.join("Cargo.lock"), lock).unwrap();
    };
    lock("0.4.0");
    cli(root)
        .args(["init", "--yes", "--no-install", "--starter-kit=hybrid"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("init::kit_needs_newer_laravel_rust"))
        .stderr(predicate::str::contains("this app uses laravel-rust 0.4.0"))
        .stderr(predicate::str::contains("cargo update -p laravel-rust"));
    assert!(!root.join("lairport.toml").exists() && !root.join("src/routes/web.rs").exists());

    // Without the kit, the same app is fine, and so is the kit on 0.5.
    cli(root).args(["init", "--yes", "--no-install", "--dry-run"]).assert().success();
    lock("0.5.0");
    cli(root).args(["init", "--yes", "--dry-run", "--starter-kit=hybrid"]).assert().success();
}

#[test]
fn init_starter_kit_goes_on_a_new_app_only() {
    let app = laravel_app();
    let root = app.path();
    std::fs::create_dir_all(root.join("resources/js/pages")).unwrap();
    std::fs::write(root.join("resources/js/pages/Welcome.tsx"), "").unwrap();

    cli(root)
        .args(["init", "--yes", "--no-install", "--starter-kit"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Added the hybrid starter kit's"))
        .stderr(predicate::str::contains("Home /dashboard, Settings /settings"))
        .stderr(predicate::str::contains("Point each tab").not());
    let routes = std::fs::read_to_string(root.join("src/routes/web.rs")).unwrap();
    assert!(routes.contains("route.get(\"/login\", sessions::create);"), "{routes}");
    assert!(root.join("resources/js/pages/auth/Login.tsx").exists());
    let package: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("package.json")).unwrap()).unwrap();
    // Exact, as a beta may change the interface between two installs.
    for name in ["@ui-sdk/core", "@ui-sdk/react"] {
        assert_eq!(package["dependencies"][name], "0.1.0-beta.26", "{name}");
    }
    assert_eq!(
        package["dependencies"]["@lairport/core"],
        concat!("^", env!("CARGO_PKG_VERSION")),
        "init's own packages still go in"
    );
    let mobile = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    assert!(mobile.contains("[[tabs]]"), "the tab bar replaces the kit's sidebar: {mobile}");
    assert!(mobile.contains("\n[header]\n"), "the native header replaces the kit's own in the app: {mobile}");
    assert!(mobile.contains("start_path = \"/dashboard\""), "the app opens on the dashboard: {mobile}");
    assert!(
        mobile.contains("dark_background = \"#0A0A0A\""),
        "the header and tab bar follow the kit's dark mode: {mobile}"
    );
    assert!(mobile.contains("\"^/login\", \"^/register\"") && mobile.contains("header = false"), "{mobile}");
    cli(root).args(["sync", "--check"]).assert().success();

    // The native kit adds its SwiftUI and Compose screens, and opens their pages natively.
    let native = laravel_app();
    std::fs::create_dir_all(native.path().join("resources/js/pages")).unwrap();
    cli(native.path()).args(["init", "--yes", "--no-install", "--starter-kit=native"]).assert().success();
    for screen in ["apps/native/ios/Screens/ProfileScreen.swift", "apps/native/android/screens/ProfileScreen.kt"] {
        assert!(native.path().join(screen).exists(), "{screen} was not added");
    }
    let mobile = std::fs::read_to_string(native.path().join("lairport.toml")).unwrap();
    for rule in [
        r#"patterns = ["^/login$", "^/register$", "^/forgot-password$", "^/reset-password/[^/]+$", "^/verify-email$"]
presentation = "native"
header = false
"#,
        // One pattern on each line, or the app's own `npm run check` fails.
        r#"patterns = [
    "^/dashboard$",
    "^/notes$",
    "^/notes/[^/]+$",
    "^/notes/[^/]+/edit$",
    "^/settings/(profile|password|appearance)$",
]
presentation = "native"
"#,
        "patterns = [\"^/dashboard$\"]\nsave_offline = true\n",
    ] {
        assert!(mobile.contains(&format!("[[rules]]\n{rule}")), "{rule} is missing in {mobile}");
    }
    let tabs: toml_edit::DocumentMut = mobile.parse().unwrap();
    let tabs = tabs["tabs"].as_array_of_tables().unwrap().iter();
    let tabs: Vec<_> = tabs.map(|tab| (tab["title"].as_str().unwrap(), tab["path"].as_str().unwrap())).collect();
    assert_eq!(tabs, [("Home", "/dashboard"), ("Notes", "/notes"), ("Settings", "/settings")]);
    // The iOS app compiles the screens with their host; the hybrid app above has neither.
    let host = std::fs::read_to_string(native.path().join("apps/native/ios/LairportScreens.swift")).unwrap();
    assert!(host.contains("final class LairportScreens: LairportScreenHost"), "{host}");
    let plugin = std::fs::read_to_string(native.path().join("apps/native/ios/LairportPlugin.swift")).unwrap();
    assert!(plugin.contains("private let screens: LairportScreenHost? = LairportScreens()"));
    let hybrid = std::fs::read_to_string(root.join("apps/native/ios/LairportPlugin.swift")).unwrap();
    assert!(hybrid.contains("private let screens: LairportScreenHost? = nil"));
    cli(native.path()).args(["sync", "--check"]).assert().success();

    // An app with pages of its own keeps them, and gets nothing.
    let existing = laravel_app();
    std::fs::create_dir_all(existing.path().join("resources/js/pages")).unwrap();
    std::fs::write(existing.path().join("resources/js/pages/Receipts.tsx"), "export default 1").unwrap();
    cli(existing.path())
        .args(["init", "--yes", "--no-install", "--starter-kit=hybrid"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("init::not_a_new_app"));
    assert!(!existing.path().join("lairport.toml").exists());
    assert!(!existing.path().join("src/routes/web.rs").exists());
}

/// Commits every file of the app, as a developer does before `init --force`.
fn commit_all(root: &Path) {
    for args in [&["init", "-q"][..], &["add", "-A"], &["commit", "-qm", "All"]] {
        let git = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"])
            // Its background work changes .git while a test reads it.
            .args(["-c", "core.autocrlf=false", "-c", "maintenance.auto=false"])
            .args(args)
            .current_dir(root)
            .output()
            .unwrap();
        assert!(git.status.success(), "{}", String::from_utf8_lossy(&git.stderr));
    }
}

/// `lairport init` without questions.
fn init_with(root: &Path, more: &[&str]) -> assert_cmd::assert::Assert {
    cli(root).args(["init", "--yes", "--no-install"]).args(more).assert()
}

#[test]
fn init_keeps_an_existing_shared_crate() {
    let app = laravel_app();
    let root = app.path();
    std::fs::create_dir_all(root.join("crates/shared/src")).unwrap();
    std::fs::write(root.join("crates/shared/Cargo.toml"), "[package]\nname = \"acme-shared\"\nversion = \"1.0.0\"\n")
        .unwrap();
    std::fs::write(root.join("crates/shared/src/lib.rs"), "pub fn total() -> u32 { 42 }\n").unwrap();
    let before = snapshot(root, &["crates"]);

    init_with(root, &["--dry-run"])
        .success()
        .stderr(predicate::str::contains("keep crates/shared, which is already in this project"))
        .stderr(predicate::str::contains("create crates/shared").not());
    init_with(root, &[])
        .success()
        .stderr(predicate::str::contains("Created lairport.toml and apps/native."))
        .stderr(predicate::str::contains("`crates/shared` is already in this project. Lairport keeps it."));
    assert!(snapshot(root, &["crates"]) == before);
    assert!(std::fs::read_to_string(root.join("Cargo.toml")).unwrap().contains("\"crates/shared\""));
    let workflow = std::fs::read_to_string(root.join(".github/workflows/lairport.yml")).unwrap();
    assert!(workflow.contains("run: cargo test -p acme-shared\n"), "{workflow}");

    init_with(root, &["--force"]).success();
    assert!(snapshot(root, &["crates"]) == before, "--force keeps it too");
}

#[test]
fn init_force_refuses_uncommitted_files() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let lib = root.join("apps/native/src/lib.rs");
    let mine = std::fs::read_to_string(&lib).unwrap() + "// Mine.\n";
    let settings = std::fs::read_to_string(root.join("lairport.toml")).unwrap() + "\n[header]\n";

    commit_all(root);
    std::fs::write(&lib, &mine).unwrap();
    std::fs::write(root.join("lairport.toml"), &settings).unwrap();
    let before = snapshot(root, &["apps", "crates", "lairport.toml", "Cargo.toml", "package.json"]);
    init_with(root, &["--force"])
        .code(1)
        .stderr(predicate::str::contains("init::uncommitted_changes"))
        .stderr(predicate::str::contains("apps/native/src/lib.rs, lairport.toml"))
        .stderr(predicate::str::contains("commit these files or move them somewhere else"));
    assert!(snapshot(root, &["apps", "crates", "lairport.toml", "Cargo.toml", "package.json"]) == before);

    // The dry run says which files it would replace, and nothing of a file that stays the same.
    init_with(root, &["--force", "--dry-run"])
        .success()
        .stderr(predicate::str::contains("replace apps/native/src/lib.rs"))
        .stderr(predicate::str::contains("replace lairport.toml"))
        .stderr(predicate::str::contains("apps/native/src/main.rs").not());

    commit_all(root);
    init_with(root, &["--force"])
        .success()
        .stderr(predicate::str::contains("Replaced apps/native/Cargo.toml, apps/native/src/lib.rs, lairport.toml."));
    assert!(!std::fs::read_to_string(&lib).unwrap().contains("// Mine."));

    // A file that Git ignores can't be brought back either.
    std::fs::write(root.join(".gitignore"), "lib.rs\n").unwrap();
    std::process::Command::new("git").args(["rm", "-q", "--cached"]).arg(&lib).current_dir(root).status().unwrap();
    commit_all(root);
    std::fs::write(&lib, &mine).unwrap();
    init_with(root, &["--force"]).code(1).stderr(predicate::str::contains("init::uncommitted_changes"));
    assert_eq!(std::fs::read_to_string(&lib).unwrap(), mine);
}

#[test]
fn init_force_keeps_the_name_id_and_url() {
    let app = laravel_app();
    let root = app.path();
    init_with(root, &["--name", "Field Notes", "--id", "com.acme.notes", "--url", "https://notes.acme.com"]).success();
    init_with(root, &["--force"]).success();
    let settings = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    for line in ["name = \"Field Notes\"", "id = \"com.acme.notes\"", "url = \"https://notes.acme.com\""] {
        assert!(settings.contains(line), "{line}: {settings}");
    }
    init_with(root, &["--force", "--name", "Notes"]).success();
    let settings = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    assert!(settings.contains("name = \"Notes\"") && settings.contains("id = \"com.acme.notes\""), "{settings}");

    // A file that can't say what they are stops init, instead of giving the app another ID.
    for (broken, code) in [
        (format!("{settings}\n<<<<<<< HEAD\n"), "lairport_toml::"),
        (settings.replace("id = \"com.acme.notes\"", "id = 5"), "lairport_toml::invalid_type"),
    ] {
        std::fs::write(root.join("lairport.toml"), &broken).unwrap();
        init_with(root, &["--force", "--name", "Notes"]).code(1).stderr(predicate::str::contains(code));
        assert_eq!(std::fs::read_to_string(root.join("lairport.toml")).unwrap(), broken);
        init_with(root, &["--force", "--name", "Notes", "--id", "com.acme.notes", "--url", "https://notes.acme.com"])
            .success();
    }
}

#[test]
fn init_finishes_a_partial_run() {
    let app = laravel_app();
    let root = app.path();
    std::fs::write(root.join("src/app.rs"), SKELETON_APP).unwrap();
    let cargo = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    init(root);
    init_with(root, &[])
        .code(1)
        .stderr(predicate::str::contains("init::already_initialized"))
        .stderr(predicate::str::contains("run `npm install` to finish the setup"))
        .stderr(predicate::str::contains("run `lairport sync`"));
    let core = root.join("node_modules/@lairport/core");
    std::fs::create_dir_all(&core).unwrap();
    std::fs::write(core.join("package.json"), "{ \"version\": \"0.14.0\" }").unwrap();
    init_with(root, &[])
        .code(1)
        .stderr(predicate::str::contains("run `lairport sync`"))
        .stderr(predicate::str::contains("npm install").not());

    let whole = snapshot(root, &["Cargo.toml", "src", "package.json"]);
    let lib = root.join("apps/native/src/lib.rs");
    let mine = std::fs::read_to_string(&lib).unwrap() + "// Mine.\n";
    std::fs::write(&lib, &mine).unwrap();
    std::fs::write(root.join("Cargo.toml"), cargo).unwrap();
    for file in ["lairport.toml", "apps/native/src/main.rs", "crates/shared/Cargo.toml"] {
        std::fs::remove_file(root.join(file)).unwrap();
    }

    init_with(root, &["--id", "com.acme.app", "--url", "https://acme.com"])
        .success()
        .stderr(predicate::str::contains("Lairport added only what was missing."));
    assert_eq!(std::fs::read_to_string(&lib).unwrap(), mine);
    assert!(root.join("apps/native/src/main.rs").exists() && root.join("crates/shared/Cargo.toml").exists());
    assert!(snapshot(root, &["Cargo.toml", "src", "package.json"]) == whole);
    cli(root).args(["sync", "--check"]).assert().success();

    // A kit's files are the app's own only once they differ from the kit's.
    let app = laravel_app();
    let root = app.path();
    std::fs::write(root.join("src/app.rs"), SKELETON_APP).unwrap();
    commit_all(root);
    init_with(root, &["--starter-kit=native"]).success();
    let settings = std::fs::read(root.join("lairport.toml")).unwrap();
    std::fs::remove_file(root.join("lairport.toml")).unwrap();
    std::fs::remove_file(root.join("resources/js/pages/auth/Login.tsx")).unwrap();
    init_with(root, &["--starter-kit=native"]).success();
    assert!(root.join("resources/js/pages/auth/Login.tsx").exists());
    assert!(std::fs::read(root.join("lairport.toml")).unwrap() == settings);
}

#[test]
fn init_leaves_an_apps_native_it_did_not_make() {
    let manifest = |package: &str| {
        format!("[package]\nname = \"{package}\"\nversion = \"1.0.0\"\n\n[lib]\nname = \"{package}_lib\"\n")
    };
    let (desktop, native) = (manifest("acme-desktop"), manifest("native"));
    let (conf, build) = ("{ \"identifier\": \"com.mine.app\" }\n", "fn main() {\n    tauri_build::build()\n}\n");
    for files in [
        // Another tool's, a crate, and the two shapes `create-tauri-app native` can leave.
        &[("package.json", "{}")][..],
        &[("Cargo.toml", desktop.as_str())],
        &[("Cargo.toml", &native), ("tauri.conf.json", conf), ("build.rs", build)],
        &[("Cargo.toml", &native), ("tauri.conf.json", conf)],
    ] {
        let app = laravel_app();
        let root = app.path();
        std::fs::create_dir_all(root.join("apps/native")).unwrap();
        for (name, text) in files {
            std::fs::write(root.join("apps/native").join(name), text).unwrap();
        }
        let before = snapshot(root, &["."]);
        init_with(root, &[])
            .code(1)
            .stderr(predicate::str::contains("init::already_initialized"))
            .stderr(predicate::str::contains("move apps/native to another folder"));
        assert!(snapshot(root, &["."]) == before);
    }

    // --force counts the files that sync would write over, too.
    let app = laravel_app();
    let root = app.path();
    commit_all(root);
    std::fs::create_dir_all(root.join("apps/native")).unwrap();
    for (name, text) in [("tauri.conf.json", conf), ("build.rs", build)] {
        std::fs::write(root.join("apps/native").join(name), text).unwrap();
    }
    init_with(root, &["--force", "--dry-run"])
        .success()
        .stderr(predicate::str::contains("replace apps/native/tauri.conf.json"))
        .stderr(predicate::str::contains("replace apps/native/build.rs"));
    init_with(root, &["--force"])
        .code(1)
        .stderr(predicate::str::contains("init::uncommitted_changes"))
        .stderr(predicate::str::contains("apps/native/build.rs").and(predicate::str::contains("tauri.conf.json")));
    assert_eq!(std::fs::read_to_string(root.join("apps/native/tauri.conf.json")).unwrap(), conf);
    commit_all(root);
    init_with(root, &["--force"]).success().stderr(predicate::str::contains("apps/native/tauri.conf.json"));
}

#[test]
fn init_starter_kit_never_replaces_files_git_does_not_have() {
    let button = "resources/js/components/ui/button.tsx";
    let write = |root: &Path, path: &str| {
        std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        std::fs::write(root.join(path), "// Mine.\n").unwrap();
    };
    let kit = ["--starter-kit=hybrid"];

    // In a repository that has the app, every untracked file counts.
    let app = laravel_app();
    let root = app.path();
    commit_all(root);
    for path in [button, "tests/auth.rs", "src/models/user.rs"] {
        write(root, path);
    }
    let before = snapshot(root, &["."]);
    init_with(root, &kit)
        .code(1)
        .stderr(predicate::str::contains("init::uncommitted_changes"))
        .stderr(predicate::str::contains(format!("{button}, src/models/user.rs, tests/auth.rs")));
    assert!(snapshot(root, &["."]) == before);
    commit_all(root);
    init_with(root, &kit).success().stderr(predicate::str::contains(button));

    // Without Git, and in a larger repository without the app, only the files of a new app go.
    let larger = tempfile::tempdir().unwrap();
    std::fs::write(larger.path().join("README.md"), "").unwrap();
    commit_all(larger.path());
    let app = laravel_app();
    let inside = larger.path().join("app");
    std::fs::create_dir(&inside).unwrap();
    for (path, contents) in snapshot(app.path(), &["."]) {
        let path = inside.join(path.strip_prefix(app.path()).unwrap());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    for root in [app.path(), &inside] {
        write(root, "src/models/user.rs");
        write(root, button);
        init_with(root, &kit)
            .code(1)
            .stderr(predicate::str::contains(format!("init would replace uncommitted work in {button}\n")));
        std::fs::remove_file(root.join(button)).unwrap();
        init_with(root, &kit).success().stderr(predicate::str::contains("Replaced src/models/user.rs."));
    }
}

#[test]
fn init_with_a_bad_package_json_writes_nothing() {
    for kit in [None, Some("--starter-kit=hybrid")] {
        // The second isn't UTF-8, and is no missing file.
        for (package, code) in [
            (&b"{ \"private\": true, }"[..], "init::invalid_package_json"),
            (b"{ \"\xE9\": 1 }", "project::cannot_read"),
        ] {
            let app = laravel_app();
            let root = app.path();
            std::fs::write(root.join("package.json"), package).unwrap();
            let before = snapshot(root, &["."]);
            cli(root)
                .args(["init", "--yes", "--no-install"])
                .args(kit)
                .assert()
                .code(1)
                .stderr(predicate::str::contains(code));
            assert!(snapshot(root, &["."]) == before, "{kit:?} {code}");
        }
    }
}

#[test]
fn init_starter_kit_refuses_an_app_with_its_own_models() {
    let app = laravel_app();
    let root = app.path();
    let write = |path: &str, text: &str| {
        std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        std::fs::write(root.join(path), text).unwrap();
    };
    let kit = ["--starter-kit=hybrid"];
    // A new `laravel new --rust` app.
    let web = "pub fn routes(route: &mut Router) {\n    route.get(\"/\", welcome::show);\n}\n";
    write("src/routes/web.rs", web);
    write("src/models/mod.rs", "mod user;\n");
    write("src/models/user.rs", "pub struct User;\n");
    write("src/http/handlers/mod.rs", "pub mod welcome;\n");
    write("src/http/handlers/welcome.rs", "");
    commit_all(root);
    init_with(root, &[&kit[..], &["--dry-run"]].concat())
        .success()
        .stderr(predicate::str::contains("replace src/routes/web.rs"))
        .stderr(predicate::str::contains("create resources/js/pages/auth/Login.tsx"));

    for (path, text) in [
        ("src/models/post.rs", "pub struct Post;\n"),
        ("src/http/handlers/posts.rs", ""),
        ("src/routes/web.rs", "route.get(\"/\", welcome::show);\nroute.get(\"/posts\", async || \"Posts\");\n"),
    ] {
        write(path, text);
        commit_all(root);
        let before = snapshot(root, &["."]);
        init_with(root, &kit)
            .code(1)
            .stderr(predicate::str::contains("init::not_a_new_app"))
            .stderr(predicate::str::contains(format!("code of its own in {path}")));
        assert!(snapshot(root, &["."]) == before);
        match path {
            "src/routes/web.rs" => write(path, web),
            _ => std::fs::remove_file(root.join(path)).unwrap(),
        }
        commit_all(root);
    }

    // A change in a file the kit replaces, on an app that is otherwise new.
    write("src/models/user.rs", "pub struct User { pub team: String }\n");
    init_with(root, &kit)
        .code(1)
        .stderr(predicate::str::contains("init::uncommitted_changes"))
        .stderr(predicate::str::contains("src/models/user.rs"));
    assert!(!root.join("lairport.toml").exists());

    // With --force, it goes on any app whose work is committed, and names what it replaced.
    write("src/models/post.rs", "pub struct Post;\n");
    commit_all(root);
    init_with(root, &[&kit[..], &["--force"]].concat())
        .success()
        .stderr(predicate::str::contains("Replaced ").and(predicate::str::contains("src/models/user.rs")));
    assert!(root.join("src/models/post.rs").exists());
}

#[test]
fn completions_json_holds_the_script() {
    let app = tempfile::tempdir().unwrap();
    let output = cli(app.path()).args(["completions", "bash", "--json"]).output().unwrap();
    assert!(output.status.success());
    // One document: the script isn't printed before it.
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["shell"], "bash");
    assert!(report["script"].as_str().unwrap().contains("complete"), "{report}");

    let output = cli(app.path()).args(["completions", "bash"]).output().unwrap();
    assert_eq!(String::from_utf8(output.stdout).unwrap(), report["script"].as_str().unwrap());
}

#[test]
fn apps_from_before_0_5_stop_until_upgrade_renames_them() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    // The layout `init` wrote before Lairport 0.5.
    std::fs::rename(root.join("lairport.toml"), root.join("mobile.toml")).unwrap();
    std::fs::rename(root.join("apps/native"), root.join("apps/mobile")).unwrap();
    std::fs::rename(root.join("resources/native"), root.join("resources/mobile")).unwrap();
    std::fs::create_dir_all(root.join("apps/mobile/gen/android")).unwrap();
    let cargo = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        cargo.replace("apps/native", "apps/mobile").replace(&new_dependency(), "lairport = \"0.2\""),
    )
    .unwrap();
    let app_rs = root.join("src/app.rs");
    std::fs::write(
        &app_rs,
        "Application::configure().with_providers(|p| { p.add(lairport::MobileServiceProvider); })\n",
    )
    .unwrap();

    // Commands that don't work on the app still run.
    for args in [&["completions", "bash"][..], &["config", "schema"]] {
        cli(root).args(args).assert().success().stderr(predicate::str::contains("names from before").not());
    }
    // The others, except upgrade, stop and name it.
    for args in [&["config", "check"][..], &["doctor", "--json"], &["sync"]] {
        cli(root)
            .args(args)
            .assert()
            .code(1)
            .stderr(predicate::str::contains("project::old_names"))
            .stderr(predicate::str::contains(
                "this app still uses mobile.toml, apps/mobile and resources/mobile, the names from before Lairport 0.5, which Lairport no longer reads",
            ))
            .stderr(predicate::str::contains("run `lairport upgrade`"));
    }
    cli(root)
        .args(["upgrade", "--dry-run"])
        .assert()
        .success()
        .stderr(predicate::str::contains("  move apps/mobile to apps/native\n  remove apps/native/gen\n"));
    assert!(root.join("mobile.toml").exists(), "--dry-run writes nothing");
    assert!(root.join("apps/mobile/gen/android").exists(), "--dry-run deletes nothing");

    cli(root).arg("upgrade").assert().success().stderr(predicate::str::contains("Moved mobile.toml to lairport.toml."));
    assert!(root.join("lairport.toml").exists() && !root.join("mobile.toml").exists());
    assert!(root.join("apps/native/Cargo.toml").exists() && root.join("resources/native/icon.png").exists());
    assert!(!root.join("apps/native/gen").exists());
    let cargo = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("\"apps/native\"") && cargo.contains(&new_dependency()), "{cargo}");
    assert!(std::fs::read_to_string(&app_rs).unwrap().contains("lairport::NativeServiceProvider"));

    cli(root)
        .args(["config", "check"])
        .assert()
        .success()
        .stderr(predicate::str::contains("lairport.toml is valid."))
        .stderr(predicate::str::contains("names from before").not());
    cli(root).args(["sync", "--check"]).assert().success();
    cli(root).arg("upgrade").assert().success().stderr(predicate::str::contains(ALREADY_CURRENT));
}

#[test]
fn upgrade_dry_run_lists_the_plugin_crates_of_an_app_from_before_0_5() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    cli(root).args(["install", "camera"]).assert().success();
    std::fs::rename(root.join("lairport.toml"), root.join("mobile.toml")).unwrap();
    std::fs::rename(root.join("apps/native"), root.join("apps/mobile")).unwrap();
    std::fs::rename(root.join("resources/native"), root.join("resources/mobile")).unwrap();
    let cargo = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        cargo.replace("apps/native", "apps/mobile").replace(&new_dependency(), "lairport = \"0.2\""),
    )
    .unwrap();
    std::fs::write(root.join("Cargo.lock"), locked("lairport-camera", "0.0.1")).unwrap();
    let output = cli(root).args(["upgrade", "--dry-run", "--json"]).output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(report["commands"].as_array().unwrap().contains(&"cargo update -p lairport-camera".into()), "{report:#}");
}

#[test]
fn upgrade_refuses_a_committed_gen_folder() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    std::fs::rename(root.join("apps/native"), root.join("apps/mobile")).unwrap();
    let manifest = root.join("apps/mobile/gen/android/AndroidManifest.xml");
    std::fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    std::fs::write(&manifest, "<manifest />").unwrap();
    git(root, &["init", "--quiet"]);
    git(root, &["add", "--force", "apps/mobile/gen"]);

    for args in [&["upgrade", "--dry-run"][..], &["upgrade"]] {
        cli(root)
            .args(args)
            .assert()
            .code(1)
            .stderr(predicate::str::contains("upgrade::tracked_gen"))
            .stderr(predicate::str::contains("apps/mobile/gen/android/AndroidManifest.xml"))
            .stderr(predicate::str::contains("git rm -r --cached apps/mobile/gen"));
        assert!(manifest.exists() && !root.join("apps/native").exists(), "it stops before the first change");
    }
    git(root, &["rm", "-r", "--quiet", "--cached", "apps/mobile/gen"]);
    // A repository Git refuses to read, as one of another user's.
    let head = std::fs::read(root.join(".git/HEAD")).unwrap();
    std::fs::write(root.join(".git/HEAD"), "broken").unwrap();
    cli(root)
        .args(["upgrade", "--no-install"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("upgrade::git_failed"))
        .stderr(predicate::str::contains("not a git repository"))
        .stderr(predicate::str::contains("run `git status`"));
    assert!(manifest.exists() && !root.join("apps/native").exists(), "it stops before the first change");
    std::fs::write(root.join(".git/HEAD"), head).unwrap();
    cli(root)
        .args(["upgrade", "--no-install"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Removed apps/native/gen"));
}

#[test]
fn upgrade_replaces_the_workflow_pin() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let path = root.join(".github/workflows/lairport.yml");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let workflow = |version: &str| {
        format!(
            "jobs:\n    native:\n        steps:\n            - uses: actions/checkout@v7\n\n            - name: Install lairport\n              run: cargo install lairport --version {version} --locked\n\n            - name: My own step\n              run: cargo install cargo-nextest --version 0.9.0 --locked\n"
        )
    };
    std::fs::write(&path, workflow("0.9.0")).unwrap();
    let output = cli(root).args(["upgrade", "--dry-run", "--json"]).output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["changes"], serde_json::json!(["update .github/workflows/lairport.yml"]));
    assert_eq!(report["old_names"], serde_json::json!([]));

    cli(root).args(["upgrade", "--no-install"]).assert().success();
    let recorded = "\"$(cat apps/native/.lairport-version)\"";
    assert_eq!(std::fs::read_to_string(&path).unwrap(), workflow(recorded));
    cli(root).args(["upgrade", "--no-install"]).assert().success().stderr(predicate::str::contains(ALREADY_CURRENT));

    // In a repository above the app, the record's path would be wrong.
    let repository = tempfile::tempdir().unwrap();
    let shop = repository.path().join("apps/shop");
    std::fs::create_dir_all(shop.parent().unwrap()).unwrap();
    std::fs::rename(root, &shop).unwrap();
    std::fs::create_dir(repository.path().join(".git")).unwrap();
    let path = repository.path().join(".github/workflows/shop.yml");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, workflow("0.9.0")).unwrap();
    cli(&shop)
        .args(["upgrade", "--no-install"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Updated ../../.github/workflows/shop.yml."));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), workflow(env!("CARGO_PKG_VERSION")));
}

#[test]
fn upgrade_lists_old_names_and_fails_until_they_are_gone() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let middleware = root.join("src/http/middleware/handle_inertia_requests.rs");
    let page = root.join("resources/js/pages/Home.vue");
    for path in [&middleware, &page] {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    }
    std::fs::write(&middleware, "// lairport::Mobile\nprops! {\n    mobile => lairport::Mobile::from(request),\n}\n")
        .unwrap();
    std::fs::write(
        &page,
        "<script setup>\nimport { mobile } from '@lairport/core';\n</script>\n<!-- $page.props.mobile -->\n<p>{{ $page.props.mobile }}</p>\n",
    )
    .unwrap();
    // The app's own hook is not Lairport's.
    std::fs::write(root.join("resources/js/menu.ts"), "import { useMobile } from './use-mobile';\n").unwrap();

    let lines = [
        "resources/js/pages/Home.vue:2  `mobile` is now `native`",
        "resources/js/pages/Home.vue:5  `mobile` is now `native`",
        "src/http/middleware/handle_inertia_requests.rs:3  `lairport::Mobile` is now `lairport::Native`",
        "src/http/middleware/handle_inertia_requests.rs:3  `mobile` is now `native`",
    ];
    let listed = format!(
        "Lairport 0.9 removed these names. Rename them, then run `lairport upgrade` again:\n  {}\n",
        lines.join("\n  ")
    );
    cli(root)
        .arg("upgrade")
        .assert()
        .code(1)
        .stderr(predicate::str::contains(&listed))
        .stderr(predicate::str::contains(ALREADY_CURRENT).not());
    let output = cli(root).args(["upgrade", "--json"]).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["ok"], false);
    assert_eq!(
        report["old_names"][0],
        serde_json::json!({ "file": "resources/js/pages/Home.vue", "line": 2, "old": "mobile", "new": "native" })
    );
    assert_eq!(report["old_names"].as_array().unwrap().len(), 4);

    // An app that also moves to this version gets the rest done first.
    age(root, &library("0.9"), "^0.9.1");
    cli(root)
        .args(["upgrade", "--no-install"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("Upgraded this app from Lairport 0.9"))
        .stderr(predicate::str::contains(&listed));

    for path in [&middleware, &page] {
        let text = std::fs::read_to_string(path).unwrap();
        std::fs::write(path, text.replace("Mobile", "Native").replace("mobile", "native")).unwrap();
    }
    cli(root).arg("upgrade").assert().success().stderr(predicate::str::contains(ALREADY_CURRENT));
}

#[test]
fn upgrade_reads_page_props_and_leaves_the_apps_own_names() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let write = |path: &str, text: &str| {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("resources/js/A.tsx", "const { mobile } = usePage<any>().props;\n");
    write("resources/js/B.tsx", "<p>Don't panic</p>\n{/* page.props.mobile */}\nthis.props.mobile\n");
    write(
        "src/device.rs",
        "use lairport::Native;\ntrait Device { fn is_mobile_app(&self) -> bool; }\nfn f() { d.is_mobile_app(); s.trim_matches('\"'); }\n// lairport::Mobile\n",
    );
    let listed = "upgrade` again:\n  resources/js/A.tsx:1  `mobile` is now `native`\n";
    let output = cli(root).args(["upgrade", "--dry-run"]).output().unwrap();
    let printed = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(printed.ends_with(listed), "{printed}");

    // The page then reads the app's own prop.
    write("src/profile.rs", "inertia::render(\"A\", props! { \"mobile\" => &user.mobile })\n");
    cli(root).args(["upgrade", "--dry-run"]).assert().success().stderr(predicate::str::contains(ALREADY_CURRENT));
}

/// What `upgrade` prints when there is nothing to do.
const ALREADY_CURRENT: &str = concat!("This app already uses Lairport ", env!("CARGO_PKG_VERSION"), ".");

/// The files `upgrade` may change.
const UPGRADED: [&str; 7] =
    ["apps", "crates", ".agents", "lairport.toml", "Cargo.toml", "package.json", ".github/workflows/lairport.yml"];

/// Gives an app from `init` the versions an older `init` wrote, and no record of the CLI.
fn age(root: &Path, library: &str, core: &str) {
    let edit = |file: &str, from: &str, to: &str| {
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        assert!(text.contains(from), "{file}: {text}");
        std::fs::write(root.join(file), text.replace(from, to)).unwrap();
    };
    edit("Cargo.toml", &new_dependency(), library);
    edit("package.json", concat!("\"^", env!("CARGO_PKG_VERSION"), "\""), &format!("\"{core}\""));
    std::fs::remove_file(root.join(VERSION_FILE)).unwrap();
}

/// The `lairport` dependency `init` wrote since 0.6.
fn library(version: &str) -> String {
    format!("lairport = {{ package = \"lairport-laravel\", version = \"{version}\" }}")
}

#[test]
fn upgrade_moves_an_app_from_every_release_to_this_version() {
    // The release, the version `init` gave the library, and the one it gave @lairport/core.
    for (release, crate_version, core) in [
        ("0.5.0", "", "^0.3.0"),
        ("0.6.0-rc.1", "0.6.0-rc.1", "^0.6.0-rc.1"),
        ("0.6.0-rc.2", "0.6.0-rc.2", "^0.6.0-rc.2"),
        ("0.6.0", "0.6", "^0.6.0"),
        ("0.6.1", "0.6", "^0.6.1"),
        ("0.7.0", "0.7", "^0.7.0"),
        ("0.8.0", "0.8", "^0.8.0"),
        ("0.8.1", "0.8", "^0.8.1"),
        ("0.9.0", "0.9", "^0.9.0"),
        ("0.9.1", "0.9", "^0.9.1"),
        ("0.10.0", "0.10", "^0.10.0"),
        ("0.11.0", "0.11", "^0.11.0"),
        ("0.11.1", "0.11", "^0.11.1"),
        ("0.12.0", "0.12", "^0.12.0"),
        ("0.12.1", "0.12", "^0.12.1"),
        ("0.12.2", "0.12", "^0.12.2"),
        ("0.13.0", "0.13", "^0.13.0"),
        ("0.13.1", "0.13", "^0.13.1"),
    ] {
        let app = laravel_app();
        let root = app.path();
        init(root);
        let line = if crate_version.is_empty() { "lairport = \"0.3\"".to_owned() } else { library(crate_version) };
        age(root, &line, core);

        cli(root)
            .args(["upgrade", "--no-install"])
            .assert()
            .success()
            .stderr(predicate::str::contains("Upgraded this app"))
            .stderr(
                predicate::str::contains(concat!("to ", env!("CARGO_PKG_VERSION"), "."))
                    .or(predicate::str::contains(concat!("to Lairport ", env!("CARGO_PKG_VERSION"), "."))),
            )
            .stderr(predicate::str::contains("moved from").not());
        let cargo = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
        assert!(cargo.contains(&new_dependency()), "{release}: {cargo}");
        let package = std::fs::read_to_string(root.join("package.json")).unwrap();
        let wanted = concat!("\"@lairport/core\": \"^", env!("CARGO_PKG_VERSION"), "\"");
        assert!(package.contains(wanted), "{release}: {package}");
        assert_eq!(std::fs::read_to_string(root.join(VERSION_FILE)).unwrap(), RECORD);
        cli(root).args(["sync", "--check"]).assert().success();

        let upgraded = snapshot(root, &UPGRADED);
        cli(root)
            .args(["upgrade", "--no-install"])
            .assert()
            .success()
            .stderr(predicate::str::contains(ALREADY_CURRENT));
        assert!(snapshot(root, &UPGRADED) == upgraded, "{release}: the second run changed a file");
    }
}

#[test]
fn upgrade_names_the_release_and_lists_its_commands_in_a_dry_run() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    age(root, &library("0.9"), "^0.9.1");
    std::fs::write(root.join("Cargo.lock"), locked("lairport-laravel", "0.9.1")).unwrap();
    let before = snapshot(root, &UPGRADED);
    let output = cli(root).args(["upgrade", "--dry-run", "--json"]).output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["changes"], serde_json::json!(["update Cargo.toml", "update package.json"]));
    assert_eq!(
        report["commands"],
        serde_json::json!(["lairport sync", "cargo update -p lairport-laravel", "npm install"])
    );
    cli(root)
        .args(["upgrade", "--dry-run", "--no-install"])
        .assert()
        .success()
        .stderr(predicate::str::contains("  run cargo update -p lairport-laravel"))
        .stderr(predicate::str::contains("npm install").not());
    assert!(snapshot(root, &UPGRADED) == before, "--dry-run writes nothing");

    std::fs::remove_file(root.join("Cargo.lock")).unwrap();
    cli(root)
        .args(["upgrade", "--no-install"])
        .assert()
        .success()
        .stderr(predicate::str::contains(concat!(
            "Upgraded this app from Lairport 0.9 to ",
            env!("CARGO_PKG_VERSION"),
            "."
        )))
        .stderr(predicate::str::contains("npm install"))
        .stderr(predicate::str::contains("git diff"));
}

/// A `Cargo.lock` that holds one crate from crates.io.
fn locked(name: &str, version: &str) -> String {
    format!(
        "version = 4\n\n[[package]]\nname = \"{name}\"\nversion = \"{version}\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n"
    )
}

#[test]
fn upgrade_refuses_an_app_newer_than_the_cli() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    std::fs::write(root.join(VERSION_FILE), "99.0.0\n").unwrap();
    let refuse = |message: &str| {
        let before = snapshot(root, &UPGRADED);
        cli(root)
            .arg("upgrade")
            .assert()
            .code(1)
            .stderr(predicate::str::contains("project::older_cli"))
            .stderr(predicate::str::contains(message))
            .stderr(predicate::str::contains("cargo install lairport --version 99.0.0 --locked"));
        assert!(snapshot(root, &UPGRADED) == before, "upgrade changed a file");
    };
    refuse("this app's native files come from Lairport 99.0.0");
    // Without a record, the packages say it.
    std::fs::write(root.join(VERSION_FILE), RECORD).unwrap();
    age(root, &library("99.0"), "^99.0.0");
    refuse("this app uses lairport-laravel 99.0.0, and this is Lairport");
}

#[test]
fn upgrade_refuses_an_app_it_cannot_move() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let cargo = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    for (from, to, code) in [
        (new_dependency(), "mobile = { package = \"laravel-rust-mobile\", version = \"0.1\" }", "upgrade::too_old"),
        ("version = \"0.5\"".to_owned(), "version = \"0.1.4\"", "upgrade::laravel_rust_outdated"),
    ] {
        assert!(cargo.contains(&from), "{cargo}");
        std::fs::write(root.join("Cargo.toml"), cargo.replace(&from, to)).unwrap();
        cli(root).arg("upgrade").assert().code(1).stderr(predicate::str::contains(code));
    }
}

#[test]
fn upgrade_keeps_path_and_exact_pins() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    age(root, &library("=0.9.1"), "0.9.1");
    let read = |file: &str| std::fs::read_to_string(root.join(file)).unwrap();
    let (cargo, package) = (read("Cargo.toml"), read("package.json"));
    let kept = |assert: assert_cmd::assert::Assert| {
        assert
            .success()
            .stderr(predicate::str::contains("Kept `lairport-laravel` at `=0.9.1` in Cargo.toml"))
            .stderr(predicate::str::contains("Kept `@lairport/core` at `0.9.1` in package.json"))
            .stderr(predicate::str::contains(ALREADY_CURRENT).not());
        assert_eq!((read("Cargo.toml"), read("package.json")), (cargo.clone(), package.clone()));
    };
    kept(cli(root).arg("upgrade").assert());
    // Cargo cannot move a pinned crate, so it does not run.
    std::fs::write(root.join("Cargo.lock"), locked("lairport-laravel", "0.9.1")).unwrap();
    kept(cli(root).arg("upgrade").assert());
    std::fs::remove_file(root.join("Cargo.lock")).unwrap();

    let own = "lairport = { package = \"lairport-laravel\", path = \"../laravel\", version = \"0.9\" }";
    std::fs::write(root.join("Cargo.toml"), cargo.replace(&library("=0.9.1"), own)).unwrap();
    std::fs::write(root.join("package.json"), package.replace("\"0.9.1\"", "\"file:../core\"")).unwrap();
    let before = snapshot(root, &UPGRADED);
    cli(root)
        .arg("upgrade")
        .assert()
        .success()
        .stderr(predicate::str::contains("Kept").not())
        .stderr(predicate::str::contains(ALREADY_CURRENT));
    assert!(snapshot(root, &UPGRADED) == before);
}

#[test]
fn upgrade_raises_the_workspace_around_the_app() {
    let parent = tempfile::tempdir().unwrap();
    let app = laravel_app();
    let shop = parent.path().join("examples/shop");
    std::fs::create_dir_all(shop.parent().unwrap()).unwrap();
    std::fs::rename(app.path(), &shop).unwrap();
    let workspace = parent.path().join("Cargo.toml");
    std::fs::write(&workspace, "[workspace]\nmembers = [\"examples/shop\", \"apps/mobile\"]\n").unwrap();
    init(&shop);
    age(&shop, "lairport = { workspace = true }", "^0.9.1");
    let text = std::fs::read_to_string(&workspace).unwrap();
    std::fs::write(&workspace, format!("{text}\n[workspace.dependencies]\n{}\n", library("0.9"))).unwrap();

    cli(&shop)
        .args(["upgrade", "--no-install"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Updated ../../Cargo.toml."));
    let raised = std::fs::read_to_string(&workspace).unwrap();
    assert!(raised.contains(&new_dependency()), "{raised}");
    assert!(raised.contains("\"apps/mobile\""), "another app's member stays: {raised}");
    let cargo = std::fs::read_to_string(shop.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("lairport = { workspace = true }"), "{cargo}");
}

#[test]
#[cfg(unix)]
fn upgrade_raises_every_workspace_member_and_names_the_version_it_updates() {
    use std::os::unix::fs::PermissionsExt;
    let app = laravel_app();
    let root = app.path();
    init(root);
    let edit = |file: &str, from: &str, to: &str| {
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        assert!(text.contains(from), "{file}: {text}");
        std::fs::write(root.join(file), text.replace(from, to)).unwrap();
    };
    edit("Cargo.toml", "\"crates/shared\"]", "\"crates/*\"]\nexclude = [\"crates/old\"]");
    for name in ["billing", "old"] {
        std::fs::create_dir_all(root.join("crates").join(name)).unwrap();
        let manifest = format!("[package]\nname = \"{name}\"\n\n[dependencies]\nlairport-laravel = \"0.12\"\n");
        std::fs::write(root.join("crates").join(name).join("Cargo.toml"), manifest).unwrap();
    }
    // As after an upgrade that raised only the root: two versions, and two of laravel-rust.
    let entry = |name: &str, version: &str| locked(name, version).replace("version = 4\n", "");
    let two = [
        "version = 4\n".to_owned(),
        entry("lairport-laravel", "0.12.2"),
        entry("lairport-laravel", env!("CARGO_PKG_VERSION")),
        entry("laravel-rust", "0.4.0"),
        entry("laravel-rust", "0.5.0"),
    ];
    std::fs::write(root.join("Cargo.lock"), two.concat()).unwrap();
    let bin = TempDir::new().unwrap();
    let log = bin.path().join("log");
    let cargo = bin.path().join("cargo");
    std::fs::write(&cargo, format!("#!/bin/sh\necho \"$*\" >> '{}'\n", log.display())).unwrap();
    std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
    let upgrade = || {
        cli(root)
            .args(["upgrade", "--no-install"])
            .env("PATH", format!("{}:{}", bin.path().display(), std::env::var("PATH").unwrap()))
            .assert()
            .success()
            .stderr(predicate::str::contains("Run `cargo tree --workspace --target all -i lairport-laravel@0.12.2`"))
            .stderr(predicate::str::contains("Upgraded this app").not())
    };
    upgrade()
        .stderr(predicate::str::contains("Updated crates/billing/Cargo.toml."))
        .stderr(predicate::str::contains("Upgraded the rest of this app"));
    let billing = std::fs::read_to_string(root.join("crates/billing/Cargo.toml")).unwrap();
    assert!(!billing.contains("\"0.12\""), "{billing}");
    let old = std::fs::read_to_string(root.join("crates/old/Cargo.toml")).unwrap();
    assert!(old.contains("\"0.12\""), "not a member: {old}");
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        concat!(
            "update -p lairport-laravel@0.12.2\nupdate -p lairport-laravel@0.12.2 -p lairport-laravel@",
            env!("CARGO_PKG_VERSION"),
            "\n"
        )
    );
    upgrade().stderr(predicate::str::contains("The rest of this app already uses Lairport"));
}

#[test]
#[cfg(unix)]
fn upgrade_names_a_failed_cargo_update() {
    use std::os::unix::fs::PermissionsExt;
    let app = laravel_app();
    let root = app.path();
    init(root);
    age(root, &library("0.9"), "^0.9.1");
    std::fs::write(root.join("Cargo.lock"), locked("lairport-laravel", "0.9.1")).unwrap();
    std::fs::write(root.join("package-lock.json"), "{ \"@lairport/core\": \"^0.9.1\" }\n").unwrap();
    let bin = TempDir::new().unwrap();
    let script = |name: &str, text: &str| {
        let path = bin.path().join(name);
        std::fs::write(&path, format!("#!/bin/sh\necho \"{name} $*\" >> commands.log\n{text}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    let path = format!("{}:{}", bin.path().display(), std::env::var("PATH").unwrap());
    let upgrade = || {
        let mut command = cli(root);
        command.arg("upgrade").env("PATH", &path);
        command
    };

    script("cargo", "echo 'no matching package' >&2; exit 101");
    script("npm", "echo 'npm is offline' >&2; exit 1");
    upgrade()
        .assert()
        .code(1)
        .stderr(predicate::str::contains("no matching package"))
        .stderr(predicate::str::contains("upgrade::cannot_update"))
        .stderr(predicate::str::contains("`cargo update -p lairport-laravel` failed, so Cargo.lock still has 0.9.1"));

    // The next run goes on with what is left.
    script("cargo", &format!("sed -i.bak 's/0\\.9\\.1/{}/' Cargo.lock", env!("CARGO_PKG_VERSION")));
    upgrade()
        .assert()
        .code(1)
        .stderr(predicate::str::contains("npm is offline"))
        .stderr(predicate::str::contains("upgrade::install_failed"))
        .stderr(predicate::str::contains("`npm install` failed, so node_modules still has the old @lairport/core"));
    cli(root)
        .args(["upgrade", "--no-install"])
        .assert()
        .success()
        .stderr(predicate::str::contains("still has an older @lairport/core than package.json asks for"));

    script("npm", concat!("echo '\"@lairport/core\": \"^", env!("CARGO_PKG_VERSION"), "\"' > package-lock.json"));
    upgrade().assert().success().stderr(predicate::str::contains("Upgraded this app"));
    upgrade().assert().success().stderr(predicate::str::contains(ALREADY_CURRENT));
    assert_eq!(
        std::fs::read_to_string(root.join("commands.log")).unwrap(),
        "cargo update -p lairport-laravel\ncargo update -p lairport-laravel\nnpm install\nnpm install\n"
    );
}

/// Gives `apps/native` a Cargo workspace of its own, by hand.
fn split(root: &Path) {
    let server = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let members = "members = [\"apps/native\", \"crates/shared\"]";
    assert!(server.contains(members), "{server}");
    std::fs::write(
        root.join("Cargo.toml"),
        server.replace(members, "members = [\"crates/shared\"]\nexclude = [\"apps/native\"]"),
    )
    .unwrap();
    let native = std::fs::read_to_string(root.join("apps/native/Cargo.toml")).unwrap();
    std::fs::write(root.join("apps/native/Cargo.toml"), format!("{native}\n[workspace]\n")).unwrap();
}

/// The checks `doctor` makes of the project itself.
fn project_checks(root: &Path) -> Vec<serde_json::Value> {
    let output = cli(root).args(["doctor", "--json", "--platform", "android"]).output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let checks = report["checks"].as_array().unwrap().iter().filter(|check| check["group"] == "Project");
    checks.cloned().collect()
}

fn check<'a>(checks: &'a [serde_json::Value], name: &str) -> &'a serde_json::Value {
    checks.iter().find(|check| check["name"] == name).unwrap_or_else(|| panic!("no `{name}` in {checks:?}"))
}

#[test]
fn a_native_app_with_its_own_cargo_workspace_works_the_same() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    cli(root).args(["install", "share", "camera"]).assert().success();
    // Both crates are locked a version behind.
    let lock = ["lairport-share", "lairport-camera"]
        .map(|name| locked(name, "0.0.1").replace("version = 4\n\n", ""))
        .join("\n");
    std::fs::write(root.join("Cargo.lock"), format!("version = 4\n\n{lock}")).unwrap();

    let commands: [&[&str]; 3] =
        [&["sync", "--check"], &["upgrade", "--dry-run", "--no-install"], &["build", "android", "--dry-run"]];
    let results = || {
        commands.map(|args| {
            let output = cli(root).args(args).output().unwrap();
            (output.status.code(), String::from_utf8(output.stderr).unwrap())
        })
    };
    let (one, one_checks) = (results(), project_checks(root));
    // The crates are another minor version, which `sync --check` refuses.
    assert_eq!(one.each_ref().map(|(code, _)| *code), [Some(1), Some(0), Some(0)], "{one:?}");
    assert!(one[1].1.contains("  run cargo update -p lairport-share"), "{}", one[1].1);

    split(root);
    std::fs::rename(root.join("Cargo.lock"), root.join("apps/native/Cargo.lock")).unwrap();
    let (two, two_checks) = (results(), project_checks(root));
    // Cargo runs in the workspace that holds the crate.
    assert!(two[1].1.contains("  run cd apps/native && cargo update -p lairport-share"), "{}", two[1].1);
    let two = two.map(|(code, text)| (code, text.replace("cd apps/native && cargo update", "cargo update")));
    assert_eq!(one, two);
    let statuses = |checks: &[serde_json::Value]| -> Vec<(String, String)> {
        checks.iter().map(|check| (check["name"].to_string(), check["status"].to_string())).collect()
    };
    assert_eq!(statuses(&one_checks), statuses(&two_checks));

    // A paid plugin leaves the server's Cargo settings alone.
    cli(root)
        .args(["install", "secure-storage"])
        .assert()
        .success()
        .stderr(predicate::str::contains("`secure-storage` is a paid plugin"))
        .stderr(predicate::str::contains("Moved apps/native").not())
        .stderr(predicate::str::contains("server's build").not());
    assert!(!root.join(".cargo/config.toml").exists());
    assert_eq!(check(&project_checks(root), "Server build")["status"], "ok");

    // The server's lock still holds the paid plugin, as after a merge.
    std::fs::write(root.join("Cargo.lock"), locked("lairport-secure-storage", "0.2.0")).unwrap();
    let checks = project_checks(root);
    assert_eq!(check(&checks, "Server build")["status"], "warn");
    assert!(check(&checks, "Server build")["hint"].as_str().unwrap().contains("`cargo check`"));

    // Cargo reads it from a folder in the repository, as the guide sets up.
    let index = "sparse+https://registry.lairport.app/cargo/index/";
    let vendored = format!(
        "[source.lairport-paid]\nregistry = \"{index}\"\nreplace-with = \"vendored-sources\"\n\n[source.vendored-sources]\ndirectory = \"vendor\"\n"
    );
    std::fs::create_dir_all(root.join(".cargo")).unwrap();
    std::fs::write(root.join(".cargo/config.toml"), vendored).unwrap();
    assert_eq!(check(&project_checks(root), "Server build")["status"], "warn", "the crate isn't in the folder");
    std::fs::create_dir_all(root.join("vendor/lairport-secure-storage")).unwrap();
    let checks = project_checks(root);
    assert_eq!(check(&checks, "Server build")["status"], "ok");
    assert!(check(&checks, "Server build")["detail"].as_str().unwrap().contains("vendor"));
}

/// The four ways a server's Cargo workspace can hold `apps/native`.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    RootPackage,
    Virtual,
    Enclosing,
    Glob,
}

/// An app of this shape after `init`, with the folder of its workspace and `apps/native` as that
/// names it. The server's crates are all local, so Cargo builds it without a network, and
/// `Cargo.lock` holds what a build with the paid `offline` plugin left there.
fn app_shaped(shape: Shape) -> (TempDir, PathBuf, PathBuf, &'static str) {
    let dir = TempDir::new().unwrap();
    let workspace = dir.path().canonicalize().unwrap();
    let write = |path: PathBuf, text: &str| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let (root, native) = match shape {
        Shape::Enclosing => (workspace.join("examples/shop"), "examples/shop/apps/native"),
        _ => (workspace.clone(), "apps/native"),
    };
    for (name, version) in [("laravel-rust", "0.5.0"), ("lairport-laravel", env!("CARGO_PKG_VERSION"))] {
        let manifest = format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\nedition = \"2024\"\n");
        write(root.join(format!("vendor/{name}/Cargo.toml")), &manifest);
        write(root.join(format!("vendor/{name}/src/lib.rs")), "");
    }
    let package = "[package]\nname = \"server\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let dependencies = "laravel-rust = { path = \"vendor/laravel-rust\" }\nlairport = { package = \"lairport-laravel\", path = \"vendor/lairport-laravel\" }\n";
    let profiles = "# Smaller builds.\n[profile.dev]\ndebug = \"line-tables-only\"\n\n[profile.dev.package.\"*\"]\ndebug = false\n";
    match shape {
        Shape::RootPackage | Shape::Glob => {
            write(root.join("Cargo.toml"), &format!("{package}\n[dependencies]\n{dependencies}\n{profiles}"));
            write(root.join("src/lib.rs"), "");
        }
        Shape::Virtual => {
            write(
                root.join("Cargo.toml"),
                &format!(
                    "[workspace]\nresolver = \"3\"\nmembers = [\"server\"]\ndefault-members = [\"server\", \"apps/native\"]\n\n[workspace.dependencies]\n{dependencies}\n{profiles}"
                ),
            );
            write(
                root.join("server/Cargo.toml"),
                &format!("{package}\n[dependencies]\nlaravel-rust.workspace = true\nlairport.workspace = true\n"),
            );
            write(root.join("server/src/lib.rs"), "");
        }
        Shape::Enclosing => {
            write(
                workspace.join("Cargo.toml"),
                &format!("[workspace]\nresolver = \"3\"\nmembers = [\n    \"examples/shop\",\n]\n\n{profiles}"),
            );
            write(root.join("Cargo.toml"), &format!("{package}\n[dependencies]\n{dependencies}"));
            write(root.join("src/lib.rs"), "");
        }
    }
    init(&root);
    if shape == Shape::Glob {
        let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
        let globs = manifest.replace("\"apps/native\", \"crates/shared\"", "\"apps/*\", \"crates/*\"");
        assert_ne!(globs, manifest);
        write(root.join("Cargo.toml"), &globs);
    }

    let paid = "source = \"sparse+https://registry.lairport.app/cargo/index/\"\nchecksum = \"0000000000000000000000000000000000000000000000000000000000000000\"\n";
    let public = paid.replace(
        "sparse+https://registry.lairport.app/cargo/index/",
        "registry+https://github.com/rust-lang/crates.io-index",
    );
    let packages = [
        ("lairport-laravel", env!("CARGO_PKG_VERSION"), ""),
        ("lairport-offline", "0.2.0", &format!("{paid}dependencies = [\n \"lairport-sqlite\",\n]\n")),
        ("lairport-sqlite", "0.2.0", paid),
        ("laravel-rust", "0.5.0", ""),
        ("native", "0.1.0", "dependencies = [\n \"lairport-offline\",\n \"tauri\",\n]\n"),
        ("server", "0.1.0", "dependencies = [\n \"lairport-laravel\",\n \"laravel-rust\",\n]\n"),
        ("shared", "0.1.0", ""),
        ("tauri", "2.0.0", &public),
    ]
    .map(|(name, version, rest)| format!("[[package]]\nname = \"{name}\"\nversion = \"{version}\"\n{rest}"));
    write(workspace.join("Cargo.lock"), &format!("version = 4\n\n{}", packages.join("\n")));
    (dir, workspace, root, native)
}

#[test]
fn a_paid_plugin_moves_the_native_app_to_its_own_workspace() {
    for shape in [Shape::RootPackage, Shape::Virtual, Shape::Enclosing, Shape::Glob] {
        let (_dir, workspace, root, native) = app_shaped(shape);
        let lock = std::fs::read_to_string(workspace.join("Cargo.lock")).unwrap();
        cli(&root)
            .args(["install", "offline"])
            .assert()
            .success()
            .stderr(predicate::str::contains(
                "Moved apps/native to its own Cargo workspace, so your server builds without the Lairport registry.",
            ))
            // The offline run was enough.
            .stderr(predicate::str::contains("cargo metadata").not())
            .stderr(predicate::str::contains("stays in").not());

        let manifest = std::fs::read_to_string(workspace.join("Cargo.toml")).unwrap();
        let server: toml_edit::DocumentMut = manifest.parse().unwrap();
        let paths = |key: &str| -> Option<Vec<&str>> {
            Some(server["workspace"].get(key)?.as_array()?.iter().filter_map(|path| path.as_str()).collect())
        };
        assert_eq!(paths("exclude").unwrap(), [native], "{shape:?}: {manifest}");
        assert!(!paths("members").unwrap().contains(&native), "{shape:?}: {manifest}");
        match shape {
            Shape::RootPackage => assert!(manifest.contains("members = [\"crates/shared\"]\nexclude"), "{manifest}"),
            Shape::Virtual => assert_eq!(paths("default-members").unwrap(), ["server"]),
            Shape::Enclosing => assert!(manifest.contains("\n    \"examples/shop\""), "{manifest}"),
            Shape::Glob => assert!(manifest.contains("members = [\"apps/*\", \"crates/*\"]"), "{manifest}"),
        }

        let own = std::fs::read_to_string(root.join("apps/native/Cargo.toml")).unwrap();
        assert!(
            own.ends_with("\n\n# Smaller builds.\n[profile.dev]\ndebug = \"line-tables-only\"\n\n[profile.dev.package.\"*\"]\ndebug = false\n\n[workspace]\n"),
            "{shape:?}: {own}"
        );
        assert_eq!(std::fs::read_to_string(root.join("apps/native/Cargo.lock")).unwrap(), lock);
        let settings = std::fs::read_to_string(root.join("apps/native/.cargo/config.toml")).unwrap();
        assert!(settings.contains("[registries.lairport]\n"), "{settings}");
        let up = if shape == Shape::Enclosing { "../../../../" } else { "../../" };
        assert!(settings.contains(&format!("[build]\ntarget-dir = \"{up}target\"\n")), "{shape:?}: {settings}");
        assert!(!root.join(".cargo").join("config.toml").exists());

        // Only what the server builds is left, at the version it had.
        let left = std::fs::read_to_string(workspace.join("Cargo.lock")).unwrap();
        assert!(left.lines().all(|line| line.is_empty() || line.starts_with('#') || lock.contains(line)), "{left}");
        for gone in ["lairport-offline", "lairport-sqlite", "native", "tauri"] {
            assert!(!left.contains(&format!("name = \"{gone}\"")), "{shape:?}: {left}");
        }
        // As on a new server, with nothing downloaded and no token.
        let empty = TempDir::new().unwrap();
        let cargo = |dir: &Path, args: &[&str]| {
            let output = std::process::Command::new("cargo")
                .args(args)
                .current_dir(dir)
                .env("CARGO_HOME", empty.path())
                .env("CARGO_TARGET_DIR", empty.path().join("target"))
                .output()
                .unwrap();
            assert!(output.status.success(), "{shape:?}: {}", String::from_utf8_lossy(&output.stderr));
            String::from_utf8(output.stdout).unwrap()
        };
        cargo(&root, &["build", "--locked"]);
        assert!(
            cargo(&root.join("apps/native"), &["locate-project", "--workspace", "--message-format", "plain"])
                .trim()
                .ends_with(&printed(&Path::new("apps").join("native").join("Cargo.toml")).replace('\'', "")),
        );

        // Nothing is left to change, and turning the plugin off keeps the workspace.
        let files = || snapshot(&workspace, &[""]);
        let after = files();
        cli(&root)
            .arg("sync")
            .assert()
            .success()
            .stderr(predicate::str::contains("already up to date"))
            .stderr(predicate::str::contains("Moved").not());
        assert!(after == files(), "{shape:?}");
        cli(&root).args(["sync", "--check"]).assert().success();
        assert_eq!(check(&project_checks(&root), "Cargo workspace")["status"], "ok", "{shape:?}");
        assert_eq!(check(&project_checks(&root), "Server build")["status"], "ok", "{shape:?}");
        let config = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
        std::fs::write(root.join("lairport.toml"), config.replace("offline = true\n", "")).unwrap();
        cli(&root).arg("sync").assert().success();
        assert!(std::fs::read_to_string(root.join("apps/native/Cargo.toml")).unwrap().contains("\n[workspace]\n"));
        assert_eq!(std::fs::read_to_string(workspace.join("Cargo.toml")).unwrap(), manifest);
    }
}

#[test]
fn an_app_from_an_older_release_moves_too() {
    let (_dir, _, root, _) = app_shaped(Shape::RootPackage);
    // As 0.13 left it, with a build folder of its own.
    let config = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    std::fs::write(root.join("lairport.toml"), config.replace("[plugins]\n", "[plugins]\noffline = true\n")).unwrap();
    let theirs = "# Ours.\n[build]\ntarget-dir = \"build\"\n";
    let entry = "\n[registries.lairport]\nindex = \"sparse+https://registry.lairport.app/cargo/index/\"\ncredential-provider = [\"cargo:token-from-stdout\", \"lairport\", \"registry-token\"]\n";
    std::fs::create_dir(root.join(".cargo")).unwrap();
    std::fs::write(root.join(".cargo/config.toml"), format!("{theirs}{entry}")).unwrap();
    let workflow = "        env:\n            CARGO_BUILD_BUILD_DIR: '{workspace-root}/target'\n      - run: cargo check -p native\n      - name: Mine\n        run: cargo check -p native --release\n";
    std::fs::create_dir_all(root.join(".github/workflows")).unwrap();
    std::fs::write(root.join(".github/workflows/lairport.yml"), workflow).unwrap();

    let before = snapshot(&root, &[""]);
    cli(&root)
        .args(["sync", "--check"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("    apps/native/Cargo.lock\n"))
        .stderr(predicate::str::contains("  apps/native moves to its own Cargo workspace"));
    cli(&root)
        .args(["upgrade", "--dry-run", "--no-install"])
        .assert()
        .stderr(predicate::str::contains("  move apps/native to its own Cargo workspace\n"));
    let checks = project_checks(&root);
    assert_eq!(check(&checks, "Server build")["status"], "warn");
    assert_eq!(check(&checks, "Server build")["fix"], "lairport sync");
    assert!(before == snapshot(&root, &[""]), "nothing is written");

    cli(&root).arg("sync").assert().success().stderr(predicate::str::contains("Moved apps/native"));
    assert_eq!(std::fs::read_to_string(root.join(".cargo/config.toml")).unwrap(), theirs);
    // The server's own build folder serves the native app too.
    let settings = std::fs::read_to_string(root.join("apps/native/.cargo/config.toml")).unwrap();
    assert_eq!(settings.trim(), entry.trim());
    assert_eq!(
        std::fs::read_to_string(root.join(".github/workflows/lairport.yml")).unwrap(),
        workflow
            .replacen("cargo check -p native\n", "cd apps/native && cargo check\n", 1)
            .replace("'{workspace-root}/target'", "${{ github.workspace }}/target")
    );
}

#[test]
fn a_move_that_could_not_prune_the_servers_lock_is_finished_later() {
    let (_dir, workspace, root, _) = app_shaped(Shape::RootPackage);
    let config = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    std::fs::write(root.join("lairport.toml"), config.replace("[plugins]\n", "[plugins]\noffline = true\n")).unwrap();
    // Cargo can't read this server's crate for now.
    let library = root.join("src/lib.rs");
    std::fs::remove_file(&library).unwrap();
    let fails = "so `cargo build --locked` fails";
    cli(&root)
        .arg("sync")
        .assert()
        .success()
        .stderr(predicate::str::contains("Moved apps/native"))
        .stderr(predicate::str::contains(fails));
    cli(&root)
        .args(["sync", "--check"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("    Cargo.lock\n"))
        .stderr(predicate::str::contains(fails))
        .stderr(predicate::str::contains("up to date").not());
    let checks = project_checks(&root);
    assert_eq!(check(&checks, "Server build")["status"], "warn");
    assert_eq!(check(&checks, "Server build")["fix"], "lairport sync");

    std::fs::write(&library, "").unwrap();
    cli(&root).arg("sync").assert().success().stderr(predicate::str::contains("out of your server's Cargo.lock"));
    let lock = std::fs::read_to_string(workspace.join("Cargo.lock")).unwrap();
    assert!(!lock.contains("name = \"native\"") && !lock.contains("name = \"tauri\""), "{lock}");
    cli(&root).args(["sync", "--check"]).assert().success();
    assert_eq!(check(&project_checks(&root), "Server build")["status"], "ok");

    // Another crate in the workspace may be called `native` too.
    let shared = root.join("crates/shared/Cargo.toml");
    let manifest = std::fs::read_to_string(&shared).unwrap();
    std::fs::write(&shared, manifest.replace("name = \"shared\"", "name = \"native\"")).unwrap();
    std::fs::write(workspace.join("Cargo.lock"), lock.replace("name = \"shared\"", "name = \"native\"")).unwrap();
    cli(&root).args(["sync", "--check"]).assert().success();
}

#[test]
fn the_move_leaves_out_profiles_cargo_ignored() {
    let (_dir, _, root, _) = app_shaped(Shape::RootPackage);
    let path = root.join("apps/native/Cargo.toml");
    let native = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{native}\n[profile.release]\npanic = \"abort\"\n")).unwrap();
    cli(&root)
        .args(["install", "offline"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Removed the build profiles in apps/native/Cargo.toml, which Cargo ignored"));
    let native = std::fs::read_to_string(&path).unwrap();
    assert!(native.contains("[profile.dev]") && !native.contains("profile.release"), "{native}");
}

#[test]
fn a_member_path_with_a_slash_at_the_end_moves_too() {
    let (_dir, _, root, _) = app_shaped(Shape::RootPackage);
    let path = root.join("Cargo.toml");
    let server = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, server.replace("\"apps/native\"", "\"./apps/native/\"")).unwrap();
    assert_eq!(check(&project_checks(&root), "Cargo workspace")["status"], "ok");
    cli(&root)
        .args(["install", "offline"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Moved apps/native"))
        .stderr(predicate::str::contains("stays in").not());
    let server = std::fs::read_to_string(&path).unwrap();
    assert!(server.contains("members = [\"crates/shared\"]\nexclude = [\"apps/native\"]"), "{server}");
}

/// A file that is a mount of its own, as in a container. Skipped where users can't mount.
#[cfg(target_os = "linux")]
#[test]
fn a_mounted_env_is_written_in_place() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let shared = root.join("shared.env");
    std::fs::write(&shared, "APP_NAME=Acme\n").unwrap();
    std::fs::write(root.join(".env"), "").unwrap();
    let mounted = |command: &str| {
        std::process::Command::new("unshare")
            .args(["--user", "--map-root-user", "--mount", "sh", "-c"])
            .arg(format!("mount --bind shared.env .env && {command}"))
            .arg(assert_cmd::cargo::cargo_bin("lairport"))
            .current_dir(root)
            .output()
    };
    if !mounted("true").is_ok_and(|output| output.status.success()) {
        eprintln!("skipped: this user can't mount");
        return;
    }
    let output = mounted("\"$0\" profiles set development --url https://dev.acme.com").unwrap();
    assert!(output.status.success(), "{output:?}");
    let text = std::fs::read_to_string(&shared).unwrap();
    assert!(text.starts_with("APP_NAME=Acme\n") && text.contains("https://dev.acme.com"), "{text}");
}

/// A command in `root` that is signed in to `server`.
fn signed_in(root: &Path, server: &mockito::ServerGuard, args: &[&str]) -> Command {
    let mut command = cli(root);
    command.args(args).env("LAIRPORT_CLOUD_URL", server.url()).env("LAIRPORT_CLOUD_TOKEN", "lrm_test");
    command
}

#[test]
fn install_checks_the_plan_before_it_writes() {
    let (_dir, _, root, _) = app_shaped(Shape::RootPackage);
    let files = ["lairport.toml", "Cargo.toml", "apps/native/Cargo.toml", "apps/native/.cargo/config.toml"];
    let read = || files.map(|path| std::fs::read_to_string(root.join(path)).ok());
    let before = read();
    let mut server = mockito::Server::new();
    server.mock("GET", "/v1/me").with_body(r#"{"account":{"plan":"free"}}"#).create();

    for args in [&["install", "offline"][..], &["install", "offline", "--dry-run"]] {
        signed_in(&root, &server, args)
            .assert()
            .failure()
            .stderr(predicate::str::contains("paid::not_in_plan"))
            .stderr(predicate::str::contains("`offline` is a paid plugin"))
            .stderr(predicate::str::contains(format!("{}/usage", server.url())));
        assert_eq!(read(), before, "{args:?}");
    }
    signed_in(&root, &server, &["install", "tabs", "sqlite", "offline"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("are paid plugins"));
    assert_eq!(read(), before);
    // A free plugin needs no plan.
    signed_in(&root, &server, &["install", "haptics"]).assert().success();

    server.reset();
    server.mock("GET", "/v1/me").with_body(r#"{"account":{"plan":"starter"}}"#).create();
    signed_in(&root, &server, &["install", "offline"]).assert().success();
    assert!(std::fs::read_to_string(root.join("lairport.toml")).unwrap().contains("offline = true"));

    // The app keeps a plugin it already has after the plan ends.
    server.reset();
    server.mock("GET", "/v1/me").with_body(r#"{"account":{"plan":"free"}}"#).create();
    signed_in(&root, &server, &["install", "offline"])
        .assert()
        .success()
        .stderr(predicate::str::contains("already has offline"));
    // A cloud build needs the plan, and keeps its own code.
    lock_packages(&root);
    signed_in(&root, &server, &["build", "android", "--cloud"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("cloud::paid_plugins_not_in_plan"));
}

/// The check `name` that `doctor` makes in `root` with this cloud and token, if it makes it.
fn doctor_signed_in(root: &Path, url: &str, token: &str, name: &str) -> Option<serde_json::Value> {
    let mut command = cli(root);
    command.args(["doctor", "--json", "--platform", "android"]);
    let output = command.env("LAIRPORT_CLOUD_URL", url).env("LAIRPORT_CLOUD_TOKEN", token).output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    report["checks"].as_array().unwrap().iter().find(|check| check["name"] == name).cloned()
}

#[test]
fn doctor_checks_the_paid_plugins_token_and_plan() {
    let (_dir, _, root, _) = app_shaped(Shape::RootPackage);
    let paid = |url: &str, token: &str| doctor_signed_in(&root, url, token, "Paid plugins");
    assert_eq!(paid("http://127.0.0.1:9", ""), None, "no paid plugin is on");
    cli(&root).args(["install", "offline"]).assert().success();

    let signed_out = paid("http://127.0.0.1:9", "").unwrap();
    assert_eq!(signed_out["status"], "fail");
    assert_eq!(signed_out["fix"], "lairport login");
    assert_eq!(signed_out["manual"], true, "`--fix` must not start a sign-in");
    let unreachable = paid("http://127.0.0.1:9", "lrm_test").unwrap();
    assert_eq!(unreachable["status"], "warn");
    assert!(unreachable["detail"].as_str().unwrap().contains("couldn't reach http://127.0.0.1:9"), "{unreachable}");

    for (status, body, expected, field, text) in [
        (200, r#"{"account":{"plan":"starter"}}"#, "ok", "detail", "your plan includes offline"),
        (200, r#"{"account":{"plan":"free"}}"#, "warn", "hint", "published before it ended"),
        (401, r#"{"error":"unauthenticated"}"#, "fail", "hint", "set LAIRPORT_CLOUD_TOKEN to a new API token"),
        (403, r#"{"error":"token_scope","message":"No."}"#, "ok", "detail", "only downloads paid plugins"),
        (503, "", "warn", "hint", "again in a minute"),
    ] {
        let mut server = mockito::Server::new();
        server.mock("GET", "/v1/me").with_status(status).with_body(body).create();
        let check = paid(&server.url(), "lrm_test").unwrap();
        assert_eq!(check["status"], expected, "{check}");
        assert!(check[field].as_str().unwrap().contains(text), "{check}");
    }

    // A plugin from a folder needs no token.
    std::fs::write(
        root.join("apps/native/Cargo.lock"),
        "version = 4\n\n[[package]]\nname = \"lairport-offline\"\nversion = \"0.2.0\"\n",
    )
    .unwrap();
    assert_eq!(paid("http://127.0.0.1:9", ""), None);
}

/// Cargo downloads with a token of its own, which ends apart from the one that reads the plan.
#[test]
fn doctor_checks_the_token_that_cargo_downloads_with() {
    let (_dir, _, root, _) = app_shaped(Shape::RootPackage);
    cli(&root).args(["install", "offline"]).assert().success();
    let people = TempDir::new().unwrap();
    let saved = people.path().join(".lairport/cloud.json");
    std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
    let paid = |all: (usize, &str), registry: (usize, &str)| {
        let mut server = mockito::Server::new();
        for (token, (status, body)) in [("lrm_all", all), ("lrm_registry", registry)] {
            let bearer = format!("Bearer {token}");
            let me = server.mock("GET", "/v1/me").match_header("authorization", bearer.as_str());
            me.with_status(status).with_body(body).create();
        }
        let signed_in =
            serde_json::json!({ "url": server.url(), "token": "lrm_all", "registry_token": "lrm_registry" });
        std::fs::write(&saved, signed_in.to_string()).unwrap();
        let mut command = cli(&root);
        home(command.args(["doctor", "--json", "--platform", "android"]), people.path());
        let report: serde_json::Value = serde_json::from_slice(&command.output().unwrap().stdout).unwrap();
        check(report["checks"].as_array().unwrap(), "Paid plugins").clone()
    };
    let starter = (200, r#"{"account":{"plan":"starter"}}"#);
    let accepted = (403, r#"{"error":"token_scope","message":"No."}"#);
    let refused = (401, r#"{"error":"unauthenticated"}"#);

    assert_eq!(paid(starter, accepted)["status"], "ok");

    let idle = paid(refused, accepted);
    assert_eq!(idle["status"], "warn");
    let detail = idle["detail"].as_str().unwrap();
    assert!(detail.starts_with("Cargo can download, but your plan for offline couldn't be checked"), "{idle}");
    assert_eq!((&idle["fix"], &idle["manual"]), (&"lairport login".into(), &true.into()));

    let revoked = paid(starter, refused);
    assert_eq!(revoked["status"], "fail");
    assert!(revoked["detail"].as_str().unwrap().starts_with("Cargo can't download offline"), "{revoked}");
    assert_eq!(revoked["fix"], "lairport login");

    assert_eq!(paid(starter, (503, ""))["status"], "warn", "the cloud can't say");
}

#[test]
fn doctor_warns_without_idempotent() {
    for shape in [Shape::RootPackage, Shape::Virtual] {
        let (_dir, _, root, _) = app_shaped(shape);
        let offline = || doctor_signed_in(&root, "http://127.0.0.1:9", "", "Offline requests");
        assert_eq!(offline(), None, "`offline` is off");
        cli(&root).args(["install", "offline"]).assert().success();

        let app = if shape == Shape::Virtual { "server/src/app.rs" } else { "src/app.rs" };
        for (source, status) in [
            ("", "warn"),
            ("// web.append(lairport::idempotent);\n", "warn"),
            ("use lairport::{Native, update};\nfn idempotent() {}\n", "warn"),
            ("fn web() { web.append(lairport::idempotent); }\n", "ok"),
            ("use lairport::{\n    Native,\n    idempotent,\n};\n", "ok"),
        ] {
            std::fs::write(root.join(app), source).unwrap();
            let check = offline().unwrap();
            assert_eq!(check["status"], status, "{source}: {check}");
            if status == "warn" {
                assert!(check["hint"].as_str().unwrap().ends_with(&format!("to {app}")), "{check}");
            }
        }
    }
}

#[test]
fn install_says_where_paid_plugins_come_from() {
    let (_dir, _, root, _) = app_shaped(Shape::RootPackage);
    cli(&root)
        .args(["install", "sqlite", "offline"])
        .env("LAIRPORT_CLOUD_URL", "http://127.0.0.1:9")
        .env("LAIRPORT_CLOUD_TOKEN", "lrm_test")
        .assert()
        .success()
        .stderr(predicate::str::contains(
            "`offline` and `sqlite` are paid plugins. Cargo downloads `lairport-offline`, `lairport-sqlite`",
        ))
        .stderr(predicate::str::contains("https://lairport.app/premium-license/").count(1))
        .stderr(predicate::str::contains("your server builds without a Lairport token").count(1))
        .stderr(predicate::str::contains("the `registry` scope"))
        .stderr(predicate::str::contains(
            "https://docs.lairport.app/native-plugins/#keep-the-servers-build-independent",
        ));
}

#[test]
fn init_checks_the_plan_before_it_writes() {
    let dir = laravel_app();
    let mut server = mockito::Server::new();
    server.mock("GET", "/v1/me").with_body(r#"{"account":{"plan":"free"}}"#).create();
    signed_in(dir.path(), &server, &["init", "--yes", "--no-install", "--with", "offline"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("paid::not_in_plan"))
        .stderr(predicate::str::contains("run `lairport init` again"));
    assert!(!dir.path().join("lairport.toml").exists());
    assert!(!dir.path().join("apps").exists());
}

#[test]
fn install_goes_on_when_the_plan_cannot_be_checked() {
    let mut server = mockito::Server::new();
    server.mock("GET", "/v1/me").with_status(401).with_body(r#"{"error":"unauthenticated"}"#).create();
    let revoked = server.url();
    for (url, token, warning) in [
        ("http://127.0.0.1:9", "lrm_test", "your plan couldn't be checked: couldn't reach http://127.0.0.1:9"),
        (revoked.as_str(), "lrm_test", "your plan couldn't be checked: Lairport Cloud didn't accept your sign-in"),
        (revoked.as_str(), "", "Run `lairport login` before you build"),
    ] {
        let (_dir, _, root, _) = app_shaped(Shape::RootPackage);
        for args in [&["install", "offline", "--dry-run"][..], &["install", "offline"]] {
            cli(&root)
                .args(args)
                .env("LAIRPORT_CLOUD_URL", url)
                .env("LAIRPORT_CLOUD_TOKEN", token)
                .assert()
                .success()
                .stderr(predicate::str::contains(warning).count(1));
        }
        assert!(std::fs::read_to_string(root.join("lairport.toml")).unwrap().contains("offline = true"));
    }
}

/// Each feature in a new app of its own, so none passes only because of another.
#[cfg(unix)]
#[test]
fn every_feature_installs_in_a_new_app_and_leaves_it_in_sync() {
    let home = TempDir::new().unwrap();
    let listed = cli(home.path()).args(["install", "--json"]).output().unwrap();
    let listed: serde_json::Value = serde_json::from_slice(&listed.stdout).unwrap();
    let group = |name: &str| {
        let features = listed["features"].as_array().unwrap();
        features.iter().find(|feature| feature["name"] == name).unwrap()["group"].clone()
    };
    for (name, expected) in [("updater", "Desktop"), ("websocket", "Network"), ("nfc", "Device")] {
        assert_eq!(group(name), expected);
    }
    for feature in listed["features"].as_array().unwrap() {
        let name = feature["name"].as_str().unwrap();
        let app = laravel_app();
        let root = app.path();
        init(root);
        fake_signer(root);
        crate::home(cli(root).args(["install", name]), home.path()).assert().success();
        cli(root).args(["sync", "--check"]).assert().success();
        let toml = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
        match name {
            "nfc" => assert!(toml.contains("nfc = \"Scan NFC tags.\""), "{toml}"),
            "persisted-scope" => assert!(toml.contains("\nfs = true"), "{toml}"),
            _ => {}
        }
    }
}

/// A Tauri CLI whose signer writes a new key pair at each run.
#[cfg(unix)]
fn fake_signer(root: &Path) {
    fake_program(
        &root.join("node_modules/.bin/tauri"),
        "[ \"$1\" = signer ] || { echo 'tauri-cli 2.13.0'; exit; }\n\
         [ -e \"$5\" ] && exit 1\n\
         echo \"private $$\" > \"$5\"\nprintf \"public$$\" > \"$5.pub\"\n",
    );
}

#[cfg(unix)]
#[test]
fn install_updater_never_replaces_a_key() {
    use std::os::unix::fs::PermissionsExt;

    let app = laravel_app();
    let root = app.path();
    init(root);
    fake_signer(root);
    let home = TempDir::new().unwrap();
    let key = home.path().join(".lairport/updater/com.acme.app.key");
    let public = home.path().join(".lairport/updater/com.acme.app.key.pub");
    let toml = root.join("lairport.toml");
    let read = |path: &Path| std::fs::read_to_string(path).unwrap();
    let install = |args: &[&str]| {
        let mut command = cli(root);
        crate::home(command.args(["install", "updater"]).args(args), home.path());
        command.assert()
    };
    let without_key = read(&toml);

    install(&["--dry-run"])
        .success()
        .stderr(predicate::str::contains("create ~/.lairport/updater/com.acme.app.key, the private key"));
    assert!(!key.exists() && read(&toml) == without_key);

    install(&[])
        .success()
        .stderr(predicate::str::contains("Added `updater = true` to [plugins]"))
        .stderr(predicate::str::contains("Back up ~/.lairport/updater/com.acme.app.key"))
        .stderr(predicate::str::contains("lairport build desktop"));
    let (first, first_public) = (read(&key), read(&public));
    assert_eq!(std::fs::metadata(&key).unwrap().permissions().mode() & 0o777, 0o600);
    assert!(read(&toml).contains(&format!("public_key = \"{first_public}\"")), "{}", read(&toml));

    // Again, and in a file that lost its key, or both its key and the plugin.
    let installed = read(&toml);
    install(&[]).success().stderr(predicate::str::contains("already has updater"));
    std::fs::write(&toml, installed.replace(&first_public, "")).unwrap();
    install(&[]).success().stderr(predicate::str::contains("Added the public key"));
    assert_eq!(read(&toml), installed);
    std::fs::write(&toml, &without_key).unwrap();
    install(&[]).success();
    assert!(read(&toml).contains(&first_public));
    assert_eq!((read(&key), read(&public)), (first.clone(), first_public.clone()));

    // Half a pair is never completed with another key.
    std::fs::write(&toml, &without_key).unwrap();
    std::fs::remove_file(&public).unwrap();
    install(&[]).failure().stderr(predicate::str::contains("install::incomplete_updater_key"));
    assert!(read(&key) == first && !public.exists() && read(&toml) == without_key);

    // Another machine has the key that lairport.toml names.
    std::fs::remove_file(&key).unwrap();
    std::fs::write(&toml, format!("{without_key}\n[updater]\npublic_key = \"theirs\"\n")).unwrap();
    install(&[]).success().stderr(predicate::str::contains("isn't on this machine"));
    assert!(!key.exists() && read(&toml).contains("\"theirs\""));
}

#[test]
fn install_updater_reports_an_updater_that_is_no_table() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let toml = root.join("lairport.toml");
    let settings = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, format!("updater = true\n{settings}")).unwrap();
    cli(root)
        .args(["install", "updater"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("lairport_toml::invalid_type"));
}

#[cfg(unix)]
#[test]
fn init_with_the_updater_waits_for_the_tauri_cli() {
    let app = laravel_app();
    cli(app.path())
        .args(["init", "--yes", "--no-install", "--id", "com.acme.app", "--url", "https://acme.com"])
        .args(["--with", "updater"])
        .assert()
        .success()
        .stderr(predicate::str::contains("Run `npm install`, then `lairport install updater`"));
    assert!(!std::fs::read_to_string(app.path().join("lairport.toml")).unwrap().contains("updater = true"));
}

#[cfg(unix)]
#[test]
fn the_updater_needs_its_key() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    fake_signer(root);
    let home = TempDir::new().unwrap();
    let key = home.path().join(".lairport/updater/com.acme.app.key");
    let toml = root.join("lairport.toml");
    crate::home(cli(root).args(["install", "updater"]), home.path()).assert().success();
    let build = |home: &Path, args: &[&str]| {
        let mut command = cli(root);
        crate::home(command.args(["build", "desktop", "--dry-run"]).args(args), home);
        command.env_remove("TAURI_SIGNING_PRIVATE_KEY").env_remove("TAURI_SIGNING_PRIVATE_KEY_PASSWORD");
        command
    };
    let signs_with = format!("TAURI_SIGNING_PRIVATE_KEY={} TAURI_SIGNING_PRIVATE_KEY_PASSWORD=''", key.display());
    build(home.path(), &[]).assert().success().stderr(predicate::str::contains(&signs_with));

    // The variable comes first, and is not shown.
    build(home.path(), &[])
        .env("TAURI_SIGNING_PRIVATE_KEY", "secret")
        .assert()
        .success()
        .stderr(predicate::str::contains("TAURI_SIGNING").not())
        .stderr(predicate::str::contains("secret").not());

    let empty = TempDir::new().unwrap();
    build(empty.path(), &[])
        .assert()
        .failure()
        .stderr(predicate::str::contains("build::no_updater_key"))
        .stderr(predicate::str::contains("the updater needs its private key to sign this build"));
    // Lairport Cloud has no key, so its build turns the update files off.
    build(empty.path(), &["--", "--config", r#"{"bundle":{"createUpdaterArtifacts":false}}"#]).assert().success();
    build(empty.path(), &["--", "--no-sign"]).assert().success();

    // A profile with an app ID of its own uses the app's key.
    let installed = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, format!("{installed}\n[profiles.staging]\napp.id = \"com.acme.app.staging\"\n")).unwrap();
    build(home.path(), &["--profile", "staging"]).assert().success().stderr(predicate::str::contains(&signs_with));

    // The plugin refuses plain http in a release build.
    std::fs::write(&toml, format!("{installed}url = \"http://localhost:9/latest.json\"\n")).unwrap();
    build(home.path(), &[]).assert().failure().stderr(predicate::str::contains("build::insecure_updater_url"));
    build(home.path(), &["--debug"]).assert().success();

    std::fs::write(&toml, installed).unwrap();
    std::fs::write(home.path().join(".lairport/updater/com.acme.app.key.pub"), "another").unwrap();
    build(home.path(), &[]).assert().failure().stderr(predicate::str::contains("build::wrong_updater_key"));
}

#[test]
fn a_registry_mirror_you_set_stays_in_use() {
    let (_dir, _, root, _) = app_shaped(Shape::RootPackage);
    let mirror = "[registries.lairport]\nindex = \"sparse+https://mirror.example.com/index/\"\n";
    std::fs::create_dir(root.join(".cargo")).unwrap();
    std::fs::write(root.join(".cargo/config.toml"), mirror).unwrap();
    cli(&root).args(["install", "offline"]).assert().success();
    assert_eq!(std::fs::read_to_string(root.join(".cargo/config.toml")).unwrap(), mirror);
    // An entry of its own would win over the root's.
    let settings = std::fs::read_to_string(root.join("apps/native/.cargo/config.toml")).unwrap();
    assert_eq!(settings, "[build]\ntarget-dir = \"../../target\"\n");
    cli(&root).args(["sync", "--check"]).assert().success();
}

#[test]
fn a_registry_entry_in_the_workspace_around_the_app_counts_too() {
    let ours = "[registries.lairport]\nindex = \"sparse+https://registry.lairport.app/cargo/index/\"\ncredential-provider = [\"cargo:token-from-stdout\", \"lairport\", \"registry-token\"]\n";
    let mirror = "[registries.lairport]\nindex = \"sparse+https://mirror.example.com/index/\"\n";
    for (entry, yours) in [(mirror, true), (ours, false)] {
        let (_dir, workspace, root, _) = app_shaped(Shape::Enclosing);
        let settings = workspace.join(".cargo/config.toml");
        std::fs::create_dir(workspace.join(".cargo")).unwrap();
        std::fs::write(&settings, entry).unwrap();
        cli(&root).args(["install", "offline"]).assert().success();
        assert_eq!(settings.exists(), yours, "an entry you changed stays, and Lairport's own moves");
        let native = std::fs::read_to_string(root.join("apps/native/.cargo/config.toml")).unwrap();
        assert_eq!(native.contains("[registries.lairport]"), !yours, "{native}");
        cli(&root).args(["sync", "--check"]).assert().success();
    }
}

#[test]
fn an_app_two_workspaces_would_break_keeps_one() {
    let (_dir, _, root, _) = app_shaped(Shape::RootPackage);
    let write = |path: &str, text: &str| std::fs::write(root.join(path), text).unwrap();
    let read = |path: &str| std::fs::read_to_string(root.join(path)).unwrap();
    let (server, native, shared) =
        (read("Cargo.toml"), read("apps/native/Cargo.toml"), read("crates/shared/Cargo.toml"));
    cli(&root)
        .args(["install", "offline", "--dry-run"])
        .assert()
        .success()
        .stderr(predicate::str::contains("  move apps/native to its own Cargo workspace\n"));

    let own = "crates/shared\", \"apps/native/plugins/scan";
    for (path, text, reason) in [
        ("Cargo.toml", format!("{server}\n[patch.crates-io]\n"), "`[patch]` in Cargo.toml works in one workspace only"),
        ("Cargo.toml", format!("{server}\n[replace]\n"), "`[replace]` in Cargo.toml works in one workspace only"),
        ("Cargo.toml", server.replace("crates/shared", own), "also lists apps/native/plugins/scan"),
        (
            "apps/native/Cargo.toml",
            native.replace("version = \"0.1.0\"", "version.workspace = true"),
            "inherits from it",
        ),
        (
            "crates/shared/Cargo.toml",
            format!("{shared}lairport-sqlite = {{ version = \"0.2\", registry = \"lairport\" }}\n"),
            "crates/shared/Cargo.toml uses the Lairport registry itself",
        ),
    ] {
        write(path, &text);
        cli(&root)
            .args(["install", "offline", "--dry-run"])
            .assert()
            .success()
            .stderr(predicate::str::contains("own Cargo workspace").not());
        cli(&root)
            .args(["install", "offline"])
            .assert()
            .success()
            .stderr(predicate::str::contains(reason))
            .stderr(predicate::str::contains("CARGO_REGISTRIES_LAIRPORT_TOKEN"))
            .stderr(predicate::str::contains("#keep-the-servers-build-independent"));
        cli(&root).arg("sync").assert().success().stderr(predicate::str::contains(reason));
        cli(&root).args(["sync", "--check"]).assert().success();
        assert!(!root.join("apps/native/Cargo.lock").exists(), "{reason}");
        assert!(read(".cargo/config.toml").contains("[registries.lairport]"), "{reason}");
        let checks = project_checks(&root);
        let hint = check(&checks, "Server build")["hint"].as_str().unwrap().to_owned();
        assert!(hint.contains("`CARGO_REGISTRIES_LAIRPORT_TOKEN`"), "{hint}");

        // Back to an app without the plugin.
        let config = read("lairport.toml");
        write("lairport.toml", &config.replace("offline = true\n", ""));
        for (path, text) in
            [("Cargo.toml", &server), ("apps/native/Cargo.toml", &native), ("crates/shared/Cargo.toml", &shared)]
        {
            write(path, text);
        }
        cli(&root).arg("sync").assert().success();
    }
}

#[test]
#[cfg(unix)]
fn upgrade_updates_a_plugin_in_the_native_apps_own_workspace() {
    use std::os::unix::fs::PermissionsExt;
    let app = laravel_app();
    let root = app.path();
    init(root);
    cli(root).args(["install", "camera"]).assert().success();
    split(root);
    std::fs::write(root.join("Cargo.lock"), locked("lairport-laravel", "0.9.1")).unwrap();
    std::fs::write(root.join("apps/native/Cargo.lock"), locked("lairport-camera", "0.0.1")).unwrap();
    let bin = TempDir::new().unwrap();
    let path = bin.path().join("cargo");
    // As when a requirement holds the crate back.
    std::fs::write(&path, format!("#!/bin/sh\necho \"$PWD $*\" >> '{}'\n", bin.path().join("log").display())).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    cli(root)
        .args(["upgrade", "--no-install"])
        .env("PATH", format!("{}:{}", bin.path().display(), std::env::var("PATH").unwrap()))
        .assert()
        .success()
        .stderr(predicate::str::contains("Cargo.lock still has lairport-laravel 0.9.1"))
        .stderr(predicate::str::contains("Run `cargo tree --workspace --target all -i lairport-laravel`"))
        .stderr(predicate::str::contains("apps/native/Cargo.lock still has lairport-camera 0.0.1"))
        .stderr(predicate::str::contains(
            "Run `cd apps/native && cargo tree --workspace --target all -i lairport-camera`",
        ))
        .stderr(predicate::str::contains("Upgraded this app").not())
        .stderr(predicate::str::contains(concat!(
            "The rest of this app already uses Lairport ",
            env!("CARGO_PKG_VERSION"),
            "."
        )));
    let home = root.canonicalize().unwrap();
    assert_eq!(
        std::fs::read_to_string(bin.path().join("log")).unwrap(),
        format!("{0} update -p lairport-laravel\n{0}/apps/native update -p lairport-camera\n", home.display())
    );
}

#[test]
fn doctor_accepts_globs_and_names_a_workspace_inside_the_servers() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let workspace = |lines: &str| {
        let members = "members = [\"apps/native\", \"crates/shared\"]";
        std::fs::write(root.join("Cargo.toml"), manifest.replace(members, lines)).unwrap();
        check(&project_checks(root), "Cargo workspace").clone()
    };
    let globs = "members = [\"apps/*\", \"crates/*\"]";
    assert_eq!(workspace(globs)["status"], "ok");

    // Cargo gives an excluded crate a workspace of its own, without a `[workspace]` in it.
    let excluded = workspace(&format!("{globs}\nexclude = [\"apps/native\"]"));
    assert_eq!(excluded["status"], "ok");
    assert_eq!(excluded["detail"], "apps/native has its own, and crates/shared is a member of the server's");

    let native = std::fs::read_to_string(root.join("apps/native/Cargo.toml")).unwrap();
    std::fs::write(root.join("apps/native/Cargo.toml"), format!("{native}\n[workspace]\n")).unwrap();
    assert_eq!(workspace(&format!("{globs}\nexclude = [\"apps/native\"]"))["status"], "ok");
    assert_eq!(workspace("members = [\"crates/shared\"]")["status"], "ok");
    let refused = workspace(globs);
    assert_eq!(refused["status"], "fail");
    assert_eq!(refused["hint"], "add apps/native to `[workspace] exclude` in Cargo.toml");
    // Cargo takes a member that is named over `exclude`.
    let refused = workspace("members = [\"apps/native\", \"crates/shared\"]\nexclude = [\"apps/native\"]");
    assert_eq!(refused["status"], "fail");
    assert_eq!(refused["hint"], "move apps/native from `members` to `exclude` under [workspace] in Cargo.toml");
}

#[test]
fn init_in_a_nested_workspace_member_and_without_package_json() {
    let parent = tempfile::tempdir().unwrap();
    let ws_root = parent.path();
    std::fs::write(ws_root.join("Cargo.toml"), "[workspace]\nmembers = [\"examples/shop\"]\nresolver = \"2\"\n")
        .unwrap();
    let shop = ws_root.join("examples/shop");
    std::fs::create_dir_all(shop.join("src")).unwrap();
    std::fs::write(
        shop.join("Cargo.toml"),
        "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nlaravel-rust = \"0.5\"\n",
    )
    .unwrap();
    std::fs::write(shop.join("src/lib.rs"), "").unwrap();

    cli(&shop)
        .args(["init", "--yes", "--no-install", "--id", "com.example.shop", "--url", "https://shop.example.com"])
        .assert()
        .success();

    let shop_cargo = std::fs::read_to_string(shop.join("Cargo.toml")).unwrap();
    assert!(!shop_cargo.contains("[workspace]"), "must not write nested [workspace]: {shop_cargo}");
    assert!(shop_cargo.contains(&new_dependency()), "{shop_cargo}");

    let parent_cargo = std::fs::read_to_string(ws_root.join("Cargo.toml")).unwrap();
    assert!(parent_cargo.contains("\"examples/shop/apps/native\""), "{parent_cargo}");
    assert!(parent_cargo.contains("\"examples/shop/crates/shared\""), "{parent_cargo}");

    let package: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(shop.join("package.json")).unwrap()).unwrap();
    assert_eq!(package["devDependencies"]["@tauri-apps/cli"], "^2");
    assert_eq!(package["dependencies"]["@lairport/core"], concat!("^", env!("CARGO_PKG_VERSION")));

    let doctor = cli(&shop).args(["doctor", "--json"]).output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&doctor.stdout).unwrap();
    let workspace_check = report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "Cargo workspace")
        .expect("Cargo workspace check");
    assert_eq!(workspace_check["status"], "ok", "{workspace_check}");
}

#[test]
fn commands_find_the_project_from_the_server_crate() {
    for (shared, dependency) in [
        ("\n[workspace.dependencies]\nlaravel-rust = \"0.5\"\n", "laravel-rust = { workspace = true }"),
        ("", "laravel-rust = \"0.5\""),
    ] {
        let repository = tempfile::tempdir().unwrap();
        let root = repository.path().join("acme");
        let server = root.join("crates/server");
        std::fs::create_dir_all(server.join("src")).unwrap();
        std::fs::create_dir_all(root.join("apps/native")).unwrap();
        std::fs::write(root.join("Cargo.toml"), format!("[workspace]\nmembers = [\"crates/*\"]\n{shared}")).unwrap();
        std::fs::write(
            server.join("Cargo.toml"),
            format!("[package]\nname = \"server\"\nversion = \"0.1.0\"\n\n[dependencies]\n{dependency}\n"),
        )
        .unwrap();
        std::fs::write(root.join("apps/native/Cargo.toml"), "[package]\nname = \"native\"\nversion = \"0.1.0\"\n")
            .unwrap();
        let config = "[app]\nname = \"Acme\"\nid = \"com.acme.app\"\n\n[server]\nurl = \"https://acme.com\"\n";
        std::fs::write(root.join("lairport.toml"), config).unwrap();

        for dir in ["", "crates/server", "crates/server/src", "apps/native"] {
            cli(&root.join(dir)).args(["config", "check"]).assert().success();
        }

        // A lairport.toml above the repository belongs to another project.
        std::fs::create_dir(server.join(".git")).unwrap();
        cli(&server)
            .args(["config", "check"])
            .assert()
            .failure()
            .stderr(predicate::str::contains("project::no_lairport_toml"));
    }
}

#[cfg(unix)]
#[test]
fn a_hoisted_tauri_cli_is_found() {
    let app = laravel_app();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path().join("apps/web");
    std::fs::create_dir_all(root.parent().unwrap()).unwrap();
    std::fs::rename(app.path(), &root).unwrap();
    init(&root);
    fake_program(&repository.path().join("node_modules/.bin/tauri"), "echo 'tauri-cli 2.9.0'\n");
    std::fs::write(repository.path().join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\n").unwrap();
    let dry_run = || {
        let output = cli(&root).args(["build", "android", "--debug", "--dry-run"]).output().unwrap();
        String::from_utf8(output.stderr).unwrap()
    };
    let check = |name: &str| {
        let output = cli(&root).args(["doctor", "--json"]).output().unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        report["checks"].as_array().unwrap().iter().find(|check| check["name"] == name).cloned()
    };

    // Outside a Git repository, the folders around the app are not its own.
    assert!(dry_run().contains(" ../../node_modules/.bin/tauri android"), "{}", dry_run());
    assert_eq!(check("Tauri CLI").unwrap()["fix"], "npm install");

    std::fs::create_dir(repository.path().join(".git")).unwrap();
    assert!(dry_run().contains(" ../../../../node_modules/.bin/tauri android"), "{}", dry_run());
    assert_eq!(check("Tauri CLI").unwrap()["status"], "ok");
    assert_eq!(check("node_modules"), None);

    std::fs::remove_dir_all(repository.path().join("node_modules")).unwrap();
    assert_eq!(check("node_modules").unwrap()["fix"], "pnpm install");
    assert_eq!(check("Tauri CLI").unwrap()["fix"], "pnpm install");
}

#[cfg(unix)]
#[test]
fn a_tauri_1_cli_is_refused() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let tauri = root.join("node_modules/.bin/tauri");
    fake_program(&tauri, "echo 'tauri-cli 1.6.0'\n");
    cli(root)
        .args(["build", "android", "--debug"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("tauri::unsupported_version"))
        .stderr(predicate::str::contains("npm install --save-dev @tauri-apps/cli@^2"));

    let check = || {
        let output = cli(root).args(["doctor", "--json"]).output().unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        report["checks"].as_array().unwrap().iter().find(|check| check["name"] == "Tauri CLI").unwrap().clone()
    };
    assert_eq!(check()["status"], "fail");

    // An older minor version than the app's `tauri` crate only gets a warning.
    std::fs::write(root.join("Cargo.lock"), "version = 4\n\n[[package]]\nname = \"tauri\"\nversion = \"2.9.3\"\n")
        .unwrap();
    fake_program(&tauri, "echo 'tauri-cli 2.8.1'\n");
    assert_eq!(check()["status"], "warn");
    assert_eq!(check()["detail"], "tauri-cli 2.8.1, older than the app's tauri 2.9.3");
    assert_eq!(check()["fix"], "npm install --save-dev @tauri-apps/cli@^2");
    fake_program(&tauri, "echo 'tauri-cli 2.9.0'\n");
    assert_eq!(check()["status"], "ok");
}

#[test]
fn every_dry_run_lists_its_steps_as_json() {
    let new = laravel_app();
    let app = laravel_app();
    let root = app.path();
    init(root);
    kept_build(root, 7, b"bundle", |_| {});
    let key = root.join("google-play.json");
    std::fs::write(
        &key,
        r#"{ "client_email": "a@b.iam.gserviceaccount.com", "private_key": "key", "token_uri": "https://example.com" }"#,
    )
    .unwrap();
    let report = |dir: &Path, args: &[&str]| -> serde_json::Value {
        let mut command = cli(dir);
        // Elsewhere it would be the key `credentials android setup` finds instead of making one.
        if args[0] == "submit" {
            command.env("GOOGLE_APPLICATION_CREDENTIALS", &key);
        }
        let output = command.args(args).args(["--dry-run", "--json"]).output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(output.status.success(), "{args:?}: {stderr}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        for step in report["steps"].as_array().unwrap_or_else(|| panic!("{args:?} has no steps: {report}")) {
            assert!(stderr.contains(&format!("  {}\n", step.as_str().unwrap())), "{args:?} prints {step}: {stderr}");
        }
        assert_eq!(report["dry_run"], true, "{args:?}");
        report
    };

    // An app that is up to date has nothing to upgrade, and says so with an empty list.
    assert_eq!(report(root, &["upgrade", "--no-install"])["steps"], serde_json::json!([]));
    age(root, &library("0.9"), "^0.9.1");
    for (dir, args, step) in [
        (new.path(), &["init", "--yes", "--no-install", "--url", "https://acme.com"][..], "create lairport.toml"),
        (root, &["install", "tabs"], "run lairport sync"),
        (root, &["upgrade", "--no-install"], "update Cargo.toml"),
        (root, &["dev", "--host", "192.168.1.20"], "npm run dev:vite"),
        (root, &["dev", "--host", "192.168.1.20"], "lairport sync"),
        (root, &["dev", "--tunnel", "expose", "--port", "9000"], "open a tunnel to port 9000 with expose"),
        (root, &["dev", "android", "--tunnel", "cloudflared"], "open a tunnel to port 8080 with cloudflared"),
        (root, &["build", "android"], "lairport sync"),
        (root, &["submit", "android"], "to the internal track of com.acme.app on Google Play"),
        // Windows names keytool.exe by its full path.
        (root, &["credentials", "android", "create"], " -genkeypair "),
        (root, &["credentials", "android", "setup", "--project", "acme"], "gcloud services enable"),
    ] {
        let report = report(dir, args);
        let steps = report["steps"].as_array().unwrap();
        assert!(steps.iter().any(|each| each.as_str().unwrap().contains(step)), "{args:?}: {steps:?}");
        if args.contains(&"--host") {
            assert_eq!(report["app_url"], "http://192.168.1.20:8080");
        }
    }
    let without = report(root, &["dev", "--host", "192.168.1.20"]);
    assert!(!without["steps"].to_string().contains("tunnel"), "{without}");
}

#[test]
fn a_closed_pipe_is_not_a_crash() {
    let empty = tempfile::tempdir().unwrap();
    for (args, code) in [
        (&["config", "schema"][..], 0),
        (&["docs"], 0),
        // With --json, a command keeps its own exit code.
        (&["config", "schema", "--json"], 0),
        (&["config", "check", "--json"], 1),
        (&["config", "chek", "--json"], 2),
    ] {
        // The reader is gone before lairport starts, as `head` is once it has its lines.
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let output = std::process::Command::new(assert_cmd::cargo::cargo_bin("lairport"))
            .args(args)
            .current_dir(empty.path())
            .stdout(writer)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!stderr.contains("panicked"), "{args:?}: {stderr}");
        assert_eq!(output.status.code(), Some(code), "{args:?}: {stderr}");
    }
}

#[test]
fn a_closed_stderr_does_not_panic() {
    let empty = tempfile::tempdir().unwrap();
    let app = laravel_app();
    init(app.path());
    for (dir, args, code) in [
        (empty.path(), &["config", "check"][..], 1),
        (app.path(), &["config", "check"], 0),
        (app.path(), &["sync", "--check"], 0),
        (app.path(), &["install"], 0),
    ] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let status = std::process::Command::new(assert_cmd::cargo::cargo_bin("lairport"))
            .args(args)
            .current_dir(dir)
            .stdout(std::process::Stdio::null())
            .stderr(writer)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(code), "{args:?}");
    }
}

#[cfg(unix)]
#[test]
fn dev_stops_when_its_reader_has_read_enough() {
    use std::io::{BufRead as _, BufReader};

    let app = laravel_app();
    let root = app.path();
    init(root);
    let pid = root.join("tauri.pid");
    fake_program(
        &root.join("node_modules/.bin/tauri"),
        &format!(
            "case \"$*\" in *dev*) echo $$ > '{}'; while :; do echo working; sleep 0.1; done ;; esac\n\
             echo 'tauri-cli 2.9.0'\n",
            pid.display()
        ),
    );
    let mut dev = cli(root);
    dev.args(["dev", "desktop", "--no-server"]).env_remove("BROADCAST_CONNECTION");
    let (reader, writer) = std::io::pipe().unwrap();
    let mut child = in_background(&dev).stderr(writer).spawn().unwrap();
    let line = BufReader::new(reader)
        .lines()
        .map(Result::unwrap)
        .find(|line| line.ends_with("working") || line.contains("native::desktop_prerequisites"));
    // Linux needs WebKitGTK for the desktop app, which not every machine that runs the tests has.
    if line.as_ref().is_some_and(|line| line.contains("native::desktop_prerequisites")) {
        child.wait().unwrap();
        return;
    }
    let read = line.is_some();
    let tauri = process_id(&pid);
    // `find` dropped the reader, as `head` does after its last line.
    let mut status = None;
    let ended = within(20, || {
        status = child.try_wait().unwrap();
        status.is_some()
    });
    if !ended {
        interrupt(&mut child, libc::SIGINT);
    }
    assert!(read && ended, "dev goes on with nobody reading its output");
    assert_eq!(status.unwrap().code(), Some(0));
    assert!(!runs(-tauri), "dev left Tauri running");
}

#[test]
fn docs_outside_a_project_prints_the_online_url() {
    let empty = tempfile::tempdir().unwrap();
    cli(empty.path()).arg("docs").assert().success().stdout(predicate::str::contains("https://docs.lairport.app"));
}

/// A lock file where the server and the native app share one workspace, with the versions of `serde`,
/// which only the native app uses here, and `axum`, which only the server does.
fn shared_lock(serde: &str, axum: &str) -> String {
    let registry = "source = \"registry+https://github.com/rust-lang/crates.io-index\"\n";
    format!(
        "version = 4\n\n\
         [[package]]\nname = \"acme-app\"\nversion = \"0.1.0\"\ndependencies = [\n \"axum\",\n]\n\n\
         [[package]]\nname = \"axum\"\nversion = \"{axum}\"\n{registry}\n\
         [[package]]\nname = \"native\"\nversion = \"0.1.0\"\ndependencies = [\n \"shared\",\n]\n\n\
         [[package]]\nname = \"serde\"\nversion = \"{serde}\"\n{registry}\n\
         [[package]]\nname = \"shared\"\nversion = \"0.1.0\"\ndependencies = [\n \"serde\",\n]\n"
    )
}

/// `lairport submit android --tag` for the store build 7 of the app's commit, which is returned too,
/// and a Play that takes `uploads` bundles.
fn tagged_submission(root: &Path, server: &mut mockito::ServerGuard, uploads: usize) -> (Command, String) {
    let mut command = play_submission(root, server, b"bundle");
    git(root, &["init", "--quiet"]);
    git(root, &["commit", "--quiet", "--allow-empty", "--message", "Release"]);
    let commit = revision(root, "HEAD");
    kept_build(root, 7, b"bundle", |record| record["commit"] = commit.clone().into());
    let api = "/androidpublisher/v3/applications/com.acme.app/edits";
    play_upload(server, "e");
    server.mock("PUT", "/session").with_body(r#"{"versionCode":7}"#).expect(uploads).create();
    server.mock("PUT", format!("{api}/e/tracks/internal").as_str()).with_body("{}").create();
    server.mock("POST", format!("{api}/e:commit").as_str()).with_body("{}").expect(uploads).create();
    command.arg("--tag");
    (command, commit)
}

/// The full ID of what `name` names in the app's Git repository. A tag with its own message has another
/// ID than its commit.
fn revision(root: &Path, name: &str) -> String {
    let run = std::process::Command::new("git").args(["rev-parse", name]).current_dir(root).output().unwrap();
    assert!(run.status.success(), "{run:?}");
    String::from_utf8(run.stdout).unwrap().trim().to_owned()
}

fn tags(root: &Path) -> String {
    let run = std::process::Command::new("git").args(["tag", "--list"]).current_dir(root).output().unwrap();
    String::from_utf8(run.stdout).unwrap()
}

#[test]
fn submit_tag_names_the_recorded_commit() {
    let app = laravel_app();
    let root = app.path();
    let mut server = mockito::Server::new();
    let (mut submit, built) = tagged_submission(root, &mut server, 1);
    // The checkout moved on after the build.
    git(root, &["commit", "--quiet", "--allow-empty", "--message", "Later"]);

    submit_dry_run(root, &["--tag"])
        .assert()
        .success()
        .stderr(predicate::str::contains(format!("tag commit {built} as app-v1.0.0+7")));
    assert_eq!(tags(root), "");

    submit
        .assert()
        .success()
        .stderr(predicate::str::contains(format!("Tagged commit {} as app-v1.0.0+7.", &built[..7])))
        .stderr(predicate::str::contains("git push origin app-v1.0.0+7"));
    assert_eq!(revision(root, "app-v1.0.0+7"), built);
}

#[test]
fn a_second_store_shares_the_tag() {
    let app = laravel_app();
    let root = app.path();
    let mut server = mockito::Server::new();
    let (mut submit, built) = tagged_submission(root, &mut server, 1);
    git(root, &["tag", "app-v1.0.0+7"]);

    submit
        .assert()
        .success()
        .stderr(predicate::str::contains("Uploaded Acme version code 7"))
        .stderr(predicate::str::contains(format!("The tag app-v1.0.0+7 already names commit {}.", &built[..7])));
    assert_eq!(revision(root, "app-v1.0.0+7"), built);

    // The iOS build of the same version and commit.
    let ipa = signed_ipa(serde_json::json!({ "Entitlements": {} }));
    kept_build(root, 8, &ipa, |record| {
        record["file"] = "Acme.ipa".into();
        record["platform"] = "ios".into();
        record["build"] = 7.into();
        record["commit"] = built.clone().into();
    });
    cli(root)
        .args(["submit", "ios", "--dry-run", "--tag"])
        .env("APPLE_API_KEY", "KEY1234567")
        .env("APPLE_API_ISSUER", "issuer-uuid")
        .assert()
        .success()
        .stderr(predicate::str::contains(format!("keep the tag app-v1.0.0+7 on commit {built}")));
}

#[test]
fn submit_tag_stops_before_a_double_upload() {
    let app = laravel_app();
    let root = app.path();
    let mut server = mockito::Server::new();
    let (mut submit, built) = tagged_submission(root, &mut server, 0);
    let mut stops = |problem: &str, fix: &str| {
        submit
            .assert()
            .code(1)
            .stderr(predicate::str::contains("submit::cannot_tag"))
            .stderr(predicate::str::contains(problem))
            .stderr(predicate::str::contains(fix))
            .stderr(predicate::str::contains("Uploading").not());
    };

    let workflow = root.join(".github/workflows/release.yml");
    std::fs::create_dir_all(workflow.parent().unwrap()).unwrap();
    std::fs::write(&workflow, "on:\n  push:\n    tags: ['app-v*']\njobs: {}\n").unwrap();
    stops("`.github/workflows/release.yml` starts on `app-v*` tags", "submit without `--tag`");
    assert_eq!(tags(root), "");
    std::fs::write(&workflow, "on:\n  push:\n    branches: [main]\njobs: {}\n").unwrap();

    git(root, &["commit", "--quiet", "--allow-empty", "--message", "Later"]);
    git(root, &["tag", "app-v1.0.0+7"]);
    stops("the tag app-v1.0.0+7 already names another commit", "git tag --delete app-v1.0.0+7");
    git(root, &["tag", "--delete", "app-v1.0.0+7"]);

    kept_build(root, 7, b"bundle", |record| record["commit"] = "0a1b2c3d4e5f".into());
    stops("this build is from commit 0a1b2c3, which this checkout doesn't have", "git fetch");
    kept_build(root, 7, b"bundle", |record| {
        record["commit"] = built.clone().into();
        record["dirty"] = true.into();
    });
    stops("this build had uncommitted changes, so commit", "commit your changes and build again");
    kept_build(root, 7, b"bundle", |_| {});
    stops("this build has no recorded commit to tag", "git tag app-v<version>+<build> <commit>");

    cli(root)
        .args(["submit", "android", "--build", "7", "--tag"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("cannot be used with"));
    assert_ne!(revision(root, "HEAD"), built);
}

/// An app released as `app-v1.2.0+42`, with three tabs and a lock file.
fn released_app() -> TempDir {
    let app = laravel_app();
    let root = app.path();
    init(root);
    let mut settings = std::fs::read_to_string(root.join("lairport.toml")).unwrap();
    for (title, path) in [("Home", "/"), ("Receipts", "/receipts"), ("Settings", "/settings")] {
        settings += &format!("\n[[tabs]]\ntitle = \"{title}\"\npath = \"{path}\"\nicon = \"home\"\n");
    }
    std::fs::write(root.join("lairport.toml"), settings).unwrap();
    cli(root).arg("sync").assert().success();
    std::fs::write(root.join("Cargo.lock"), shared_lock("1.0.1", "0.8.0")).unwrap();
    std::fs::write(root.join(".gitignore"), "/target\n").unwrap();
    git(root, &["init", "--quiet"]);
    release(root, "app-v1.2.0+42");
    app
}

/// Commits everything and tags it.
fn release(root: &Path, tag: &str) {
    git(root, &["add", "."]);
    git(root, &["commit", "--quiet", "--message", tag]);
    git(root, &["tag", tag]);
}

/// What `lairport diff --json` prints.
fn diff_json(root: &Path, args: &[&str]) -> serde_json::Value {
    let run = cli(root).args(["diff", "--json"]).args(args).assert().success();
    serde_json::from_slice(&run.get_output().stdout).unwrap()
}

/// Changes a file of the app, which must have `old` once.
fn replace_in(root: &Path, file: &str, old: &str, new: &str) {
    let text = std::fs::read_to_string(root.join(file)).unwrap();
    assert_eq!(text.matches(old).count(), 1, "{old} in {file}: {text}");
    std::fs::write(root.join(file), text.replacen(old, new, 1)).unwrap();
}

fn append_to(root: &Path, file: &str, added: &str) {
    let text = std::fs::read_to_string(root.join(file)).unwrap_or_default();
    std::fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
    std::fs::write(root.join(file), text + added).unwrap();
}

#[test]
fn diff_calls_what_a_deploy_changes_web_only() {
    let app = released_app();
    let root = app.path();

    append_to(root, "resources/js/pages/home.tsx", "export default () => null;\n");
    append_to(root, "src/lib.rs", "// A route.\n");
    append_to(root, "lairport.toml", "\n[[rules]]\npatterns = [\"/edit$\"]\npresentation = \"modal\"\n");
    replace_in(root, "lairport.toml", "version = \"1.0.0\"", "version = \"1.3.0\"\nminimum_version = \"1.0.0\"");
    cli(root).arg("sync").assert().success();
    std::fs::write(root.join("Cargo.lock"), shared_lock("1.0.1", "0.9.0")).unwrap();

    cli(root)
        .arg("diff")
        .env("GITHUB_ACTIONS", "true")
        .assert()
        .success()
        .stderr(predicate::str::contains("Comparing your app with app-v1.2.0+42..."))
        .stderr(predicate::str::contains("Web only. Installed apps get these changes when you deploy."))
        .stderr(predicate::str::contains("::warning::").not())
        .stderr(predicate::str::contains("WARN").not());
    let json = diff_json(root, &[]);
    assert_eq!(json["against"], "app-v1.2.0+42");
    assert_eq!(json["needs_release"], false);
    assert_eq!(json["changes"], serde_json::json!([]));
}

#[test]
fn diff_lists_each_change_that_needs_a_store_release() {
    let app = released_app();
    let root = app.path();
    let changes = |args: &[&str]| {
        let json = diff_json(root, args);
        assert_eq!(json["needs_release"], true, "{json}");
        json["changes"].clone()
    };

    replace_in(root, "lairport.toml", "[plugins]\n", "[plugins]\nshare = true\n");
    cli(root).arg("sync").assert().success();
    assert_eq!(
        changes(&[]),
        serde_json::json!(["plugins.share changed.", "apps/native/Cargo.toml changed."]),
        "none of the other files that sync writes"
    );
    release(root, "app-v1.3.0+43");

    append_to(root, "crates/shared/src/lib.rs", "// Money.\n");
    append_to(root, "crates/shared/src/new.rs", "");
    append_to(root, "resources/native/offline.html", "<p>Offline</p>\n");
    append_to(root, "apps/native/gen/android/build.gradle.kts", "");
    assert_eq!(
        changes(&[]),
        serde_json::json!([
            "crates/shared/src/lib.rs changed.",
            "crates/shared/src/new.rs changed.",
            "resources/native/offline.html changed."
        ])
    );
    release(root, "app-v1.4.0+44");

    replace_in(root, "lairport.toml", "[server]\n", "[server]\nallowed_hosts = [\"auth.acme.com\"]\n");
    replace_in(root, "lairport.toml", "path = \"/receipts\"", "path = \"/expenses\"");
    let hosts = "server.allowed_hosts changed. Installed apps keep the old hosts until people update.";
    let tab =
        "The tab path /receipts is gone. Keep that route rendering the page, because installed apps still open it.";
    assert_eq!(changes(&[]), serde_json::json!([hosts, "tabs changed.", tab]));
    cli(root)
        .arg("diff")
        .env("GITHUB_ACTIONS", "true")
        .assert()
        .success()
        .stderr(predicate::str::contains("These changes need a store release:\n"))
        .stderr(predicate::str::contains(format!(
            "\n::warning::These changes need a store release: {hosts} tabs changed. {tab}\n"
        )));
    release(root, "app-v1.10.0+45");

    std::fs::write(root.join("Cargo.lock"), shared_lock("1.0.2", "0.9.0")).unwrap();
    assert_eq!(changes(&[]), serde_json::json!(["serde went from 1.0.1 to 1.0.2."]));
    // An older release by name, and the newest by version: 1.10.0 is after 1.4.0.
    assert_eq!(changes(&["app-v1.4.0+44"]).as_array().unwrap().len(), 4);
    assert_eq!(diff_json(root, &[])["against"], "app-v1.10.0+45");
}

#[test]
fn diff_does_not_count_the_native_apps_own_workspace() {
    let app = released_app();
    let root = app.path();

    // What `sync` does once a paid plugin is on, and then Cargo, which drops the server's packages.
    replace_in(root, "Cargo.toml", "members = [\"apps/native\", ", "exclude = [\"apps/native\"]\nmembers = [");
    append_to(root, "apps/native/Cargo.toml", "\n[profile.release]\nlto = true\n\n[workspace]\n");
    append_to(root, "apps/native/.cargo/config.toml", "[build]\ntarget-dir = \"../../target\"\n");
    std::fs::write(root.join("apps/native/Cargo.lock"), shared_lock("1.0.1", "0.8.0")).unwrap();
    std::fs::write(root.join("Cargo.lock"), "version = 4\n").unwrap();
    assert_eq!(diff_json(root, &[])["changes"], serde_json::json!([]));

    std::fs::write(root.join("apps/native/Cargo.lock"), shared_lock("1.0.2", "0.8.0")).unwrap();
    append_to(root, "apps/native/.cargo/config.toml", "rustflags = [\"--cfg\", \"beta\"]\n");
    assert_eq!(
        diff_json(root, &[])["changes"],
        serde_json::json!(["apps/native/.cargo/config.toml changed.", "serde went from 1.0.1 to 1.0.2."])
    );
}

#[test]
fn diff_counts_a_translation_only_in_the_apps_own_text() {
    let app = released_app();
    let root = app.path();
    append_to(root, "lang/es.json", "{ \"Welcome back\": \"Hola\", \"Settings\": \"Ajustes\" }\n");
    cli(root).arg("sync").assert().success();
    release(root, "app-v1.3.0+43");

    replace_in(root, "lang/es.json", "Hola", "Hola de nuevo");
    assert_eq!(diff_json(root, &[])["changes"], serde_json::json!([]), "only a page says it");
    replace_in(root, "lang/es.json", "Ajustes", "Preferencias");
    assert_eq!(diff_json(root, &[])["changes"], serde_json::json!(["lang/es.json changed."]), "a tab's title");
}

#[test]
fn diff_follows_the_native_apps_own_crates_in_a_larger_repository() {
    let repository = tempfile::tempdir().unwrap();
    let top = repository.path();
    let app = laravel_app();
    let root = top.join("apps/shop");
    init(app.path());
    std::fs::create_dir_all(top.join("apps")).unwrap();
    std::fs::rename(app.path(), &root).unwrap();
    let crate_toml = "[package]\nname = \"money\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    append_to(top, "crates/money/Cargo.toml", crate_toml);
    append_to(top, "crates/money/src/lib.rs", "");
    append_to(top, "crates/other/src/lib.rs", "");
    replace_in(
        &root,
        "crates/shared/Cargo.toml",
        "[dependencies]\n",
        "[dependencies]\nmoney = { path = \"../../../../crates/money\" }\n",
    );
    let native = "\n[dependencies]\n";
    replace_in(
        &root,
        "apps/native/Cargo.toml",
        native,
        &format!("{native}shared = {{ path = \"../../crates/shared\" }}\n"),
    );
    git(top, &["init", "--quiet"]);
    release(top, "v1");

    append_to(top, "crates/money/src/lib.rs", "// Cents.\n");
    append_to(top, "crates/other/src/lib.rs", "// Not in the app.\n");
    append_to(&root, "crates/shared/src/lib.rs", "// Receipts.\n");
    assert_eq!(
        diff_json(&root, &["v1"])["changes"],
        serde_json::json!(["crates/shared/src/lib.rs changed.", "crates/money/src/lib.rs changed."])
    );
}

#[test]
fn diff_follows_a_patch_to_a_local_copy() {
    let app = released_app();
    let root = app.path();
    let changes = || diff_json(root, &[])["changes"].clone();
    // The lock file as Cargo writes it: a package from a folder has no source.
    let source = "version = \"1.0.1\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n";
    let lock = shared_lock("1.0.1", "0.8.0");
    assert_eq!(lock.matches(source).count(), 1);
    let patched = lock.replace(source, "version = \"1.0.1\"\n");

    append_to(
        root,
        "Cargo.toml",
        "\n[patch.crates-io]\nserde = { path = \"vendor/serde\" }\naxum = { path = \"vendor/axum\" }\n",
    );
    for name in ["serde", "axum"] {
        append_to(
            root,
            &format!("vendor/{name}/Cargo.toml"),
            &format!("[package]\nname = \"{name}\"\nversion = \"1.0.1\"\n"),
        );
        append_to(root, &format!("vendor/{name}/src/lib.rs"), "");
    }
    std::fs::write(root.join("Cargo.lock"), &patched).unwrap();
    assert_eq!(
        changes(),
        serde_json::json!([
            "vendor/serde/Cargo.toml changed.",
            "vendor/serde/src/lib.rs changed.",
            "serde went from 1.0.1 to a local copy."
        ]),
        "not axum, which only the server has"
    );
    append_to(root, "vendor/other/Cargo.toml", "[package]\nname = \"serde\"\nversion = \"1.0.1\"\n");
    release(root, "app-v1.3.0+43");
    assert_eq!(changes(), serde_json::json!([]));

    append_to(root, "vendor/serde/src/lib.rs", "// Fixed.\n");
    append_to(root, "vendor/axum/src/lib.rs", "// Fixed.\n");
    assert_eq!(changes(), serde_json::json!(["vendor/serde/src/lib.rs changed."]));
    release(root, "app-v1.4.0+44");

    replace_in(root, "Cargo.toml", "vendor/serde", "vendor/other");
    assert_eq!(changes(), serde_json::json!(["The patch of serde in Cargo.toml changed."]));
    replace_in(root, "Cargo.toml", "serde = { path = \"vendor/other\" }\n", "");
    std::fs::write(root.join("Cargo.lock"), &lock).unwrap();
    assert_eq!(changes(), serde_json::json!(["serde went from a local copy to 1.0.1."]));
    release(root, "app-v1.5.0+45");

    // `[replace]` keeps the package, and names the copy.
    append_to(root, "Cargo.toml", "\n[replace]\n\"serde:1.0.1\" = { path = \"vendor/serde\" }\n");
    let copy = "[[package]]\nname = \"serde\"\nversion = \"1.0.1\"\n";
    let replaced = lock.replace(source, &format!("{source}replace = \"serde 1.0.1\"\n\n{copy}"));
    std::fs::write(root.join("Cargo.lock"), replaced).unwrap();
    assert_eq!(changes(), serde_json::json!(["serde went from 1.0.1 to a local copy."]));
}

#[test]
fn diff_compares_what_the_native_app_inherits() {
    let app = released_app();
    let root = app.path();
    let changes = || diff_json(root, &[])["changes"].clone();
    let dependencies = "\n[dependencies]\n";
    replace_in(root, "apps/native/Cargo.toml", dependencies, &format!("{dependencies}serde.workspace = true\n"));
    append_to(
        root,
        "Cargo.toml",
        "\n[workspace.dependencies]\nserde = { version = \"1\", features = [\"derive\"] }\naxum = \"0.8\"\n",
    );
    release(root, "app-v1.3.0+43");

    replace_in(root, "Cargo.toml", "axum = \"0.8\"", "axum = { version = \"0.8\", features = [\"ws\"] }");
    assert_eq!(changes(), serde_json::json!([]), "only the server can use it");
    replace_in(root, "Cargo.toml", "[\"derive\"]", "[\"derive\", \"rc\"]");
    assert_eq!(changes(), serde_json::json!(["workspace.dependencies.serde in Cargo.toml changed."]));

    // The same in a workspace of the native app's own.
    replace_in(root, "Cargo.toml", "members = [\"apps/native\", ", "exclude = [\"apps/native\"]\nmembers = [");
    append_to(root, "apps/native/Cargo.toml", "\n[workspace.dependencies]\nserde = { version = \"1\" }\n");
    release(root, "app-v1.4.0+44");
    replace_in(
        root,
        "apps/native/Cargo.toml",
        "serde = { version = \"1\" }",
        "serde = { version = \"1\", features = [\"rc\"] }",
    );
    assert_eq!(changes(), serde_json::json!(["workspace.dependencies.serde in apps/native/Cargo.toml changed."]));
}

#[test]
fn diff_reads_a_file_that_todays_checks_refuse() {
    let app = released_app();
    let root = app.path();
    let settings = std::fs::read_to_string(root.join("lairport.toml")).unwrap();

    // An unknown key is stepped over.
    append_to(root, "lairport.toml", "\n[old_table]\nkey = 1\n");
    release(root, "app-v1.3.0+43");
    std::fs::write(root.join("lairport.toml"), &settings).unwrap();
    assert_eq!(diff_json(root, &[])["changes"], serde_json::json!([]));

    // A value that the server needs isn't, so the files are compared as they are.
    replace_in(root, "lairport.toml", "id = \"com.acme.app\"", "id = \"com.acme-app\"");
    release(root, "app-v1.4.0+44");
    std::fs::write(root.join("lairport.toml"), &settings).unwrap();
    assert_eq!(diff_json(root, &[])["changes"], serde_json::json!(["app.id changed."]));
}

#[test]
fn diff_compares_the_production_profile() {
    let app = released_app();
    let root = app.path();
    append_to(root, "lairport.toml", "\n[profiles.staging.app]\nname = \"Acme Staging\"\n");
    assert_eq!(diff_json(root, &[])["changes"], serde_json::json!([]));
    append_to(root, "lairport.toml", "\n[profiles.production.app]\nname = \"Acme Pro\"\n");
    assert_eq!(diff_json(root, &[])["changes"], serde_json::json!(["app.name changed."]));
}

#[test]
fn diff_names_a_commit_or_tag_it_cannot_find() {
    let app = laravel_app();
    let root = app.path();
    init(root);
    cli(root).arg("diff").assert().failure().stderr(predicate::str::contains("diff::git_failed"));
    git(root, &["init", "--quiet"]);
    release(root, "v1");
    cli(root)
        .arg("diff")
        .assert()
        .failure()
        .stderr(predicate::str::contains("diff::no_release_tag"))
        .stderr(predicate::str::contains("lairport diff origin/main"));
    cli(root)
        .args(["diff", "v9"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("diff::unknown_commit"))
        .stderr(predicate::str::contains("git has no commit or tag named `v9`"))
        .stderr(predicate::str::contains("git fetch --tags"));
    // Without a lock file it says what it can't compare.
    cli(root).args(["diff", "v1"]).assert().success().stderr(predicate::str::contains("Cargo.lock in v1"));

    std::fs::remove_file(root.join("lairport.toml")).unwrap();
    git(root, &["commit", "--quiet", "--all", "--message", "Web"]);
    git(root, &["checkout", "--quiet", "v1", "--", "lairport.toml"]);
    let json = diff_json(root, &["HEAD"]);
    assert_eq!(json["changes"], serde_json::json!(["HEAD has no lairport.toml, so the whole app is new."]));
}

/// The `lairport-laravel` version `init` asks for: "0.6", or the pre-release itself.
fn package_version() -> String {
    let version = env!("CARGO_PKG_VERSION");
    if version.contains('-') { version.to_owned() } else { version.rsplit_once('.').unwrap().0.to_owned() }
}

/// The `lairport` dependency `init` and `upgrade` write.
fn new_dependency() -> String {
    format!("lairport = {{ package = \"lairport-laravel\", version = \"{}\" }}", package_version())
}

//! `laravel-mobile init`: adds `mobile.toml`, `apps/mobile`, and `crates/shared` to a Laravel
//! Rust app and joins them into its Cargo workspace.

use std::path::Path;

use laravel_mobile_config::{FILE_NAME, MobileConfig};
use miette::{IntoDiagnostic, Result, miette};
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, value};

use crate::InitArgs;
use crate::commands::sync;
use crate::project::{MOBILE_DIR, Project, SHARED_DIR};
use crate::tauri::{self, PackageManager};
use crate::ui;

const MOBILE_TOML: &str = include_str!("../../templates/mobile.toml");
const ICON: &[u8] = include_bytes!("../../templates/icon.png");
const ICON_PATH: &str = "resources/mobile/icon.png";

/// The starter files, relative to the project root.
const TEMPLATES: &[(&str, &[u8])] = &[
    ("apps/mobile/Cargo.toml", include_bytes!("../../templates/mobile/Cargo.toml.stub")),
    ("apps/mobile/build.rs", include_bytes!("../../templates/mobile/build.rs")),
    ("apps/mobile/src/main.rs", include_bytes!("../../templates/mobile/src/main.rs")),
    ("apps/mobile/src/lib.rs", include_bytes!("../../templates/mobile/src/lib.rs")),
    ("apps/mobile/.gitignore", include_bytes!("../../templates/mobile/gitignore.txt")),
    ("crates/shared/Cargo.toml", include_bytes!("../../templates/shared/Cargo.toml.stub")),
    ("crates/shared/src/lib.rs", include_bytes!("../../templates/shared/src/lib.rs")),
    (SKILL_PATH, include_bytes!("../../templates/skill.md")),
];

/// The agent skill that teaches coding agents this app's mobile conventions, next to the
/// skills a Laravel Rust app ships with.
const SKILL_PATH: &str = ".agents/skills/building-mobile-apps/SKILL.md";
const SKILL_LINE: &str = "- `building-mobile-apps` — The iOS and Android apps: `mobile.toml`, native plugins and permissions, `apps/mobile`, `crates/shared`, and `laravel-mobile` commands.";

#[derive(Debug, Clone)]
struct Answers {
    name: String,
    id: String,
    url: String,
}

impl Answers {
    fn render(&self) -> String {
        let quote = |text: &str| toml_edit::Value::from(text).to_string();
        MOBILE_TOML
            .replace("{{name}}", &quote(&self.name))
            .replace("{{id}}", &quote(&self.id))
            .replace("{{url}}", &quote(&self.url))
    }

    /// The problem with the answer at `path`, such as `app.id`, as one line.
    fn problem(&self, path: &str) -> Option<String> {
        let error = MobileConfig::parse(&self.render(), FILE_NAME).err()?;
        let issue = error.issues().iter().find(|issue| issue.path() == path)?;
        Some(match issue.help_text() {
            Some(help) => format!("{}: {help}", issue.message()),
            None => issue.message().to_owned(),
        })
    }
}

pub fn run(cwd: &Path, args: InitArgs) -> Result<u8> {
    let project = Project::find(cwd)?;

    let existing: Vec<&str> =
        [FILE_NAME, MOBILE_DIR, SHARED_DIR].into_iter().filter(|path| project.path(path).exists()).collect();
    if !existing.is_empty() && !args.force {
        return Err(miette!(
            code = "init::already_initialized",
            help = "run `laravel-mobile sync` to regenerate the native files, or pass --force to overwrite the starter files",
            "this project already has {}",
            existing.join(", ")
        ));
    }

    let answers = ask(&project, &args)?;
    let cargo_path = project.path("Cargo.toml");
    let cargo = std::fs::read_to_string(&cargo_path).into_diagnostic()?;
    let new_cargo = add_to_workspace(&cargo)?;

    let mut writes: Vec<(String, Vec<u8>)> = vec![(FILE_NAME.into(), answers.render().into_bytes())];
    writes.extend(TEMPLATES.iter().map(|(path, contents)| ((*path).to_owned(), contents.to_vec())));
    if !project.path(ICON_PATH).exists() {
        writes.push((ICON_PATH.into(), ICON.to_vec()));
    }
    // The device API adapter and the Tauri CLI arrive with the project's own `npm install`,
    // like the rest of its tooling.
    let package = std::fs::read_to_string(project.path("package.json")).ok();
    let new_package = match &package {
        Some(text) => tauri::add_to_package_json(text)?,
        None => None,
    };
    let manager = PackageManager::detect(&project.root);
    let added = new_package.as_ref().map(|(_, added)| added.join(" and ")).unwrap_or_default();

    if args.dry_run {
        ui::heading("laravel-mobile init would:");
        for (path, _) in &writes {
            eprintln!("  create {path}");
        }
        if new_cargo != cargo {
            eprintln!(
                "  update Cargo.toml: add {MOBILE_DIR} and {SHARED_DIR} to [workspace] and declare `shared` in [workspace.dependencies]"
            );
        }
        if new_package.is_some() {
            eprintln!("  update package.json: add {added}");
            if !args.no_install {
                eprintln!("  run {}", manager.install());
            }
        }
        if std::fs::read_to_string(project.path("AGENTS.md")).ok().and_then(|agents| list_skill(&agents)).is_some() {
            eprintln!("  update AGENTS.md: list the building-mobile-apps skill");
        }
        let config = MobileConfig::parse(&answers.render(), FILE_NAME)?;
        for file in config.generated_files() {
            eprintln!("  generate {MOBILE_DIR}/{}", file.path);
        }
        return Ok(0);
    }

    for (path, contents) in &writes {
        let full = project.path(path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).into_diagnostic()?;
        }
        std::fs::write(&full, contents).map_err(|error| miette!("cannot write {path}: {error}"))?;
    }
    if new_cargo != cargo {
        std::fs::write(&cargo_path, &new_cargo).into_diagnostic()?;
    }
    let agents_path = project.path("AGENTS.md");
    if let Ok(agents) = std::fs::read_to_string(&agents_path)
        && let Some(updated) = list_skill(&agents)
    {
        std::fs::write(&agents_path, updated).into_diagnostic()?;
    }

    if let Some((new_package, _)) = &new_package {
        std::fs::write(project.path("package.json"), new_package).into_diagnostic()?;
    }

    let config = project.config()?;
    let plan = sync::plan(&project, &config)?;
    sync::write(&plan)?;

    ui::success(format!("Created {FILE_NAME}, {MOBILE_DIR}, and {SHARED_DIR}."));
    if new_cargo != cargo {
        ui::success(format!("Added {MOBILE_DIR} and {SHARED_DIR} to the Cargo workspace."));
    }
    ui::success(format!("Generated {} native files from {FILE_NAME}.", plan.writes.len()));
    match (&new_package, package.is_some()) {
        (Some(_), _) if args.no_install => {
            ui::success(format!("Added {added} to package.json. Run `{}` to install them.", manager.install()))
        }
        (Some(_), _) => {
            ui::step(format!("Running {}...", ui::cyan(manager.install())));
            match manager.install_command(&project.root).output() {
                Ok(output) if output.status.success() => {
                    ui::success(format!("Added {added} to package.json and installed them."))
                }
                result => {
                    if let Ok(output) = result {
                        eprint!("{}", String::from_utf8_lossy(&[output.stdout, output.stderr].concat()));
                    }
                    ui::warn(format!(
                        "Added {added} to package.json, but `{}` failed. Run it yourself to install them.",
                        manager.install()
                    ));
                }
            }
        }
        (None, false) => ui::warn(format!(
            "This project has no package.json, so {} and the Tauri CLI were not added. Run `{}` and `{}` once it has one.",
            tauri::CORE_PACKAGE,
            manager.add(tauri::CORE_PACKAGE),
            manager.add_dev()
        )),
        (None, true) => {}
    }
    if config.server_host() == "localhost" || config.server_host() == "127.0.0.1" {
        ui::warn(format!(
            "server.url is {}. Set it to your production URL in {FILE_NAME} before you build for the stores; \
             `laravel-mobile dev` uses this machine either way.",
            config.server.url
        ));
    }

    ui::next_steps(&[
        ("laravel-mobile doctor", "check the iOS and Android toolchains"),
        ("laravel-mobile dev", "open the app on a phone on your network"),
        ("laravel-mobile dev ios", "or run it in the iOS simulator (dev android for Android)"),
    ]);
    Ok(0)
}

/// The answers from flags, then prompts in a terminal, then defaults from `.env` and `Cargo.toml`.
fn ask(project: &Project, args: &InitArgs) -> Result<Answers> {
    let env = project.env();
    let mut answers = Answers {
        name: args.name.clone().unwrap_or_else(|| {
            env.get("APP_NAME")
                .filter(|name| !name.is_empty() && *name != "Laravel")
                .cloned()
                .unwrap_or_else(|| title_case(&project.package_name))
        }),
        id: args.id.clone().unwrap_or_else(|| format!("com.example.{}", id_segment(&project.package_name))),
        url: args.url.clone().unwrap_or_else(|| {
            env.get("APP_URL").filter(|url| !url.is_empty()).cloned().unwrap_or_else(|| "http://localhost:8000".into())
        }),
    };
    answers.url = answers.url.trim_end_matches('/').to_owned();

    if ui::interactive() && !args.yes {
        cliclack::intro("laravel-mobile init").into_diagnostic()?;
        let prompts: [(&str, &str, bool); 3] = [
            ("app.name", "App name, shown under its icon", args.name.is_none()),
            ("app.id", "Bundle ID, used by the App Store and Google Play", args.id.is_none()),
            ("server.url", "Production URL the app loads", args.url.is_none()),
        ];
        for (path, prompt, ask) in prompts {
            if !ask {
                continue;
            }
            let current = answers.clone();
            let default = match path {
                "app.name" => &answers.name,
                "app.id" => &answers.id,
                _ => &answers.url,
            }
            .clone();
            let answer: String = cliclack::input(prompt)
                .default_input(&default)
                .validate(move |input: &String| -> Result<(), String> {
                    let mut candidate = current.clone();
                    set(&mut candidate, path, input.trim());
                    candidate.problem(path).map_or(Ok(()), Err)
                })
                .interact()
                .into_diagnostic()?;
            set(&mut answers, path, answer.trim());
        }
        cliclack::outro("Writing your mobile app").into_diagnostic()?;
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
    Ok(answers)
}

fn set(answers: &mut Answers, path: &str, value: &str) {
    match path {
        "app.name" => answers.name = value.to_owned(),
        "app.id" => answers.id = value.to_owned(),
        _ => answers.url = value.trim_end_matches('/').to_owned(),
    }
}

/// `my-app` → `My App`.
fn title_case(package: &str) -> String {
    package
        .split(['-', '_'])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map(|first| first.to_uppercase().chain(chars).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `my-app` → `my_app`, a valid app ID segment.
fn id_segment(package: &str) -> String {
    // Only letters and digits: Android rejects `-` and Tauri rejects `_`.
    let segment: String = package.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect();
    match segment.chars().next() {
        Some(first) if first.is_ascii_alphabetic() => segment,
        Some(_) => format!("app{segment}"),
        None => "app".to_owned(),
    }
}

/// Adds the mobile skill to the `## Skills` list in `AGENTS.md`, or `None` when it is already
/// listed or the file has no such list.
fn list_skill(agents: &str) -> Option<String> {
    if agents.contains("`building-mobile-apps`") {
        return None;
    }
    let heading = agents.find("\n## Skills")?;
    let section_end = agents[heading + 1..].find("\n## ").map_or(agents.len(), |end| heading + 1 + end);
    let last_item = agents[heading..section_end].rfind("\n- ")? + heading;
    let insert_at = agents[last_item + 1..].find('\n').map_or(agents.len(), |end| last_item + 1 + end);
    Some(format!("{}\n{SKILL_LINE}{}", &agents[..insert_at], &agents[insert_at..]))
}

/// Adds `apps/mobile` and `crates/shared` to `[workspace] members` and declares `shared` in
/// `[workspace.dependencies]`, keeping the file's comments and formatting. A crate opts in with
/// `shared.workspace = true`; declaring it there instead of in `[dependencies]` keeps Cargo from
/// warning that it is unused until the app uses it.
fn add_to_workspace(text: &str) -> Result<String> {
    let mut doc: DocumentMut = text.parse().map_err(|error| miette!("Cargo.toml is not valid TOML: {error}"))?;

    let workspace = doc
        .entry("workspace")
        .or_insert(Item::Table(Table::new()))
        .as_table_mut()
        .ok_or_else(|| miette!("`workspace` in Cargo.toml must be a table"))?;
    let members = workspace
        .entry("members")
        .or_insert(value(Array::new()))
        .as_array_mut()
        .ok_or_else(|| miette!("`workspace.members` in Cargo.toml must be an array"))?;
    for member in [MOBILE_DIR, SHARED_DIR] {
        if !members.iter().any(|existing| existing.as_str() == Some(member)) {
            members.push(member);
        }
    }

    let deps = workspace
        .entry("dependencies")
        .or_insert(Item::Table(Table::new()))
        .as_table_like_mut()
        .ok_or_else(|| miette!("`workspace.dependencies` in Cargo.toml must be a table"))?;
    if !deps.contains_key("shared") {
        let mut shared = InlineTable::new();
        shared.insert("path", SHARED_DIR.into());
        deps.insert("shared", value(shared));
    }
    Ok(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_names_become_names_and_ids() {
        assert_eq!(title_case("laravel-rust-skeleton"), "Laravel Rust Skeleton");
        assert_eq!(id_segment("endo-baddie"), "endobaddie");
        assert_eq!(id_segment("my_app"), "myapp");
        assert_eq!(id_segment("3d-shop"), "app3dshop");
    }

    #[test]
    fn the_skill_is_listed_after_the_last_skill_once() {
        let agents = "# App\n\n## Skills\n\nLoad these:\n\n- `a` — A.\n- `b` — B.\n\n## Other\n";
        let listed = list_skill(agents).unwrap();
        assert_eq!(
            listed,
            format!("# App\n\n## Skills\n\nLoad these:\n\n- `a` — A.\n- `b` — B.\n{SKILL_LINE}\n\n## Other\n")
        );
        assert_eq!(list_skill(&listed), None);
        assert_eq!(list_skill("# App without skills\n"), None);
    }

    #[test]
    fn the_workspace_edit_is_idempotent_and_keeps_comments() {
        let original = "# My app\n[package]\nname = \"acme\"\n\n[dependencies]\nlaravel-rust = \"0.1\" # pinned\n";
        let once = add_to_workspace(original).unwrap();
        assert!(once.starts_with("# My app\n"));
        assert!(once.contains("laravel-rust = \"0.1\" # pinned"));
        assert!(once.contains("[workspace]\nmembers = [\"apps/mobile\", \"crates/shared\"]"));
        assert!(once.contains("[workspace.dependencies]\nshared = { path = \"crates/shared\" }"), "{once}");
        assert!(!once.contains("[dependencies]\nlaravel-rust = \"0.1\" # pinned\nshared"), "{once}");
        assert_eq!(add_to_workspace(&once).unwrap(), once);
    }
}

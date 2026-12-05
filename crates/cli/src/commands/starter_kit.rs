//! `lairport init --starter-kit`: login, registration, settings, and a layout made for both the
//! web and the app, added to a new `laravel new --rust` app.

use clap::ValueEnum;
use include_dir::{Dir, include_dir};
use lairport_config::{FILE_NAME, MobileConfig};
use miette::{IntoDiagnostic, Result, miette};
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, value};

use crate::commands::sync;
use crate::project::Project;
use crate::tauri;

/// A starter kit `init` can add.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum StarterKit {
    /// shadcn's interface in a WebView, with the native tab bar in place of its sidebar.
    Hybrid,
    /// The hybrid kit, plus SwiftUI and Compose screens for the dashboard and login.
    Native,
}

static HYBRID: Dir = include_dir!("$CARGO_MANIFEST_DIR/templates/starter-kits/hybrid");
static NATIVE: Dir = include_dir!("$CARGO_MANIFEST_DIR/templates/starter-kits/native");

/// The pages the native kit draws natively: `[[rules]] presentation = "native"` in mobile.toml.
const NATIVE_PAGES: &[&str] = &["^/dashboard$", "^/login$"];

/// The packages the hybrid kit's interface imports, which `laravel new --rust` doesn't install.
const HYBRID_PACKAGES: &[(&str, &str, &str)] = &[
    ("dependencies", "@ui-sdk/core", "^0.1.0-beta.24"),
    ("dependencies", "@ui-sdk/react", "^0.1.0-beta.24"),
    ("dependencies", "class-variance-authority", "^0.7.1"),
    ("dependencies", "cn", "^0.5.2"),
    ("dependencies", "lucide-react", "^0.475.0"),
    ("dependencies", "tw-animate-css", "^1.4.0"),
    ("devDependencies", "shadcn", "^4.24.1"),
];

impl StarterKit {
    pub fn name(self) -> String {
        self.to_possible_value().expect("no skipped kits").get_name().to_owned()
    }

    fn files(self) -> Vec<(String, &'static [u8])> {
        let mut files = Vec::new();
        collect(&HYBRID, &mut files);
        if self == StarterKit::Native {
            collect(&NATIVE, &mut files);
        }
        files
    }

    /// Points the native kit's pages at its native screens in mobile.toml, once init has written
    /// it, then syncs.
    pub fn configure(self, project: &Project) -> Result<()> {
        if self != StarterKit::Native {
            return Ok(());
        }
        let source = project.config_source()?;
        let mut document: DocumentMut = source.parse().into_diagnostic()?;
        let mut rule = Table::new();
        rule.insert("patterns", value(NATIVE_PAGES.iter().copied().collect::<Array>()));
        rule.insert("presentation", value("native"));
        match document.get_mut("rules").and_then(Item::as_array_of_tables_mut) {
            Some(rules) => rules.push(rule),
            None => {
                let mut rules = ArrayOfTables::new();
                rules.push(rule);
                document.insert("rules", Item::ArrayOfTables(rules));
            }
        }
        let updated = document.to_string();
        MobileConfig::parse(&updated, FILE_NAME)?;
        std::fs::write(project.path(FILE_NAME), updated).into_diagnostic()?;
        sync::write(&sync::plan(project, &project.config()?)?)
    }

    fn packages(self) -> &'static [(&'static str, &'static str, &'static str)] {
        HYBRID_PACKAGES
    }

    /// The paths the kit writes, for `init --dry-run`.
    pub fn paths(self) -> Vec<String> {
        self.files().into_iter().map(|(path, _)| path).collect()
    }

    /// Refuses unless the app is a new `laravel new --rust` app, whose pages the kit replaces.
    pub fn check(self, project: &Project) -> Result<()> {
        let routes = std::fs::read_to_string(project.path("src/routes/web.rs")).unwrap_or_default();
        let pages: Vec<String> = std::fs::read_dir(project.path("resources/js/pages"))
            .map(|entries| entries.flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default();
        let own_pages: Vec<&String> =
            pages.iter().filter(|page| !["Welcome.tsx", "Error.tsx"].contains(&page.as_str())).collect();
        if routes.contains("\"/login\"") || !own_pages.is_empty() {
            return Err(miette!(
                code = "init::not_a_new_app",
                help = "run `lairport init` without --starter-kit to add the app to this one, or start from `laravel new my-app --rust`",
                "the {} starter kit only goes on a new app, and this one already has its own pages",
                self.name()
            ));
        }
        Ok(())
    }

    /// Writes the kit's files over the new app's, and adds its packages to `package.json`.
    pub fn write(self, project: &Project) -> Result<usize> {
        let files = self.files();
        for (path, contents) in &files {
            let full = project.path(path);
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent).into_diagnostic()?;
            }
            std::fs::write(&full, contents).map_err(|error| miette!("cannot write {path}: {error}"))?;
        }
        let package_path = project.path("package.json");
        if let Ok(text) = std::fs::read_to_string(&package_path)
            && let Some((updated, _)) = tauri::add_packages(&text, self.packages())?
        {
            std::fs::write(&package_path, updated).into_diagnostic()?;
        }
        Ok(files.len())
    }
}

fn collect(dir: &'static Dir<'static>, files: &mut Vec<(String, &'static [u8])>) {
    for file in dir.files() {
        files.push((file.path().to_string_lossy().replace('\\', "/"), file.contents()));
    }
    for dir in dir.dirs() {
        collect(dir, files);
    }
}

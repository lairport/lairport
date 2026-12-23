//! `lairport init --starter-kit`: login, registration, settings, and a layout made for both the
//! web and the app, added to a new `laravel new --rust` app.

use clap::ValueEnum;
use include_dir::{Dir, include_dir};
use lairport_config::Config;
use miette::{Result, miette};
use toml_edit::{Array, ArrayOfTables, Item, Table, value};

use crate::commands::sync;
use crate::project::{Project, cannot_write, laravel_rust_upgrade, minor_version, write_atomic};
use crate::tauri;

/// A starter kit `init` can add.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum StarterKit {
    /// shadcn's interface in a WebView, with the native tab bar in place of its sidebar.
    Hybrid,
    /// The hybrid kit, with the dashboard and login as SwiftUI and Compose screens.
    Native,
}

static HYBRID: Dir = include_dir!("$CARGO_MANIFEST_DIR/templates/starter-kits/hybrid");
static NATIVE: Dir = include_dir!("$CARGO_MANIFEST_DIR/templates/starter-kits/native");

/// The kit's page background in light and dark mode: `--background` in its app.css.
const KIT_BACKGROUND: (&str, &str) = ("#FFFFFF", "#0A0A0A");

/// The kit's guest pages, which draw their own branding instead of the native header.
const GUEST_PAGES: &[&str] = &["^/login", "^/register", "^/forgot-password", "^/reset-password", "^/verify-email"];

/// The pages the native kit draws natively, with whether they keep the native header. Rules
/// aren't merged, the last match decides everything, so the guest pages' rule turns the header
/// off again.
const NATIVE_PAGES: &[(&[&str], bool)] =
    &[(&["^/dashboard$", "^/settings/(profile|password|appearance)$"], true), (&["^/login$", "^/register$"], false)];

/// What the kit adds to the root view's `<html>` tag: `data-app` in the iOS and Android app.
const APP_ATTRIBUTE: &str =
    r#"{% if page.props.native and page.props.native.platform in ["ios", "android"] %} data-app{% endif %}"#;

/// The oldest `laravel-rust` the kits are written for: their login limit groups IPv6 addresses by
/// network from this version on.
const OLDEST_LARAVEL_RUST: (u64, u64) = (0, 5);

/// The packages the hybrid kit's interface imports, which `laravel new --rust` doesn't install.
/// `@ui-sdk` is exact while it is in beta: raise it by hand, once the visual checks pass.
const HYBRID_PACKAGES: &[(&str, &str, &str)] = &[
    ("dependencies", "@ui-sdk/core", "0.1.0-beta.26"),
    ("dependencies", "@ui-sdk/react", "0.1.0-beta.26"),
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

    /// Turns on the native header, hides it on the guest pages, which keep their own branding,
    /// and points the native kit's pages at its native screens, once init has written
    /// lairport.toml. Then syncs.
    pub fn configure(self, project: &Project) -> Result<()> {
        let mut document = project.document()?;
        if !document.contains_key("header") {
            document.insert("header", Item::Table(Table::new()));
        }
        // The app opens on the dashboard, which sends a guest to login: one redirect, not two through `/`.
        document["server"]["start_path"] = value("/dashboard");
        // The splash, header, and tab bar match the kit's pages, in dark mode too.
        if !document.contains_key("splash") {
            let mut splash = Table::new();
            splash.insert("background", value(KIT_BACKGROUND.0));
            splash.insert("dark_background", value(KIT_BACKGROUND.1));
            document.insert("splash", Item::Table(splash));
        }
        let mut guest = Table::new();
        guest.insert("patterns", value(GUEST_PAGES.iter().copied().collect::<Array>()));
        guest.insert("header", value(false));
        let mut rules = vec![guest];
        if self == StarterKit::Native {
            for &(patterns, header) in NATIVE_PAGES {
                let mut native = Table::new();
                native.insert("patterns", value(patterns.iter().copied().collect::<Array>()));
                native.insert("presentation", value("native"));
                if !header {
                    native.insert("header", value(false));
                }
                rules.push(native);
            }
        }
        if !matches!(document.get("rules"), Some(Item::ArrayOfTables(_))) {
            document.insert("rules", Item::ArrayOfTables(ArrayOfTables::new()));
        }
        let existing = document["rules"].as_array_of_tables_mut().expect("rules was just made an array of tables");
        for rule in rules {
            existing.push(rule);
        }
        let updated = document.to_string();
        Config::parse(&updated, project.config_file())?;
        project.write(project.config_file(), &updated)?;
        sync::write(&sync::plan(project, &project.config()?, None)?)
    }

    fn packages(self) -> &'static [(&'static str, &'static str, &'static str)] {
        HYBRID_PACKAGES
    }

    /// The paths the kit writes, for `init --dry-run`.
    pub fn paths(self) -> Vec<String> {
        self.files().into_iter().map(|(path, _)| path).collect()
    }

    /// Refuses unless the app is a new `laravel new --rust` app, whose pages the kit replaces, on a
    /// `laravel-rust` the kits are written for.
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
        if let Some(version) = project.laravel_rust_version()
            && minor_version(&version).is_some_and(|version| version < OLDEST_LARAVEL_RUST)
        {
            let (major, minor) = OLDEST_LARAVEL_RUST;
            return Err(miette!(
                code = "init::kit_needs_newer_laravel_rust",
                help = laravel_rust_upgrade(),
                "this app uses laravel-rust {version}, and the {} starter kit needs {major}.{minor} or newer",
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
                std::fs::create_dir_all(parent).map_err(cannot_write(parent))?;
            }
            write_atomic(&full, contents)
                .map_err(|error| miette!(code = "init::cannot_write", "cannot write {path}: {error}"))?;
        }
        // The kit's `app:` styles, such as larger touch targets, follow `<html data-app>`. The root
        // view sets it from the `native` prop, so a page rendered on the server has them too.
        let view_path = project.path("resources/views/app.html");
        if let Ok(view) = std::fs::read_to_string(&view_path) {
            let mut updated = view.clone();
            if !updated.contains(" data-app")
                && let Some(at) = updated.find("<html").map(|at| at + "<html".len())
            {
                updated.insert_str(at, APP_ATTRIBUTE);
            }
            updated = load_fonts_later(&updated);
            if updated != view {
                write_atomic(&view_path, updated).map_err(cannot_write(&view_path))?;
            }
        }
        let package_path = project.path("package.json");
        if let Ok(text) = std::fs::read_to_string(&package_path)
            && let Some((updated, _)) = tauri::add_packages(&text, self.packages())?
        {
            write_atomic(&package_path, updated).map_err(cannot_write(&package_path))?;
        }
        Ok(files.len())
    }
}

/// `view` with its web font stylesheets loading without blocking the page, so a slow or captive
/// network shows the page in the system font at once instead of a blank app for half a minute.
/// The native kit's screens wait for the page, so they wait for the font too.
fn load_fonts_later(view: &str) -> String {
    let mut out = String::with_capacity(view.len());
    let mut rest = view;
    while let Some(start) = rest.find("<link") {
        let Some(len) = rest[start..].find('>') else { break };
        let tag = &rest[start..start + len];
        out.push_str(&rest[..start]);
        if tag.contains("fonts.bunny.net") && tag.contains(r#"rel="stylesheet""#) && !tag.contains("media=") {
            let tag = tag.trim_end_matches('/').trim_end();
            out.push_str(tag);
            out.push_str(r#" media="print" onload="this.media='all'""#);
        } else {
            out.push_str(tag);
        }
        rest = &rest[start + len..];
    }
    out.push_str(rest);
    out
}

/// The native kit's screen registries, `Screens.swift` and `Screens.kt` in `apps/native`, with no
/// screens in them, for `lairport install native-screens`.
pub fn screen_registries() -> [(&'static str, String); 2] {
    ["ios/Screens/Screens.swift", "android/screens/Screens.kt"].map(|path| {
        let kit = NATIVE.get_file(format!("apps/native/{path}")).and_then(|file| file.contents_utf8());
        let kit = kit.expect("the native kit has both registries");
        (path, kit.lines().filter(|line| !line.contains("Screen(props")).map(|line| format!("{line}\n")).collect())
    })
}

fn collect(dir: &'static Dir<'static>, files: &mut Vec<(String, &'static [u8])>) {
    for file in dir.files() {
        files.push((file.path().to_string_lossy().replace('\\', "/"), file.contents()));
    }
    for dir in dir.dirs() {
        collect(dir, files);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn web_fonts_stop_blocking_the_page() {
        let view = r#"<link rel="preconnect" href="https://fonts.bunny.net">
<link href="https://fonts.bunny.net/css?family=instrument-sans:400,500,600" rel="stylesheet" />
<link rel="stylesheet" href="/build/app.css">"#;
        let updated = super::load_fonts_later(view);
        assert_eq!(
            updated,
            r#"<link rel="preconnect" href="https://fonts.bunny.net">
<link href="https://fonts.bunny.net/css?family=instrument-sans:400,500,600" rel="stylesheet" media="print" onload="this.media='all'">
<link rel="stylesheet" href="/build/app.css">"#
        );
        assert_eq!(super::load_fonts_later(&updated), updated, "a second run changes nothing");
    }
}

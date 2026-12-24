//! `lairport init --starter-kit`: login, registration, settings, and a layout made for both the
//! web and the app, added to a new `laravel new --rust` app.

use std::collections::BTreeMap;

use clap::ValueEnum;
use include_dir::{Dir, include_dir};
use lairport_config::Config;
use miette::{Result, miette};
use toml_edit::{Array, ArrayOfTables, Item, Table, Value, value};

use crate::commands::sync;
use crate::project::{Project, laravel_rust_upgrade, minor_version};
use crate::{source, ui};

/// A starter kit `init` can add.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum StarterKit {
    /// shadcn's interface in a WebView, with the native tab bar in place of its sidebar.
    Hybrid,
    /// The hybrid kit, with its pages drawn as SwiftUI and Compose screens, and an example resource
    /// (alpha).
    Native,
}

static HYBRID: Dir = include_dir!("$CARGO_MANIFEST_DIR/templates/starter-kits/hybrid");
static NATIVE: Dir = include_dir!("$CARGO_MANIFEST_DIR/templates/starter-kits/native");

/// The kit's page background in light and dark mode: `--background` in its app.css.
const KIT_BACKGROUND: (&str, &str) = ("#FFFFFF", "#0A0A0A");

/// The kit's guest pages, which draw their own branding instead of the native header.
const GUEST_PAGES: &[&str] = &["^/login", "^/register", "^/forgot-password", "^/reset-password", "^/verify-email"];

/// The guest pages the native kit draws natively, without the native header. Exact, so the signed
/// link in a verification email, `/verify-email/{id}/{hash}`, stays a plain redirect.
const NATIVE_GUEST_PAGES: &[&str] =
    &["^/login$", "^/register$", "^/forgot-password$", "^/reset-password/[^/]+$", "^/verify-email$"];

/// The native kit's other native pages. `/notes/create` matches the pattern of one note.
const NATIVE_PAGES: &[&str] =
    &["^/dashboard$", "^/notes$", "^/notes/[^/]+$", "^/notes/[^/]+/edit$", "^/settings/(profile|password|appearance)$"];

/// The native pages that open without a connection.
const OFFLINE_PAGES: &[&str] = &["^/dashboard$"];

/// What the kit adds to the root view's `<html>` tag: `data-app` in the iOS and Android app.
const APP_ATTRIBUTE: &str =
    r#"{% if page.props.native and page.props.native.platform in ["ios", "android"] %} data-app{% endif %}"#;

/// The oldest `laravel-rust` the kits are written for: their login limit groups IPv6 addresses by
/// network from this version on.
const OLDEST_LARAVEL_RUST: (u64, u64) = (0, 5);

/// The folders where an app keeps code that a kit replaces or can't use, with the files of a new
/// `laravel new --rust` app.
const NEW_APP_FILES: &[(&str, &[&str])] = &[
    ("resources/js/pages", &["Welcome.tsx", "Error.tsx"]),
    ("src/http/handlers", &["mod.rs", "welcome.rs"]),
    ("src/models", &["mod.rs", "user.rs"]),
];

/// The routes files a kit replaces, with the one route each has in a new app.
const NEW_APP_ROUTES: &[(&str, &str)] = &[("src/routes/web.rs", "/"), ("src/routes/api.rs", "/version")];

/// The other files of a new app that a kit replaces.
const NEW_APP_OTHERS: &[&str] = &[
    "resources/css/app.css",
    "resources/js/app.tsx",
    "src/http/middleware/handle_inertia_requests.rs",
    "tests/welcome.rs",
];

/// Whether a new `laravel new --rust` app has a file at `path`, so a kit may replace it.
pub fn in_new_app(path: &str) -> bool {
    NEW_APP_OTHERS.contains(&path)
        || NEW_APP_ROUTES.iter().any(|(routes, _)| *routes == path)
        || NEW_APP_FILES.iter().any(|(folder, names)| {
            path.strip_prefix(folder).and_then(|name| name.strip_prefix('/')).is_some_and(|name| names.contains(&name))
        })
}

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

    /// The kit's files, by their path in the app.
    pub fn contents(self) -> BTreeMap<String, &'static [u8]> {
        let mut files = BTreeMap::new();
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
        let rule = |patterns: &[&str], keys: &[(&str, Value)]| {
            let mut rule = Table::new();
            let mut list: Array = patterns.iter().copied().collect();
            // As the app's own formatter writes a line over 120 characters.
            if format!("patterns = {list}").len() > 120 {
                list.iter_mut().for_each(|pattern| pattern.decor_mut().set_prefix("\n    "));
                list.set_trailing_comma(true);
                list.set_trailing("\n");
            }
            rule.insert("patterns", value(list));
            for (key, setting) in keys {
                rule.insert(key, value(setting.clone()));
            }
            rule
        };
        let mut rules = vec![rule(GUEST_PAGES, &[("header", false.into())])];
        if self == StarterKit::Native {
            rules.push(rule(NATIVE_GUEST_PAGES, &[("presentation", "native".into()), ("header", false.into())]));
            rules.push(rule(NATIVE_PAGES, &[("presentation", "native".into())]));
            // Every matching rule adds its keys, so the dashboard stays native.
            rules.push(rule(OFFLINE_PAGES, &[("save_offline", true.into())]));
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

    /// The packages the kit's pages import: the table in `package.json`, the name, and the version.
    pub fn packages(self) -> &'static [(&'static str, &'static str, &'static str)] {
        HYBRID_PACKAGES
    }

    /// Refuses unless the app is a new `laravel new --rust` app, whose pages the kit replaces, on a
    /// `laravel-rust` the kits are written for. With `force`, any app will do.
    pub fn check(self, project: &Project, force: bool) -> Result<()> {
        let own = if force { Vec::new() } else { self.own_files(project) };
        if !own.is_empty() {
            let shown = own.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
            let more = if own.len() > 5 { format!(", and {} more", own.len() - 5) } else { String::new() };
            return Err(miette!(
                code = "init::not_a_new_app",
                help = "run `lairport init` without --starter-kit to add the app to this one, or start from `laravel new my-app --rust`",
                "the {} starter kit only goes on a new app, and this one has code of its own in {shown}{more}",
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

    /// The pages, models, handlers, and routes that neither a new `laravel new --rust` app nor this
    /// kit has. The kit's own are there when an earlier `init` stopped halfway.
    fn own_files(self, project: &Project) -> Vec<String> {
        let kit = self.contents();
        let read = |path: &str| std::fs::read(project.path(path)).unwrap_or_default();
        let mut own = Vec::new();
        for (folder, new_app) in NEW_APP_FILES {
            let folder = project.path(folder);
            let files = sync::files_under(&folder).into_iter();
            own.extend(
                files
                    .filter(|file| {
                        let name = ui::relative(file, &folder);
                        !new_app.contains(&name.as_str()) && !name.rsplit('/').next().unwrap_or(&name).starts_with('.')
                    })
                    .map(|file| ui::relative(&file, &project.root)),
            );
        }
        for (path, route) in NEW_APP_ROUTES {
            if has_other_routes(&String::from_utf8_lossy(&read(path)), route) {
                own.push((*path).to_owned());
            }
        }
        own.retain(|path| kit.get(path).is_none_or(|contents| read(path) != *contents));
        own.sort();
        own
    }
}

/// Whether a routes file has a route besides `known`, the one of a new app. A new app's `/` shows
/// its welcome page.
fn has_other_routes(text: &str, known: &str) -> bool {
    let code = source::without_comments(text, b"\"");
    code.match_indices('(').any(|(open, _)| {
        let Some((path, handler)) =
            code[open + 1..].trim_start().strip_prefix('"').and_then(|rest| rest.split_once('"'))
        else {
            return false;
        };
        let handler = &handler[..handler.find(';').unwrap_or(handler.len())];
        path.starts_with('/') && (path != known || path == "/" && !handler.to_lowercase().contains("welcome"))
    })
}

/// The root view of a `laravel new` app, made to fit the kit: marked in the app, dark from the first
/// paint when that is the setting, with fonts that load later and a nonce on its inline scripts, which
/// the content security policy asks for. `None` when it already fits, or when it isn't a whole page.
pub fn fit_view(view: &str) -> Option<String> {
    let html = view.find("<html")? + "<html".len();
    let mut updated = view.to_owned();
    // The kit's `app:` styles, such as larger touch targets, follow `<html data-app>`. The root view
    // sets it from the `native` prop, so a page rendered on the server has them too.
    if !view.contains(" data-app") {
        updated.insert_str(html, APP_ATTRIBUTE);
    }
    let updated = add_nonces(&load_fonts_later(&set_theme_first(&updated)));
    (updated != view).then_some(updated)
}

/// Applies the saved appearance as the kit's `hooks/use-appearance.tsx` does, which runs only once
/// the page's scripts have loaded.
const SET_THEME: &str = r#"<script nonce="{{ csp_nonce() }}">
    (() => {
        let appearance;
        try { appearance = localStorage.getItem('appearance'); } catch {}
        const system = !appearance || appearance === 'system';
        const dark = system ? matchMedia('(prefers-color-scheme: dark)').matches : appearance === 'dark';
        const html = document.documentElement;
        html.classList.toggle('dark', dark);
        html.style.colorScheme = dark ? 'dark' : 'light';
    })();
</script>"#;

/// `view` with the theme set before anything else in its `<head>` loads, unless a script of its own
/// sets it.
fn set_theme_first(view: &str) -> String {
    let sets_theme = view.split("<script").skip(1).any(|rest| {
        let script = rest.split("</script").next().unwrap_or_default();
        script.contains("classList") && script.contains("dark")
    });
    let Some(end) = view.find("</head>").filter(|_| !sets_theme) else { return view.to_owned() };
    let head = view[..end].find("<head").unwrap_or(end);
    let loads = ["<link", "<script", "<style", "{{ vite"].iter().filter_map(|tag| view[head..end].find(tag)).min();
    let at = loads.map_or(end, |loads| head + loads);
    let line = view[..at].rsplit('\n').next().unwrap_or_default();
    let indent = if line.trim().is_empty() { line } else { "" };
    let script = SET_THEME.replace('\n', &format!("\n{indent}"));
    format!("{}{script}\n{indent}{}", &view[..at], &view[at..])
}

/// Applies the stylesheet right before it once that has loaded. A stylesheet from the cache can be
/// there before the script runs.
const SHOW_FONT: &str = r#"<script nonce="{{ csp_nonce() }}">
    (() => {
        const font = document.currentScript.previousElementSibling;
        const show = () => { font.media = 'all'; };
        font.sheet ? show() : font.addEventListener('load', show, { once: true });
    })();
</script>"#;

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
        rest = &rest[start + len..];
        if tag.contains(r#"href="https://fonts."#) && tag.contains(r#"rel="stylesheet""#) && !tag.contains("media=") {
            let line = out.rsplit('\n').next().unwrap_or_default();
            let indent: String = line.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
            out.push_str(tag.trim_end_matches('/').trim_end());
            out.push_str(r#" media="print">"#);
            for line in SHOW_FONT.lines() {
                out.push_str(&format!("\n{indent}{line}"));
            }
            rest = &rest[1..];
        } else {
            out.push_str(tag);
        }
    }
    out.push_str(rest);
    out
}

/// `view` with the request's nonce on each inline script that has none.
fn add_nonces(view: &str) -> String {
    let mut out = String::with_capacity(view.len());
    let mut rest = view;
    while let Some(start) = rest.find("<script") {
        let after = start + "<script".len();
        let Some(len) = rest[after..].find('>') else { break };
        let attributes = &rest[after..after + len];
        out.push_str(&rest[..after]);
        let has = |name: &str| attributes.split_whitespace().any(|attribute| attribute.starts_with(name));
        if !has("src=") && !has("nonce") {
            out.push_str(r#" nonce="{{ csp_nonce() }}""#);
        }
        // Past the script's own text, which can hold "<script" in a string.
        let end = rest[after..].find("</script").map_or(rest.len(), |end| after + end);
        out.push_str(&rest[after..end]);
        rest = &rest[end..];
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
        let empty: String =
            kit.lines().filter(|line| !line.contains("Screen(props")).map(|line| format!("{line}\n")).collect();
        // Swift refuses `[ ]` as an empty dictionary.
        (path, empty.replace("= [\n    ]", "= [:]"))
    })
}

fn collect(dir: &'static Dir<'static>, files: &mut BTreeMap<String, &'static [u8]>) {
    for file in dir.files() {
        files.insert(file.path().to_string_lossy().replace('\\', "/"), file.contents());
    }
    for dir in dir.dirs() {
        collect(dir, files);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kits_font_link_has_no_inline_handler() {
        let view = r#"<head>
    <link rel="preconnect" href="https://fonts.bunny.net">
    <link href="https://fonts.bunny.net/css?family=instrument-sans:400,500,600" rel="stylesheet" />
    <link rel="stylesheet" href="/build/app.css">"#;
        let updated = load_fonts_later(view);
        assert_eq!(
            updated,
            r#"<head>
    <link rel="preconnect" href="https://fonts.bunny.net">
    <link href="https://fonts.bunny.net/css?family=instrument-sans:400,500,600" rel="stylesheet" media="print">
    <script nonce="{{ csp_nonce() }}">
        (() => {
            const font = document.currentScript.previousElementSibling;
            const show = () => { font.media = 'all'; };
            font.sheet ? show() : font.addEventListener('load', show, { once: true });
        })();
    </script>
    <link rel="stylesheet" href="/build/app.css">"#
        );
        assert!(!updated.contains("onload="), "the content security policy blocks inline handlers");
        assert_eq!(load_fonts_later(&updated), updated, "a second run changes nothing");
    }

    #[test]
    fn the_kits_view_sets_the_theme_first() {
        let view = "<html>
    <head>
        <meta charset=\"utf-8\">
        <link rel=\"stylesheet\" href=\"https://fonts.bunny.net/css?family=inter\">
        {{ vite_react_refresh() }}
    </head>
    <body>{{ inertia }}</body>
</html>
";
        let fitted = fit_view(view).unwrap();
        let script = "        <meta charset=\"utf-8\">
        <script nonce=\"{{ csp_nonce() }}\">
            (() => {
                let appearance;
";
        assert!(fitted.contains(script), "{fitted}");
        assert!(fitted.contains("\n        </script>\n        <link rel=\"stylesheet\""), "{fitted}");
        assert_eq!(fit_view(&fitted), None, "a second run changes nothing");

        // The page's scripts set it again from the same key, in the same way.
        let hook = HYBRID.get_file("resources/js/hooks/use-appearance.tsx").and_then(|file| file.contents_utf8());
        for shared in ["localStorage.getItem('appearance')", "classList.toggle('dark', ", "style.colorScheme = "] {
            assert!(SET_THEME.contains(shared) && hook.unwrap().contains(shared), "{shared}");
        }

        let own = "<html><head><script>document.documentElement.classList.add('dark')</script></head></html>";
        assert_eq!(set_theme_first(own), own, "a view that sets the theme stays");
        // Scripts that don't set it, and a head with nothing to load.
        let other = "<html><head><script>let a = 'dark';</script></head></html>";
        assert!(set_theme_first(other).starts_with(&format!("<html><head>{SET_THEME}\n<script>let a")));
        assert_eq!(set_theme_first("<head></head>"), format!("<head>{SET_THEME}\n</head>"));
        let without_its_tag = "<html></head><header></header></html>";
        assert!(set_theme_first(without_its_tag).starts_with("<html><script"));
    }

    #[test]
    fn the_native_kit_has_the_same_screens_on_both_phones() {
        // Each line of a registry: the component, and the type that holds its props.
        let screens = |path: &str, before: &str, after: &str| -> BTreeMap<String, String> {
            let registry = NATIVE.get_file(path).and_then(|file| file.contents_utf8()).unwrap();
            let entries = registry.lines().filter(|line| line.contains("Screen(props"));
            entries
                .map(|line| {
                    let (component, rest) = line.trim().strip_prefix('"').unwrap().split_once('"').unwrap();
                    let props = rest.split_once(before).unwrap().1.split_once(after).unwrap().0;
                    (component.to_owned(), props.to_owned())
                })
                .collect()
        };
        let ios = screens("apps/native/ios/Screens/Screens.swift", "screen(", ".self)");
        assert!(ios.contains_key("Dashboard"), "{ios:?}");
        assert_eq!(ios, screens("apps/native/android/screens/Screens.kt", "screen<", ">"));
    }

    #[test]
    fn back_skips_the_form_of_a_new_note_on_the_web_and_both_phones() {
        for (path, replace) in [
            ("resources/js/pages/notes/Form.tsx", "options={{ replace: !note }}"),
            ("apps/native/ios/Screens/NoteFormScreen.swift", "\"body\": text], replace: true)"),
            ("apps/native/android/screens/NoteFormScreen.kt", "post(\"/notes\", form, replace = true)"),
        ] {
            let form = NATIVE.get_file(path).and_then(|file| file.contents_utf8()).unwrap();
            assert!(form.contains(replace), "{path}");
        }
    }

    #[test]
    fn a_web_font_from_any_font_host_loads_later() {
        let fitted = |href: &str| load_fonts_later(&format!(r#"<link rel="stylesheet" href="{href}">"#));
        for href in ["https://fonts.googleapis.com/css2?family=Inter", "https://fonts.bunny.net/css?family=inter"] {
            assert!(fitted(href).contains(r#" media="print">"#), "{href}");
        }
        for href in ["/build/fonts.css", "https://cdn.acme.com/app.css"] {
            assert!(!fitted(href).contains("media="), "{href}");
        }
    }

    #[test]
    fn inline_scripts_get_the_nonce_once() {
        let view = r#"<html>
<script>document.write('<script>1<\/script>')</script>
<script type="module">let a;</script>
<script data-src="x">let b;</script>
<script nonce="{{ csp_nonce() }}">let c;</script>
<script src="/build/app.js"></script>
</html>"#;
        let updated = add_nonces(view);
        assert_eq!(
            updated,
            r#"<html>
<script nonce="{{ csp_nonce() }}">document.write('<script>1<\/script>')</script>
<script nonce="{{ csp_nonce() }}" type="module">let a;</script>
<script nonce="{{ csp_nonce() }}" data-src="x">let b;</script>
<script nonce="{{ csp_nonce() }}">let c;</script>
<script src="/build/app.js"></script>
</html>"#
        );
        assert_eq!(add_nonces(&updated), updated, "a second run changes nothing");
    }

    #[test]
    fn a_new_apps_routes_are_not_its_own() {
        // laravel/rust 0.5, and 0.2 with its middleware.
        for web in [
            "pub fn routes(route: &mut Router) {\n    route.get(\"/\", welcome::show);\n\n    route.fallback(async || laravel::abort(404));\n}\n",
            "    route.get(\"/\", welcome::show);\n    // route.get(\"/about\", about::show);\n    route\n        .fallback(async || laravel::abort(404))\n        .without_middleware::<PreventRequestForgery>();\n",
        ] {
            assert!(!has_other_routes(web, "/"), "{web}");
        }
        let api = "    route.get(\"/version\", async || Json(json!({ \"laravel\": laravel::VERSION })));\n";
        assert!(!has_other_routes(api, "/version"));

        for own in [
            "route.get(\"/\", home::show);",
            "route.get(\"/\", welcome::show);\nroute.get(\n    \"/about\",\n    async || \"Hello\",\n);",
            "route.prefix(\"/admin\").group(admin);",
        ] {
            assert!(has_other_routes(own, "/"), "{own}");
        }
    }

    #[test]
    fn the_native_kits_routes_include_the_hybrid_ones() {
        // The native kit replaces these files whole, so a line added to the hybrid one alone is lost.
        let mut replaced = BTreeMap::new();
        collect(&NATIVE, &mut replaced);
        for path in ["src/routes/web.rs", "src/http/handlers/mod.rs"] {
            let text = |contents: &'static [u8]| std::str::from_utf8(contents).unwrap().lines();
            let native: Vec<&str> = text(replaced[path]).collect();
            for line in text(StarterKit::Hybrid.contents()[path]) {
                assert!(native.contains(&line), "the native kit's {path} lacks the hybrid kit's line `{line}`");
            }
        }
    }

    #[test]
    fn a_view_that_is_not_a_whole_page_stays_as_it_is() {
        assert_eq!(fit_view(""), None);
        assert_eq!(fit_view("{% extends \"base.html\" %}\n<script>let a;</script>\n"), None);
        let fitted = fit_view("<html lang=\"en\">\n<script>let a;</script>\n</html>\n").unwrap();
        assert!(fitted.contains(" data-app") && fitted.contains("<script nonce="), "{fitted}");
        assert_eq!(fit_view(&fitted), None);
    }
}

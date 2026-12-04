//! The native files `laravel-mobile sync` writes from `mobile.toml`. Every function here is
//! pure, so `sync --check` can compare its output with the files on disk.

use serde_json::{Value, json};
use url::Url;

use crate::MobileConfig;

/// A file `laravel-mobile sync` writes, relative to `apps/mobile`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedFile {
    pub path: &'static str,
    pub contents: String,
}

const ANDROID_BLOCK_START: &str =
    "<!-- laravel-mobile: permissions from mobile.toml. Edit mobile.toml, not this block. -->";
const ANDROID_BLOCK_END: &str = "<!-- end laravel-mobile -->";

/// The path of the Android manifest inside `apps/mobile`, once `cargo tauri android init` ran.
pub const ANDROID_MANIFEST: &str = "gen/android/app/src/main/AndroidManifest.xml";

/// The Gradle build file of the Android app inside `apps/mobile`, once `cargo tauri android init` ran.
pub const ANDROID_GRADLE: &str = "gen/android/app/build.gradle.kts";

const GRADLE_BLOCK_START: &str = "// laravel-mobile: release signing. Written by `laravel-mobile sync`; do not edit.";
const GRADLE_BLOCK_END: &str = "// end laravel-mobile";
const GRADLE_IMPORT: &str = "import java.util.Properties";
const ACTIVITY_BLOCK_START: &str = "// laravel-mobile: keep pages clear of the system bars and keyboard. Written by `laravel-mobile sync`; do not edit.";

/// Environment variables that sign Android release builds, overriding the upload key file.
pub const ANDROID_SIGNING_ENV: [(&str, &str); 4] = [
    ("ANDROID_KEYSTORE", "storeFile"),
    ("ANDROID_KEYSTORE_PASSWORD", "storePassword"),
    ("ANDROID_KEY_ALIAS", "keyAlias"),
    ("ANDROID_KEY_PASSWORD", "keyPassword"),
];

/// The `window` label of the app's single WebView.
pub const MAIN_WINDOW: &str = "main";

impl MobileConfig {
    /// Every file `laravel-mobile sync` writes into `apps/mobile`.
    pub fn generated_files(&self) -> Vec<GeneratedFile> {
        vec![
            GeneratedFile { path: "tauri.conf.json", contents: pretty(&self.tauri_config()) },
            GeneratedFile {
                path: "capabilities/mobile.json",
                contents: pretty(&self.capability("mobile", &[self.origin_pattern()])),
            },
            GeneratedFile { path: "Info.ios.plist", contents: self.info_plist() },
            GeneratedFile { path: "path-configuration.json", contents: pretty(&self.path_configuration()) },
            GeneratedFile { path: "src/plugins.rs", contents: self.plugins_rs() },
            GeneratedFile { path: "mobile.schema.json", contents: pretty(&crate::json_schema()) },
        ]
    }

    /// The server's host, such as `acme.com`.
    pub fn server_host(&self) -> String {
        Url::parse(&self.server.url).ok().and_then(|url| url.host_str().map(str::to_owned)).unwrap_or_default()
    }

    /// The URL pattern that may call native code, such as `https://acme.com/*`.
    pub fn origin_pattern(&self) -> String {
        format!("{}/*", self.server.url.trim_end_matches('/'))
    }

    /// `tauri.conf.json`. The app loads the live server, so `frontendDist` is `server.url`;
    /// `laravel-mobile dev` points the window at this machine on the command line instead.
    pub fn tauri_config(&self) -> Value {
        let mut config = json!({
            "$schema": "https://schema.tauri.app/config/2",
            "productName": self.app.name,
            "version": self.app.version,
            "identifier": self.app.id,
            "build": { "frontendDist": self.server.url },
            "app": {
                "windows": [{ "label": MAIN_WINDOW, "title": self.app.name, "url": self.server.start_path }],
                "security": { "capabilities": ["mobile"] },
            },
            "bundle": {
                "active": true,
                "targets": "all",
                "icon": ["icons/icon.png"],
                "iOS": {
                    "minimumSystemVersion": self.ios.minimum_version,
                    "bundleVersion": self.app.build.to_string(),
                },
                "android": { "minSdkVersion": self.android.min_sdk, "versionCode": self.app.build },
            },
        });
        if let Some(team_id) = &self.ios.team_id {
            config["bundle"]["iOS"]["developmentTeam"] = json!(team_id);
        }
        if !self.deep_links.is_empty() {
            let schemes = (!self.deep_links.schemes.is_empty())
                .then(|| json!({ "scheme": self.deep_links.schemes, "appLink": false }));
            let hosts =
                self.deep_links.hosts.iter().map(|host| json!({ "scheme": ["https"], "host": host, "appLink": true }));
            let mobile: Vec<Value> = schemes.into_iter().chain(hosts).collect();
            config["plugins"] = json!({ "deep-link": { "mobile": mobile } });
        }
        config
    }

    /// A Tauri capability that lets `urls` call the core API and every enabled plugin. Other
    /// origins, including `server.allowed_hosts`, cannot call native code.
    pub fn capability(&self, identifier: &str, urls: &[String]) -> Value {
        let permissions: Vec<&str> = std::iter::once("core:default")
            .chain(self.enabled_plugins().iter().flat_map(|plugin| plugin.permissions.iter().copied()))
            .collect();
        json!({
            "identifier": identifier,
            "description": "Generated by laravel-mobile from mobile.toml. Do not edit.",
            "windows": [MAIN_WINDOW],
            "platforms": ["iOS", "android"],
            "remote": { "urls": urls },
            "permissions": permissions,
        })
    }

    /// `Info.ios.plist`, which Tauri merges into the Xcode project's `Info.plist`.
    pub fn info_plist(&self) -> String {
        let p = &self.permissions;
        let entries = [
            ("NSCameraUsageDescription", &p.camera),
            ("NSMicrophoneUsageDescription", &p.microphone),
            ("NSPhotoLibraryUsageDescription", &p.photos),
            ("NSLocationWhenInUseUsageDescription", &p.location),
            ("NSContactsUsageDescription", &p.contacts),
            ("NSFaceIDUsageDescription", &p.biometrics),
        ];
        let mut plist = String::from(concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<!-- Generated by `laravel-mobile sync` from mobile.toml. Do not edit. -->\n",
            "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
            "<plist version=\"1.0\">\n<dict>\n",
        ));
        for (key, reason) in entries {
            if let Some(reason) = reason {
                plist.push_str(&format!("    <key>{key}</key>\n    <string>{}</string>\n", xml_escape(reason)));
            }
        }
        plist.push_str("</dict>\n</plist>\n");
        plist
    }

    /// `path-configuration.json`, which the native tab bar and the JS adapter read.
    pub fn path_configuration(&self) -> Value {
        let mut hosts = vec![self.server_host()];
        hosts.extend(self.server.allowed_hosts.iter().cloned());
        let tabs: Vec<Value> = self
            .tabs
            .iter()
            .map(|tab| {
                let (ios, android) = tab.icon.platform_names();
                json!({
                    "title": tab.title,
                    "path": tab.path,
                    "icon": {
                        "ios": tab.sf_symbol.as_deref().unwrap_or(ios),
                        "android": tab.material_icon.as_deref().unwrap_or(android),
                    },
                })
            })
            .collect();
        let default_rule =
            json!({ "patterns": [".*"], "properties": { "presentation": "push", "pull_to_refresh": true } });
        let rules = std::iter::once(default_rule).chain(self.rules.iter().map(|rule| {
            json!({
                "patterns": rule.patterns,
                "properties": { "presentation": rule.presentation, "pull_to_refresh": rule.pull_to_refresh },
            })
        }));
        json!({
            "version": 1,
            "settings": { "start_path": self.server.start_path, "allowed_hosts": hosts, "tabs": tabs },
            "rules": rules.collect::<Vec<_>>(),
        })
    }

    /// The `<uses-permission>` and `<queries>` elements for `[permissions]`, in the order of that table.
    pub fn android_permissions(&self) -> Vec<&'static str> {
        let p = &self.permissions;
        let mut permissions = Vec::new();
        let mut add = |enabled: bool, elements: &[&'static str]| {
            if enabled {
                permissions.extend_from_slice(elements);
            }
        };
        add(
            p.camera.is_some(),
            &[
                r#"<uses-permission android:name="android.permission.CAMERA" />"#,
                // Android 11+ hides other apps' activities unless declared, so without these the
                // WebView's `<input capture>` cannot find the camera app and opens the file picker.
                r#"<queries><intent><action android:name="android.media.action.IMAGE_CAPTURE" /></intent></queries>"#,
                r#"<queries><intent><action android:name="android.media.action.VIDEO_CAPTURE" /></intent></queries>"#,
            ],
        );
        add(p.microphone.is_some(), &[r#"<uses-permission android:name="android.permission.RECORD_AUDIO" />"#]);
        add(
            p.photos.is_some(),
            &[
                r#"<uses-permission android:name="android.permission.READ_MEDIA_IMAGES" />"#,
                r#"<uses-permission android:name="android.permission.READ_EXTERNAL_STORAGE" android:maxSdkVersion="32" />"#,
            ],
        );
        add(
            p.location.is_some(),
            &[
                r#"<uses-permission android:name="android.permission.ACCESS_COARSE_LOCATION" />"#,
                r#"<uses-permission android:name="android.permission.ACCESS_FINE_LOCATION" />"#,
            ],
        );
        add(p.contacts.is_some(), &[r#"<uses-permission android:name="android.permission.READ_CONTACTS" />"#]);
        add(p.biometrics.is_some(), &[r#"<uses-permission android:name="android.permission.USE_BIOMETRIC" />"#]);
        add(p.notifications, &[r#"<uses-permission android:name="android.permission.POST_NOTIFICATIONS" />"#]);
        permissions
    }

    /// `manifest`, the `AndroidManifest.xml` that `cargo tauri android init` generated, with the
    /// permissions from `[permissions]` in a marked block before `<application`. Replaces the
    /// block from an earlier sync, so running it again changes nothing.
    pub fn patch_android_manifest(&self, manifest: &str) -> String {
        let mut lines: Vec<&str> = Vec::new();
        let mut in_block = false;
        for line in manifest.lines() {
            match line.trim() {
                ANDROID_BLOCK_START => in_block = true,
                ANDROID_BLOCK_END => in_block = false,
                _ if !in_block => lines.push(line),
                _ => {}
            }
        }

        // Changing the system font or display size would otherwise recreate the activity and lose
        // the page and anything typed into it (catalog EDGE-06).
        let handled: Vec<String> =
            lines.iter().map(|line| with_config_changes(line, &["fontScale", "density"])).collect();
        let lines: Vec<&str> = handled.iter().map(String::as_str).collect();

        let permissions = self.android_permissions();
        let application = lines.iter().position(|line| line.trim_start().starts_with("<application"));
        if let (false, Some(index)) = (permissions.is_empty(), application) {
            let indent: String = lines[index].chars().take_while(|c| c.is_whitespace()).collect();
            let mut block = vec![format!("{indent}{ANDROID_BLOCK_START}")];
            block.extend(permissions.iter().map(|element| format!("{indent}{element}")));
            block.push(format!("{indent}{ANDROID_BLOCK_END}"));
            let mut out: Vec<String> = lines[..index].iter().map(|line| (*line).to_owned()).collect();
            out.extend(block);
            out.extend(lines[index..].iter().map(|line| (*line).to_owned()));
            return out.join("\n") + "\n";
        }
        lines.join("\n") + "\n"
    }

    /// Where the Android upload key's properties live, outside the repository, relative to the
    /// home directory: `storeFile`, `storePassword`, `keyAlias`, and `keyPassword`.
    pub fn android_key_file(&self) -> String {
        format!(".laravel-mobile/keystores/{}.properties", self.app.id)
    }

    /// `gradle`, the `app/build.gradle.kts` that `cargo tauri android init` generated, with a
    /// marked block at the end that signs release builds with the upload key from the
    /// environment or [`Self::android_key_file`]. The native project is regenerated (D3), so
    /// signing lives here rather than in a hand edit. Patching again changes nothing.
    pub fn patch_android_gradle(&self, gradle: &str) -> String {
        let kept = match gradle.find(GRADLE_BLOCK_START) {
            Some(start) => {
                let end = gradle[start..]
                    .find(GRADLE_BLOCK_END)
                    .map_or(gradle.len(), |end| start + end + GRADLE_BLOCK_END.len());
                format!("{}{}", &gradle[..start], gradle[end..].trim_start_matches('\n'))
            }
            None => gradle.to_owned(),
        };
        // Inside build.gradle.kts, `java.` names the project's `java` extension, not the package,
        // so the block uses `Properties` through this import (Tauri's template already has it)
        // and `File`, which Gradle imports by default.
        let kept = if kept.lines().any(|line| line.trim() == GRADLE_IMPORT) {
            kept
        } else {
            format!("{GRADLE_IMPORT}\n{kept}")
        };
        let overrides: String = ANDROID_SIGNING_ENV
            .iter()
            .map(|(env, key)| format!("    System.getenv(\"{env}\")?.let {{ setProperty(\"{key}\", it) }}\n"))
            .collect();
        format!(
            r#"{kept}

{GRADLE_BLOCK_START}
val laravelMobileSigning = Properties().apply {{
    val keyFile = File(System.getProperty("user.home"), "{key_file}")
    if (keyFile.exists()) keyFile.inputStream().use {{ load(it) }}
{overrides}}}
if (laravelMobileSigning.getProperty("storeFile") != null) {{
    android {{
        signingConfigs {{
            create("release") {{
                storeFile = file(laravelMobileSigning.getProperty("storeFile"))
                storePassword = laravelMobileSigning.getProperty("storePassword")
                keyAlias = laravelMobileSigning.getProperty("keyAlias")
                keyPassword = laravelMobileSigning.getProperty("keyPassword") ?: storePassword
            }}
        }}
        buildTypes {{
            getByName("release") {{ signingConfig = signingConfigs.getByName("release") }}
        }}
    }}
}}
{GRADLE_BLOCK_END}
"#,
            kept = kept.trim_end_matches('\n'),
            key_file = self.android_key_file(),
        )
    }

    /// The `MainActivity.kt` that `cargo tauri android init` generated, inside `apps/mobile`.
    pub fn android_activity_path(&self) -> String {
        format!("gen/android/app/src/main/java/{}/MainActivity.kt", self.app.id.replace('.', "/"))
    }

    /// `activity`, Tauri's `MainActivity.kt`, with a marked block after `super.onCreate` that
    /// pads the WebView by the status bar, display cutout, navigation bar, and keyboard. Tauri
    /// turns on edge-to-edge (Android 15 forces it), so without this the page draws under the
    /// clock and the keyboard covers inputs. iOS already keeps the WebView in the safe area.
    /// Patching again changes nothing; an unrecognized file is left as is.
    pub fn patch_android_activity(&self, activity: &str) -> String {
        let mut lines: Vec<&str> = Vec::new();
        let mut in_block = false;
        for line in activity.lines() {
            match line.trim() {
                l if l.starts_with(ACTIVITY_BLOCK_START) => in_block = true,
                GRADLE_BLOCK_END if in_block => in_block = false,
                _ if !in_block => lines.push(line),
                _ => {}
            }
        }
        let Some(index) = lines.iter().position(|line| line.contains("super.onCreate(savedInstanceState)")) else {
            return activity.to_owned();
        };
        let indent: String = lines[index].chars().take_while(|c| c.is_whitespace()).collect();
        let block = [
            ACTIVITY_BLOCK_START,
            "androidx.core.view.ViewCompat.setOnApplyWindowInsetsListener(findViewById(android.R.id.content)) { view, insets ->",
            "  val edges = insets.getInsets(",
            "    androidx.core.view.WindowInsetsCompat.Type.systemBars() or",
            "      androidx.core.view.WindowInsetsCompat.Type.displayCutout() or",
            "      androidx.core.view.WindowInsetsCompat.Type.ime()",
            "  )",
            "  view.setPadding(edges.left, edges.top, edges.right, edges.bottom)",
            "  androidx.core.view.WindowInsetsCompat.CONSUMED",
            "}",
            GRADLE_BLOCK_END,
        ];
        let mut out: Vec<String> = lines[..=index].iter().map(|line| (*line).to_owned()).collect();
        out.extend(block.iter().map(|line| format!("{indent}{line}")));
        out.extend(lines[index + 1..].iter().map(|line| (*line).to_owned()));
        out.join("\n") + "\n"
    }

    /// `src/plugins.rs`, which registers every enabled plugin with the Tauri builder.
    pub fn plugins_rs(&self) -> String {
        let mut source = String::from(concat!(
            "// @generated by `laravel-mobile sync` from mobile.toml. Do not edit.\n",
            "// Enable plugins in the [plugins] table of mobile.toml, then run `laravel-mobile sync`.\n\n",
            "pub fn register<R: tauri::Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {\n",
        ));
        for plugin in self.enabled_plugins() {
            source.push_str(&format!("    #[cfg(mobile)]\n    let builder = builder.plugin({});\n", plugin.init));
        }
        let deep_links = self.enabled_plugins().iter().any(|plugin| plugin.key == "deep-link");
        source.push_str("    #[cfg(mobile)]\n    let builder = builder.plugin(links());\n");
        if deep_links {
            source.push_str("    #[cfg(mobile)]\n    let builder = builder.plugin(deep_links());\n");
        }
        source.push_str("    builder\n}\n");
        let hosts: Vec<String> = std::iter::once(self.server_host())
            .chain(self.server.allowed_hosts.iter().cloned())
            .map(|host| format!("{host:?}"))
            .collect();
        source.push_str(&LINKS_RS.replace("HOSTS_PLACEHOLDER", &hosts.join(", ")));
        if deep_links {
            let list = |items: &[String]| items.iter().map(|item| format!("{item:?}")).collect::<Vec<_>>().join(", ");
            source.push_str(
                &DEEP_LINKS_RS
                    .replace("SCHEMES_PLACEHOLDER", &list(&self.deep_links.schemes))
                    .replace("LINK_HOSTS_PLACEHOLDER", &list(&self.deep_links.hosts)),
            );
        } else {
            source.push_str(NO_DEEP_LINKS_RS);
        }
        source
    }
}

/// The stand-in for [`DEEP_LINKS_RS`] in an app without `[deep_links]`.
const NO_DEEP_LINKS_RS: &str = r#"
#[cfg(mobile)]
fn page_for(_config: &tauri::Config, _link: &tauri::Url) -> Option<tauri::Url> {
    None
}
"#;

/// The deep link routing in `src/plugins.rs`, when the `deep-link` plugin is installed.
const DEEP_LINKS_RS: &str = r#"
/// `deep_links.schemes` and `deep_links.hosts`: the only links that open a page of the app.
#[cfg(mobile)]
const SCHEMES: &[&str] = &[SCHEMES_PLACEHOLDER];
#[cfg(mobile)]
const LINK_HOSTS: &[&str] = &[LINK_HOSTS_PLACEHOLDER];

/// Opens deep links, such as `acme://receipts/42` or an app link to `https://acme.com/receipts/42`,
/// on that page of the app, so an OAuth provider that sends people back with one signs them in.
#[cfg(mobile)]
fn deep_links<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    use tauri::Manager as _;
    use tauri_plugin_deep_link::DeepLinkExt as _;

    let first_load = std::sync::atomic::AtomicBool::new(true);
    tauri::plugin::Builder::new("laravel-mobile-deep-links")
        .setup(|app, _api| {
            let handle = app.clone();
            app.deep_link().on_open_url(move |event| {
                let page = event.urls().first().and_then(|link| page_for(handle.config(), link));
                if let (Some(page), Some(webview)) = (page, handle.get_webview_window("main")) {
                    let _ = webview.navigate(page);
                }
            });
            Ok(())
        })
        // A link that launches the app arrives while the start page is still loading, which then
        // replaces it. Once that first page has loaded, open the link the app was launched with.
        .on_page_load(move |webview, payload| {
            if payload.event() != tauri::webview::PageLoadEvent::Finished
                || !first_load.swap(false, std::sync::atomic::Ordering::SeqCst)
            {
                return;
            }
            let webview = webview.clone();
            // Asking the plugin waits on the native side, which runs on this thread.
            std::thread::spawn(move || {
                let launched = webview.deep_link().get_current().ok().flatten().unwrap_or_default();
                let Some(page) = launched.first().and_then(|link| page_for(webview.config(), link)) else {
                    return;
                };
                if webview.url().ok().as_ref() != Some(&page) {
                    let _ = webview.navigate(page);
                }
            });
        })
        .build()
}

/// The app's page for a deep link: the link's path, query, and fragment on the app's server,
/// which is this machine's address under `laravel-mobile dev`.
#[cfg(mobile)]
fn page_for(config: &tauri::Config, link: &tauri::Url) -> Option<tauri::Url> {
    let window = config.app.windows.iter().find_map(|window| match &window.url {
        tauri::WebviewUrl::External(url) => Some(url.clone()),
        _ => None,
    });
    let mut page = window.or_else(|| match &config.build.frontend_dist {
        Some(tauri::utils::config::FrontendDist::Url(url)) => Some(url.clone()),
        _ => None,
    })?;
    // `acme://receipts/42` names the page in its host and path, an app link in its path alone.
    // Anything else, such as a shared `file://` URL, is not a page of the app.
    let path = match (link.scheme(), link.host_str()) {
        ("https", Some(host)) if LINK_HOSTS.iter().any(|allowed| allowed.eq_ignore_ascii_case(host)) => {
            link.path().to_owned()
        }
        (scheme, host) if SCHEMES.contains(&scheme) => match host {
            Some(host) => format!("/{host}{}", link.path()),
            None => link.path().to_owned(),
        },
        _ => return None,
    };
    page.set_path(&path);
    page.set_query(link.query());
    page.set_fragment(link.fragment());
    Some(page)
}
"#;

/// The link routing in `src/plugins.rs`. Hosts come from `server.url` and `server.allowed_hosts`.
const LINKS_RS: &str = r#"
/// The hosts whose pages open inside the app: `server.url`'s and `server.allowed_hosts`.
#[cfg(mobile)]
const HOSTS: &[&str] = &[HOSTS_PLACEHOLDER];

/// Keeps the app's own pages in the app and opens every other link with the system: other
/// websites in the browser, `mailto:` in the mail app, and `tel:` in the phone app.
#[cfg(mobile)]
fn links<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    use tauri::Manager as _;
    use tauri_plugin_opener::OpenerExt as _;

    tauri::plugin::Builder::new("laravel-mobile-links")
        .on_navigation(|webview, url| {
            if stays_in_app(webview, url) {
                return true;
            }
            // A link to an app link host opens its page here. Handed to the system, Android would
            // only send it straight back to this app.
            if let Some(page) = page_for(webview.config(), url) {
                let webview = webview.clone();
                std::thread::spawn(move || {
                    let _ = webview.navigate(page);
                });
                return false;
            }
            // Opening waits on the native side, which runs on this thread, so ask from another.
            let (app, url) = (webview.app_handle().clone(), url.to_string());
            std::thread::spawn(move || {
                let _ = app.opener().open_url(url, None::<&str>);
            });
            false
        })
        .build()
}

#[cfg(mobile)]
fn stays_in_app<R: tauri::Runtime>(webview: &tauri::Webview<R>, url: &tauri::Url) -> bool {
    use tauri::Manager as _;

    match url.scheme() {
        "http" | "https" => {}
        "about" | "blob" | "data" | "javascript" | "tauri" | "asset" => return true,
        _ => return false,
    }
    let Some(host) = url.host_str() else { return true };
    // `laravel-mobile dev` opens the window on this machine's address instead of `server.url`.
    let window_hosts = webview.config().app.windows.iter().filter_map(|window| match &window.url {
        tauri::WebviewUrl::External(start) => start.host_str(),
        _ => None,
    });
    host == "localhost"
        || host.ends_with(".localhost")
        || HOSTS.iter().copied().chain(window_hosts).any(|allowed| match allowed.strip_prefix("*.") {
            Some(domain) => host.strip_suffix(domain).is_some_and(|sub| sub.ends_with('.')),
            None => allowed.eq_ignore_ascii_case(host),
        })
}
"#;

/// `line` with `changes` added to the `android:configChanges` it sets, if it sets one.
fn with_config_changes(line: &str, changes: &[&str]) -> String {
    const ATTRIBUTE: &str = "android:configChanges=\"";
    let Some(start) = line.find(ATTRIBUTE).map(|at| at + ATTRIBUTE.len()) else { return line.to_owned() };
    let Some(end) = line[start..].find('"').map(|at| start + at) else { return line.to_owned() };
    let mut values: Vec<&str> = line[start..end].split('|').filter(|value| !value.is_empty()).collect();
    for change in changes {
        if !values.contains(change) {
            values.push(change);
        }
    }
    format!("{}{}{}", &line[..start], values.join("|"), &line[end..])
}

fn pretty(value: &Value) -> String {
    let mut text = serde_json::to_string_pretty(value).expect("JSON values always serialize");
    text.push('\n');
    text
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

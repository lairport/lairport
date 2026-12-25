//! The native files `lairport sync` writes from `lairport.toml`. Every function here is
//! pure, so `sync --check` can compare its output with the files on disk.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};
use url::Url;

use crate::plugins::cfg_attribute;
use crate::screens::KOTLIN_PLUGIN;
use crate::validate::{
    ACCESSED_API_PREFIX, DATA_TYPE_PREFIX, DEEP_LINK_ARGUMENT, LOWEST_WINDOW_HEIGHT, LOWEST_WINDOW_WIDTH,
    PURPOSE_PREFIX, whole_argument,
};
use crate::{Config, DESKTOPS, Os, PHONES, Plugin, Scope, ShellArg};

/// A file `lairport sync` writes, relative to `apps/native`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedFile {
    pub path: String,
    pub contents: String,
}

const ANDROID_BLOCK_START: &str =
    "<!-- lairport: permissions from lairport.toml. Edit lairport.toml, not this block. -->";
const ANDROID_BLOCK_END: &str = "<!-- end lairport -->";

/// The path of the Android manifest inside `apps/native`, once `cargo tauri android init` ran.
pub const ANDROID_MANIFEST: &str = "gen/android/app/src/main/AndroidManifest.xml";

/// The drawable Android shows notifications with, which `lairport sync` draws from the app icon.
pub const ANDROID_NOTIFICATION_ICON: &str = "ic_notification";

/// The Gradle build file of the Android app inside `apps/native`, once `cargo tauri android init` ran.
pub const ANDROID_GRADLE: &str = "gen/android/app/build.gradle.kts";

/// The Android project's top-level Gradle build file inside `apps/native`.
pub const ANDROID_ROOT_GRADLE: &str = "gen/android/build.gradle.kts";
pub const ANDROID_GRADLE_PROPERTIES: &str = "gen/android/gradle.properties";

/// Where `sync` copies the app's Firebase config for push notifications on Android.
pub const ANDROID_GOOGLE_SERVICES: &str = "gen/android/app/google-services.json";

/// The Google Services Gradle plugin, which reads `google-services.json` for Firebase.
const GOOGLE_SERVICES_CLASSPATH: &str =
    "        classpath(\"com.google.gms:google-services:4.6.0\") // lairport: push-notifications";

/// The APIs Apple asks a reason for that every iOS app uses: the shell stores the theme, Rust's
/// file code reads file dates, the dialog plugin reads those of a picked file, and the runtime
/// measures elapsed time.
const BASE_REASONS: [(&str, &str); 4] = [
    ("UserDefaults", "CA92.1"),
    ("FileTimestamp", "C617.1"),
    ("FileTimestamp", "3B52.1"),
    ("SystemBootTime", "35F9.1"),
];

/// The R8 rules file that `lairport sync` writes beside `app/build.gradle.kts`.
const ANDROID_PROGUARD_RULES: &str = "proguard-lairport.pro";
const GRADLE_BLOCK_START: &str = "// lairport: release signing. Written by `lairport sync`; do not edit.";
const GRADLE_BLOCK_END: &str = "// end lairport";
const GRADLE_IMPORT: &str = "import java.util.Properties";
/// How the block opens Android's settings. `android {` names a type that Android Gradle plugin 9
/// deprecates, and each use warns.
const ANDROID_EXTENSION: &str = "configure<com.android.build.api.dsl.ApplicationExtension>";
const ACTIVITY_BLOCK_START: &str =
    "// lairport: keep pages clear of the system bars and keyboard. Written by `lairport sync`; do not edit.";
const USER_AGENT_BLOCK_START: &str =
    "// lairport: mark requests from the app. Written by `lairport sync`; do not edit.";

/// The lines that open and close the blocks `sync` writes in Android project files. A line of the
/// app's own, such as `// lairport: keep this`, is neither.
const BLOCK_STARTS: [&str; 4] = [ANDROID_BLOCK_START, GRADLE_BLOCK_START, ACTIVITY_BLOCK_START, USER_AGENT_BLOCK_START];
const BLOCK_ENDS: [&str; 2] = [ANDROID_BLOCK_END, GRADLE_BLOCK_END];

/// Where `sync` patches the files that `cargo tauri android init` wrote.
const APPLICATION_TAG: &str = "<application";
const CONFIG_CHANGES: &str = "android:configChanges=\"";
const ACTIVITY_ON_CREATE: &str = "super.onCreate(savedInstanceState)";
const ACTIVITY_CLASS: &str = "class MainActivity : TauriActivity() {";
const STRING_KEYS: [&str; 2] = ["<string name=\"app_name\">", "<string name=\"main_activity_title\">"];
const ANDROID_PLUGIN_CLASSPATH: &str = "classpath(\"com.android.tools.build:gradle";

/// The feature that Tauri's manifest names itself, for Android TV.
const TV_FEATURE: &str = "android.software.leanback";

/// Whether a block that `sync` wrote in `contents`, an Android manifest, Gradle file or activity,
/// has lost its end line. Patching such a file would remove everything after the block's start.
pub fn unclosed_block(contents: &str) -> bool {
    let mut open = false;
    for line in contents.lines().map(str::trim) {
        if BLOCK_STARTS.contains(&line) {
            if open {
                return true;
            }
            open = true;
        } else if BLOCK_ENDS.contains(&line) {
            open = false;
        }
    }
    open
}

/// The lines of `contents`, an Android project file, outside the blocks that `sync` wrote.
fn outside_blocks(contents: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut in_block = false;
    for line in contents.lines() {
        match line.trim() {
            start if BLOCK_STARTS.contains(&start) => in_block = true,
            end if in_block && BLOCK_ENDS.contains(&end) => in_block = false,
            _ if !in_block => lines.push(line),
            _ => {}
        }
    }
    lines
}

/// The line of `MainActivity.kt` that opens the class.
fn opens_activity(line: &str) -> bool {
    line.contains("class MainActivity") && line.trim_end().ends_with('{')
}

/// The Android string resources `cargo tauri android init` wrote, inside `apps/native`.
pub const ANDROID_STRINGS: &str = "gen/android/app/src/main/res/values/strings.xml";

const BACKUP_RULES_HEADER: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- Generated by `lairport sync`: keeps the WebView's cookies and storage, which hold the login session, out of backups. -->\n";
/// What `sync` sets on `<application>`: the backup rules, and right to left support, without
/// which Android never mirrors the native header and tab bar for Arabic or Hebrew.
const APPLICATION_ATTRIBUTES: [&str; 4] = [
    r#"android:fullBackupContent="@xml/lairport_backup_rules""#,
    r#"android:dataExtractionRules="@xml/lairport_data_extraction_rules""#,
    r#"android:supportsRtl="true""#,
    // Android 13+ sends Back through OnBackInvokedCallback, which the app's dispatcher handles.
    r#"android:enableOnBackInvokedCallback="true""#,
];

/// Gradle settings `sync` keeps in `gen/android/gradle.properties`: Tauri's template uses DSL and
/// Java 8 settings, and project options, that the Android Gradle Plugin warns about on every build.
const GRADLE_PROPERTIES: [(&str, &str); 2] = [
    (
        "android.sync.suppressAgpWarnings",
        "DEPRECATED_DSL,JAVA_COMPILE_DEPRECATED_SOURCE_TARGET,UNSUPPORTED_PROJECT_OPTION_USE",
    ),
    ("android.javaCompile.suppressSourceTargetDeprecationWarning", "true"),
];

/// Environment variables that sign Android release builds, overriding the upload key file.
pub const ANDROID_SIGNING_ENV: [(&str, &str); 4] = [
    ("ANDROID_KEYSTORE", "storeFile"),
    ("ANDROID_KEYSTORE_PASSWORD", "storePassword"),
    ("ANDROID_KEY_ALIAS", "keyAlias"),
    ("ANDROID_KEY_PASSWORD", "keyPassword"),
];

/// The permission that lets the server's pages call the app's own Tauri commands. Tauri refuses
/// app commands from a remote origin unless a capability grants them by name.
const APP_COMMANDS_PERMISSION: &str = "allow-app-commands";
const APP_COMMANDS_PERMISSION_FILE: &str = "permissions/app-commands.toml";

/// A command's name, without the attributes before it, such as `#[cfg(desktop)] open_window`.
fn command_name(command: &str) -> &str {
    command.split_whitespace().next_back().unwrap_or_default()
}

/// The Tauri permission file that allows `commands`, which `tauri_build` reads from `permissions/`.
/// It is written without commands too: Tauri counts `server.url` as local, and lets local pages call
/// every command of an app that has no such file.
fn app_commands_permission(commands: &[&str]) -> String {
    // A command with one version for phones and one for the desktop is listed twice.
    let mut names: Vec<&str> = Vec::new();
    for name in commands.iter().map(|command| command_name(command)) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let list = names.iter().map(|name| format!("{name:?}")).collect::<Vec<_>>().join(", ");
    format!(
        "# Generated by `lairport sync` from the app's `generate_handler!` calls. Do not edit.\n\n\
         [[permission]]\n\
         identifier = \"{APP_COMMANDS_PERMISSION}\"\n\
         description = \"Lets the server's pages call the app's own commands.\"\n\
         commands.allow = [{list}]\n"
    )
}

/// The permission for the native side of `@lairport/core`, such as the share sheet.
const LAIRPORT_PERMISSION: &str = "lairport:default";

/// The permission for `native.files.move`, `.copy`, `.list`, and `.delete`, and for where
/// `.download` saves.
const FILES_PERMISSION: &str = "lairport-files:default";

/// What the app says when a visit from a native screen fails, by its HTTP status. 0 means that no
/// answer came, 419 that the CSRF token was refused, and none is any other status.
const VISIT_FAILURES: [(Option<u16>, &str); 6] = [
    (Some(0), "Couldn't reach the server. Your changes are still here, so try again."),
    (Some(409), "This is still being sent. Wait a moment."),
    (Some(413), "That file is too large to send."),
    (Some(419), "This page had expired. Try again."),
    (Some(429), "Too many attempts. Wait a moment, then try again."),
    (None, "Something went wrong on the server. Try again."),
];

/// The commands of Tauri itself that `@lairport/core` calls, and `core:resources:allow-close`, which
/// `@tauri-apps/plugin-store` calls. `core:default` would allow far more.
const CORE_PERMISSIONS: [&str; 4] = [
    "core:event:allow-listen",
    "core:event:allow-unlisten",
    "core:path:allow-resolve-directory",
    "core:resources:allow-close",
];

/// What Tauri's own scripts call in the desktop window: the shortcut that opens the inspector in
/// a debug build, `window.print()` on macOS, and the zoom keys.
const DESKTOP_CORE_PERMISSIONS: [&str; 3] =
    ["core:webview:allow-internal-toggle-devtools", "core:webview:allow-print", "core:webview:allow-set-webview-zoom"];

/// `build.rs`, which declares the commands of the app's own `lairport` plugin so Tauri lets
/// the server's pages call them.
const BUILD_RS: &str = r###"// @generated by `lairport sync`. Do not edit.

/// The commands of `@lairport/core`'s native side. `register_listener` lets pages hear the app
/// leave the screen and come back.
const COMMANDS: &[&str] = &[
    "share",
    "device_secure",
    "title",
    "page_dialog",
    "set_theme",
    "visiting",
    "page",
    "visit_progress",
    "visit_failed",
    "form_queued",
    "forget_pages",
    "reset_navigation",
    "toast",
    "action_sheet",
    "lock_orientation",
    "register_listener",
    "local_network",
    "connect_bars",
    "message_dialog",
    "scanner_cancel_button",
    "haptic",
    "keep_awake",
    "header_actions",
    "open_server",
    "server_opened",
];

/// The commands of the connect page alone, which `capabilities/connect.json` gives it.
const FOR_CONNECT_PAGE: &[&str] = &["open_server", "server_opened"];

fn main() {
    let commands = COMMANDS.iter();
    let for_pages = commands.filter(|name| !FOR_CONNECT_PAGE.contains(name));
    let for_pages = for_pages.map(|command| format!("allow-{}", command.replace('_', "-")));
    let for_pages = tauri_build::DefaultPermissionRule::Allow(for_pages.collect());
    let lairport = tauri_build::InlinedPlugin::new();
    let lairport = lairport.commands(COMMANDS).default_permission(for_pages);
    // `native.files.move`, `.copy`, `.list`, and `.delete`, inside the app's own folders.
    let files = tauri_build::InlinedPlugin::new()
        .commands(&["move_file", "copy_file", "list", "delete_file"])
        .default_permission(tauri_build::DefaultPermissionRule::AllowAllCommands);
    let plugins = tauri_build::Attributes::new().plugin("lairport", lairport);
    let plugins = plugins.plugin("lairport-files", files);
    tauri_build::try_build(plugins).expect("failed to run tauri-build");

    #[cfg(target_os = "macos")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("ios") {
        link_ios_plugin();
    }
}

/// The result, or a build error that says what went wrong and with which file.
#[cfg(target_os = "macos")]
fn need<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|error| panic!("{what}: {error}"))
}

/// Builds `ios/LairportPlugin.swift` as a Swift package next to Tauri's own, as a Tauri
/// plugin crate would, and links it into the app.
#[cfg(target_os = "macos")]
fn link_ios_plugin() {
    use std::path::{Path, PathBuf};

    fn copy(from: &Path, to: &Path) {
        let skipped = [".build", "Package.resolved", "Tests"];
        let created = std::fs::create_dir_all(to);
        need(created, &format!("cannot create {}", to.display()));
        let entries = std::fs::read_dir(from);
        for entry in need(entries, &format!("cannot read {}", from.display())).flatten() {
            let name = entry.file_name();
            if skipped.iter().any(|skip| name == *skip) {
                continue;
            }
            let path = entry.path();
            let kind = entry.file_type();
            let kind = need(kind, &format!("cannot read {}", path.display()));
            if kind.is_dir() {
                copy(&path, &to.join(&name));
            } else {
                let copied = std::fs::copy(&path, to.join(&name));
                need(copied, &format!("cannot copy {}", path.display()));
            }
        }
    }

    println!("cargo:rerun-if-changed=ios/LairportPlugin.swift");
    println!("cargo:rerun-if-changed=ios/LairportScreens.swift");
    println!("cargo:rerun-if-changed=ios/Screens");
    let out = need(
        std::env::var("OUT_DIR"),
        "Cargo did not set OUT_DIR for apps/native/build.rs",
    );
    let package = PathBuf::from(out).join("lairport-ios");
    let library = need(
        std::env::var("DEP_TAURI_IOS_LIBRARY_PATH"),
        "this version of Tauri did not say where its iOS library is; run `cargo update -p tauri`, then `lairport doctor`",
    );
    copy(Path::new(&library), &package.join("tauri-api"));
    let sources = package.join("Sources/lairport");
    let _ = std::fs::remove_dir_all(&sources);
    let created = std::fs::create_dir_all(&sources);
    need(created, &format!("cannot create {}", sources.display()));
    let copy_swift = |file: &str| {
        let hint = "run `lairport sync` to write it again";
        let copied = std::fs::copy(format!("ios/{file}"), sources.join(file));
        need(copied, &format!("cannot copy ios/{file}; {hint}"));
    };
    copy_swift("LairportPlugin.swift");
    // The app's own SwiftUI screens, for `presentation = "native"` pages, and their host. SwiftUI
    // as the screens use it needs iOS 15, which Swift tools 5.5 can name.
    let screens = Path::new("ios/Screens");
    if screens.is_dir() {
        copy_swift("LairportScreens.swift");
        copy(screens, &sources.join("Screens"));
    }
    let mut manifest = PACKAGE_SWIFT.to_owned();
    if screens.is_dir() {
        manifest = manifest.replace("swift-tools-version:5.3", "swift-tools-version:5.5");
        manifest = manifest.replace(".iOS(.v13)", ".iOS(.v15)");
    }
    let path = package.join("Package.swift");
    let written = std::fs::write(&path, manifest);
    need(written, &format!("cannot write {}", path.display()));
    tauri_utils::build::link_apple_library("lairport", &package);
}

#[cfg(target_os = "macos")]
const PACKAGE_SWIFT: &str = r##"// swift-tools-version:5.3
import PackageDescription

let package = Package(
    name: "lairport",
    platforms: [.macOS(.v10_13), .iOS(.v13)],
    products: [.library(name: "lairport", type: .static, targets: ["lairport"])],
    dependencies: [.package(name: "Tauri", path: "tauri-api")],
    targets: [.target(name: "lairport", dependencies: [.byName(name: "Tauri")], path: "Sources/lairport")]
)
"##;
"###;

/// The native iOS side of the app, which `build.rs` builds and links.
pub const IOS_PLUGIN_PATH: &str = "ios/LairportPlugin.swift";

// The app's own Swift screens compile in the same module, so every type here has the prefix
// `Lairport`, which leaves names such as `Tab` to the developer.
// Three of its commands stand in for Tauri's plugins, and `LairportLoadFailures` for WRY.
// `haptic`: Upstream: https://github.com/tauri-apps/plugins-workspace/issues/2471. Remove when the
// haptics plugin makes its generators on the main thread.
// `messageDialog`: Upstream: https://github.com/tauri-apps/plugins-workspace/issues/3237. Remove
// when the dialog plugin answers without a view controller.
// `scannerCancelButton`: Upstream: https://github.com/tauri-apps/plugins-workspace/issues/3348.
// Remove when a windowed scan answers on iOS.
// `LairportLoadFailures`: Upstream: https://github.com/tauri-apps/wry/pull/1993. Remove when WRY
// reports failed page loads. It passes on every method it doesn't have. Each one it has must call
// WRY's too, so when WRY's navigation delegate gains a method, look for it here.
// Iframes: Upstream: https://github.com/tauri-apps/wry/pull/1992. Remove when WRY says which frame
// navigates.
const IOS_PLUGIN: &str = r##"// @generated by `lairport sync` from lairport.toml. Do not edit.
import CryptoKit
import Tauri
import UIKit
import WebKit

/// A tab from `[[tabs]]`, or a link from `[[menu]]`, in lairport.toml.
struct LairportTab {
    let title: String
    let path: String
    let symbol: String
}

/// The app's own texts and titles in other languages, by lowercase language tag and then by the
/// English text, from the app's `lang/*.json`.
private let lairportTranslations: [String: [String: String]] = TRANSLATIONS

/// The translations for the language that iOS chose from the app's, so that the text agrees with
/// iOS's own controls and the layout's direction: the exact one, then the same without its script,
/// such as `zh-cn` for `zh-hans-cn`, then ever shorter ones.
private let lairportTexts: [String: String] = {
    let tag = (Bundle.main.preferredLocalizations.first ?? "en").lowercased()
    let parts = tag.components(separatedBy: "-")
    let shorter = parts.indices.reversed().map { parts[...$0].joined(separator: "-") }
    let tags = [tag, "\(parts[0])-\(parts[parts.count - 1])"] + shorter
    return tags.compactMap { lairportTranslations[$0] }.first ?? [:]
}()

/// `text`, which is English, in the language iOS chose when the app has it.
func lairportText(_ text: String) -> String { lairportTexts[text] ?? text }

/// A rule from `[[rules]]` in lairport.toml. A page takes each setting from the last matching rule
/// that sets it, so `nil` leaves it to the rules before.
struct LairportRule {
    let patterns: [String]
    let pullToRefresh: Bool?
    let header: Bool?
    let largeTitle: Bool?
    /// `push`, `modal`, or `native`.
    let presentation: String?
    let saveOffline: Bool?

    var modal: Bool { presentation == "modal" }
    var native: Bool { presentation == "native" }
}

/// The patterns this phone can read. A bad one is logged and matches no page, and the rest of its
/// rule stays.
func lairportPatterns(_ patterns: [String]) -> [String] {
    patterns.filter { pattern in
        do {
            _ = try NSRegularExpression(pattern: pattern)
            return true
        } catch {
            NSLog("%@", "Lairport skips the pattern `\(pattern)` in [[rules]], because iOS can't read it.")
            return false
        }
    }
}

/// The rules in a server's path-configuration.json, or nil when they can't stand in for the
/// built-in ones: the first rule must match every page with `.*` and set every key, as the
/// built-in first rule does.
func lairportRules(_ data: Data) -> [LairportRule]? {
    guard let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
        json["version"] as? Int == 1, let list = json["rules"] as? [[String: Any]] else { return nil }
    var parsed: [LairportRule] = []
    for rule in list {
        guard let patterns = rule["patterns"] as? [String] else { return nil }
        let properties = rule["properties"] as? [String: Any] ?? [:]
        parsed.append(LairportRule(
            patterns: lairportPatterns(patterns), pullToRefresh: properties["pull_to_refresh"] as? Bool, header: properties["header"] as? Bool,
            largeTitle: properties["large_title"] as? Bool, presentation: properties["presentation"] as? String,
            saveOffline: properties["save_offline"] as? Bool))
    }
    guard let first = parsed.first, first.patterns.contains(".*"), first.pullToRefresh != nil, first.header != nil, first.presentation != nil else { return nil }
    return parsed
}

class LairportVisitArgs: Decodable {
    let url: String
    /// Whether the visit is a step to a new page, not a tab, a reload, or a page that replaces this one.
    let animate: Bool?
}

/// How a page looked as the user left it, and the look of the app at that time.
struct LairportPicture {
    let page: URL
    let view: UIView
    let size: CGSize
    let style: UIUserInterfaceStyle
}

/// A step from `page` to a new page, or to the one before it.
struct LairportTurn {
    let page: URL
    /// The page Back returns to, or nil for a new page.
    let back: URL?
    /// `page` as it looked, or for a swipe the page under it.
    let picture: UIView
    var swiped = false
    /// For a swipe, whether the page under it has drawn, and whether `page` has left the screen.
    var drew = false
    var out = false
}

class LairportPageArgs: Decodable {
    let signedOut: Bool?
    let userChanged: Bool?
    /// Who the page named with `native.offline.as()`: an ID, `NSNull` for nobody, or none when it named
    /// no one.
    let owner: Any?

    private enum CodingKeys: String, CodingKey {
        case signedOut, userChanged, owner
    }

    required init(from decoder: Decoder) throws {
        let values = try decoder.container(keyedBy: CodingKeys.self)
        signedOut = try values.decodeIfPresent(Bool.self, forKey: .signedOut)
        userChanged = try values.decodeIfPresent(Bool.self, forKey: .userChanged)
        if let name = try values.decodeIfPresent(String.self, forKey: .owner) {
            owner = name
        } else if values.contains(.owner) {
            owner = NSNull()
        } else {
            owner = nil
        }
    }
}

class LairportVisitProgressArgs: Decodable {
    /// `page`, `form`, or `more`, for the next rows of a list.
    let kind: String
    let running: Bool
    let percent: Int?
}

class LairportVisitFailedArgs: Decodable {
    /// The HTTP status, or 0 when no answer came.
    let status: Int
    /// `expired` when the server refused the form's CSRF token.
    let reason: String?
}

class LairportFormQueuedArgs: Decodable {
    let saved: Bool
}

/// What a native screen asks of the app: open a page, send a form, or go back. Each goes through
/// the WebView, as the page's own links and forms do.
struct LairportScreenActions {
    /// The page's address, whether it replaces this one in the history, and whether it keeps the
    /// page's state.
    let visit: (String, Bool, Bool) -> Void
    /// The form's address, its data and files as JSON, and whether the page that answers replaces
    /// this one in the history.
    let post: (String, String, String, Bool) -> Void
    let back: () -> Void
    /// Loads these props again, or all of them when the list is empty, as pull to refresh does.
    let reload: ([String]) -> Void
    /// Adds the next page of this `inertia::scroll` prop to its rows.
    let loadMore: (String) -> Void
    /// Shows this page as a web page until the user leaves it.
    let showWebPage: () -> Void
    /// Deletes the pages kept for offline.
    let forgetPages: () -> Void
    /// Says why a form can't be sent, by the HTTP status a server would answer.
    let fail: (Int) -> Void
    /// The app's Appearance setting, `light`, `dark`, or `system`, and a way to change it.
    let theme: () -> String
    let setTheme: (String) -> Void
}

/// The app's own screens, which `LairportScreens.swift` draws when apps/native/ios/Screens has them.
protocol LairportScreenHost: AnyObject {
    /// Draws the screen for `page`, an Inertia page object as JSON, over the WebView, or returns
    /// false when the app has no screen for its component. `saved` is a page kept from an earlier
    /// visit, shown while the server can't be reached.
    /// `refreshable` is the page's `pull_to_refresh`.
    func show(over webview: WKWebView, page: Data, saved: Bool, refreshable: Bool, actions: LairportScreenActions) -> Bool
    func hide()
    /// The user came to another page. Going `back` shows its screen where the user left it, and with
    /// `keepState` the next screen keeps this one's state when both draw the same component.
    func arrive(back: Bool, keepState: Bool)
    /// Drops the state of every screen, for another user or server.
    func forgetStates()
    /// Shows whether a visit of this `kind` runs: `page`, `form`, or `more`. `percent` is how much of a
    /// form's files is sent.
    func progress(kind: String, running: Bool, percent: Int?)
    /// Tells the screen why its visit or form failed, because the app's own message can be under a
    /// dialog.
    func fail(_ message: String)
    /// Ends all that shows a visit or a pull on its way.
    func endVisit()
    /// The view the screens draw in, which moves with the page.
    var view: UIView? { get }
}

class LairportThemeArgs: Decodable {
    let theme: String
}

class LairportToastArgs: Decodable {
    let message: String
    let duration: String?
}

struct LairportSheetAction: Decodable {
    let label: String
    let destructive: Bool?
}

class LairportActionSheetArgs: Decodable {
    let title: String?
    let message: String?
    let actions: [LairportSheetAction]
    let cancelLabel: String?
}

class LairportOrientationArgs: Decodable {
    let orientation: String?
}

class LairportMessageDialogArgs: Decodable {
    let title: String?
    let message: String
    let okLabel: String?
    let cancelLabel: String?
}

/// A dialog's one answer. UIKit can close a dialog, or never show it, without running any of its
/// actions, and the page still waits. The actions hold this, so it goes with them, and `closed`
/// answers then.
class LairportDialogAnswer {
    private var closed: (() -> Void)?

    init(closed: @escaping () -> Void) {
        self.closed = closed
    }

    func give(_ answer: () -> Void) {
        guard closed != nil else { return }
        closed = nil
        answer()
    }

    deinit { closed?() }
}

class LairportScannerCancelButtonArgs: Decodable {
    let visible: Bool
}

class LairportHapticArgs: Decodable {
    /// `impact`, `notification`, or `selection`.
    let kind: String
    /// For `impact`, how hard: `light`, `medium`, `heavy`, `soft`, or `rigid`. For `notification`,
    /// `success`, `warning`, or `error`.
    let style: String?
}

class LairportKeepAwakeArgs: Decodable {
    let on: Bool
}

/// A button or menu item of the page's `<NativeHeader>`.
struct LairportHeaderItem: Decodable {
    let id: String
    let label: String
    /// A built-in icon's name, as in `[[tabs]]`.
    let icon: String?
    let disabled: Bool?
    let destructive: Bool?
}

class LairportHeaderActionsArgs: Decodable {
    /// The page the items are for.
    let url: String
    let actions: [LairportHeaderItem]
    let menu: [LairportHeaderItem]
}

class LairportServerOpenedArgs: Decodable {
    let addresses: [String]
}

// Xcode 16's SDK marks the handler with the main actor, and WebKit finds the method only when its
// type is the SDK's.
#if compiler(>=6.0)
typealias LairportNavigationAnswer = @MainActor (WKNavigationActionPolicy) -> Void
typealias LairportResponseAnswer = @MainActor (WKNavigationResponsePolicy) -> Void
#else
typealias LairportNavigationAnswer = (WKNavigationActionPolicy) -> Void
typealias LairportResponseAnswer = (WKNavigationResponsePolicy) -> Void
#endif

/// Hears the WebView's failed loads and new pages alongside Tauri's own navigation handling, which
/// it passes everything else to. A page that can't load shows the offline page, which returns to it
/// once its server answers.
final class LairportLoadFailures: NSObject, WKNavigationDelegate {
    private let tauri: WKNavigationDelegate?
    private let started: () -> Void
    private let finished: () -> Void
    private let left: () -> Void
    private var committed = false
    // Whether the page that is loading answers a form, which can't be asked for again by its address.
    private var answersForm = false
    // The page a proxy or a stopped server answered with a 502, 503, or 504, until it finishes.
    private var busy: URL?

    /// `started` runs as a new page shows, `finished` once it has loaded, and `left` when the page
    /// on screen opens another one with a full load.
    init(tauri: WKNavigationDelegate?, started: @escaping () -> Void, finished: @escaping () -> Void, left: @escaping () -> Void) {
        self.tauri = tauri
        self.started = started
        self.finished = finished
        self.left = left
    }

    // The offline page's address, standing in for `url`. Its `reason` picks the text it shows.
    private func offlinePage(for url: URL, reason: String) -> String {
        var allowed = CharacterSet.alphanumerics
        allowed.insert(charactersIn: "-._~")
        let to = url.absoluteString.addingPercentEncoding(withAllowedCharacters: allowed) ?? ""
        return "lairport://localhost/?to=\(to)&reason=\(reason)"
    }

    // Tauri hears only a load's address, not its frame, so it would open an iframe's page in the
    // browser. A page in an iframe loads in place, and still can't call native code: that goes by
    // the frame's own address.
    func webView(_ webView: WKWebView, decidePolicyFor navigationAction: WKNavigationAction, decisionHandler: @escaping LairportNavigationAnswer) {
        let scheme = navigationAction.request.url?.scheme?.lowercased() ?? ""
        if let frame = navigationAction.targetFrame, !frame.isMainFrame, !navigationAction.shouldPerformDownload,
            ["http", "https", "about", "data", "blob"].contains(scheme) {
            return decisionHandler(.allow)
        }
        if navigationAction.targetFrame?.isMainFrame == true {
            answersForm = (navigationAction.request.httpMethod ?? "GET") != "GET"
            busy = nil
            // Before the first page shows, this is that page or one it redirects to.
            if committed { left() }
        }
        let asked: Void? = tauri?.webView?(webView, decidePolicyFor: navigationAction, decisionHandler: decisionHandler)
        if asked == nil {
            decisionHandler(.allow)
        }
    }

    func webView(_ webView: WKWebView, decidePolicyFor navigationResponse: WKNavigationResponse, decisionHandler: @escaping LairportResponseAnswer) {
        if navigationResponse.isForMainFrame {
            let status = (navigationResponse.response as? HTTPURLResponse)?.statusCode ?? 200
            busy = !answersForm && (502...504).contains(status) ? navigationResponse.response.url : nil
        }
        let asked: Void? = tauri?.webView?(webView, decidePolicyFor: navigationResponse, decisionHandler: decisionHandler)
        if asked == nil {
            decisionHandler(.allow)
        }
    }

    // A 503 with an Inertia page is the app's own error page, so it stays.
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        tauri?.webView?(webView, didFinish: navigation)
        guard let url = busy else { return finished() }
        busy = nil
        let page = offlinePage(for: url, reason: "busy")
        let script = "(() => { if (document.querySelector('script[data-page]')) return false; location.replace('\(page)'); return true; })()"
        webView.evaluateJavaScript(script) { [weak self] left, _ in
            if (left as? Bool) != true { self?.finished() }
        }
    }

    // A full load replaced the page, which Inertia's visits don't.
    func webView(_ webView: WKWebView, didCommit navigation: WKNavigation!) {
        tauri?.webView?(webView, didCommit: navigation)
        committed = true
        started()
    }

    override func responds(to selector: Selector!) -> Bool {
        super.responds(to: selector) || (tauri?.responds(to: selector) ?? false)
    }

    override func forwardingTarget(for selector: Selector!) -> Any? {
        tauri?.responds(to: selector) == true ? tauri : nil
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        tauri?.webView?(webView, didFailProvisionalNavigation: navigation, withError: error)
        // WebKit reports a download, or a link that opened in the browser, in its own domain, and a
        // load another one replaced as cancelled. Neither is a page that failed.
        let error = error as NSError
        guard error.domain == NSURLErrorDomain, error.code != NSURLErrorCancelled,
            let url = error.userInfo[NSURLErrorFailingURLErrorKey] as? URL,
            ["http", "https"].contains(url.scheme ?? "") else { return }
        let certificate = [
            NSURLErrorSecureConnectionFailed, NSURLErrorServerCertificateHasBadDate, NSURLErrorServerCertificateUntrusted,
            NSURLErrorServerCertificateHasUnknownRoot, NSURLErrorServerCertificateNotYetValid,
            NSURLErrorClientCertificateRejected, NSURLErrorClientCertificateRequired,
        ]
        // The server answered, and its answer is no page, whatever the connection.
        let broken = [
            NSURLErrorHTTPTooManyRedirects, NSURLErrorRedirectToNonExistentLocation, NSURLErrorBadServerResponse,
            NSURLErrorCannotDecodeRawData, NSURLErrorCannotDecodeContentData, NSURLErrorCannotParseResponse,
            NSURLErrorAppTransportSecurityRequiresSecureConnection,
        ]
        NSLog("%@", "Lairport: The page \(url.path) can't open: \(error.localizedDescription)")
        let reason = certificate.contains(error.code) ? "secure" : broken.contains(error.code) ? "failed" : "offline"
        if let page = URL(string: offlinePage(for: url, reason: reason)) {
            webView.load(URLRequest(url: page))
        }
    }
}

class LairportPlugin: Plugin, UITabBarDelegate, UINavigationBarDelegate, UIAdaptivePresentationControllerDelegate, UIGestureRecognizerDelegate {
    private let tabs: [LairportTab] = [
        TABS
    ]
    private let links: [LairportTab] = [
        MENU
    ]
    // Replaced by the server's own rules once they arrive, so a deploy changes them without a new build.
    private let builtInRules: [LairportRule] = [
        LairportRule(patterns: [".*"], pullToRefresh: true, header: true, largeTitle: false, presentation: "push", saveOffline: false),
        RULES
    ]
    private lazy var rules: [LairportRule] = builtInRules
    private let hasHeader = HAS_HEADER
    // The app opens on its connect page and picks its server there: Preview and development builds.
    private let picksServer = PICKS_SERVER
    // `server.url`, and `server.next_url` while the site moves there.
    private let serverAddresses: [String] = [SERVER_ADDRESSES]
    // Folders of the app's plugins, in Application Support, that backups leave out.
    private let backupExcludes: [String] = [BACKUP_EXCLUDES]
    // `haptics = true` under [plugins].
    private let hasHaptics = HAS_HAPTICS
    private weak var webview: WKWebView?
    private let header = UINavigationBar()
    private let headerItem = UINavigationItem()
    // The header menu's own items: `[[menu]]`, and "Change server".
    private var menuItems: [UIMenuElement] = []
    // The SF Symbol of each built-in icon, for the page's own buttons.
    private let symbols: [String: String] = [
        ICONS
    ]
    // The buttons of the page's `<NativeHeader>`, until a full load replaces the page.
    private var pageButtons: LairportHeaderActionsArgs?
    // Whether the page is another allowed host's, which gets neither the menu nor buttons.
    private var onOtherHost = false
    private let tabBar = UITabBar()
    private let refresh = UIRefreshControl()
    private var observers: [NSKeyValueObservation] = []
    // The page a tab tap landed on, after any redirect, such as /settings/profile for /settings.
    private var tabLanding: URL?
    private var tabTapped = false
    // The tab the page is under, and each tab's stack of pages. Tapping a tab opens the top of its
    // stack again.
    private var currentTab: Int?
    private var stacks: [Int: [URL]] = [:]
    // The tab of the last page in the history. While a full load is on its way, `currentTab` is the
    // new page's already.
    private var lastTab: Int?
    // The last page shown and its place in the WebView's history, which tell a page that replaced
    // it from one that came after it.
    private var lastPage: (index: Int, url: URL)?
    // The app's own server, which its tabs and menu open on: `server.url`, this machine under
    // `dev`, or the one picked on the connect page. A page of another allowed host is not under a tab.
    private var appOrigin: URL?
    // The addresses of the server picked on the connect page, the one the user picked first. Its
    // first page can be another host's, such as a login provider's that it sends guests to.
    private var pickedAddresses: [String] = []
    private var pickedServer: URL? { pickedAddresses.first.flatMap { URL(string: $0) } }
    // Route parameters such as `household` in /{household}/lists, from the pages seen so far.
    private var routeValues: [String: String] = [:]
    // A page from a `presentation = "modal"` rule opens in a sheet, over a picture of the page
    // before it, taken as `@lairport/core` starts the visit.
    private var sheet: UINavigationController?
    private var backdrop: UIView?
    private var nextBackdrop: (path: String, picture: UIView)?
    private var loadFailures: LairportLoadFailures?
    // A swipe from the edge goes back, with or without `[header]`. WebKit's own gesture skips history
    // entries, the tabs' stacks, and the page's `native.app.onBack` handlers.
    private let swipe = UIScreenEdgePanGestureRecognizer()
    // The last pages the user left, which show under the page as a swipe moves it. One can take
    // 12 MB, so only five stay.
    private var pictures: [LairportPicture] = []
    // The step to another page that is on its way, and the picture on screen for it.
    private var turn: LairportTurn?
    private var cover: UIView?
    private var coverDeadline: DispatchWorkItem?
    private var onTabPage = false
    private var keyboardOpen = false
    private var toTop: NSLayoutConstraint?
    private var belowHeader: NSLayoutConstraint?
    private var aboveTabBar: NSLayoutConstraint?
    private var toBottom: NSLayoutConstraint?
    // The app's own screens for `presentation = "native"` pages, from apps/native/ios/Screens.
    private let screens: LairportScreenHost? = SCREENS
    private var screenShown = false
    // What shows that a page is on its way, and the wait before it.
    private var loadingSign: UIView?
    private var loadingWait: DispatchWorkItem?
    // The page a screen asked to show as a web page, until the user leaves it, as `decoded` gives it.
    private var webPage: String?
    // The ID of the user the saved page on screen was for, who owns a form sent from it.
    private var savedUser: Any?
    // Why a visit failed while the page object before it was still on its way to the screen, such as
    // for an expired form, whose new props come first. That page would empty `navigator.failure`.
    private var lateFailure: String?
    // Who the page on screen named with `native.offline.as()`, as `LairportPageArgs` gives it.
    private var namedOwner: Any?
    // The key of a saved page that keeps `namedOwner`.
    private let pageOwnerKey = "lairportOwner"
    // The last page and its place in the WebView's history, which tell a screen how the user came to it.
    private var arrived: (index: Int, url: URL)?
    // The page that Back opens with a visit, when the history has another one behind this.
    private var backTo: URL?
    // Whether the screen's last visit keeps its state.
    private var keepsState = false
    // The page whose screen the hidden web page waits for, or that shows as it is for want of one.
    private var awaited: URL?
    private var revealLimit: DispatchWorkItem?
    // The page the app was on when the system closed it, until the first page has loaded.
    private var pageToReopen: URL?
    // Whether the last page was for a signed-out user.
    private var guest = false
    // Saved pages are written, read, and deleted in turn.
    private let pageQueue = DispatchQueue(label: "lairport.pages", qos: .utility)
    // How often the saved pages were forgotten, so a page read before a logout isn't saved after it.
    private var timesForgotten = 0

    override func load(webview: WKWebView) {
        self.webview = webview
        excludeFromBackups()
        pageQueue.async { self.dropOldPages() }
        loadFailures = LairportLoadFailures(tauri: webview.navigationDelegate, started: { [weak self] in
            // The page that asked for these is gone, and the new one can't take them back.
            UIApplication.shared.isIdleTimerDisabled = false
            self?.hideScannerCancel()
            self?.pageButtons = nil
            self?.drawButtons()
            // The page that would say how a screen's visit ends is gone too.
            if self?.screenShown == true { self?.endVisit() }
            // A full load has no motion, but a swipe's picture stays until the page has loaded.
            if self?.turn?.swiped != true { self?.endMotion() }
            // The page is in the history now, so it goes on its tab's stack.
            DispatchQueue.main.async { self?.follow() }
        }, finished: { [weak self] in
            self?.pageDrew()
            self?.reopenPage()
        }, left: { [weak self] in
            // A page the user or a tapped notification opens wins over the last one.
            self?.pageToReopen = nil
        })
        webview.navigationDelegate = loadFailures
        takeRememberedPage()
        // The start page is on its way with the text in tauri.ios.conf.json, which is the same for
        // every device. From here on, the server hears this one's.
        webview.customUserAgent = userAgent
        scaleText()
        NotificationCenter.default.addObserver(
            self, selector: #selector(scaleText), name: UIContentSizeCategory.didChangeNotification, object: nil)
        // The window exists once the WebView is in it, on the next turn of the main loop.
        DispatchQueue.main.async { self.applyTheme() }

        refresh.addTarget(self, action: #selector(pulled), for: .valueChanged)
        swipe.addTarget(self, action: #selector(swiped))
        swipe.edges = rightToLeft ? .right : .left
        swipe.delegate = self
        // Around the page rather than on it, so it works over a native screen too.
        webview.superview?.addGestureRecognizer(swipe)
        NotificationCenter.default.addObserver(
            self, selector: #selector(forgetPictures), name: UIApplication.didReceiveMemoryWarningNotification, object: nil)
        // The keyboard covers the tab bar rather than the page sitting above both.
        NotificationCenter.default.addObserver(
            self, selector: #selector(keyboardShown), name: UIResponder.keyboardWillShowNotification, object: nil)
        NotificationCenter.default.addObserver(
            self, selector: #selector(keyboardHidden), name: UIResponder.keyboardWillHideNotification, object: nil)
        // `native.app.onPause` and `onResume`: the app leaving the screen and coming back.
        NotificationCenter.default.addObserver(
            self, selector: #selector(paused), name: UIApplication.didEnterBackgroundNotification, object: nil)
        NotificationCenter.default.addObserver(
            self, selector: #selector(resumed), name: UIApplication.willEnterForegroundNotification, object: nil)
        if hasHeader || !tabs.isEmpty, let parent = webview.superview {
            layOut(webview, in: parent)
        }
        // Each visit, including Inertia's, selects its tab and applies its rule.
        observers.append(webview.observe(\.url) { [weak self] _, _ in
            DispatchQueue.main.async { self?.follow() }
        })
        observers.append(webview.observe(\.canGoBack) { [weak self] _, _ in
            DispatchQueue.main.async { self?.follow() }
        })
        // The header shows the page's `<Head title>`, which Inertia sets after each visit.
        observers.append(webview.observe(\.title) { [weak self] webview, _ in
            DispatchQueue.main.async {
                self?.headerItem.title = webview.title
                self?.sheet?.topViewController?.title = webview.title
            }
        })
        observers.append(webview.observe(\.isLoading) { [weak self] webview, _ in
            if !webview.isLoading {
                DispatchQueue.main.async {
                    self?.refresh.endRefreshing()
                    self?.tabTapped = false
                    // The page that loaded is now the one on screen, such as a server's first page
                    // after the connect page, whose address arrived before it did.
                    self?.follow()
                }
            }
        })
        follow()
    }

    // What WebKit says on this device, which it tells only a page, with the app's marker, so the
    // server can tell the app from a browser. On an iPad, WebKit says it's a Mac.
    private var userAgent: String {
        let version = UIDevice.current.systemVersion.replacingOccurrences(of: ".", with: "_")
        let system = UIDevice.current.userInterfaceIdiom == .pad
            ? "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)"
            : "Mozilla/5.0 (iPhone; CPU iPhone OS \(version) like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Mobile/15E148"
        return "\(system) MARKER"
    }

    // The text size from the phone's settings, which WebKit leaves out of web pages. It grows the
    // text and not the layout, as on Android. The page's styles get it as `--lairport-text-scale`.
    // Most iPads show a page as a Mac does, where WebKit ignores the percentage, so there only the
    // page's own styles can grow the text.
    @objc private func scaleText() {
        guard let webview = webview else { return }
        let size = UITraitCollection(preferredContentSizeCategory: UIApplication.shared.preferredContentSizeCategory)
        let scaled = UIFontMetrics(forTextStyle: .body).scaledValue(for: 16, compatibleWith: size) / 16
        let percent = Int((min(max(scaled, 0.8), 2) * 100).rounded())
        let script = """
            (style => {
                style.setProperty('-webkit-text-size-adjust', '\(percent)%');
                style.setProperty('--lairport-text-scale', '\(Double(percent) / 100)');
            })(document.documentElement.style)
            """
        // The page on screen, and each later one before it draws. WebKit can't take one script back,
        // so the scripts of earlier sizes still run, before this one.
        webview.evaluateJavaScript(script)
        webview.configuration.userContentController.addUserScript(
            WKUserScript(source: script, injectionTime: .atDocumentStart, forMainFrameOnly: false))
    }

    // The header sits above the page and the tab bar under it. The header hides on pages whose
    // rule says `header = false`, and the tab bar on pages under no tab, such as the login page.
    private func layOut(_ webview: WKWebView, in parent: UIView) {
        var constraints: [NSLayoutConstraint] = []
        if hasHeader {
            // In the splash screen's colors, in dark mode too, reaching up behind the status bar.
            let appearance = UINavigationBarAppearance()
            appearance.configureWithOpaqueBackground()
            appearance.backgroundColor = UIColor { $0.userInterfaceStyle == .dark ? DARK_BG : lairportColor("LIGHT_BG") }
            let text = UIColor { $0.userInterfaceStyle == .dark ? DARK_FG : lairportColor("LIGHT_FG") }
            appearance.titleTextAttributes = [.foregroundColor: text]
            appearance.largeTitleTextAttributes = [.foregroundColor: text]
            header.standardAppearance = appearance
            header.scrollEdgeAppearance = appearance
            header.compactAppearance = appearance
            header.tintColor = text
            header.delegate = self
            header.items = [headerItem]
            headerItem.largeTitleDisplayMode = .always
            menuItems = links.map { link in
                UIAction(title: lairportText(link.title), image: UIImage(systemName: link.symbol)) { [weak self] _ in
                    self?.open(link.path)
                }
            }
            // Last, in a section of its own.
            if picksServer {
                menuItems.append(UIMenu(options: .displayInline, children: [
                    UIAction(title: lairportText("Change server"), image: UIImage(systemName: "server.rack")) { [weak self] _ in
                        self?.changeServer()
                    },
                ]))
            }
            drawButtons()
            header.translatesAutoresizingMaskIntoConstraints = false
            parent.addSubview(header)
            constraints += [
                header.leadingAnchor.constraint(equalTo: parent.leadingAnchor),
                header.trailingAnchor.constraint(equalTo: parent.trailingAnchor),
                header.topAnchor.constraint(equalTo: parent.safeAreaLayoutGuide.topAnchor),
            ]
        }
        if !tabs.isEmpty {
            tabBar.items = tabs.enumerated().map { index, tab in
                UITabBarItem(title: lairportText(tab.title), image: UIImage(systemName: tab.symbol), tag: index)
            }
            // In the header's colors, which are the splash screen's, in dark mode too.
            let appearance = UITabBarAppearance()
            appearance.configureWithOpaqueBackground()
            appearance.backgroundColor = UIColor { $0.userInterfaceStyle == .dark ? DARK_BG : lairportColor("LIGHT_BG") }
            let text = UIColor { $0.userInterfaceStyle == .dark ? DARK_FG : lairportColor("LIGHT_FG") }
            for item in [appearance.stackedLayoutAppearance, appearance.inlineLayoutAppearance, appearance.compactInlineLayoutAppearance] {
                item.selected.iconColor = text
                item.selected.titleTextAttributes = [.foregroundColor: text]
                item.normal.iconColor = text.withAlphaComponent(0.6)
                item.normal.titleTextAttributes = [.foregroundColor: text.withAlphaComponent(0.6)]
            }
            tabBar.standardAppearance = appearance
            tabBar.scrollEdgeAppearance = appearance
            tabBar.delegate = self
            tabBar.translatesAutoresizingMaskIntoConstraints = false
            parent.addSubview(tabBar)
            constraints += [
                tabBar.leadingAnchor.constraint(equalTo: parent.leadingAnchor),
                tabBar.trailingAnchor.constraint(equalTo: parent.trailingAnchor),
                tabBar.bottomAnchor.constraint(equalTo: parent.bottomAnchor),
            ]
        }
        NSLayoutConstraint.activate(constraints)
        pin(webview, in: parent)
    }

    // The page fills the space between the header and the tab bar; `follow` picks which edges.
    private func pin(_ webview: WKWebView, in parent: UIView) {
        guard hasHeader || !tabs.isEmpty else {
            webview.translatesAutoresizingMaskIntoConstraints = true
            webview.frame = parent.bounds
            webview.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            return
        }
        webview.translatesAutoresizingMaskIntoConstraints = false
        toTop = webview.topAnchor.constraint(equalTo: parent.topAnchor)
        toBottom = webview.bottomAnchor.constraint(equalTo: parent.bottomAnchor)
        belowHeader = hasHeader ? webview.topAnchor.constraint(equalTo: header.bottomAnchor) : nil
        aboveTabBar = tabs.isEmpty ? nil : webview.bottomAnchor.constraint(equalTo: tabBar.topAnchor)
        NSLayoutConstraint.activate([
            webview.leadingAnchor.constraint(equalTo: parent.leadingAnchor),
            webview.trailingAnchor.constraint(equalTo: parent.trailingAnchor),
            toTop!,
            toBottom!,
        ])
    }

    // The header's background reaches up behind the status bar.
    func position(for bar: UIBarPositioning) -> UIBarPosition {
        return .topAttached
    }

    // Every rule that matches, merged in order, the way CSS cascades: the first rule sets every key.
    private func rule(for path: String) -> LairportRule? {
        let page = path.isEmpty ? "/" : path
        let matching = rules.filter { rule in
            rule.patterns.contains { page.range(of: $0, options: .regularExpression) != nil }
        }
        func last<Value>(_ key: (LairportRule) -> Value?) -> Value? { matching.reversed().compactMap(key).first }
        return LairportRule(patterns: [], pullToRefresh: last { $0.pullToRefresh }, header: last { $0.header }, largeTitle: last { $0.largeTitle }, presentation: last { $0.presentation }, saveOffline: last { $0.saveOffline })
    }

    // The rule of a page in the history, or nil on another host, whose pages have none: they aren't
    // the app's, so they open as any page does, with the header.
    private func rule(of url: URL) -> LairportRule? {
        onServer(url) ? rule(for: url.path) : nil
    }

    // From the app's own server: its /.well-known/lairport/path-configuration.json, which
    // lairport-laravel serves from the deployed lairport.toml. Until it answers, the app uses the
    // rules it saved from that server, or the built-in ones. A server that can't be reached, or
    // sends rules this app can't read, is asked again on a later page, at most every 30 seconds, or
    // on its first page after the offline page. A 404 means it has no rules, so the built-in ones
    // apply. An app that picks its server on the phone starts over with each new server.
    // The request has the app's user agent, whose version tells the server which rules to leave out.
    private var rulesServer: URL?
    private var rulesAsking = false
    private var rulesAsked: Date?
    // The last time the server sent good rules or a 404.
    private var rulesAnswered: Date?
    private func fetchRules(_ page: URL) {
        guard let current = origin(page) else { return }
        // Only the app's own server has its rules, not another allowed host.
        if let own = appOrigin ?? pickedServer, !sameServer(current, own) { return }
        let server = sameServer(current, rulesServer) ? rulesServer! : current
        if server != rulesServer {
            guard rulesServer == nil || picksServer else { return }
            rulesServer = server
            rulesAsking = false
            rulesAsked = nil
            rulesAnswered = nil
            rules = savedRules(server) ?? builtInRules
        }
        if let asked = rulesAsked, Date().timeIntervalSince(asked) < 30 { return }
        guard !rulesAsking, rulesAnswered == nil,
            let address = URL(string: "/.well-known/lairport/path-configuration.json", relativeTo: page)?.absoluteURL else { return }
        rulesAsking = true
        rulesAsked = Date()
        var request = URLRequest(url: address, timeoutInterval: 5)
        request.setValue(userAgent, forHTTPHeaderField: "User-Agent")
        URLSession.shared.dataTask(with: request) { [weak self] data, response, _ in
            let status = (response as? HTTPURLResponse)?.statusCode
            let fetched = status == 200 ? data.flatMap(lairportRules) : nil
            DispatchQueue.main.async {
                guard let self = self, self.rulesServer == server else { return }
                self.rulesAsking = false
                guard fetched != nil || status == 404 else { return }
                self.rulesAnswered = Date()
                self.rules = fetched ?? self.builtInRules
                self.saveRules(fetched == nil ? nil : data, from: server)
                self.follow()
            }
        }.resume()
    }

    // An app left open for long gets the rules of a deploy since then as it comes back. That includes
    // an app that got a 404, which a server can also give for a moment during a deploy.
    private func refreshRules() {
        guard let answered = rulesAnswered, Date().timeIntervalSince(answered) > 60 * 60 else { return }
        rulesAnswered = nil
        if let page = webview?.url { fetchRules(page) }
    }

    // The server's last good rules, kept for the next launch. Another server, version, or build
    // doesn't use them: a new build has newer rules of its own.
    private func saveRules(_ data: Data?, from server: URL) {
        UserDefaults.standard.set(data, forKey: "lairport.rules")
        UserDefaults.standard.set(rulesKey(server), forKey: "lairport.rulesFor")
    }

    private func savedRules(_ server: URL) -> [LairportRule]? {
        guard UserDefaults.standard.string(forKey: "lairport.rulesFor") == rulesKey(server) else { return nil }
        return UserDefaults.standard.data(forKey: "lairport.rules").flatMap(lairportRules)
    }

    private func rulesKey(_ server: URL) -> String {
        let app = Bundle.main.infoDictionary
        let version = app?["CFBundleShortVersionString"] as? String ?? ""
        let build = app?["CFBundleVersion"] as? String ?? ""
        return "\(server.absoluteString) \(version) \(build)"
    }

    // The bundled connect page, which Tauri serves from tauri://localhost and the app opens on.
    private func onConnectPage(_ url: URL?) -> Bool {
        picksServer && url?.scheme == "tauri"
    }

    // Loads the connect page, the first page the app loaded, again, rather than going back to it
    // through history, which skips the entries a tab's visit added.
    private func changeServer() {
        guard let webview = webview,
            let first = webview.backForwardList.backList.first?.url ?? webview.backForwardList.currentItem?.url else { return }
        webview.load(URLRequest(url: first))
    }

    // A web page's server, such as https://acme.com, or nil for the pages the app serves itself.
    private func origin(_ url: URL) -> URL? {
        let address = url.absoluteString
        guard let scheme = url.scheme, ["http", "https"].contains(scheme), let start = address.range(of: "://")?.upperBound else { return nil }
        // Only the host is read, because iOS 15 and 16 can't read some queries that WebKit does.
        let host = address[start...].prefix { !"/?#".contains($0) }.split(separator: "@").last ?? ""
        return URL(string: "\(scheme)://\(host)")
    }

    // Whether a page is the app's own. A page of another allowed host, such as a login provider's,
    // gets no native screen, and never what the user typed in one.
    private func onServer(_ url: URL?) -> Bool {
        guard let url = url, let server = appOrigin else { return false }
        return sameServer(origin(url), server)
    }

    // Whether two addresses are one server's. A site that moves has two, and sends its pages from
    // the old one to the new one. A server the user picked can add https or `www.` to its address.
    private func sameServer(_ a: URL?, _ b: URL?) -> Bool {
        guard let a = a, let b = b else { return false }
        return a == b || [serverAddresses, pickedAddresses].contains {
            $0.contains(a.absoluteString) && $0.contains(b.absoluteString)
        }
    }

    // `server_opened`: the connect page is about to go to the server at these addresses.
    @objc public func serverOpened(_ invoke: Invoke) throws {
        let args = try invoke.parseArgs(LairportServerOpenedArgs.self)
        DispatchQueue.main.async {
            self.pickedAddresses = args.addresses
            invoke.resolve()
        }
    }

    private func follow() {
        guard let webview = webview, let url = webview.url else { return }
        fetchRules(url)
        // The connect page belongs to no server: it shows no header or tabs, and the next server
        // starts its tabs' stacks afresh. While a server's first page loads, the WebView already
        // gives its address but still shows the connect page, which keeps its look until then.
        if onConnectPage(webview.backForwardList.currentItem?.url ?? url) {
            webview.scrollView.refreshControl = nil
            endMotion()
            forgetPictures()
            if let sheet = sheet {
                sheet.presentingViewController?.dismiss(animated: false)
                restore(webview)
            }
            currentTab = nil
            lastTab = nil
            stacks.removeAll()
            tabLanding = nil
            appOrigin = nil
            hideScreen()
            screens?.forgetStates()
            if hasHeader {
                header.isHidden = true
                belowHeader?.isActive = false
                toTop?.isActive = true
            }
            onTabPage = false
            showTabBar()
            return
        }
        if url.scheme == "lairport" { return followOfflinePage(webview) }
        if appOrigin == nil { appOrigin = pickedServer }
        if appOrigin == nil || sameServer(origin(url), appOrigin) { appOrigin = origin(url) }
        let elsewhere = origin(url) != appOrigin
        // A full load gives its address before the page is in the history.
        let history = webview.backForwardList
        let arriving = webview.isLoading && history.currentItem?.url != url
        let replaced = arriving ? nil : replacedPage(url, in: history)
        let wentBack = lastPage.map { history.backList.count < $0.index } ?? false
        if !arriving { lastPage = (history.backList.count, url) }
        let path = url.path
        let page = path.isEmpty ? "/" : path
        let rule = rule(of: url)
        // Tauri turns bouncing off, and without it a pull down never reaches the refresh control.
        let pulls = rule?.pullToRefresh ?? true
        webview.scrollView.refreshControl = pulls ? refresh : nil
        webview.scrollView.bounces = pulls
        webview.scrollView.alwaysBounceVertical = pulls
        if !arriving { arrive(url, in: history) }
        showScreen()
        if rule?.modal ?? false {
            // A tab whose page opens in a sheet, such as Add, stays on the tab under the sheet.
            tabTapped = false
            endMotion()
            present(webview, page: page)
            return drawButtons()
        }
        // A page that isn't a sheet, such as where a form in the sheet redirects to, opens under
        // it as the sheet closes.
        leaveSheet(webview)
        if !arriving { coverOldPage(url, wentBack: wentBack) }

        let current = elsewhere ? nil : tab(for: page)
        if let current = current {
            routeValues.merge(parameters(tabs[current].path, page) ?? [:]) { $1 }
        }
        // Until the tab's page finishes loading, its last address is where the tap landed.
        if tabTapped {
            tabLanding = webview.url
            // An Inertia visit lands at once; a full load lands when it finishes.
            if !webview.isLoading {
                tabTapped = false
            }
        }
        if let replaced = replaced, let tab = lastTab, stacks[tab]?.last == replaced {
            stacks[tab]?.removeLast()
        }
        currentTab = current
        if !arriving { lastTab = current }
        if let current = current, !arriving {
            let root = segments(page).count == segments(tabs[current].path).count || url == tabLanding
            stacks[current] = stacked(url, on: stacks[current] ?? [], root: root, replaced: replaced != nil)
        }
        drawHeader(rule, back: canGoBack(), elsewhere: elsewhere)
        drawTabBar()
    }

    // Whether the page has a Back, in the header and as a swipe. A tab's own page is the bottom of
    // its stack, so it has none, as the tab bar is the way out, except the first tab's in an app that
    // picks its server, where Back returns to the connect page. Off a tab, WebKit's own canGoBack
    // skips entries a page added without a tap, such as a tab's visit, so it reads the whole list
    // instead.
    private func canGoBack() -> Bool {
        guard let webview = webview, let url = webview.url else { return false }
        let pages = webview.backForwardList
        if onConnectPage(pages.currentItem?.url ?? url) { return false }
        // Only the connect page can be behind an offline page that shows before the server's first.
        if url.scheme == "lairport" && appOrigin == nil { return picksServer }
        guard let tab = currentTab else { return !pages.backList.isEmpty }
        return (stacks[tab]?.count ?? 0) > 1 || (picksServer && tab == 0)
    }

    // The page whose place in the history `url` took, as an Inertia visit with `replace` does. A
    // page added to a full history also gets the last place, but then the last page is before it.
    private func replacedPage(_ url: URL, in history: WKBackForwardList) -> URL? {
        guard let last = lastPage, last.index == history.backList.count, last.url != url,
            history.backItem?.url != last.url else { return nil }
        return last.url
    }

    // Tells the screens how the user came to a page: Back, or a new visit.
    private func arrive(_ url: URL, in history: WKBackForwardList) {
        let last = arrived
        arrived = (history.backList.count, url)
        guard last?.url != url else { return }
        let back = url == backTo || last.map { history.backList.count < $0.index } ?? false
        screens?.arrive(back: back, keepState: keepsState)
        backTo = nil
        // A search visits again before its last visit has come, so a new page doesn't end this.
        if back { keepsState = false }
    }

    // The next user starts with each tab's own page, not where the last one was. The page on
    // screen is the first of its tab's new stack.
    private func forgetNavigation() {
        forgetPage()
        screens?.forgetStates()
        stacks.removeAll()
        routeValues.removeAll()
        tabLanding = nil
        nextBackdrop = nil
        endMotion()
        forgetPictures()
        backdrop?.subviews.forEach { $0.removeFromSuperview() }
        follow()
    }

    // `native.navigation.reset`, for pages that don't share who is signed in.
    @objc public func resetNavigation(_ invoke: Invoke) throws {
        DispatchQueue.main.async {
            self.forgetNavigation()
            invoke.resolve()
        }
    }

    // The offline page stands in for the page it returns to, so the tabs, their stacks, and the
    // header stay as they were. Before a page of the server has shown, they are that page's.
    private func followOfflinePage(_ webview: WKWebView) {
        // The server was away when it was asked for its rules, so its next page asks again.
        rulesAsked = nil
        refresh.endRefreshing()
        tabTapped = false
        leaveSheet(webview)
        if let url = webview.url { arrive(url, in: webview.backForwardList) }
        showScreen()
        drawButtons()
        guard appOrigin == nil, let to = offlinePage() else { return }
        let page = to.path.isEmpty ? "/" : to.path
        currentTab = tab(for: page)
        drawHeader(rule(for: page), back: canGoBack())
        drawTabBar()
    }

    // The tab a page is under, such as /receipts for /receipts/42, or /{household}/lists for
    // /sunny-house/lists/7. Of two, the one that ranks higher, and then the first.
    private func tab(for page: String) -> Int? {
        tabs.indices
            .filter { parameters(tabs[$0].path, page) != nil }
            .max { rank(tabs[$0].path) < rank(tabs[$1].path) }
    }

    // On another host's page the header always shows, as its Back is the way out, but without the
    // menu. The rules and the menu are for the app's own pages.
    private func drawHeader(_ rule: LairportRule?, back canGoBack: Bool, elsewhere: Bool = false) {
        guard hasHeader else { return }
        let shown = elsewhere || (rule?.header ?? true)
        header.isHidden = !shown
        toTop?.isActive = false
        belowHeader?.isActive = false
        (shown ? belowHeader : toTop)?.isActive = true
        header.prefersLargeTitles = rule?.largeTitle ?? false
        headerItem.title = webview?.title
        onOtherHost = elsewhere
        drawButtons()
        headerItem.leftBarButtonItem = canGoBack
            ? UIBarButtonItem(image: UIImage(systemName: "chevron.backward"), style: .plain, target: self, action: #selector(back))
            : nil
        // Without it, VoiceOver says the name of the picture.
        headerItem.leftBarButtonItem?.accessibilityLabel = lairportText("Back")
    }

    // `<NativeHeader>`: the page's own buttons and menu items. The page sends them again after each
    // visit, and empty lists once it has none.
    @objc public func headerActions(_ invoke: Invoke) throws {
        let args = try invoke.parseArgs(LairportHeaderActionsArgs.self)
        invoke.resolve()
        DispatchQueue.main.async {
            self.pageButtons = args
            self.drawButtons()
        }
    }

    // The buttons of the page on screen, which can differ from the one that sent the last ones for a
    // moment. The query doesn't count, so a page keeps them as a filter changes. A native screen
    // covers the page, so it shows none.
    private func buttonsOnScreen() -> LairportHeaderActionsArgs? {
        // Only the path matters, and iOS 15 and 16 can't read some queries that WebKit does.
        guard let buttons = pageButtons, !screenShown, let url = webview?.url,
            let page = URL(string: String(buttons.url.prefix { $0 != "?" && $0 != "#" })),
            let server = appOrigin, origin(url) == server, origin(page) == server, page.path == url.path else { return nil }
        return buttons
    }

    // An open sheet covers the header, so its bar has the buttons then, without the app's menu.
    private func drawButtons() {
        let buttons = buttonsOnScreen()
        if let sheet = sheet {
            sheet.topViewController?.navigationItem.rightBarButtonItems = barItems(buttons, menu: [])
        } else {
            headerItem.rightBarButtonItems = barItems(buttons, menu: onOtherHost ? [] : menuItems)
        }
    }

    // Two buttons at most, then a menu with the page's other items above `menu`. The first of the
    // result is the one at the edge.
    private func barItems(_ buttons: LairportHeaderActionsArgs?, menu: [UIMenuElement]) -> [UIBarButtonItem] {
        let actions = buttons?.actions ?? []
        var items: [UIBarButtonItem] = actions.prefix(2).reversed().map { item -> UIBarButtonItem in
            let button = UIBarButtonItem(primaryAction: action(item))
            button.accessibilityLabel = item.label
            button.isEnabled = item.disabled != true
            if item.destructive == true { button.tintColor = .systemRed }
            return button
        }
        let rest = (actions.dropFirst(2) + (buttons?.menu ?? [])).map(action)
        // Two sections, with a line between them.
        let all: [UIMenuElement] = rest.isEmpty ? menu : [UIMenu(options: .displayInline, children: rest)] + menu
        if !all.isEmpty {
            let button = UIBarButtonItem(
                title: lairportText("Menu"), image: UIImage(systemName: "ellipsis.circle"), primaryAction: nil, menu: UIMenu(children: all))
            button.accessibilityLabel = lairportText("Menu")
            items.insert(button, at: 0)
        }
        return items
    }

    // An item whose icon this app doesn't have shows its label.
    private func action(_ item: LairportHeaderItem) -> UIAction {
        var attributes: UIMenuElement.Attributes = []
        if item.disabled == true { attributes.insert(.disabled) }
        if item.destructive == true { attributes.insert(.destructive) }
        let image = item.icon.flatMap { symbols[$0] }.flatMap { UIImage(systemName: $0) }
        return UIAction(title: item.label, image: image, attributes: attributes) { [weak self] _ in
            let quoted = String(data: try! JSONSerialization.data(withJSONObject: [item.id]), encoding: .utf8)!
            self?.webview?.evaluateJavaScript("window.__lairportHeaderAction && window.__lairportHeaderAction(\(quoted)[0])")
        }
    }

    private func drawTabBar() {
        guard !tabs.isEmpty else { return }
        if let current = currentTab {
            tabBar.selectedItem = tabBar.items?[current]
        }
        onTabPage = currentTab != nil
        showTabBar()
    }

    // Pages under no tab, such as the login page, show no tab bar, nor does an open keyboard.
    private func showTabBar() {
        guard !tabs.isEmpty else { return }
        let shown = onTabPage && !keyboardOpen
        tabBar.isHidden = !shown
        aboveTabBar?.isActive = false
        toBottom?.isActive = false
        (shown ? aboveTabBar : toBottom)?.isActive = true
    }

    @objc private func keyboardShown() {
        keyboardOpen = true
        showTabBar()
    }

    @objc private func keyboardHidden() {
        keyboardOpen = false
        showTabBar()
    }

    @objc private func pulled() {
        webview?.reload()
    }

    @objc private func paused() {
        rememberPage()
        trigger("pause", data: [:])
    }

    @objc private func resumed() {
        // iOS can also say this as the app starts, when the last page has yet to open.
        if pageToReopen == nil { forgetPage() }
        trigger("resume", data: [:])
        refreshRules()
    }

    // iOS can close the app while it is away, such as for memory while the camera is open. The page
    // the user left is kept here, and opens again when the app starts within 30 minutes.
    private func rememberPage() {
        guard let page = webview?.url, canReopen(page), origin(page) == appOrigin, sheet == nil,
            tabs.isEmpty || currentTab != nil else { return forgetPage() }
        UserDefaults.standard.set(page.absoluteString, forKey: "lairport.page")
        UserDefaults.standard.set(Date(), forKey: "lairport.pageLeft")
    }

    private func forgetPage() {
        pageToReopen = nil
        for key in ["lairport.page", "lairport.pageLeft"] {
            UserDefaults.standard.removeObject(forKey: key)
        }
    }

    private func takeRememberedPage() {
        let saved = UserDefaults.standard
        let page = saved.string(forKey: "lairport.page").flatMap { resolve($0) }
        let left = saved.object(forKey: "lairport.pageLeft") as? Date ?? .distantPast
        guest = saved.bool(forKey: "lairport.pageGuest")
        forgetPage()
        if (0..<30 * 60).contains(Date().timeIntervalSince(left)) { pageToReopen = page }
    }

    // A page of a server, but not the update page, or one whose address works only once or holds a
    // secret, such as a link from an email.
    private func canReopen(_ page: URL) -> Bool {
        guard origin(page) != nil, !page.path.hasPrefix("/.well-known/lairport/") else { return false }
        // Read from the text, because iOS 15 and 16 can't read some queries that WebKit does.
        let query = page.absoluteString.prefix { $0 != "#" }.drop { $0 != "?" }.dropFirst()
        return !query.split(separator: "&").contains { value in
            let name = String(value.prefix { $0 != "=" })
            return ["token", "code", "state", "signature"].contains(name.removingPercentEncoding ?? name)
        }
    }

    // Opens the last page over the first one, so Back has somewhere to go. It must be on the same
    // server, or for an app that picks its server, on one it still reaches. The connect page opens
    // that one, as only it can give a server native access. A deep link that starts the app loads
    // after this, so it wins.
    private func reopenPage() {
        guard let page = pageToReopen, let webview = webview, let first = webview.url else { return }
        pageToReopen = nil
        if sameServer(origin(first), origin(page)) {
            if first != page { webview.load(URLRequest(url: page)) }
        } else if onConnectPage(first) {
            var request = URLRequest(url: page, timeoutInterval: 3)
            request.httpMethod = "HEAD"
            URLSession.shared.dataTask(with: request) { _, response, _ in
                guard response != nil else { return }
                DispatchQueue.main.async {
                    guard webview.url == first else { return }
                    let quoted = String(data: try! JSONSerialization.data(withJSONObject: [page.absoluteString]), encoding: .utf8)!
                    webview.evaluateJavaScript("window.__lairportReopen(\(quoted)[0])")
                }
            }.resume()
        }
    }

    // `native.toast`: a banner at the top of the screen that goes by itself.
    private var banner: UIView?

    @objc public func toast(_ invoke: Invoke) throws {
        let args = try invoke.parseArgs(LairportToastArgs.self)
        invoke.resolve()
        DispatchQueue.main.async { self.showBanner(args.message, for: args.duration == "long" ? 3.5 : 2) }
    }

    private func showBanner(_ message: String, for seconds: TimeInterval) {
        guard let window = webview?.window else { return }
        banner?.removeFromSuperview()
        let label = UILabel()
        label.text = message
        label.numberOfLines = 3
        label.textAlignment = .center
        label.font = .preferredFont(forTextStyle: .subheadline)
        label.adjustsFontForContentSizeCategory = true
        label.translatesAutoresizingMaskIntoConstraints = false
        let banner = UIVisualEffectView(effect: UIBlurEffect(style: .systemThickMaterial))
        banner.layer.cornerRadius = 22
        banner.layer.cornerCurve = .continuous
        banner.clipsToBounds = true
        banner.translatesAutoresizingMaskIntoConstraints = false
        banner.contentView.addSubview(label)
        banner.isAccessibilityElement = true
        banner.accessibilityLabel = message
        banner.accessibilityTraits = .staticText
        window.addSubview(banner)
        NSLayoutConstraint.activate([
            label.leadingAnchor.constraint(equalTo: banner.contentView.leadingAnchor, constant: 20),
            label.trailingAnchor.constraint(equalTo: banner.contentView.trailingAnchor, constant: -20),
            label.topAnchor.constraint(equalTo: banner.contentView.topAnchor, constant: 12),
            label.bottomAnchor.constraint(equalTo: banner.contentView.bottomAnchor, constant: -12),
            banner.centerXAnchor.constraint(equalTo: window.centerXAnchor),
            banner.topAnchor.constraint(equalTo: window.safeAreaLayoutGuide.topAnchor, constant: 8),
            banner.widthAnchor.constraint(lessThanOrEqualTo: window.widthAnchor, constant: -32),
        ])
        // A tap sends it away early.
        banner.addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(hideBanner)))
        banner.alpha = 0
        banner.transform = CGAffineTransform(translationX: 0, y: -24)
        UIView.animate(withDuration: 0.25) {
            banner.alpha = 1
            banner.transform = .identity
        }
        self.banner = banner
        UIAccessibility.post(notification: .announcement, argument: message)
        DispatchQueue.main.asyncAfter(deadline: .now() + seconds) { [weak self, weak banner] in
            if let banner = banner, banner === self?.banner { self?.hideBanner() }
        }
    }

    @objc private func hideBanner() {
        guard let banner = banner else { return }
        self.banner = nil
        UIView.animate(withDuration: 0.25, animations: {
            banner.alpha = 0
            banner.transform = CGAffineTransform(translationX: 0, y: -24)
        }) { _ in banner.removeFromSuperview() }
    }

    // `native.dialog.actionSheet`: the system's action sheet, a popover on iPad. Resolves the chosen
    // action's index, or none for Cancel.
    @objc public func actionSheet(_ invoke: Invoke) throws {
        let args = try invoke.parseArgs(LairportActionSheetArgs.self)
        let answer = LairportDialogAnswer { invoke.resolve([:]) }
        DispatchQueue.main.async { self.onTop { host in
            guard let webview = self.webview, let host = host else { return }
            let sheet = UIAlertController(title: args.title, message: args.message, preferredStyle: .actionSheet)
            for (index, action) in args.actions.enumerated() {
                sheet.addAction(UIAlertAction(title: action.label, style: action.destructive == true ? .destructive : .default) { _ in
                    answer.give { invoke.resolve(["index": index]) }
                })
            }
            // On iPad, a tap outside the popover chooses Cancel too.
            sheet.addAction(UIAlertAction(title: args.cancelLabel ?? lairportText("Cancel"), style: .cancel) { _ in answer.give { invoke.resolve([:]) } })
            // An iPad shows it as a popover, which needs a place to point at. An iPhone shows it
            // from the bottom of the screen, with Cancel.
            if UIDevice.current.userInterfaceIdiom == .pad, let popover = sheet.popoverPresentationController {
                popover.sourceView = webview
                popover.sourceRect = CGRect(x: webview.bounds.midX, y: webview.bounds.maxY, width: 0, height: 0)
                popover.permittedArrowDirections = []
            }
            host.present(sheet, animated: true)
        } }
    }

    // Calls `show` with the controller on top, such as a sheet, which shows the next one. UIKit drops
    // what shows over a controller that is still coming or going, so this waits for it. While the
    // page is in a sheet, its backdrop is what stays in the window. Call it on the main thread.
    private func onTop(_ show: @escaping (UIViewController?) -> Void) {
        var top = (backdrop ?? webview)?.window?.rootViewController
        while let presented = top?.presentedViewController {
            if presented.isBeingPresented || presented.isBeingDismissed {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) { self.onTop(show) }
                return
            }
            top = presented
        }
        show(top)
    }

    // `native.dialog.alert` and `confirm`: the system's alert. Resolves whether the user chose OK.
    // Without a `cancelLabel` it has only OK. One that closes by itself, such as with the sheet
    // under it, wasn't OK.
    @objc public func messageDialog(_ invoke: Invoke) throws {
        let args = try invoke.parseArgs(LairportMessageDialogArgs.self)
        let answer = LairportDialogAnswer { invoke.resolve(["ok": false]) }
        DispatchQueue.main.async { self.onTop { host in
            guard let host = host else {
                return answer.give {
                    invoke.reject("The app has no window to show the dialog in. Show it once the page is on screen.")
                }
            }
            let alert = UIAlertController(title: args.title, message: args.message, preferredStyle: .alert)
            if let cancelLabel = args.cancelLabel {
                alert.addAction(UIAlertAction(title: lairportText(cancelLabel), style: .cancel) { _ in answer.give { invoke.resolve(["ok": false]) } })
            }
            let ok = UIAlertAction(title: args.okLabel ?? lairportText("OK"), style: .default) { _ in
                answer.give { invoke.resolve(["ok": true]) }
            }
            alert.addAction(ok)
            alert.preferredAction = ok
            host.present(alert, animated: true)
        } }
    }

    // `native.scanner.scan`: the barcode scanner's camera covers the page and has no way out of
    // its own, so this button floats above it, at the bottom of the page.
    private var scannerCancel: UIButton?

    @objc public func scannerCancelButton(_ invoke: Invoke) throws {
        let args = try invoke.parseArgs(LairportScannerCancelButtonArgs.self)
        DispatchQueue.main.async {
            self.hideScannerCancel()
            guard args.visible else { return invoke.resolve() }
            guard let webview = self.webview, let window = webview.window else {
                return invoke.reject("The app has no window to show the Cancel button in. Scan once the page is on screen.")
            }
            var look = UIButton.Configuration.filled()
            look.title = lairportText("Cancel")
            look.buttonSize = .large
            look.cornerStyle = .capsule
            look.baseBackgroundColor = .systemBackground
            look.baseForegroundColor = .label
            let button = UIButton(configuration: look, primaryAction: UIAction { [weak self] _ in
                self?.webview?.evaluateJavaScript("window.__lairportScannerCancel?.()")
            })
            button.translatesAutoresizingMaskIntoConstraints = false
            window.addSubview(button)
            NSLayoutConstraint.activate([
                button.centerXAnchor.constraint(equalTo: webview.centerXAnchor),
                button.bottomAnchor.constraint(equalTo: webview.safeAreaLayoutGuide.bottomAnchor, constant: -24),
            ])
            self.scannerCancel = button
            invoke.resolve()
        }
    }

    private func hideScannerCancel() {
        scannerCancel?.removeFromSuperview()
        scannerCancel = nil
    }

    // `native.haptics`, all but `vibrate`. UIKit's generators belong on the main thread.
    @objc public func haptic(_ invoke: Invoke) throws {
        guard hasHaptics else {
            return invoke.reject("Command haptic not found. Set `haptics = true` under [plugins] in lairport.toml, then run `lairport sync` and rebuild the app.")
        }
        let args = try invoke.parseArgs(LairportHapticArgs.self)
        DispatchQueue.main.async {
            let impacts: [String: UIImpactFeedbackGenerator.FeedbackStyle] = [
                "light": .light, "medium": .medium, "heavy": .heavy, "soft": .soft, "rigid": .rigid,
            ]
            let notifications: [String: UINotificationFeedbackGenerator.FeedbackType] = [
                "success": .success, "warning": .warning, "error": .error,
            ]
            if args.kind == "selection" {
                UISelectionFeedbackGenerator().selectionChanged()
            } else if args.kind == "impact", let style = impacts[args.style ?? "medium"] {
                UIImpactFeedbackGenerator(style: style).impactOccurred()
            } else if args.kind == "notification", let type = notifications[args.style ?? "success"] {
                UINotificationFeedbackGenerator().notificationOccurred(type)
            } else {
                return invoke.reject("haptic takes the kind `impact`, `notification`, or `selection`, and a style of that kind, such as `light` or `success`.")
            }
            invoke.resolve()
        }
    }

    // `native.screen.keepAwake` and `allowSleep`. The next full page load lets the screen sleep.
    @objc public func keepAwake(_ invoke: Invoke) throws {
        let args = try invoke.parseArgs(LairportKeepAwakeArgs.self)
        DispatchQueue.main.async {
            UIApplication.shared.isIdleTimerDisabled = args.on
            invoke.resolve()
        }
    }

    // `native.screen.lock` and `unlock`, within the ways Info.plist allows: iOS stops an app that
    // asks for a way its Info.plist leaves out.
    @objc public func lockOrientation(_ invoke: Invoke) throws {
        let args = try invoke.parseArgs(LairportOrientationArgs.self)
        DispatchQueue.main.async {
            let allowed = self.appOrientations()
            let wanted: UIInterfaceOrientationMask
            switch args.orientation {
            case "portrait": wanted = .portrait
            case "landscape": wanted = .landscape
            default: wanted = allowed
            }
            guard allowed.isSuperset(of: wanted) else {
                return invoke.reject("The app only turns one way. Set `orientation = \"any\"` under [app] in lairport.toml to lock it at runtime, then run `lairport sync` and rebuild the app.")
            }
            // Tauri's window controller lets the app set the ways it turns.
            let setter = NSSelectorFromString("setSupportedInterfaceOrientations:")
            guard let controller = self.webview?.window?.rootViewController, controller.responds(to: setter) else {
                return invoke.resolve()
            }
            controller.setValue(wanted.rawValue, forKey: "supportedInterfaceOrientations")
            if #available(iOS 16.0, *) {
                controller.setNeedsUpdateOfSupportedInterfaceOrientations()
                self.webview?.window?.windowScene?.requestGeometryUpdate(.iOS(interfaceOrientations: wanted)) { _ in }
            }
            invoke.resolve()
        }
    }

    // The ways the app turns, from lairport.toml through Info.plist.
    private func appOrientations() -> UIInterfaceOrientationMask {
        let pad = UIDevice.current.userInterfaceIdiom == .pad
        let names = (pad ? Bundle.main.object(forInfoDictionaryKey: "UISupportedInterfaceOrientations~ipad") as? [String] : nil)
            ?? Bundle.main.object(forInfoDictionaryKey: "UISupportedInterfaceOrientations") as? [String]
            ?? []
        let masks: [String: UIInterfaceOrientationMask] = [
            "UIInterfaceOrientationPortrait": .portrait,
            "UIInterfaceOrientationPortraitUpsideDown": .portraitUpsideDown,
            "UIInterfaceOrientationLandscapeLeft": .landscapeLeft,
            "UIInterfaceOrientationLandscapeRight": .landscapeRight,
        ]
        let mask = names.reduce(into: UIInterfaceOrientationMask()) { mask, name in mask.formUnion(masks[name] ?? []) }
        return mask.isEmpty ? .allButUpsideDown : mask
    }

    // `@lairport/core` says where each Inertia visit goes before it leaves, so a sheet can open
    // over a picture of the page it leaves, and a new page can slide in over one.
    @objc public func visiting(_ invoke: Invoke) throws {
        let args = try invoke.parseArgs(LairportVisitArgs.self)
        invoke.resolve()
        DispatchQueue.main.async { self.pageToReopen = nil }
        // The picture is taken at once, from what is on screen: a visit to a nearby server can
        // land before an asynchronous snapshot would finish.
        let picture = {
            guard let webview = self.webview, self.sheet == nil,
                let path = URL(string: args.url, relativeTo: webview.url)?.path else { return }
            let modal = self.rule(for: path)?.modal ?? false
            self.leavePage(for: args.url, animate: args.animate == true && !modal)
            guard modal,
                let view = webview.snapshotView(afterScreenUpdates: false) else { return }
            self.nextBackdrop = (path.isEmpty ? "/" : path, view)
        }
        if Thread.isMainThread {
            picture()
        } else {
            DispatchQueue.main.async(execute: picture)
        }
    }

    // `@lairport/core` says each time Inertia has a new page object, such as a form that came back
    // with errors, which a native screen draws.
    // The pages kept for offline show the last user's data, so they go once a user is gone, and a
    // guest's own stay. `userChanged` comes once, when a user signs out or another takes over. After
    // a new start only `signedOut` tells that the last page's user is gone.
    @objc public func page(_ invoke: Invoke) throws {
        let args = try invoke.parseArgs(LairportPageArgs.self)
        invoke.resolve()
        let signedOut = args.signedOut == true
        if args.userChanged == true {
            DispatchQueue.main.async { self.forgetNavigation() }
        }
        DispatchQueue.main.async {
            let left = signedOut && !self.guest
            if left { self.forgetPage() }
            if left || args.userChanged == true { self.forgetPages() }
            if signedOut != self.guest { self.rememberGuest(signedOut) }
            // A native page has drawn once its screen shows.
            if let url = self.webview?.url, !self.hasScreen(url) { self.pageDrew() }
        }
        guard screens != nil else { return }
        DispatchQueue.main.async {
            self.namedOwner = args.owner
            self.showScreen()
        }
    }

    private func hasScreen(_ url: URL) -> Bool {
        screens != nil && decoded(url) != webPage && onServer(url) && (rule(for: url.path)?.native ?? false)
    }

    // In the order of the kept pages: after the last user's are deleted, and before a new user's.
    private func rememberGuest(_ signedOut: Bool) {
        guest = signedOut
        pageQueue.async { UserDefaults.standard.set(signedOut, forKey: "lairport.pageGuest") }
    }

    // `native.forgetPages`, for an app whose pages don't share who is signed in.
    @objc public func forgetPages(_ invoke: Invoke) throws {
        DispatchQueue.main.async {
            self.forgetPages()
            self.pageQueue.async { invoke.resolve() }
        }
    }

    private func forgetPages() {
        timesForgotten += 1
        pageQueue.async {
            if let dir = self.savedPages() { try? FileManager.default.removeItem(at: dir) }
        }
    }

    // A `presentation = "native"` page shows the app's own screen over the WebView, which still
    // makes each visit, so Back, the tabs, the session, and the page's title work as they do for
    // web pages. The screen draws the page object Inertia got. With `save_offline` the phone keeps
    // it, for the offline page to show the next time the server can't be reached.
    private func showScreen() {
        guard let screens = screens, let webview = webview, let url = webview.url else { return }
        // A link to a part of the web page doesn't leave it.
        if decoded(url) == webPage { return hideScreen() }
        webPage = nil
        if url != awaited { awaited = nil }
        if url.scheme == "lairport" {
            // Before a page of the server has shown, a saved page is enough, as only the server's are saved.
            if let to = offlinePage(), appOrigin == nil || onServer(to),
                let rule = rule(for: to.path), rule.native, rule.saveOffline ?? false, let saved = savedPage(to),
                screens.show(over: webview, page: saved, saved: true, refreshable: true, actions: screenActions) {
                coverPage(webview)
                let page = try? JSONSerialization.jsonObject(with: saved) as? [String: Any]
                let auth = (page?["props"] as? [String: Any])?["auth"] as? [String: Any]
                let user = auth?["user"]
                let id = (user as? [String: Any])?["id"]
                savedUser = page?[pageOwnerKey] ?? (user is NSNull ? user : id is NSNull ? nil : id)
            } else {
                hideScreen()
            }
            return
        }
        guard onServer(url), let rule = rule(for: url.path), rule.native else { return hideScreen() }
        // Until its screen draws, the web page stays hidden, so it doesn't show for a moment first.
        if !screenShown && url != awaited { awaitScreen(webview) }
        awaited = url
        let forgotten = timesForgotten
        lateFailure = nil
        webview.evaluateJavaScript(
            "JSON.stringify({ at: location.href, loaded: document.readyState === 'complete', inertia: !!document.querySelector('[data-page]'), hooks: !!window.__lairportPost, page: JSON.stringify(window.__lairportPage ?? null) })"
        ) { [weak self] result, _ in
            guard let self = self, webview.url == url, let json = result as? String,
                let answer = try? JSONSerialization.jsonObject(with: Data(json.utf8)) as? [String: Any] else { return }
            // A page without `@lairport/core` never reports a page object, so it shows as it is. An
            // Inertia page can still load the script that has it, so it gets the 3 seconds. The page
            // before can still answer for one on its way.
            if answer["loaded"] as? Bool == true, answer["hooks"] as? Bool != true {
                guard let at = (answer["at"] as? String).flatMap({ self.resolve($0) }), self.decoded(at) == self.decoded(url) else { return }
                if answer["inertia"] as? Bool == true {
                    // The screen of the page before stays for as long.
                    if self.screenShown { self.limitWait() }
                    return
                }
                self.hideScreen()
                return self.pageDrew()
            }
            // Inertia reports the page after the URL changes, so until then the page object is the
            // one before, which the next report replaces.
            guard let data = (answer["page"] as? String)?.data(using: .utf8),
                let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                let address = object["url"] as? String else { return }
            guard let pageURL = self.resolve(address, on: url) else {
                self.hideScreen()
                return self.pageDrew()
            }
            guard self.decoded(pageURL) == self.decoded(url) else { return }
            if screens.show(over: webview, page: data, saved: false, refreshable: rule.pullToRefresh ?? true, actions: self.screenActions) {
                if let message = self.lateFailure { screens.fail(message) }
                self.coverPage(webview, pageURL: address)
                if rule.saveOffline ?? false, forgotten == self.timesForgotten { self.keepPage(url, data) }
            } else {
                self.hideScreen()
            }
            self.pageDrew()
        }
    }

    // The page under a screen keeps out of VoiceOver's way, and its pull to refresh, which
    // reloads only the WebView, is off.
    // The page learns which of its URLs a screen draws, as `data-lairport-screen` on its root,
    // so it can leave messages such as a form's status toast to the screen.
    private func coverPage(_ webview: WKWebView, pageURL: String? = nil) {
        screenShown = true
        awaited = nil
        revealPage()
        drawButtons()
        webview.scrollView.refreshControl = nil
        webview.accessibilityElementsHidden = true
        if let pageURL = pageURL,
            let quoted = String(data: try! JSONSerialization.data(withJSONObject: [pageURL]), encoding: .utf8) {
            webview.evaluateJavaScript("document.documentElement.dataset.lairportScreen = \(quoted)[0]")
        }
    }

    // It shows after 3 seconds anyway, for a page that never reports its page object. A page still on
    // its way then hides again as it arrives.
    private func awaitScreen(_ webview: WKWebView) {
        webview.alpha = 0
        limitWait()
        showLoading()
    }

    private func limitWait() {
        revealLimit?.cancel()
        let limit = DispatchWorkItem { [weak self] in
            self?.awaited = nil
            self?.hideScreen()
        }
        revealLimit = limit
        DispatchQueue.main.asyncAfter(deadline: .now() + 3, execute: limit)
    }

    private func revealPage() {
        revealLimit?.cancel()
        revealLimit = nil
        webview?.alpha = 1
        endLoading()
    }

    private func hideScreen() {
        revealPage()
        guard screenShown else { return }
        screenShown = false
        drawButtons()
        screens?.hide()
        webview?.accessibilityElementsHidden = false
        webview?.evaluateJavaScript("delete document.documentElement.dataset.lairportScreen")
    }

    // `@lairport/core` says when a visit from a screen starts and ends, and how much of a form's files
    // is sent.
    @objc public func visitProgress(_ invoke: Invoke) throws {
        let args = try invoke.parseArgs(LairportVisitProgressArgs.self)
        invoke.resolve()
        DispatchQueue.main.async {
            // The user can leave the screen before its visit ends.
            let running = args.running && self.screenShown
            // A visit that keeps the screen's state, such as a search, doesn't leave it.
            let counts = args.kind != "page" || !self.keepsState
            self.screens?.progress(kind: args.kind, running: running && counts, percent: args.percent)
            if args.kind == "more" { return }
            if !running { self.endLoading() } else if args.percent == nil { self.showLoading() }
        }
    }

    // A visit from a screen failed. The screen stays, with what the user typed.
    @objc public func visitFailed(_ invoke: Invoke) throws {
        let args = try invoke.parseArgs(LairportVisitFailedArgs.self)
        invoke.resolve()
        DispatchQueue.main.async { self.showFailure(args.reason == "expired" ? 419 : args.status) }
    }

    private func showFailure(_ status: Int) {
        endVisit()
        let message = failure(status)
        lateFailure = message
        screens?.fail(message)
        showBanner(message, for: 3.5)
    }

    private func failure(_ status: Int) -> String {
        switch status {
        FAILURES
        }
    }

    private func endVisit() {
        keepsState = false
        screens?.endVisit()
        endLoading()
    }

    // A page that takes over 400 ms shows that it's on its way: with a thin bar over a screen, or a
    // spinner until the first screen draws.
    private func showLoading() {
        loadingWait?.cancel()
        let wait = DispatchWorkItem { [weak self] in self?.drawLoading() }
        loadingWait = wait
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.4, execute: wait)
    }

    private func drawLoading() {
        loadingSign?.removeFromSuperview()
        guard let webview = webview, let parent = webview.superview else { return }
        let sign: UIView = screenShown ? UIProgressView(progressViewStyle: .bar) : UIActivityIndicatorView(style: .large)
        sign.translatesAutoresizingMaskIntoConstraints = false
        parent.addSubview(sign)
        loadingSign = sign
        let page = webview.safeAreaLayoutGuide
        if let bar = sign as? UIProgressView {
            NSLayoutConstraint.activate([
                bar.topAnchor.constraint(equalTo: page.topAnchor),
                bar.leadingAnchor.constraint(equalTo: page.leadingAnchor),
                bar.trailingAnchor.constraint(equalTo: page.trailingAnchor),
            ])
            parent.layoutIfNeeded()
            // Nobody knows how long the server takes, so the bar slows down before the end.
            UIView.animate(withDuration: 10, delay: 0, options: .curveEaseOut) { bar.setProgress(0.9, animated: true) }
        } else if let spinner = sign as? UIActivityIndicatorView {
            NSLayoutConstraint.activate([
                spinner.centerXAnchor.constraint(equalTo: page.centerXAnchor),
                spinner.centerYAnchor.constraint(equalTo: page.centerYAnchor),
            ])
            spinner.startAnimating()
        }
    }

    private func endLoading() {
        loadingWait?.cancel()
        loadingWait = nil
        loadingSign?.removeFromSuperview()
        loadingSign = nil
    }

    private lazy var screenActions = LairportScreenActions(
        visit: { [weak self] url, replace, keepState in
            guard let self = self else { return }
            self.visit(
                self.serverURL(url), fromTab: false,
                options: "{ replace: \(replace), preserveState: \(keepState), preserveScroll: \(keepState) }")
            self.keepsState = keepState
        },
        post: { [weak self] url, data, files, replace in
            guard let self = self else { return }
            self.keepsState = false
            if self.offlinePage() != nil { return self.queueForm(url, data, files) }
            guard let page = self.webview?.url, let server = self.appOrigin, self.onServer(page) else { return self.hideScreen() }
            guard self.onServer(self.resolve(url, on: page)) else {
                self.endVisit()
                return NSLog("%@", "The form for \(url) wasn't sent, because it isn't on the app's server. Use a path, such as `/login`.")
            }
            // The WebView gives the address of a page on its way while the last one still runs, so the
            // script checks where it is too. It also reads the form's address as the page does, which
            // takes `/\evil.com` for another host.
            let quoted = String(data: try! JSONSerialization.data(withJSONObject: [url, server.absoluteString]), encoding: .utf8)!
            self.webview?.evaluateJavaScript(
                "location.origin === \(quoted)[1] && new URL(\(quoted)[0], location.href).origin === location.origin && window.__lairportPost && window.__lairportPost(\(quoted)[0], \(data), \(files), { replace: \(replace) })"
            ) { [weak self] started, _ in
                // Without the page's hook, or when it refuses the form, nothing says that it ended.
                if started as? Bool != true { self?.endVisit() }
            }
        },
        back: { [weak self] in self?.back() },
        reload: { [weak self] only in
            guard let self = self else { return }
            // On the offline page, a pull asks the server first, as Try again does. Your own offline
            // page has no hook for that, so there it opens the page.
            if let to = self.offlinePage() {
                let quoted = String(data: try! JSONSerialization.data(withJSONObject: [to.absoluteString]), encoding: .utf8)!
                self.webview?.evaluateJavaScript("window.__lairportRetry ? window.__lairportRetry() : location.assign(\(quoted)[0])")
            } else {
                let props = String(data: try! JSONSerialization.data(withJSONObject: only), encoding: .utf8)!
                self.webview?.evaluateJavaScript("window.__lairportReload ? window.__lairportReload(\(props)) : location.reload()")
            }
        },
        loadMore: { [weak self] prop in
            let quoted = String(data: try! JSONSerialization.data(withJSONObject: [prop]), encoding: .utf8)!
            self?.webview?.evaluateJavaScript("window.__lairportMore && window.__lairportMore(\(quoted)[0])")
        },
        showWebPage: { [weak self] in
            guard let self = self else { return }
            self.webPage = self.webview?.url.map(self.decoded)
            self.follow()
        },
        forgetPages: { [weak self] in self?.forgetPages() },
        fail: { [weak self] status in self?.showFailure(status) },
        theme: { UserDefaults.standard.string(forKey: "lairport.theme") ?? "system" },
        setTheme: { [weak self] theme in
            UserDefaults.standard.set(theme, forKey: "lairport.theme")
            self?.applyTheme()
            // The web pages keep the setting too, as when a page calls `native.setTheme`.
            let quoted = String(data: try! JSONSerialization.data(withJSONObject: [theme]), encoding: .utf8)!
            self?.webview?.evaluateJavaScript("window.dispatchEvent(new CustomEvent('lairport:theme', { detail: \(quoted)[0] }))")
        }
    )

    // A saved screen on the offline page has no server to send its form to. With the `offline` plugin,
    // the page keeps the form on the phone, but not its files, and `formQueued` says if it did.
    // `@lairport/core` sends it only for its owner: the one that `native.offline.as()` named, or else
    // `auth.user`. A page with neither keeps none.
    private func queueForm(_ url: String, _ data: String, _ files: String) {
        guard files == "[]", let user = savedUser else { return showQueued(false) }
        let quoted = String(data: try! JSONSerialization.data(withJSONObject: [url, user] as [Any]), encoding: .utf8)!
        webview?.evaluateJavaScript(
            "!!window.__lairportQueue && window.__lairportQueue(\(quoted)[0], \(data), \(quoted)[1])"
        ) { [weak self] taken, _ in
            if taken as? Bool != true { self?.showQueued(false) }
        }
    }

    @objc public func formQueued(_ invoke: Invoke) throws {
        let args = try invoke.parseArgs(LairportFormQueuedArgs.self)
        invoke.resolve()
        DispatchQueue.main.async { self.showQueued(args.saved) }
    }

    private func showQueued(_ saved: Bool) {
        endVisit()
        let offline = lairportText("You're offline. Connect to the internet, then try again.")
        let text = saved ? lairportText("Saved. It will send when you're back online.") : offline
        if !saved { screens?.fail(text) }
        showBanner(text, for: 3.5)
    }

    // The page the offline page stands in for, while it shows.
    private func offlinePage() -> URL? {
        guard let url = webview?.url, url.scheme == "lairport" else { return nil }
        return URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems?
            .first { $0.name == "to" }?.value.flatMap { resolve($0) }
    }

    // A saved screen's links go to the server its page came from, not the offline page's origin.
    private func serverURL(_ url: String) -> String {
        guard let to = offlinePage() else { return url }
        return resolve(url, on: to)?.absoluteString ?? url
    }

    // iOS 15 and 16 can't read an address with a character such as `|` until it is encoded.
    private func resolve(_ address: String, on base: URL? = nil) -> URL? {
        if let url = URL(string: address, relativeTo: base) { return url.absoluteURL }
        let allowed = CharacterSet.urlQueryAllowed.union(CharacterSet(charactersIn: "%#"))
        return address.addingPercentEncoding(withAllowedCharacters: allowed)
            .flatMap { URL(string: $0, relativeTo: base)?.absoluteURL }
    }

    // A page's address to compare, without its fragment. The server and WebKit can encode it differently.
    private func decoded(_ url: URL) -> String {
        let query = url.query.map { "?" + ($0.removingPercentEncoding ?? $0) } ?? ""
        return (origin(url)?.absoluteString ?? "") + url.path + query
    }

    // The `save_offline` pages as they were last shown, by their URL. Read and write them on `pageQueue`.
    private nonisolated func savedPages() -> URL? {
        try? FileManager.default.url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
            .appendingPathComponent("lairport-pages", isDirectory: true)
    }

    // Every address of one server gives the same file, so a page that a redirect led to, such as on
    // `server.next_url`, is found by the address the app opened. Call it on the main thread.
    private func savedPageFile(_ url: URL) -> URL? {
        let server = origin(url)?.absoluteString ?? ""
        let address = [serverAddresses, pickedAddresses].first { $0.contains(server) }?.first ?? server
        let page = address + String(decoded(url).dropFirst(server.count))
        let digest = SHA256.hash(data: Data(page.utf8))
        return savedPages()?.appendingPathComponent(digest.map { String(format: "%02x", $0) }.joined() + ".json")
    }

    // Seven days at most. An older version of the app kept every native page, in files without `.json`.
    private nonisolated func savedPageAge(_ file: URL) -> TimeInterval? {
        guard file.pathExtension == "json",
            let saved = try? file.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate else { return nil }
        let age = Date().timeIntervalSince(saved)
        return (0..<7 * 24 * 60 * 60).contains(age) ? age : nil
    }

    private nonisolated func dropOldPages() {
        guard let dir = savedPages(),
            let files = try? FileManager.default.contentsOfDirectory(at: dir, includingPropertiesForKeys: nil) else { return }
        let ages = files.compactMap { file in savedPageAge(file).map { (file: file, age: $0) } }
        let kept = ages.sorted { $0.age < $1.age }.prefix(50).map { $0.file }
        for file in files where !kept.contains(file) { try? FileManager.default.removeItem(at: file) }
    }

    // The folder stays out of backups, as the WebView's data does, and nobody can read a page while
    // the phone is locked.
    private func keepPage(_ url: URL, _ page: Data) {
        guard let dir = savedPages(), let file = savedPageFile(url) else { return }
        var page = page
        // In front of the page's own keys, so the rest stays as the page wrote it.
        if let owner = namedOwner,
            let name = try? JSONSerialization.data(withJSONObject: owner, options: .fragmentsAllowed) {
            page = Data("{\"\(pageOwnerKey)\":".utf8) + name + Data(",".utf8) + page.dropFirst()
        }
        let kept = page
        pageQueue.async {
            self.makeFolderWithoutBackup(dir)
            try? kept.write(to: file, options: [.atomic, .completeFileProtection])
            self.dropOldPages()
        }
    }

    private func excludeFromBackups() {
        guard let support = try? FileManager.default.url(
            for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true) else { return }
        for path in backupExcludes {
            makeFolderWithoutBackup(support.appendingPathComponent(path, isDirectory: true))
        }
    }

    // The mark on a folder covers every file in it.
    private nonisolated func makeFolderWithoutBackup(_ url: URL) {
        var folder = url
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try? folder.setResourceValues(values)
    }

    private func savedPage(_ url: URL) -> Data? {
        guard let file = savedPageFile(url) else { return nil }
        return pageQueue.sync { savedPageAge(file) == nil ? nil : try? Data(contentsOf: file) }
    }

    // The page moves into a sheet, and a picture of the page before it takes its place.
    private func present(_ webview: WKWebView, page: String) {
        if let sheet = sheet {
            sheet.topViewController?.title = webview.title
            return
        }
        guard let parent = webview.superview, parent.window?.rootViewController != nil else { return }
        let backdrop = UIView(frame: webview.frame)
        backdrop.backgroundColor = webview.backgroundColor
        if let next = nextBackdrop, next.path == page {
            next.picture.frame = backdrop.bounds
            next.picture.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            backdrop.addSubview(next.picture)
        }
        nextBackdrop = nil
        parent.insertSubview(backdrop, aboveSubview: webview)
        self.backdrop = backdrop

        let content = UIViewController()
        content.title = webview.title
        content.navigationItem.leftBarButtonItem = UIBarButtonItem(
            barButtonSystemItem: .close, target: self, action: #selector(closeSheet))
        content.navigationItem.leftBarButtonItem?.accessibilityLabel = lairportText("Close")
        webview.removeFromSuperview()
        webview.translatesAutoresizingMaskIntoConstraints = true
        webview.frame = content.view.bounds
        webview.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        content.view.addSubview(webview)
        let sheet = UINavigationController(rootViewController: content)
        sheet.presentationController?.delegate = self
        self.sheet = sheet
        onTop { [weak self] host in
            // Another visit can close it before it shows.
            if self?.sheet === sheet { host?.present(sheet, animated: true) }
        }
    }

    // Close, or a swipe down, goes back to the page under the sheet.
    @objc private func closeSheet() {
        sheet?.presentingViewController?.dismiss(animated: true) { [weak self] in self?.closed() }
    }

    func presentationControllerDidDismiss(_ presentationController: UIPresentationController) {
        closed()
    }

    private func closed() {
        guard let webview = webview, sheet != nil else { return }
        restore(webview)
        closeToPage(webview)
    }

    // Goes back past every page the sheet showed, to the last one before it that isn't a sheet's.
    private func closeToPage(_ webview: WKWebView) {
        let pages = webview.backForwardList.backList.map { $0.url }
        let under = pages.lastIndex { $0.scheme != "lairport" && !(rule(of: $0)?.modal ?? false) }
        if let under = under, origin(pages[under]) != nil {
            webview.evaluateJavaScript("history.go(\(under - pages.count))")
        } else {
            // The app opened on the sheet's page, from a link, so there is no page under it.
            open(filled(tabs.first?.path ?? "/"))
        }
    }

    // An open sheet closes, and the page it held shows under it. What presented the sheet dismisses
    // it, because a sheet with a dialog over it would dismiss only the dialog.
    private func leaveSheet(_ webview: WKWebView) {
        if let sheet = sheet {
            sheet.presentingViewController?.dismiss(animated: true)
            restore(webview)
        }
        backdrop?.removeFromSuperview()
        backdrop = nil
    }

    // The page moves back under the picture, which goes once the page before it shows.
    private func restore(_ webview: WKWebView) {
        guard let backdrop = backdrop, let parent = backdrop.superview else { return }
        sheet = nil
        webview.removeFromSuperview()
        parent.insertSubview(webview, belowSubview: backdrop)
        pin(webview, in: parent)
    }

    // `native.setTheme`: the app's own Appearance setting, kept for the next launch. The header,
    // tab bar, status bar, and the page's `prefers-color-scheme` all follow the window's style.
    @objc public func setTheme(_ invoke: Invoke) throws {
        let args = try invoke.parseArgs(LairportThemeArgs.self)
        UserDefaults.standard.set(args.theme, forKey: "lairport.theme")
        DispatchQueue.main.async { self.applyTheme() }
        invoke.resolve()
    }

    private func applyTheme() {
        let style: UIUserInterfaceStyle
        switch UserDefaults.standard.string(forKey: "lairport.theme") {
        case "light": style = .light
        case "dark": style = .dark
        default: style = .unspecified
        }
        webview?.window?.overrideUserInterfaceStyle = style
    }

    // Each tab keeps its own stack of pages: a tab's own page starts it, a visit pushes, and Back
    // pops, so Back never leaves the tab the page is under. A page that `replaced` the top one, which
    // is off the stack by now, is no step back, even to the address of the page before.
    private func stacked(_ url: URL, on stack: [URL], root: Bool, replaced: Bool) -> [URL] {
        if root {
            return [url]
        }
        if !replaced && stack.count >= 2 && stack[stack.count - 2] == url {
            return Array(stack.dropLast())
        }
        return stack.last == url ? stack : stack + [url]
    }

    // The header's Back lets the page's own `native.app.onBack` handlers take it first, such as to
    // close a menu. A page that a swipe moved then slides back into place.
    @objc private func back() {
        webview?.evaluateJavaScript("window.__lairportBack ? window.__lairportBack() === true : false") { [weak self] taken, _ in
            guard let self = self else { return }
            if (taken as? Bool) == true {
                self.putPageBack()
            } else {
                self.goBack()
            }
        }
    }

    // Back goes down the tab's stack, the way the WebView's history does when it agrees, so the
    // page keeps its scroll position.
    private func goBack() {
        guard let webview = webview else { return }
        slideBack()
        // The offline page is in no stack, and the page before it is the last one that loaded.
        if webview.url?.scheme == "lairport" { return historyBack() }
        guard let tab = currentTab, var stack = stacks[tab], stack.count > 1 else {
            // Back on a server's first tab page returns to the connect page.
            return picksServer && currentTab == 0 ? changeServer() : historyBack()
        }
        stack.removeLast()
        stacks[tab] = stack
        if webview.backForwardList.backItem?.url == stack.last {
            historyBack()
        } else if let page = stack.last {
            visit(page.absoluteString, fromTab: false)
            backTo = page
        }
    }

    // The page's own history.back(), because WebKit's goBack skips entries a page added without a
    // tap, which every visit a tab or Back starts is.
    private func historyBack() {
        webview?.evaluateJavaScript("history.back()")
    }

    // The page Back returns to: the one before it in its tab's stack, or else in the history.
    private func pageBehind() -> URL? {
        if webview?.url?.scheme != "lairport", let tab = currentTab, let stack = stacks[tab], stack.count > 1 {
            return stack[stack.count - 2]
        }
        return webview?.backForwardList.backItem?.url
    }

    private var rightToLeft: Bool { webview?.effectiveUserInterfaceLayoutDirection == .rightToLeft }

    // The WebView, and the native screen over it.
    private func pageViews() -> [UIView] { [webview, screens?.view].compactMap { $0 } }

    // The page as it looks now, with a native screen over it, for motion and swipes. The system's
    // Reduce Motion turns both off, and then a swipe still goes back as the finger lifts.
    private func takePicture() -> UIView? {
        guard !UIAccessibility.isReduceMotionEnabled, sheet == nil, cover == nil,
            let webview = webview, let parent = webview.superview, !webview.frame.isEmpty else { return nil }
        let picture = parent.resizableSnapshotView(from: webview.frame, afterScreenUpdates: false, withCapInsets: .zero)
        picture?.frame = webview.frame
        return picture
    }

    // A visit is on its way, so the page's picture is taken before it changes.
    private func leavePage(for url: String, animate: Bool) {
        guard let webview = webview, let page = webview.url else { return }
        let picture = takePicture()
        if let picture = picture {
            dropOldPictures()
            pictures.removeAll { $0.page == page }
            pictures.append(LairportPicture(
                page: page, view: picture, size: webview.window?.bounds.size ?? .zero, style: webview.traitCollection.userInterfaceStyle))
            if pictures.count > 5 { pictures.removeFirst() }
        }
        // Back can start a visit of its own.
        if let back = turn?.back, back.absoluteString == url { return }
        endMotion()
        if animate, let picture = picture {
            turn = LairportTurn(page: page, back: nil, picture: picture)
        }
    }

    // A picture in the other theme, or in another size after the screen turned, is of no use.
    private func dropOldPictures() {
        let size = webview?.window?.bounds.size ?? .zero
        let style = webview?.traitCollection.userInterfaceStyle
        pictures.removeAll { $0.size != size || $0.style != style }
    }

    @objc private func forgetPictures() {
        pictures.removeAll()
    }

    // Inertia changes the address before it draws the page, so until then the old page's picture
    // covers the WebView. The same path is no step, on Back too, nor is another page than Back asked for.
    private func coverOldPage(_ url: URL, wentBack: Bool) {
        guard let turn = turn, !turn.swiped, cover == nil, turn.page != url else { return }
        let step = turn.page.path != url.path && (turn.back.map { $0 == url } ?? !wentBack)
        guard step else { return endMotion() }
        cover = turn.picture
        placeCoverOver()
        uncoverSoon()
    }

    // Over the page, and under the header and the tab bar.
    private func placeCoverOver() {
        guard let cover = cover, let webview = webview, let parent = webview.superview else { return }
        let top = pageViews().last { $0.superview === parent } ?? webview
        parent.insertSubview(cover, aboveSubview: top)
    }

    // A page that never says it has drawn shows after a second, without motion.
    private func uncoverSoon() {
        let deadline = DispatchWorkItem { [weak self] in self?.endMotion() }
        coverDeadline = deadline
        DispatchQueue.main.asyncAfter(deadline: .now() + 1, execute: deadline)
    }

    // The new page has drawn: it slides in over the old one, or on Back the old one slides out.
    private func pageDrew() {
        guard let started = turn, let url = webview?.url, url != started.page else { return }
        if cover == nil { follow() }
        guard let turn = turn, let cover = cover, let webview = webview, let parent = cover.superview else { return }
        if turn.swiped {
            self.turn?.drew = true
            if turn.out { slide(0.15) { cover.alpha = 0 } }
            return
        }
        coverDeadline?.cancel()
        self.turn = nil
        if turn.back == nil {
            parent.insertSubview(cover, belowSubview: webview)
            movePage(1)
            slide(0.35) { self.movePage(0) }
        } else {
            let width = parent.bounds.width * (rightToLeft ? -1 : 1)
            pageViews().forEach { $0.transform = CGAffineTransform(translationX: -0.3 * width, y: 0) }
            slide(0.35) {
                self.pageViews().forEach { $0.transform = .identity }
                cover.transform = CGAffineTransform(translationX: width, y: 0)
            }
        }
    }

    // How far the page is off the screen, from 0 to 1, over the picture, which moves less, as in
    // other iOS apps.
    private func movePage(_ share: CGFloat) {
        guard let cover = cover, let parent = cover.superview else { return }
        let width = parent.bounds.width * (rightToLeft ? -1 : 1)
        pageViews().forEach { $0.transform = CGAffineTransform(translationX: share * width, y: 0) }
        cover.transform = CGAffineTransform(translationX: -0.3 * (1 - share) * width, y: 0)
    }

    private func slide(_ seconds: TimeInterval, _ changes: @escaping () -> Void) {
        let moved = cover
        UIView.animate(withDuration: seconds, delay: 0, options: .curveEaseOut, animations: changes) { [weak self] _ in
            if let self = self, self.cover === moved { self.endMotion() }
        }
    }

    // The page is in place, with no picture over or under it.
    private func endMotion() {
        turn = nil
        coverDeadline?.cancel()
        coverDeadline = nil
        guard let cover = cover else { return }
        self.cover = nil
        for view in pageViews() + [cover] {
            view.layer.removeAllAnimations()
            view.transform = .identity
        }
        cover.alpha = 1
        cover.removeFromSuperview()
    }

    // Not in a sheet, on the connect page, or where the header would show no Back.
    func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
        sheet == nil && cover == nil && canGoBack()
    }

    // The page and a native screen scroll only once the touch turns out not to be a swipe back.
    func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldBeRequiredToFailBy otherGestureRecognizer: UIGestureRecognizer) -> Bool {
        otherGestureRecognizer is UIPanGestureRecognizer
    }

    @objc private func swiped() {
        guard let parent = swipe.view, parent.bounds.width > 0 else { return }
        let way: CGFloat = rightToLeft ? -1 : 1
        let share = min(max(swipe.translation(in: parent).x * way / parent.bounds.width, 0), 1)
        switch swipe.state {
        case .began:
            startSwipe(in: parent)
            movePage(share)
        case .changed:
            movePage(share)
        case .ended:
            // Past a third of the page, or a flick.
            let speed = swipe.velocity(in: parent).x * way
            if speed > 500 || (share > 1.0 / 3 && speed > -500) {
                if cover != nil { uncoverSoon() }
                back()
            } else {
                putPageBack()
            }
        default:
            putPageBack()
        }
    }

    // The page before this one, as the user left it, goes under the page. Without its picture,
    // there is only the page's color.
    private func startSwipe(in parent: UIView) {
        endMotion()
        guard !UIAccessibility.isReduceMotionEnabled, let webview = webview, let page = webview.url,
            webview.superview === parent else { return }
        dropOldPictures()
        let behind = pageBehind()
        let blank = UIView(frame: webview.frame)
        blank.backgroundColor = webview.backgroundColor
        let picture = pictures.last(where: { $0.page == behind })?.view ?? blank
        turn = LairportTurn(page: page, back: behind, picture: picture, swiped: true)
        cover = picture
        parent.insertSubview(picture, belowSubview: webview)
    }

    private func putPageBack() {
        guard turn?.swiped == true else { return }
        coverDeadline?.cancel()
        slide(0.25) { self.movePage(0) }
    }

    // Back is on its way. After a swipe the page moves the rest of the way out, and the picture
    // takes its place until the page before it has drawn. After a tap it slides out once that page
    // has drawn.
    private func slideBack() {
        if let cover = cover, turn?.swiped == true {
            UIView.animate(withDuration: 0.2, delay: 0, options: .curveEaseOut, animations: { self.movePage(1) }) { [weak self] _ in
                guard let self = self, self.cover === cover, let turn = self.turn else { return }
                if turn.drew { return self.endMotion() }
                self.turn?.out = true
                self.placeCoverOver()
                self.pageViews().forEach { $0.transform = .identity }
            }
        } else if let page = webview?.url, let behind = pageBehind(), let picture = takePicture() {
            endMotion()
            turn = LairportTurn(page: page, back: behind, picture: picture)
        }
    }

    private func segments(_ path: String) -> [Substring] {
        path.split(separator: "/")
    }

    // Tabs rank by their segments, then by their plain ones: /{household}/lists and /settings both
    // win over /{household}.
    private func rank(_ pattern: String) -> (Int, Int) {
        let parts = segments(pattern)
        return (parts.count, parts.filter { !$0.hasPrefix("{") }.count)
    }

    // The values a tab's path takes from a page under it, such as ["household": "sunny-house"]
    // for /{household}/lists and /sunny-house/lists/7, or nil when the page isn't under it.
    private func parameters(_ pattern: String, _ page: String) -> [String: String]? {
        let (want, have) = (segments(pattern), segments(page))
        guard want.count <= have.count else { return nil }
        var values: [String: String] = [:]
        for (part, segment) in zip(want, have) {
            if part.hasPrefix("{") && part.hasSuffix("}") {
                values[String(part.dropFirst().dropLast())] = String(segment)
            } else if part != segment {
                return nil
            }
        }
        return values
    }

    // A tab's path with its route parameters filled from the pages seen so far, or the start
    // page while one is still unknown.
    private func filled(_ pattern: String) -> String {
        var missing = false
        let parts = segments(pattern).map { part -> String in
            guard part.hasPrefix("{") && part.hasSuffix("}") else { return String(part) }
            guard let value = routeValues[String(part.dropFirst().dropLast())] else {
                missing = true
                return ""
            }
            return value
        }
        return missing ? "/" : "/" + parts.joined(separator: "/")
    }

    // Another tab opens the page it last showed, as in other iOS apps, unless that page was for
    // other route values, such as another household. Tapping the current tab again goes back to
    // its page, or reloads it when already there.
    func tabBar(_ tabBar: UITabBar, didSelect item: UITabBarItem) {
        if item.tag != currentTab, let last = stacks[item.tag]?.last,
            parameters(tabs[item.tag].path, last.path.isEmpty ? "/" : last.path)?.allSatisfy({ routeValues[$0.key] == $0.value }) == true {
            visit(last.absoluteString, fromTab: false)
        } else {
            open(filled(tabs[item.tag].path), fromTab: true)
        }
    }

    // A tab or menu link opens its page on the app's own server, whatever page shows, and reloads
    // it when it is already open. When no page of the server has shown yet, that is the server the
    // offline page waits for. `@lairport/core` takes a visit without options for a tap on a tab, which
    // moves no page in.
    private func open(_ path: String, fromTab: Bool = false) {
        guard let webview = webview, let url = webview.url, let server = appOrigin ?? pickedServer ?? offlinePage(),
            let target = URL(string: path, relativeTo: server)?.absoluteURL else { return }
        let landedHere = fromTab && url == tabLanding && tabs.firstIndex { $0.path == path } == currentTab
        if (origin(target) == origin(url) && target.path == url.path && url.query == nil) || landedHere {
            webview.reload()
        } else {
            visit(target.absoluteString, fromTab: fromTab, options: fromTab ? "undefined" : "{}")
        }
    }

    // An Inertia visit when the page has `@lairport/core` set up, so the layout and its state
    // stay, as with a `<Link>`; a full load otherwise.
    private func visit(_ url: String, fromTab: Bool, options: String = "undefined") {
        guard let webview = webview,
            let data = try? JSONSerialization.data(withJSONObject: [url]),
            let literal = String(data: data, encoding: .utf8) else { return }
        tabTapped = fromTab
        backTo = nil
        keepsState = false
        webview.evaluateJavaScript(
            "(u => window.__lairportVisit ? window.__lairportVisit(u, \(options)) : location.assign(u))(\(literal)[0])")
    }
}

/// A `#RRGGBB` color from lairport.toml.
private func lairportColor(_ hex: String) -> UIColor {
    let value = UInt32(hex.dropFirst(), radix: 16) ?? 0
    return UIColor(
        red: CGFloat((value >> 16) & 0xFF) / 255, green: CGFloat((value >> 8) & 0xFF) / 255,
        blue: CGFloat(value & 0xFF) / 255, alpha: 1)
}

@_cdecl("init_plugin_lairport")
public func initPlugin() -> Plugin {
    return LairportPlugin()
}
"##;

// `Survivor` stands in for WRY's `RustWebViewClient`. A new override there must be forwarded here,
// or the app loses it without an error.
// Crashed pages: Upstream: https://github.com/tauri-apps/wry/pull/2007. Remove when WRY handles
// `onRenderProcessGone`.
// Failed loads: Upstream: https://github.com/tauri-apps/wry/pull/1993. Remove when WRY reports
// failed page loads.
const ANDROID_PLUGIN: &str = r#"// @generated by `lairport sync` from lairport.toml. Do not edit.
package PACKAGE

import android.app.Activity
import android.app.KeyguardManager
import android.content.Context
import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import android.content.res.ColorStateList
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Build
import android.os.SystemClock
import android.view.Menu
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.view.accessibility.AccessibilityNodeInfo
import android.webkit.ClientCertRequest
import android.webkit.HttpAuthHandler
import android.webkit.RenderProcessGoneDetail
import android.webkit.SafeBrowsingResponse
import android.webkit.SslErrorHandler
import android.webkit.ValueCallback
import android.webkit.WebBackForwardList
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import androidx.activity.OnBackPressedCallback
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.pm.PackageInfoCompat
import androidx.core.graphics.ColorUtils
import androidx.core.view.AccessibilityDelegateCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import androidx.swiperefreshlayout.widget.SwipeRefreshLayout
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.google.android.material.appbar.MaterialToolbar
import com.google.android.material.bottomnavigation.BottomNavigationView
import com.google.android.material.bottomsheet.BottomSheetDialog
import com.google.android.material.navigation.NavigationBarView
import com.google.android.material.progressindicator.CircularProgressIndicator
import com.google.android.material.progressindicator.LinearProgressIndicator
import com.google.android.material.snackbar.Snackbar

@InvokeArg
class ToastArgs {
    var message: String = ""
    var duration: String = "short"
}

@InvokeArg
class SheetAction {
    var label: String = ""
    var destructive: Boolean = false
}

@InvokeArg
class ActionSheetArgs {
    var title: String? = null
    var message: String? = null
    var actions: List<SheetAction> = listOf()
}

@InvokeArg
class MessageDialogArgs {
    var title: String? = null
    var message: String = ""
    var okLabel: String? = null
    var cancelLabel: String? = null
}

@InvokeArg
class OrientationArgs {
    var orientation: String? = null
}

@InvokeArg
class KeepAwakeArgs {
    var on: Boolean = false
}

/// A button or menu item of the page's `<NativeHeader>`. `icon` is a built-in icon's name, as in
/// `[[tabs]]`.
@InvokeArg
class HeaderItem {
    var id: String = ""
    var label: String = ""
    var icon: String? = null
    var disabled: Boolean = false
    var destructive: Boolean = false
}

/// `url` is the page the items are for.
@InvokeArg
class HeaderActionsArgs {
    var url: String = ""
    var actions: List<HeaderItem> = listOf()
    var menu: List<HeaderItem> = listOf()
}

@InvokeArg
class TitleArgs {
    var title: String? = null
}

@InvokeArg
class PageDialogArgs {
    var open: Boolean = false
}

@InvokeArg
class PageArgs {
    var signedOut: Boolean = false
    var userChanged: Boolean = false
}

/// `kind` is `page`, `form`, or `more`, for the next rows of a list.
@InvokeArg
class VisitProgressArgs {
    var kind: String = ""
    var running: Boolean = false
    var percent: Int? = null
}

/// `status` is the HTTP status, or 0 when no answer came. `reason` is `expired` when the server
/// refused the form's CSRF token.
@InvokeArg
class VisitFailedArgs {
    var status: Int = 0
    var reason: String? = null
}

@InvokeArg
class FormQueuedArgs {
    var saved: Boolean = false
}

@InvokeArg
class ThemeArgs {
    var theme: String = "system"
}

@InvokeArg
class ConnectBarsArgs {
    var color: String = ""
}

@InvokeArg
class ServerOpenedArgs {
    var addresses: List<String> = listOf()
}

@InvokeArg
class VisitArgs {
    var url: String = ""
    var animate: Boolean = false
}

/// A step from `page` to a new page, or to `back`, the one before it.
class Turn(val page: String, val back: String?)

@InvokeArg
class ShareArgs {
    var title: String? = null
    var text: String? = null
    var url: String? = null
}

/// A tab from `[[tabs]]`, or a link from `[[menu]]`, in lairport.toml.
class Tab(val title: String, val path: String, val icon: Int)

/// The app's own texts and titles in other languages, by lowercase language tag and then by the
/// English text, from the app's `lang/*.json`.
private val translations: Map<String, Map<String, String>> = TRANSLATIONS

/// `text`, which is English, in the phone's language when the app has it: the exact one, then the
/// same without its script, such as `zh-cn` for `zh-hans-cn`, then ever shorter ones.
fun lairportText(text: String): String {
    val tag = android.os.LocaleList.getDefault()[0].toLanguageTag().lowercase(java.util.Locale.ROOT)
    val parts = tag.split("-")
    val shorter = parts.indices.reversed().map { parts.take(it + 1).joinToString("-") }
    val texts = (listOf(tag, "${parts.first()}-${parts.last()}") + shorter).firstNotNullOfOrNull { translations[it] }
    return texts?.get(text) ?: text
}

/// A rule from `[[rules]]` in lairport.toml. A page takes each setting from the last matching rule
/// that sets it, so `null` leaves it to the rules before.
/// `presentation` is `push`, `modal`, or `native`.
class Rule(
    val patterns: List<Regex>,
    val pullToRefresh: Boolean?,
    val header: Boolean?,
    val presentation: String?,
    val saveOffline: Boolean?,
)

/// What a page's matching rules add up to.
class PageRule(val pullToRefresh: Boolean, val header: Boolean, val presentation: String, val saveOffline: Boolean) {
    val modal get() = presentation == "modal"
    val native get() = presentation == "native"
}

/// A rule's pattern, or null when this phone can't read it. A bad one is logged and matches no
/// page, and the rest of its rule stays.
private fun pattern(text: String): Regex? = runCatching { Regex(text) }.getOrElse {
    android.util.Log.w("Lairport", "Lairport skips the pattern `$text` in [[rules]], because Android can't read it.")
    null
}

/// The rules in a server's path-configuration.json, or null when they can't stand in for the
/// built-in ones: the first rule must match every page with `.*` and set every key, as the
/// built-in first rule does.
fun parseRules(text: String): List<Rule>? {
    val json = org.json.JSONObject(text)
    if (json.optInt("version") != 1) return null
    val list = json.getJSONArray("rules")
    val parsed = (0 until list.length()).map { index ->
        val rule = list.getJSONObject(index)
        val patterns = rule.getJSONArray("patterns")
        val properties = rule.optJSONObject("properties") ?: org.json.JSONObject()
        fun flag(key: String): Boolean? = if (properties.has(key)) properties.getBoolean(key) else null
        val presentation = if (properties.has("presentation")) properties.getString("presentation") else null
        Rule((0 until patterns.length()).mapNotNull { pattern(patterns.getString(it)) }, flag("pull_to_refresh"), flag("header"), presentation, flag("save_offline"))
    }
    val first = parsed.firstOrNull() ?: return null
    val complete = first.patterns.any { it.pattern == ".*" } &&
        first.pullToRefresh != null && first.header != null && first.presentation != null
    return if (complete) parsed else null
}

/// What a native screen asks of the app: open a page, send a form, or go back. Each goes through
/// the WebView, as the page's own links and forms do.
/// `visit` takes the page's address, whether it replaces this one in the history, and whether it
/// keeps the page's state. `post` takes the form's address, its data and files as JSON, and whether
/// the page that answers replaces this one in the history.
/// `reload` loads these props again, or all of them when the list is empty, as pull to refresh does,
/// and `loadMore` adds the next page of an `inertia::scroll` prop to its rows. `showWebPage` shows
/// this page as a web page until the user leaves it, and `forgetPages` deletes the pages kept for
/// offline. `fail` says why a form can't be sent, by the HTTP status a server would answer. `theme`
/// and `setTheme` read and change the app's Appearance setting, `light`, `dark`, or `system`.
class ScreenActions(
    val visit: (String, Boolean, Boolean) -> Unit,
    val post: (String, String, String, Boolean) -> Unit,
    val back: () -> Unit,
    val reload: (List<String>) -> Unit,
    val loadMore: (String) -> Unit,
    val showWebPage: () -> Unit,
    val forgetPages: () -> Unit,
    val fail: (Int) -> Unit,
    val theme: () -> String,
    val setTheme: (String) -> Unit,
    /// The page's title, which TalkBack says as its screen appears.
    val title: () -> String,
)

/// The app's own screens, which `LairportScreens.kt` draws when apps/native/android/screens has them.
interface ScreenHost {
    /// Draws the screen for `page`, an Inertia page object as JSON, over the WebView in `frame`, or
    /// returns false when the app has no screen for its component. `saved` is a page kept from an
    /// earlier visit, shown while the server can't be reached.
    /// `refreshable` is the page's `pull_to_refresh`.
    fun show(frame: FrameLayout, page: String, saved: Boolean, refreshable: Boolean, night: Boolean, actions: ScreenActions): Boolean
    fun hide()
    /// The user came to another page. Going `back` shows its screen where the user left it, and with
    /// `keepState` the next screen keeps this one's state when both draw the same component.
    fun arrive(back: Boolean, keepState: Boolean)
    /// Drops the state of every screen, for another user or server.
    fun forgetStates()
    /// Shows whether a visit of this `kind` runs: `page`, `form`, or `more`. `percent` is how much of a
    /// form's files is sent.
    fun progress(kind: String, running: Boolean, percent: Int?)
    /// Tells the screen why its visit or form failed, because the app's own message can be under a
    /// dialog.
    fun fail(message: String)
    /// Ends all that shows a visit or a pull on its way.
    fun endVisit()
}

/// The plugin, so MainActivity can hand it the WebView of an activity Android made again.
private var lairportPlugin: LairportPlugin? = null

/// Called by MainActivity for each WebView it makes. See `LairportPlugin.reattach`.
fun reattachLairport(activity: Activity, webView: WebView) = lairportPlugin?.reattach(activity, webView)

@TauriPlugin(permissions = [Permission(strings = ["android.permission.ACCESS_LOCAL_NETWORK"], alias = "localNetwork")])
class LairportPlugin(private var activity: Activity) : Plugin(activity) {
    init {
        lairportPlugin = this
    }

    private val tabs = listOf<Tab>(
        TABS
    )
    // Replaced by the server's own rules once they arrive, so a deploy changes them without a new build.
    private val builtInRules = listOf<Rule>(
        Rule(listOf(Regex(".*")), true, true, "push", false),
        RULES
    )
    private var rules = builtInRules
    private val links = listOf<Tab>(
        MENU
    )
    private val hasHeader = HAS_HEADER
    // The app opens on its connect page and picks its server there: Preview and development builds.
    private val picksServer = PICKS_SERVER
    // `server.url`, and `server.next_url` while the site moves there.
    private val serverAddresses = listOf(SERVER_ADDRESSES)
    // The page a tab tap landed on, after any redirect, such as /settings/profile for /settings.
    private var tabLanding: String? = null
    private var tabTapped = false
    // The tab the page is under, and each tab's stack of pages. Tapping a tab opens the top of
    // its stack again.
    private var currentTab: Int? = null
    // The tab of the last page in the history. While a page the app loads is on its way,
    // `currentTab` is the new page's already.
    private var lastTab: Int? = null
    // Route parameters such as `household` in /{household}/lists, from the pages seen so far.
    private val routeValues = mutableMapOf<String, String>()
    private val stacks = mutableMapOf<Int, List<String>>()
    // The last page shown and its place in the WebView's history, which tell a page that replaced
    // it from one that came after it.
    private var lastPage: Pair<Int, String>? = null
    // The app's own server, which its tabs and menu open on: `server.url`, this machine under
    // `dev`, or the one picked on the connect page. A page of another allowed host is not under a tab.
    private var appOrigin: String? = null
    // The addresses of the server picked on the connect page, the one the user picked first. Its
    // first page can be another host's, such as a login provider's that it sends guests to.
    private var pickedAddresses = listOf<String>()
    private var header: MaterialToolbar? = null
    // The drawing of each built-in icon, for the page's own buttons.
    private val icons = mapOf<String, Int>(
        ICONS
    )
    // The buttons of the page's `<NativeHeader>`, until a full load replaces the page.
    private var pageButtons: HeaderActionsArgs? = null
    // Whether the page is another allowed host's, which gets neither the menu nor buttons.
    private var onOtherHost = false
    private var backIcon: android.graphics.drawable.Drawable? = null
    private var tabBar: BottomNavigationView? = null
    private var refresh: SwipeRefreshLayout? = null
    // Whether the page shows a sheet of its own, a modal <dialog> or a popover, which the page's
    // script reports, so pull to refresh leaves its gestures to it.
    @Volatile private var dialogOnPage = false
    // Whether the page keeps the pull under way, such as one in a list that can scroll up. Until
    // the page has answered, `pullAskedAt` is the time it was asked, else null.
    private var pageKeepsPull = false
    private var pullAskedAt: Long? = null
    private var column: LinearLayout? = null
    // A page from a `presentation = "modal"` rule opens in a sheet, over a picture of the page
    // before it, taken as `@lairport/core` starts the visit.
    private var sheet: FrameLayout? = null
    private var sheetCard: LinearLayout? = null
    private var sheetBar: MaterialToolbar? = null
    private var backdrop: ImageView? = null
    private var nextBackdrop: Pair<String, Bitmap>? = null
    // The step to another page that is on its way, which moves that page in.
    private var turn: Turn? = null
    private var barColor = Color.WHITE
    // The connect page's own color behind the status and navigation bars, such as the
    // introduction's navy, until a server's page loads.
    private var connectBars: Int? = null
    private var onTabPage = false
    private var keyboardOpen = false
    private var webView: WebView? = null
    // The frame the WebView sits in, where a native screen covers it.
    private var frame: FrameLayout? = null
    // The app's own screens for `presentation = "native"` pages, from apps/native/android/screens.
    private var screens: ScreenHost? = SCREENS
    private var screenShown = false
    // What shows that a page is on its way.
    private var loadingSign: View? = null
    // The page a screen asked to show as a web page, until the user leaves it, as `decoded` gives it.
    private var webPage: String? = null
    // The ID of the user the saved page on screen was for, who owns a form sent from it.
    private var savedUser: Any? = null
    // Why a visit failed while the page object before it was still on its way to the screen, such as
    // for an expired form, whose new props come first. That page would empty `navigator.failure`.
    private var lateFailure: String? = null
    // Who the page on screen named with `native.offline.as()`: an ID, JSON's null for nobody, or null
    // when it named no one.
    private var namedOwner: Any? = null
    // The last page and its place in the WebView's history, which tell a screen how the user came to it.
    private var arrived: Pair<Int, String>? = null
    // The page that Back opens with a visit, when the history has another one behind this.
    private var backTo: String? = null
    // Whether the screen's last visit keeps its state.
    private var keepsState = false
    // The page whose screen the hidden web page waits for, or that shows as it is for want of one.
    private var awaited: String? = null
    // Saved pages are written, read, and deleted in turn.
    private val pageQueue = java.util.concurrent.Executors.newSingleThreadExecutor()
    // How often the saved pages were forgotten, so a page read before a logout isn't saved after it.
    private var timesForgotten = 0
    private val back = object : OnBackPressedCallback(true) {
        override fun handleOnBackPressed() = goBack()
    }

    // Android makes the activity again for changes it can't hand to a running one, such as the
    // theme colors it applies just after the phone starts, and the new activity has a new
    // WebView. Tauri loads each plugin only once, so the header, tabs, and screen move to the new
    // WebView here, as the first one got them in `load`.
    fun reattach(activity: Activity, webView: WebView) {
        val old = this.webView ?: return
        if (old === webView) return
        old.removeCallbacks(revealPage)
        old.removeCallbacks(drawLoading)
        loadingSign = null
        awaited = null
        this.activity = activity
        header = null
        backIcon = null
        tabBar = null
        refresh = null
        column = null
        frame = null
        sheet = null
        sheetCard = null
        sheetBar = null
        backdrop = null
        nextBackdrop = null
        turn = null
        lastPage = null
        arrived = null
        keyboardOpen = false
        screenShown = false
        pageButtons = null
        keptAwake = false
        textScale = null
        screens = SCREENS
        load(webView)
    }

    // Wraps the WebView in pull to refresh, and puts the tab bar under it.
    override fun load(webView: WebView) {
        this.webView = webView
        dropUnsafeBridge(webView)
        scaleText(activity.resources.configuration)
        pageQueue.execute { runCatching { dropOldPages() } }
        // Added after Tauri's own, so it handles Back first.
        val owner = activity as AppCompatActivity
        owner.onBackPressedDispatcher.addCallback(owner, back)
        takeRememberedPage()
        webView.setDownloadListener { url, agent, disposition, type, _ ->
            runCatching { saveDownload(url, agent, disposition, type) }.onFailure {
                android.util.Log.e("Lairport", "${url.substringBefore('?')} can't be downloaded: ${it.message}")
                downloadEnded(url, null)
            }
        }
        webView.post {
            dropUnsafeBridge(webView)
            askForWebViewUpdate()
            // Tauri's client has no answer for a renderer Android stopped, so Android would end the
            // whole app. This one forwards everything else to Tauri's. Android 7 can't name the
            // client itself, but its WebView can.
            if (WebViewFeature.isFeatureSupported(WebViewFeature.GET_WEB_VIEW_CLIENT)) {
                webView.webViewClient = Survivor(WebViewCompat.getWebViewClient(webView))
            }
            if (WebViewFeature.isFeatureSupported(WebViewFeature.GET_WEB_CHROME_CLIENT)) {
                WebViewCompat.getWebChromeClient(webView)?.let { webView.webChromeClient = FilePicking(it) }
            }
            val parent = webView.parent as? ViewGroup ?: return@post
            val index = parent.indexOfChild(webView)
            val params = webView.layoutParams
            parent.removeView(webView)

            // The page sits in a frame of its own, because plugins such as the barcode scanner put
            // views beside it, in its parent, and pull to refresh lays out only its first child.
            val frame = FrameLayout(activity).apply {
                addView(webView, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
            }
            val refresh = object : SwipeRefreshLayout(activity) {
                override fun onInterceptTouchEvent(event: MotionEvent): Boolean {
                    if (event.actionMasked != MotionEvent.ACTION_DOWN) return super.onInterceptTouchEvent(event)
                    // The layout measures the pull from here, so it hears of the touch before the page does.
                    pageKeepsPull = false
                    pullAskedAt = null
                    val taken = super.onInterceptTouchEvent(event)
                    askAboutPull(webView, event)
                    return taken
                }
            }.apply {
                addView(frame, ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
                // The frame never scrolls, so ask the page whether it's scrolled down. A pull while
                // the page shows a sheet of its own, such as a modal <dialog>, is the sheet's, such
                // as a swipe that closes it, and never reloads the page beneath.
                setOnChildScrollUpCallback { _, _ -> dialogOnPage || webView.canScrollVertically(-1) || pageKeepsPull || waitsAboutPull() }
                setOnRefreshListener { webView.reload() }
            }
            val column = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
            column.addView(refresh, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))

            // Without this, Android tints the navigation bar strip with a translucent scrim.
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) activity.window.isNavigationBarContrastEnforced = false

            // The header above the page: its title, Back on pages below a tab's own, and the menu.
            if (hasHeader) {
                val header = MaterialToolbar(activity).apply {
                    backIcon = androidx.core.content.ContextCompat.getDrawable(activity, androidx.appcompat.R.drawable.abc_ic_ab_back_material)?.mutate()
                    setNavigationOnClickListener { goBack() }
                }
                column.addView(header, 0, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
                this.header = header
            }

            if (tabs.isNotEmpty()) {
                val tabBar = BottomNavigationView(activity).apply {
                    labelVisibilityMode = NavigationBarView.LABEL_VISIBILITY_LABELED
                    tabs.forEachIndexed { index, tab -> menu.add(Menu.NONE, index, index, tab.title).setIcon(tab.icon) }
                    // Another tab opens the page it last showed, as in other Android apps, unless
                    // that page was for other route values, such as another household.
                    setOnItemSelectedListener { item ->
                        val last = stacks[item.itemId]?.lastOrNull()?.takeIf { url ->
                            parameters(tabs[item.itemId].path, Uri.parse(url).path ?: "/")?.all { (name, value) -> routeValues[name] == value } == true
                        }
                        if (last != null) visit(webView, last, false) else open(webView, tabs[item.itemId])
                        true
                    }
                    // Tapping the current tab again goes back to its page, or reloads it when already there.
                    setOnItemReselectedListener { item -> open(webView, tabs[item.itemId]) }
                }
                column.addView(tabBar, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
                // The keyboard covers the tab bar rather than pushing it up above itself. The window
                // resizes for the keyboard, so each layout checks whether it is open.
                column.viewTreeObserver.addOnGlobalLayoutListener {
                    val open = ViewCompat.getRootWindowInsets(column)?.isVisible(WindowInsetsCompat.Type.ime()) == true
                    if (open != keyboardOpen) {
                        keyboardOpen = open
                        showTabBar()
                    }
                }
                this.tabBar = tabBar
            }
            parent.addView(column, index, params)
            // Each move to another parent takes the page's focus, and without it toasts on the page
            // don't count down.
            webView.requestFocus()
            this.frame = frame
            this.column = column
            this.refresh = refresh
            paint(activity.resources.configuration)
            follow(webView)
        }
    }

    // The downloads on their way, by Android's ID for each, with the address each came from.
    private val downloads = mutableMapOf<Long, String>()

    // Saves a file the page links to in Downloads, as a browser does. The WebView leaves that to the
    // app. Android's own service asks for the file again, with the page's cookies, shows it in the
    // notifications, and never replaces another file.
    private fun saveDownload(url: String, agent: String?, disposition: String?, type: String?) {
        require(url.startsWith("https:") || url.startsWith("http:")) {
            "Android saves only files that a server sends. Write this one with `native.files.write`."
        }
        val name = downloadName(url, disposition, type)
        val request = android.app.DownloadManager.Request(Uri.parse(url))
            .setTitle(name)
            .setMimeType(type)
            .setNotificationVisibility(android.app.DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
        agent?.let { request.addRequestHeader("User-Agent", it) }
        android.webkit.CookieManager.getInstance().getCookie(url)?.let { request.addRequestHeader("Cookie", it) }
        val folder = android.os.Environment.DIRECTORY_DOWNLOADS
        // Before Android 10 the shared folder needs a permission, so the file goes in the app's own.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) request.setDestinationInExternalPublicDir(folder, name)
        else request.setDestinationInExternalFilesDir(activity, folder, name)
        val service = activity.getSystemService(Context.DOWNLOAD_SERVICE) as android.app.DownloadManager
        if (downloads.isEmpty()) {
            // Android's download app sends this, so it must reach the app from outside.
            androidx.core.content.ContextCompat.registerReceiver(
                activity.applicationContext,
                downloadReceiver,
                android.content.IntentFilter(android.app.DownloadManager.ACTION_DOWNLOAD_COMPLETE),
                androidx.core.content.ContextCompat.RECEIVER_EXPORTED,
            )
        }
        downloads[service.enqueue(request)] = url
    }

    private val downloadReceiver = object : android.content.BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val id = intent.getLongExtra(android.app.DownloadManager.EXTRA_DOWNLOAD_ID, -1)
            val url = downloads.remove(id) ?: return
            if (downloads.isEmpty()) context.unregisterReceiver(this)
            val service = context.getSystemService(Context.DOWNLOAD_SERVICE) as android.app.DownloadManager
            val path = service.query(android.app.DownloadManager.Query().setFilterById(id))?.use { row ->
                if (!row.moveToFirst()) return@use null
                val status = row.getInt(row.getColumnIndexOrThrow(android.app.DownloadManager.COLUMN_STATUS))
                val file = row.getString(row.getColumnIndexOrThrow(android.app.DownloadManager.COLUMN_LOCAL_URI))
                if (status == android.app.DownloadManager.STATUS_SUCCESSFUL) Uri.parse(file).path else null
            }
            downloadEnded(url, path)
        }
    }

    // Tells the page, as the desktop app does. Another website's page has no use for the path.
    private fun downloadEnded(url: String, path: String?) {
        val webView = webView ?: return
        if (origin(webView.url ?: return) != appOrigin) return
        val detail = org.json.JSONObject().put("url", url).put("path", path ?: org.json.JSONObject.NULL).put("success", path != null)
        webView.evaluateJavascript("window.dispatchEvent(new CustomEvent('lairport:download', { detail: $detail }))", null)
    }

    // The name the server gives the file. Android's own reader knows no `filename*`, which holds a
    // name with letters outside ASCII.
    private fun downloadName(url: String, disposition: String?, type: String?): String {
        val exact = Regex("filename\\*\\s*=\\s*UTF-8''([^;\\s]+)", RegexOption.IGNORE_CASE).find(disposition ?: "")
        val name = exact?.let { Uri.decode(it.groupValues[1]) } ?: android.webkit.URLUtil.guessFileName(url, disposition, type)
        return name.replace(Regex("[\\\\/:*?\"<>|\\p{Cntrl}]"), "_").trimStart('.', ' ').ifEmpty { "download" }
    }

    // A WebView without message listeners can't tell which page calls native code, so an iframe of
    // another host would call it as the app's own page. There, no page can. Removing the bridge
    // counts from the next page. The first WebView has the bridge when `load` runs, and that of a
    // recreated activity gets it just after, so it's removed at both times, before the first page.
    private fun dropUnsafeBridge(webView: WebView) {
        if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) return
        webView.removeJavascriptInterface("ipc")
    }

    // Once a launch. On some phones Chrome draws the pages, so this names the app to update.
    private var askedForWebView = false
    private fun askForWebViewUpdate() {
        if (askedForWebView || WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) return
        askedForWebView = true
        val chrome = "com.android.chrome"
        val app = WebViewCompat.getCurrentWebViewPackage(activity)?.packageName ?: "com.google.android.webview"
        val message = if (app == chrome) lairportText("Update Chrome to use this app's features.")
            else lairportText("Update Android System WebView to use this app's features.")
        androidx.appcompat.app.AlertDialog.Builder(activity)
            .setMessage(message)
            .setNegativeButton(lairportText("Not now"), null)
            .setPositiveButton(lairportText("Update")) { _, _ ->
                // A phone without the Play Store opens its web page.
                val addresses = listOf("market://details?id=$app", "https://play.google.com/store/apps/details?id=$app")
                addresses.any { runCatching { activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(it))) }.isSuccess }
            }
            .show()
    }

    // `native.setTheme`: the app's own Appearance setting, kept for the next launch, which the
    // header, tab bar, and system bars follow instead of the phone's.
    private val preferences = activity.getSharedPreferences("lairport", Context.MODE_PRIVATE)

    // Android can close the app while it is away, such as for memory while the camera is open. The
    // page the user left is kept here, and opens again when the app starts within 30 minutes: on
    // the same server, or for an app that picks its server, on one it still reaches.
    private val RESTORE_PAGE = "restorePage"
    private val RESTORE_LEFT = "restoreLeft"
    private val RESTORE_GUEST = "restoreGuest"
    private var restorePage: String? = null
    // Whether the last page was for a signed-out user.
    private var guest = false
    private var onScreen = true

    private fun rememberPage() {
        val page = webView?.url
        val reopens = page != null && canReopen(page) && origin(page) == appOrigin && sheet == null &&
            (tabs.isEmpty() || currentTab != null)
        if (page != null && reopens) savePage(page) else forgetPage()
    }

    // `commit`, because the app may end right after.
    private fun savePage(page: String) {
        preferences.edit().putString(RESTORE_PAGE, page).putLong(RESTORE_LEFT, System.currentTimeMillis()).commit()
    }

    private fun forgetPage() {
        restorePage = null
        preferences.edit().remove(RESTORE_PAGE).remove(RESTORE_LEFT).apply()
    }

    private fun takeRememberedPage() {
        val page = preferences.getString(RESTORE_PAGE, null)
        val age = System.currentTimeMillis() - preferences.getLong(RESTORE_LEFT, 0)
        guest = preferences.getBoolean(RESTORE_GUEST, false)
        forgetPage()
        if (age in 0 until 30 * 60_000 && !opensAPage(activity.intent)) restorePage = page
        pageCrashed = preferences.getBoolean(RESTORE_CRASHED, false)
        if (pageCrashed) preferences.edit().remove(RESTORE_CRASHED).apply()
    }

    // A page of a server, but not the update page, or one whose address works only once or holds a
    // secret, such as a link from an email.
    private fun canReopen(url: String): Boolean {
        val page = Uri.parse(url)
        return origin(url) != null && page.path?.startsWith("/.well-known/lairport/") != true &&
            page.queryParameterNames.none { it in setOf("token", "code", "state", "signature") }
    }

    // Whether a deep link or a tapped notification, the app's own or Firebase's, started the app.
    // Its page wins over the last one. MainActivity drops one that Android only gives again.
    private fun opensAPage(intent: Intent?): Boolean =
        intent != null && (intent.data != null || intent.hasExtra("NotificationId") || intent.hasExtra("google.message_id"))

    override fun onNewIntent(intent: Intent) {
        if (opensAPage(intent)) restorePage = null
    }

    // The page's renderer crashed, or Android stopped it for memory. The app ends, and starts again
    // at once on the same page if it's on screen. A page that crashes twice within a minute would do
    // so forever, so then the app opens its first page, and when that crashes too, it stays closed.
    private val RESTORE_CRASHES = "restoreCrashes"
    private val RESTORE_CRASHED_AT = "restoreCrashedAt"
    private val RESTORE_CRASHED = "restoreCrashed"
    private var pageCrashed = false

    // Tauri reads the types of every method here, and Android 7 has no `RenderProcessGoneDetail`.
    private fun renderProcessGone(view: WebView, crashed: Boolean): Boolean {
        val page = view.url.orEmpty()
        android.util.Log.e("Lairport", "The page ${Uri.parse(page).path} stopped working. didCrash() is $crashed.")
        val crashes = if (crashed) countCrash() else 0
        when {
            crashes > 1 -> {
                forgetPage()
                preferences.edit().putBoolean(RESTORE_CRASHED, true).commit()
            }
            !onScreen -> rememberPage()
            canReopen(page) -> savePage(page)
        }
        if (crashes > 2) {
            activity.finishAndRemoveTask()
        } else if (onScreen) {
            activity.packageManager.getLaunchIntentForPackage(activity.packageName)?.let {
                it.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)
                activity.startActivity(it)
            }
        }
        android.os.Process.killProcess(android.os.Process.myPid())
        return true
    }

    // How many crashes came within a minute of the one before, with this one.
    private fun countCrash(): Int {
        val now = System.currentTimeMillis()
        val again = now - preferences.getLong(RESTORE_CRASHED_AT, 0) in 0 until 60_000
        val crashes = if (again) preferences.getInt(RESTORE_CRASHES, 0) + 1 else 1
        preferences.edit().putInt(RESTORE_CRASHES, crashes).putLong(RESTORE_CRASHED_AT, now).commit()
        return crashes
    }

    // The first page has loaded, so the last one opens over it, and Back has somewhere to go.
    private fun restore(view: WebView, url: String) {
        if (pageCrashed) {
            pageCrashed = false
            showSnackbar(view, lairportText("That page stopped working, so the app opened its first page."), Snackbar.LENGTH_LONG)
        }
        val saved = restorePage ?: return
        restorePage = null
        val first = Uri.parse(url)
        if (sameServer(origin(url), origin(saved))) {
            if (url != saved) view.loadUrl(saved)
        } else if (picksServer && first.host == "tauri.localhost") {
            Thread {
                val reached = runCatching {
                    val connection = java.net.URL(saved).openConnection() as java.net.HttpURLConnection
                    connection.connectTimeout = 3000
                    connection.readTimeout = 3000
                    connection.requestMethod = "HEAD"
                    connection.responseCode
                    connection.disconnect()
                }.isSuccess
                // The user may have picked a server meanwhile. The connect page opens this one, as
                // only it can give a server native access.
                val script = "window.__lairportReopen(${org.json.JSONObject.quote(saved)})"
                if (reached) activity.runOnUiThread { if (view.url == url) view.evaluateJavascript(script, null) }
            }.start()
        }
    }

    // The offline page's address, standing in for `url`. Its `reason` picks the text it shows.
    private fun offlineAddress(url: String, reason: String) = "http://lairport.localhost/?to=${Uri.encode(url)}&reason=$reason"

    // Answers the file field whose picker is open, while there is one, that nothing was chosen.
    private var closePicker: (() -> Unit)? = null

    // Tauri's own client, for file fields. Android's WebView opens no other picker until the last one
    // has its answer, and loses an answer that comes after the page that asked is gone. So a page that
    // loads behind the picker answers it first, and what the user then picks is dropped.
    private inner class FilePicking(private val tauri: WebChromeClient) : WebChromeClient() {
        override fun onShowFileChooser(view: WebView, answer: ValueCallback<Array<Uri>>, field: FileChooserParams): Boolean {
            var open = true
            val once = ValueCallback<Array<Uri>> { files ->
                if (open) {
                    open = false
                    closePicker = null
                    answer.onReceiveValue(files)
                }
            }
            closePicker = { once.onReceiveValue(null) }
            return tauri.onShowFileChooser(view, once, field)
        }

        override fun onProgressChanged(view: WebView, progress: Int) = tauri.onProgressChanged(view, progress)
        override fun onReceivedTitle(view: WebView, title: String) = tauri.onReceivedTitle(view, title)
        override fun onReceivedIcon(view: WebView, icon: Bitmap) = tauri.onReceivedIcon(view, icon)
        override fun onReceivedTouchIconUrl(view: WebView, url: String, precomposed: Boolean) =
            tauri.onReceivedTouchIconUrl(view, url, precomposed)
        override fun onShowCustomView(view: View, callback: CustomViewCallback) = tauri.onShowCustomView(view, callback)
        override fun onHideCustomView() = tauri.onHideCustomView()
        override fun onCreateWindow(view: WebView, isDialog: Boolean, isUserGesture: Boolean, result: android.os.Message) =
            tauri.onCreateWindow(view, isDialog, isUserGesture, result)
        override fun onRequestFocus(view: WebView) = tauri.onRequestFocus(view)
        override fun onCloseWindow(window: WebView) = tauri.onCloseWindow(window)
        override fun onJsAlert(view: WebView, url: String, message: String, result: android.webkit.JsResult) =
            tauri.onJsAlert(view, url, message, result)
        override fun onJsConfirm(view: WebView, url: String, message: String, result: android.webkit.JsResult) =
            tauri.onJsConfirm(view, url, message, result)
        override fun onJsPrompt(view: WebView, url: String, message: String, value: String, result: android.webkit.JsPromptResult) =
            tauri.onJsPrompt(view, url, message, value, result)
        override fun onJsBeforeUnload(view: WebView, url: String, message: String, result: android.webkit.JsResult) =
            tauri.onJsBeforeUnload(view, url, message, result)
        override fun onGeolocationPermissionsShowPrompt(origin: String, callback: android.webkit.GeolocationPermissions.Callback) =
            tauri.onGeolocationPermissionsShowPrompt(origin, callback)
        override fun onGeolocationPermissionsHidePrompt() = tauri.onGeolocationPermissionsHidePrompt()
        override fun onPermissionRequest(request: android.webkit.PermissionRequest) = tauri.onPermissionRequest(request)
        override fun onPermissionRequestCanceled(request: android.webkit.PermissionRequest) =
            tauri.onPermissionRequestCanceled(request)
        override fun onConsoleMessage(message: android.webkit.ConsoleMessage) = tauri.onConsoleMessage(message)
        override fun getDefaultVideoPoster() = tauri.defaultVideoPoster
        override fun getVideoLoadingProgressView() = tauri.videoLoadingProgressView
        override fun getVisitedHistory(callback: ValueCallback<Array<String>>) = tauri.getVisitedHistory(callback)
    }

    // Tauri's own client, with the renderer's end handled, the saved page restored, and the offline
    // page in place of a page without a secure connection or from a server that is down. Every other
    // call goes to Tauri's, which serves the app's own pages and reports each visit.
    private inner class Survivor(private val tauri: WebViewClient) : WebViewClient() {
        // The page that is loading, until it shows. Android asks for it on another thread. Addresses
        // here have no fragment, as the server never gets it.
        @Volatile private var loading: String? = null
        // That page's address, and each one it redirected to.
        @Volatile private var trail = setOf<String>()
        // The addresses of the page that went to the offline page from here, until it loads again.
        @Volatile private var gone = setOf<String>()
        // The last address that Tauri was asked for, which it doesn't hear for a redirect.
        @Volatile private var asked: String? = null
        // The page a proxy or a stopped server answered with a 502, 503, or 504, until it finishes.
        @Volatile private var busy: String? = null

        private fun loads(request: WebResourceRequest) {
            if (!request.isForMainFrame) return
            val url = request.url.toString().substringBefore('#')
            loading = url
            trail = if (request.isRedirect) trail + url else setOf(url)
            busy = null
            if (url in gone) gone = emptySet()
            // This runs before the server is asked, so the page that opened the picker is still there.
            webView?.post { closePicker?.invoke() }
        }
        // From here on, a request to the page's address is one of its own, such as a poll. Another
        // page can be loading by now, which stays.
        private fun arrived(url: String) {
            if (url.substringBefore('#') == loading) loading = null
        }

        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail) =
            renderProcessGone(view, detail.didCrash())
        override fun onPageFinished(view: WebView, url: String) {
            arrived(url)
            val page = url.substringBefore('#')
            // The offline page is already on its way. Tauri's report would send it there again,
            // without the reason.
            if (page in gone) return
            tauri.onPageFinished(view, url)
            if (page != busy) return loaded(view, url)
            busy = null
            // A 503 with an Inertia page is the app's own error page, so it stays.
            val offline = org.json.JSONObject.quote(offlineAddress(url, "busy"))
            view.evaluateJavascript(
                "(() => { if (document.querySelector('script[data-page]')) return false; location.replace($offline); return true; })()",
            ) { left -> if (left != "true") loaded(view, url) }
        }
        // The first question about the page's screen can come before its scripts have run.
        private fun loaded(view: WebView, url: String) {
            restore(view, url)
            view.url?.let { showScreen(view, it) }
        }
        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
            asked = request.url.toString()
            loads(request)
            return tauri.shouldInterceptRequest(view, request)
        }
        // Android asks here, and not above, for the address a page redirects to.
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            // A link the user taps wins over the last page.
            if (request.isForMainFrame && request.hasGesture()) restorePage = null
            val taken = tauri.shouldOverrideUrlLoading(view, request)
            if (!taken) loads(request)
            return taken
        }
        override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
            // A full load has no motion.
            turn = null
            pageButtons = null
            drawButtons()
            // The page that would say how a screen's visit ends is gone.
            if (screenShown) endVisit()
            tauri.onPageStarted(view, url, favicon)
        }
        override fun doUpdateVisitedHistory(view: WebView, url: String, isReload: Boolean) =
            tauri.doUpdateVisitedHistory(view, url, isReload)
        override fun onLoadResource(view: WebView, url: String) = tauri.onLoadResource(view, url)
        override fun onPageCommitVisible(view: WebView, url: String) {
            arrived(url)
            tauri.onPageCommitVisible(view, url)
        }
        override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
            tauri.onReceivedError(view, request, error)
            if (!request.isForMainFrame) return
            val url = request.url.toString().substringBefore('#')
            // The page is on its way to the offline page already, with a reason of its own.
            if (url in gone) return
            // Tauri loads such an address once more, for a redirect that the app itself serves.
            if (error.errorCode == ERROR_CONNECT && request.url.toString() != asked) return
            val cause = error.description?.toString().orEmpty()
            // Every other error is the connection's.
            leave(view, url, if (brokenPage.any { it in cause }) "failed" else "offline", cause)
        }
        // Goes at once, because Chromium's own error page is on its way too.
        private fun leave(view: WebView, url: String, reason: String, cause: String) {
            android.util.Log.e("Lairport", "The page ${Uri.parse(url).path} can't open: $cause")
            // After a redirect, the load ends under its first address.
            gone = trail + url
            view.loadUrl(offlineAddress(url, reason))
        }
        // What Chromium calls an answer it can't show, whatever the connection.
        private val brokenPage = listOf(
            "ERR_TOO_MANY_REDIRECTS", "ERR_INVALID_REDIRECT", "ERR_UNSAFE_REDIRECT", "ERR_UNKNOWN_URL_SCHEME",
            "ERR_INVALID_RESPONSE", "ERR_INVALID_HTTP_RESPONSE", "ERR_RESPONSE_HEADERS_", "ERR_CONTENT_DECODING_FAILED",
            "ERR_BLOCKED_BY_RESPONSE", "ERR_UNSAFE_PORT", "ERR_CLEARTEXT_NOT_PERMITTED",
        )
        override fun onReceivedHttpError(view: WebView, request: WebResourceRequest, response: WebResourceResponse) {
            tauri.onReceivedHttpError(view, request, response)
            // The answer to a form can't be asked for again by its address.
            if (!request.isForMainFrame || request.method != "GET") return
            val url = request.url.toString().substringBefore('#')
            val isDown = response.statusCode in 502..504
            // Chromium shows its own error page for an answer without a body.
            val length = response.responseHeaders?.entries?.firstOrNull { it.key.equals("Content-Length", true) }?.value
            if (length == "0") {
                leave(view, url, if (isDown) "busy" else "failed", "the server answered with ${response.statusCode} and no page")
            } else if (isDown) {
                busy = url
            }
        }
        override fun onFormResubmission(view: WebView, dontResend: android.os.Message, resend: android.os.Message) =
            tauri.onFormResubmission(view, dontResend, resend)
        // Tauri's client cancels the load, and nothing here offers a way past the certificate. An
        // image or script from another server fails here too, which leaves the page as it is.
        override fun onReceivedSslError(view: WebView, handler: SslErrorHandler, error: android.net.http.SslError) {
            tauri.onReceivedSslError(view, handler, error)
            val url = error.url.substringBefore('#')
            if (url != loading) return
            gone = setOf(url)
            view.loadUrl(offlineAddress(url, "secure"))
        }
        override fun onReceivedClientCertRequest(view: WebView, request: ClientCertRequest) =
            tauri.onReceivedClientCertRequest(view, request)
        override fun onReceivedHttpAuthRequest(view: WebView, handler: HttpAuthHandler, host: String, realm: String) =
            tauri.onReceivedHttpAuthRequest(view, handler, host, realm)
        override fun shouldOverrideKeyEvent(view: WebView, event: android.view.KeyEvent) = tauri.shouldOverrideKeyEvent(view, event)
        override fun onUnhandledKeyEvent(view: WebView, event: android.view.KeyEvent) = tauri.onUnhandledKeyEvent(view, event)
        override fun onScaleChanged(view: WebView, oldScale: Float, newScale: Float) = tauri.onScaleChanged(view, oldScale, newScale)
        override fun onReceivedLoginRequest(view: WebView, realm: String, account: String?, args: String) =
            tauri.onReceivedLoginRequest(view, realm, account, args)
        override fun onSafeBrowsingHit(view: WebView, request: WebResourceRequest, threatType: Int, callback: SafeBrowsingResponse) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O_MR1) tauri.onSafeBrowsingHit(view, request, threatType, callback)
        }
    }

    @Command
    fun setTheme(invoke: Invoke) {
        val args = invoke.parseArgs(ThemeArgs::class.java)
        preferences.edit().putString("theme", args.theme).apply()
        activity.runOnUiThread { paint(activity.resources.configuration) }
        invoke.resolve()
    }

    // The activity handles dark mode itself rather than restarting, so the colors follow it here.
    override fun onConfigurationChanged(newConfig: Configuration) {
        // A picture taken in the other orientation would stretch, so the backdrop keeps its color.
        backdrop?.setImageDrawable(null)
        webView?.post {
            paint(newConfig)
            scaleText(newConfig)
        }
    }

    // The text size from the phone's settings, which the WebView already gives the page's text. The
    // page's styles get it as `--lairport-text-scale`: the page on screen, and each later one before
    // it draws.
    private var textScale: androidx.webkit.ScriptHandler? = null
    private fun scaleText(configuration: Configuration) {
        val webView = webView ?: return
        val script = "document.documentElement.style.setProperty('--lairport-text-scale', '${configuration.fontScale}')"
        webView.evaluateJavascript(script, null)
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) return
        textScale?.remove()
        textScale = WebViewCompat.addDocumentStartJavaScript(webView, script, setOf("*"))
    }

    // The strips behind the status and navigation bars, the header, and the tab bar match the
    // splash screen, in dark mode too, with icons and text that stay readable on it.
    private fun night(configuration: Configuration) = when (preferences.getString("theme", "system")) {
        "dark" -> true
        "light" -> false
        else -> (configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES
    }

    private fun paint(configuration: Configuration) {
        val night = night(configuration)
        val background = Color.parseColor(if (night) "DARK_BACKGROUND" else "BACKGROUND")
        val light = ColorUtils.calculateLuminance(background) > 0.5
        val foreground = if (light) Color.BLACK else Color.WHITE
        barColor = background
        val strips = connectBars ?: background
        val lightStrips = ColorUtils.calculateLuminance(strips) > 0.5
        activity.window.decorView.setBackgroundColor(strips)
        paintSheet()
        WindowCompat.getInsetsController(activity.window, activity.window.decorView).apply {
            isAppearanceLightStatusBars = lightStrips
            isAppearanceLightNavigationBars = lightStrips
        }
        header?.apply {
            setBackgroundColor(background)
            setTitleTextColor(foreground)
            backIcon?.setTint(foreground)
        }
        drawButtons()
        tabBar?.apply {
            // Here rather than where the tabs are made, so they follow a change of language too.
            tabs.forEachIndexed { index, tab -> menu.getItem(index).title = lairportText(tab.title) }
            val colors = ColorStateList(
                arrayOf(intArrayOf(android.R.attr.state_checked), intArrayOf()),
                intArrayOf(foreground, ColorUtils.setAlphaComponent(foreground, 0x99)),
            )
            setBackgroundColor(background)
            itemIconTintList = colors
            itemTextColor = colors
            itemActiveIndicatorColor = ColorStateList.valueOf(ColorUtils.setAlphaComponent(foreground, 0x1F))
        }
        if (screenShown) webView?.let { webView -> webView.url?.let { showScreen(webView, it) } }
    }

    // Each visit, including Inertia's, selects its tab and applies its rule. It also saves the
    // cookies: Chromium writes them only every 30 seconds or so, and a visit follows each login,
    // so the session survives the app being killed right after signing in.
    override fun onWebViewHistoryChanged(webView: WebView) {
        follow(webView)
        sleepOnNewPage(webView)
        android.webkit.CookieManager.getInstance().flush()
    }

    // Every rule that matches, merged in order, the way CSS cascades: the first rule sets every key.
    private fun rule(path: String): PageRule {
        val matching = rules.filter { rule -> rule.patterns.any { it.containsMatchIn(path) } }.asReversed()
        return PageRule(
            matching.firstNotNullOfOrNull { it.pullToRefresh } ?: true,
            matching.firstNotNullOfOrNull { it.header } ?: true,
            matching.firstNotNullOfOrNull { it.presentation } ?: "push",
            // A server from before this key leaves it out of its first rule.
            matching.firstNotNullOfOrNull { it.saveOffline } ?: false,
        )
    }

    // The rule of a page in the history. Another host's pages have none: they aren't the app's, so
    // they open as any page does, with the header.
    private fun ruleOf(url: String): PageRule =
        if (onServer(url)) rule(Uri.parse(url).path ?: "/") else PageRule(true, true, "push", false)

    // From the app's own server: its /.well-known/lairport/path-configuration.json, which
    // lairport-laravel serves from the deployed lairport.toml. Until it answers, the app uses the
    // rules it saved from that server, or the built-in ones. A server that can't be reached, or
    // sends rules this app can't read, is asked again on a later page, at most every 30 seconds, or
    // on its first page after the offline page. A 404 means it has no rules, so the built-in ones
    // apply. An app that picks its server on the phone starts over with each new server.
    // The request has the page's user agent, whose app version tells the server which rules to
    // leave out.
    private var rulesServer: String? = null
    private var rulesAsking = false
    private var rulesAsked: Long? = null
    // The last time the server sent good rules or a 404.
    private var rulesAnswered: Long? = null
    private fun fetchRules(webView: WebView, url: String) {
        val current = origin(url) ?: return
        // Only the app's own server has its rules, not another allowed host.
        val own = appOrigin ?: pickedAddresses.firstOrNull()
        if (own != null && !sameServer(current, own)) return
        val server = rulesServer?.takeIf { sameServer(current, it) } ?: current
        if (server != rulesServer) {
            if (rulesServer != null && !picksServer) return
            rulesServer = server
            rulesAsking = false
            rulesAsked = null
            rulesAnswered = null
            rules = savedRules(server) ?: builtInRules
        }
        val now = SystemClock.elapsedRealtime()
        if (rulesAsking || rulesAnswered != null || rulesAsked?.let { now - it < 30_000 } == true) return
        rulesAsking = true
        rulesAsked = now
        val address = "$current/.well-known/lairport/path-configuration.json"
        // Settings answer only on the main thread.
        val userAgent = webView.settings.userAgentString
        Thread {
            var status = 0
            var text = ""
            val fetched = runCatching {
                val connection = java.net.URL(address).openConnection() as java.net.HttpURLConnection
                connection.connectTimeout = 5000
                connection.readTimeout = 5000
                connection.setRequestProperty("User-Agent", userAgent)
                try {
                    status = connection.responseCode
                    if (status == 200) {
                        text = connection.inputStream.bufferedReader().readText()
                        parseRules(text)
                    } else null
                } finally {
                    connection.disconnect()
                }
            }.getOrNull()
            activity.runOnUiThread {
                if (rulesServer != server) return@runOnUiThread
                rulesAsking = false
                if (fetched == null && status != 404) return@runOnUiThread
                rulesAnswered = SystemClock.elapsedRealtime()
                rules = fetched ?: builtInRules
                saveRules(if (fetched == null) null else text, server)
                follow(webView)
            }
        }.start()
    }

    // An app left open for long gets the rules of a deploy since then as it comes back. That includes
    // an app that got a 404, which a server can also give for a moment during a deploy.
    private fun refreshRules() {
        val answered = rulesAnswered ?: return
        if (SystemClock.elapsedRealtime() - answered <= 60 * 60 * 1000) return
        rulesAnswered = null
        webView?.let { webView -> webView.url?.let { fetchRules(webView, it) } }
    }

    // The server's last good rules, kept for the next launch. Another server, version, or build
    // doesn't use them: a new build has newer rules of its own.
    private fun saveRules(text: String?, server: String) {
        preferences.edit().putString("rules", text).putString("rulesFor", rulesKey(server)).apply()
    }

    private fun savedRules(server: String): List<Rule>? {
        if (preferences.getString("rulesFor", null) != rulesKey(server)) return null
        return preferences.getString("rules", null)?.let { runCatching { parseRules(it) }.getOrNull() }
    }

    private fun rulesKey(server: String): String {
        val app = activity.packageManager.getPackageInfo(activity.packageName, 0)
        return "$server ${app.versionName} ${PackageInfoCompat.getLongVersionCode(app)}"
    }

    // A web page's server, such as https://acme.com, or null for the pages the app serves itself:
    // tauri.localhost is the bundled connect page, and lairport.localhost the offline page.
    private fun origin(url: String): String? {
        val page = Uri.parse(url)
        if (page.scheme != "https" && page.scheme != "http") return null
        if (page.host == "tauri.localhost" || page.host == "lairport.localhost") return null
        return "${page.scheme}://${page.encodedAuthority?.substringAfterLast('@')}"
    }

    // Whether a page is the app's own. A page of another allowed host, such as a login provider's,
    // gets no native screen, and never what the user typed in one.
    private fun onServer(url: String?): Boolean = url != null && sameServer(origin(url), appOrigin)

    // Whether two addresses are one server's. A site that moves has two, and sends its pages from
    // the old one to the new one. A server the user picked can add https or `www.` to its address.
    private fun sameServer(a: String?, b: String?): Boolean =
        a != null && b != null && (a == b || listOf(serverAddresses, pickedAddresses).any { a in it && b in it })

    // `server_opened`: the connect page is about to go to the server at these addresses.
    @Command
    fun serverOpened(invoke: Invoke) {
        val args = invoke.parseArgs(ServerOpenedArgs::class.java)
        activity.runOnUiThread {
            pickedAddresses = args.addresses
            invoke.resolve()
        }
    }

    // `java.net.URI` refuses characters that Chromium leaves in an address, such as `|`.
    private fun resolve(base: String?, url: String): String? = runCatching { java.net.URL(java.net.URL(base), url).toString() }.getOrNull()

    // A page's address to compare, without its fragment. The server and Chromium can encode it differently.
    private fun decoded(url: String): String {
        val page = Uri.parse(url)
        return origin(url).orEmpty() + page.path.orEmpty() + page.query?.let { "?$it" }.orEmpty()
    }

    private fun follow(webView: WebView) {
        val page = webView.url ?: return
        askForLocalNetwork(webView, page)
        fetchRules(webView, page)
        // The connect page belongs to no server: it shows no header or tabs, and the next server
        // starts its tabs' stacks afresh.
        if (onConnectPage(webView)) {
            refresh?.isRefreshing = false
            refresh?.isEnabled = false
            hideScreen()
            screens?.forgetStates()
            closeSheet()
            turn = null
            currentTab = null
            lastTab = null
            stacks.clear()
            tabLanding = null
            appOrigin = null
            header?.visibility = View.GONE
            onTabPage = false
            showTabBar()
            return
        }
        if (connectBars != null) {
            connectBars = null
            paint(activity.resources.configuration)
        }
        if (Uri.parse(page).host == "lairport.localhost") return followOfflinePage(webView, page)
        if (appOrigin == null) appOrigin = pickedAddresses.firstOrNull()
        if (appOrigin == null || sameServer(origin(page), appOrigin)) appOrigin = origin(page)
        val elsewhere = origin(page) != appOrigin
        // A page the app loads gives its address before it is in the history.
        val history = webView.copyBackForwardList()
        val arriving = webView.progress < 100 && history.currentItem?.url != page
        val replaced = if (arriving) null else replacedPage(page, history)
        val wentBack = lastPage?.let { history.currentIndex < it.first } ?: false
        if (!arriving) lastPage = history.currentIndex to page
        val path = Uri.parse(page).path ?: "/"
        val rule = ruleOf(page)
        refresh?.isRefreshing = false
        refresh?.isEnabled = rule.pullToRefresh
        if (!arriving) arrive(page, history)
        showScreen(webView, page)
        if (rule.modal) {
            // A tab whose page opens in a sheet, such as Add, stays on the tab under the sheet.
            tabTapped = false
            turn = null
            present(webView, path)
            return drawButtons()
        }
        // A page that isn't a sheet, such as where a form in the sheet redirects to, opens under
        // it as the sheet closes.
        closeSheet()
        if (!arriving) movePageIn(page, wentBack)
        val current = if (elsewhere) null else tabFor(path)
        if (current != null) parameters(tabs[current].path, path)?.let { routeValues.putAll(it) }
        if (tabTapped) {
            tabLanding = webView.url
            tabTapped = false
        }
        val left = lastTab
        if (replaced != null && left != null && stacks[left]?.lastOrNull() == replaced) {
            stacks[left] = stacks[left].orEmpty().dropLast(1)
        }
        currentTab = current
        if (!arriving) lastTab = current
        if (current != null && !arriving) {
            val root = segments(path).size == segments(tabs[current].path).size || page == tabLanding
            stacks[current] = stacked(page, stacks[current].orEmpty(), root, replaced != null)
        }
        // A tab's own page is the bottom of its stack, so it has no Back, as the tab bar is the way out.
        // Chromium's own Back check skips entries a page added without a tap, such as a tab's visit, so it
        // reads the whole list instead.
        val back = if (current != null) stacks[current].orEmpty().size > 1 else history.currentIndex > 0
        drawHeader(webView, rule, back, elsewhere)
        drawTabBar()
    }

    // A new page moves a short way in with a fade, and on Back the page before it comes from the other
    // side. There is no picture of the old page, because drawing one is slow on cheaper phones. The
    // delay gives Inertia time to draw the page, whose address comes first. The same path is no step,
    // on Back too, nor is another page than Back asked for.
    private fun movePageIn(page: String, wentBack: Boolean) {
        val turn = turn ?: return
        if (page == turn.page) return
        this.turn = null
        val step = Uri.parse(page).path != Uri.parse(turn.page).path && (if (turn.back != null) page == turn.back else !wentBack)
        val frame = frame ?: return
        if (!step || !animates()) return
        val rightToLeft = frame.layoutDirection == View.LAYOUT_DIRECTION_RTL
        val distance = 30 * activity.resources.displayMetrics.density
        frame.animate().cancel()
        frame.alpha = 0f
        frame.translationX = if ((turn.back == null) != rightToLeft) distance else -distance
        frame.animate().alpha(1f).translationX(0f).setStartDelay(50).setDuration(250)
            .setInterpolator(android.view.animation.DecelerateInterpolator()).start()
    }

    // "Remove animations" in the phone's settings sets this scale to 0 too.
    private fun animates(): Boolean =
        android.provider.Settings.Global.getFloat(activity.contentResolver, android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f) > 0f

    // The page whose place in the history `url` took, as an Inertia visit with `replace` does. A
    // page added to a full history also gets the last place, but then the last page is before it.
    private fun replacedPage(url: String, history: WebBackForwardList): String? {
        val (index, last) = lastPage ?: return null
        val before = history.getItemAtIndex(history.currentIndex - 1)?.url
        return last.takeIf { index == history.currentIndex && last != url && before != last }
    }

    // Tells the screens how the user came to a page: Back, or a new visit.
    private fun arrive(url: String, history: WebBackForwardList) {
        val last = arrived
        arrived = history.currentIndex to url
        if (last?.second == url) return
        val back = url == backTo || (last != null && history.currentIndex < last.first)
        screens?.arrive(back, keepsState)
        backTo = null
        // A search visits again before its last visit has come, so a new page doesn't end this.
        if (back) keepsState = false
    }

    // The next user starts with each tab's own page, not where the last one was. The page on
    // screen is the first of its tab's new stack.
    private fun forgetNavigation() {
        forgetPage()
        screens?.forgetStates()
        stacks.clear()
        routeValues.clear()
        tabLanding = null
        nextBackdrop = null
        turn = null
        backdrop?.setImageDrawable(null)
        webView?.let { follow(it) }
    }

    // `native.navigation.reset`, for pages that don't share who is signed in.
    @Command
    fun resetNavigation(invoke: Invoke) {
        activity.runOnUiThread {
            forgetNavigation()
            invoke.resolve()
        }
    }

    // The offline page stands in for the page it returns to, so the tabs, their stacks, and the
    // header stay as they were. Before a page of the server has shown, they are that page's.
    private fun followOfflinePage(webView: WebView, url: String) {
        // The server was away when it was asked for its rules, so its next page asks again.
        rulesAsked = null
        refresh?.isRefreshing = false
        tabTapped = false
        closeSheet()
        arrive(url, webView.copyBackForwardList())
        showScreen(webView, url)
        drawButtons()
        if (appOrigin != null) return
        val to = offlinePage(webView) ?: return
        val path = Uri.parse(to).path ?: "/"
        currentTab = tabFor(path)
        // Only the connect page can be behind it.
        drawHeader(webView, rule(path), picksServer)
        drawTabBar()
    }

    // The tab a page is under, such as /receipts for /receipts/42, or /{household}/lists for
    // /sunny-house/lists/7. Of two, the one with more segments, then with more plain ones, so
    // /settings wins over /{household}, and then the first.
    private fun tabFor(path: String): Int? = tabs.indices
        .filter { parameters(tabs[it].path, path) != null }
        .maxWithOrNull(compareBy<Int>({ segments(tabs[it].path).size }, { plainSegments(tabs[it].path) }))

    // On another host's page the header always shows, as its Back is the way out, but without the
    // menu. The rules and the menu are for the app's own pages.
    private fun drawHeader(webView: WebView, rule: PageRule, back: Boolean, elsewhere: Boolean = false) {
        val header = header ?: return
        header.visibility = if (elsewhere || rule.header) View.VISIBLE else View.GONE
        onOtherHost = elsewhere
        drawButtons()
        webView.title?.let { header.title = it }
        header.navigationIcon = if (back) backIcon else null
        header.navigationContentDescription = if (back) lairportText("Back") else null
    }

    // `<NativeHeader>`: the page's own buttons and menu items. The page sends them again after each
    // visit, and empty lists once it has none.
    @Command
    fun headerActions(invoke: Invoke) {
        val args = invoke.parseArgs(HeaderActionsArgs::class.java)
        invoke.resolve()
        activity.runOnUiThread {
            pageButtons = args
            drawButtons()
        }
    }

    // The buttons of the page on screen, which can differ from the one that sent the last ones for a
    // moment. The query doesn't count, so a page keeps them as a filter changes. A native screen
    // covers the page, so it shows none.
    private fun buttonsOnScreen(): HeaderActionsArgs? {
        val buttons = pageButtons ?: return null
        val url = webView?.url ?: return null
        val server = appOrigin ?: return null
        val here = origin(url) == server && origin(buttons.url) == server && Uri.parse(url).path == Uri.parse(buttons.url).path
        return if (here && !screenShown) buttons else null
    }

    // An open sheet covers the header, so its bar has the buttons then, without the app's menu.
    private fun drawButtons() {
        val buttons = buttonsOnScreen()
        val sheetBar = sheetBar
        if (sheetBar != null) fillBar(sheetBar, buttons, false) else header?.let { fillBar(it, buttons, !onOtherHost) }
    }

    // Two of the page's buttons at most. Its other items go first in the overflow menu, with a line
    // between them and `[[menu]]`, whose links have the bar to themselves on a page without any.
    private fun fillBar(bar: MaterialToolbar, buttons: HeaderActionsArgs?, withMenu: Boolean) {
        val menu = bar.menu
        menu.clear()
        androidx.core.view.MenuCompat.setGroupDividerEnabled(menu, true)
        val foreground = if (ColorUtils.calculateLuminance(barColor) > 0.5) Color.BLACK else Color.WHITE
        val actions = buttons?.actions.orEmpty()
        val rest = actions.drop(2) + buttons?.menu.orEmpty()
        actions.take(2).forEach { addButton(menu, it, foreground) }
        // The menu follows the phone's dark mode, not the bar's color.
        val night = (activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES
        rest.forEach { item ->
            val label = android.text.SpannableString(item.label)
            if (item.destructive && !item.disabled) {
                label.setSpan(android.text.style.ForegroundColorSpan(errorRed(night)), 0, label.length, 0)
            }
            menu.add(PAGE_GROUP, Menu.NONE, 0, label).setEnabled(!item.disabled)
                .setOnMenuItemClickListener { tapped(item) }
                .setShowAsAction(android.view.MenuItem.SHOW_AS_ACTION_NEVER)
        }
        if (withMenu) {
            val place = if (actions.isEmpty() && rest.isEmpty()) android.view.MenuItem.SHOW_AS_ACTION_IF_ROOM
            else android.view.MenuItem.SHOW_AS_ACTION_NEVER
            links.forEach { link ->
                menu.add(APP_GROUP, Menu.NONE, 1, lairportText(link.title)).setIcon(link.icon)
                    .setOnMenuItemClickListener { webView?.let { open(it, link) }; true }
                    .setShowAsAction(place)
            }
            // Last, out of the way in the overflow menu.
            if (picksServer) menu.add(APP_GROUP, Menu.NONE, 1, lairportText("Change server"))
                .setOnMenuItemClickListener { webView?.let { changeServer(it) }; true }
                .setShowAsAction(android.view.MenuItem.SHOW_AS_ACTION_NEVER)
            for (index in 0 until menu.size()) {
                menu.getItem(index).takeIf { it.groupId == APP_GROUP }?.icon?.mutate()?.setTint(foreground)
            }
        }
        bar.overflowIcon?.mutate()?.setTint(foreground)
    }

    // One of the page's buttons in the bar. One whose icon this app doesn't have shows its label, in
    // a view of its own, because the bar would write it in capitals and in the theme's color.
    private fun addButton(menu: Menu, item: HeaderItem, foreground: Int) {
        val color = if (item.destructive) errorRed(foreground == Color.WHITE) else foreground
        // Material dims what is off to 38%.
        val shown = if (item.disabled) ColorUtils.setAlphaComponent(color, 0x61) else color
        val button = menu.add(PAGE_GROUP, Menu.NONE, 0, item.label).setEnabled(!item.disabled)
            .setOnMenuItemClickListener { tapped(item) }
        val icon = icons[item.icon]?.let { androidx.core.content.ContextCompat.getDrawable(activity, it) }?.mutate()
        if (icon != null) {
            icon.setTint(shown)
            button.icon = icon
        } else {
            button.actionView = android.widget.Button(activity, null, android.R.attr.borderlessButtonStyle).apply {
                text = item.label
                isAllCaps = false
                isEnabled = !item.disabled
                setTextColor(shown)
                setOnClickListener { tapped(item) }
            }
        }
        button.setShowAsAction(android.view.MenuItem.SHOW_AS_ACTION_ALWAYS)
    }

    private fun tapped(item: HeaderItem): Boolean {
        val id = org.json.JSONObject.quote(item.id)
        webView?.evaluateJavascript("window.__lairportHeaderAction && window.__lairportHeaderAction($id)", null)
        return true
    }

    // Material's error red, on a dark or a light surface.
    private fun errorRed(dark: Boolean) = if (dark) Color.rgb(0xF2, 0xB8, 0xB5) else Color.rgb(0xB3, 0x26, 0x1E)

    private fun drawTabBar() {
        val tabBar = tabBar ?: return
        val current = currentTab
        if (current != null && tabBar.selectedItemId != current) {
            tabBar.menu.findItem(current).isChecked = true
        }
        // Pages under no tab, such as the login page, show no tab bar.
        onTabPage = current != null
        showTabBar()
    }

    // `@lairport/core` says where each Inertia visit goes before it leaves, so a sheet can open
    // over a picture of the page it leaves, and a new page can move in.
    @Command
    fun visiting(invoke: Invoke) {
        val args = invoke.parseArgs(VisitArgs::class.java)
        invoke.resolve()
        activity.runOnUiThread {
            restorePage = null
            val webView = webView ?: return@runOnUiThread
            val target = resolve(webView.url, args.url) ?: return@runOnUiThread
            val path = Uri.parse(target).path?.ifEmpty { "/" } ?: "/"
            val page = webView.url
            // Back can start a visit of its own, which keeps its motion.
            if (turn?.back == null || turn?.back != args.url) {
                turn = if (args.animate && page != null && sheet == null && !rule(path).modal) Turn(page, null) else null
            }
            if (sheet != null || !rule(path).modal || webView.width == 0 || webView.height == 0) return@runOnUiThread
            val picture = Bitmap.createBitmap(webView.width, webView.height, Bitmap.Config.ARGB_8888)
            webView.draw(Canvas(picture))
            nextBackdrop = path to picture
        }
    }

    // `@lairport/core` says each time Inertia has a new page object, such as a form that came back
    // with errors, which a native screen draws.
    // The pages kept for offline show the last user's data, so they go once a user is gone, and a
    // guest's own stay. `userChanged` comes once, when a user signs out or another takes over. After
    // a new start only `signedOut` tells that the last page's user is gone.
    @Command
    fun page(invoke: Invoke) {
        val args = invoke.parseArgs(PageArgs::class.java)
        val owner = invoke.getArgs().opt("owner")
        invoke.resolve()
        if (args.userChanged) activity.runOnUiThread { forgetNavigation() }
        activity.runOnUiThread {
            val left = args.signedOut && !guest
            if (left) forgetPage()
            if (left || args.userChanged) forgetPages()
            if (args.signedOut != guest) rememberGuest(args.signedOut)
        }
        if (screens == null) return
        activity.runOnUiThread {
            namedOwner = owner
            webView?.let { webView -> webView.url?.let { showScreen(webView, it) } }
        }
    }

    // In the order of the kept pages: after the last user's are deleted, and before a new user's.
    private fun rememberGuest(signedOut: Boolean) {
        guest = signedOut
        pageQueue.execute { preferences.edit().putBoolean(RESTORE_GUEST, signedOut).commit() }
    }

    // `native.forgetPages`, for an app whose pages don't share who is signed in.
    @Command
    fun forgetPages(invoke: Invoke) {
        activity.runOnUiThread {
            forgetPages()
            pageQueue.execute { invoke.resolve() }
        }
    }

    private fun forgetPages() {
        timesForgotten++
        pageQueue.execute { savedPages().deleteRecursively() }
    }

    // A `presentation = "native"` page shows the app's own screen over the WebView, which still
    // makes each visit, so Back, the tabs, the session, and the page's title work as they do for
    // web pages. The screen draws the page object Inertia got. With `save_offline` the phone keeps
    // it, for the offline page to show the next time the server can't be reached.
    private fun showScreen(webView: WebView, url: String) {
        val screens = screens ?: return
        val frame = frame ?: return
        // A link to a part of the web page doesn't leave it.
        if (decoded(url) == webPage) return hideScreen()
        webPage = null
        if (url != awaited) awaited = null
        val page = Uri.parse(url)
        if (page.host == "lairport.localhost") {
            val to = page.getQueryParameter("to")
            val rule = rule(to?.let { Uri.parse(it).path } ?: "/")
            // Before a page of the server has shown, a saved page is enough, as only the server's are saved.
            val saved = to?.takeIf { (appOrigin == null || onServer(it)) && rule.native && rule.saveOffline }?.let { savedPage(it) }
            if (saved != null && screens.show(frame, saved, true, true, night(activity.resources.configuration), screenActions)) {
                coverPage(webView)
                val page = org.json.JSONObject(saved)
                val user = page.optJSONObject("props")?.optJSONObject("auth")?.opt("user")
                val nobody = org.json.JSONObject.NULL
                savedUser = when {
                    page.has(PAGE_OWNER) -> page.get(PAGE_OWNER)
                    user === nobody -> user
                    else -> (user as? org.json.JSONObject)?.opt("id")?.takeIf { it !== nobody }
                }
            } else {
                hideScreen()
            }
            return
        }
        val rule = rule(page.path ?: "/")
        if (!onServer(url) || !rule.native) return hideScreen()
        // Until its screen draws, the web page stays hidden, so it doesn't show for a moment first.
        // It shows after 3 seconds anyway, for a page that never reports its page object.
        if (!screenShown && url != awaited) {
            webView.alpha = 0f
            limitWait(webView)
            showLoading()
        }
        awaited = url
        val timesForgotten = timesForgotten
        lateFailure = null
        webView.evaluateJavascript(
            "JSON.stringify({ at: location.href, loaded: document.readyState === 'complete', inertia: !!document.querySelector('[data-page]'), hooks: !!window.__lairportPost, page: JSON.stringify(window.__lairportPage ?? null) })",
        ) { result ->
            val answer = runCatching { org.json.JSONObject(org.json.JSONTokener(result).nextValue() as String) }.getOrNull()
            if (answer == null || webView.url != url) return@evaluateJavascript
            // A page without `@lairport/core` never reports a page object, so it shows as it is. An
            // Inertia page can still load the script that has it, so it gets the 3 seconds. The page
            // before can still answer for one on its way.
            if (answer.getBoolean("loaded") && !answer.getBoolean("hooks")) {
                if (decoded(answer.getString("at")) != decoded(url)) return@evaluateJavascript
                if (!answer.getBoolean("inertia")) return@evaluateJavascript hideScreen()
                // The screen of the page before stays for as long.
                if (screenShown) limitWait(webView)
                return@evaluateJavascript
            }
            // Inertia reports the page after the URL changes, so until then the page object is the
            // one before, which the next report replaces.
            val json = answer.getString("page")
            val pageUrl = runCatching { org.json.JSONObject(json).getString("url") }.getOrNull() ?: return@evaluateJavascript
            val address = resolve(url, pageUrl) ?: return@evaluateJavascript hideScreen()
            if (decoded(address) != decoded(url)) return@evaluateJavascript
            if (screens.show(frame, json, false, rule.pullToRefresh, night(activity.resources.configuration), screenActions)) {
                lateFailure?.let { screens.fail(it) }
                coverPage(webView, pageUrl)
                if (rule.saveOffline && timesForgotten == this.timesForgotten) keepPage(url, json)
            } else {
                hideScreen()
            }
        }
    }

    // The page under a screen keeps out of TalkBack's way, and its pull to refresh, which reloads
    // only the WebView, is off. Chromium reports the page to TalkBack whatever the WebView's
    // importantForAccessibility says once TalkBack has read it, but leaves out a page nobody can
    // see, so the page stays transparent under the screen.
    // The page learns which of its URLs a screen draws, as `data-lairport-screen` on its root,
    // so it can leave messages such as a form's status toast to the screen.
    private fun coverPage(webView: WebView, pageUrl: String? = null) {
        screenShown = true
        awaited = null
        endLoading()
        drawButtons()
        refresh?.isEnabled = false
        webView.removeCallbacks(revealPage)
        webView.alpha = 0f
        webView.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        if (pageUrl != null) {
            webView.evaluateJavascript("document.documentElement.dataset.lairportScreen = ${org.json.JSONObject.quote(pageUrl)}", null)
        }
    }

    // A page still on its way then hides again as it arrives.
    private val revealPage = Runnable {
        awaited = null
        hideScreen()
    }

    private fun limitWait(webView: WebView) {
        webView.removeCallbacks(revealPage)
        webView.postDelayed(revealPage, 3000)
    }

    // `@lairport/core` says when a visit from a screen starts and ends, and how much of a form's files
    // is sent.
    @Command
    fun visitProgress(invoke: Invoke) {
        val args = invoke.parseArgs(VisitProgressArgs::class.java)
        invoke.resolve()
        activity.runOnUiThread {
            // The user can leave the screen before its visit ends.
            val running = args.running && screenShown
            // A visit that keeps the screen's state, such as a search, doesn't leave it.
            val counts = args.kind != "page" || !keepsState
            screens?.progress(args.kind, running && counts, args.percent)
            if (args.kind == "more") return@runOnUiThread
            if (!running) endLoading() else if (args.percent == null) showLoading()
        }
    }

    // A visit from a screen failed. The screen stays, with what the user typed.
    @Command
    fun visitFailed(invoke: Invoke) {
        val args = invoke.parseArgs(VisitFailedArgs::class.java)
        invoke.resolve()
        activity.runOnUiThread { showFailure(if (args.reason == "expired") 419 else args.status) }
    }

    private fun showFailure(status: Int) {
        endVisit()
        val message = failure(status)
        lateFailure = message
        screens?.fail(message)
        webView?.let { showSnackbar(it, message, Snackbar.LENGTH_LONG) }
    }

    private fun failure(status: Int): String = when (status) {
        FAILURES
    }

    private fun endVisit() {
        keepsState = false
        screens?.endVisit()
        endLoading()
    }

    // A page that takes over 400 ms shows that it's on its way: with a thin bar over a screen, or a
    // spinner until the first screen draws.
    private fun showLoading() {
        webView?.removeCallbacks(drawLoading)
        webView?.postDelayed(drawLoading, 400)
    }

    private val drawLoading = Runnable {
        val frame = frame ?: return@Runnable
        frame.removeView(loadingSign)
        val sign = if (screenShown) LinearProgressIndicator(activity) else CircularProgressIndicator(activity)
        sign.isIndeterminate = true
        sign.setIndicatorColor(if (ColorUtils.calculateLuminance(barColor) > 0.5) Color.BLACK else Color.WHITE)
        val width = if (screenShown) ViewGroup.LayoutParams.MATCH_PARENT else ViewGroup.LayoutParams.WRAP_CONTENT
        val gravity = if (screenShown) android.view.Gravity.TOP else android.view.Gravity.CENTER
        frame.addView(sign, FrameLayout.LayoutParams(width, ViewGroup.LayoutParams.WRAP_CONTENT, gravity))
        loadingSign = sign
    }

    private fun endLoading() {
        webView?.removeCallbacks(drawLoading)
        frame?.removeView(loadingSign)
        loadingSign = null
    }

    private fun hideScreen() {
        endLoading()
        webView?.removeCallbacks(revealPage)
        webView?.alpha = 1f
        if (!screenShown) return
        screenShown = false
        drawButtons()
        screens?.hide()
        webView?.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
        webView?.evaluateJavascript("delete document.documentElement.dataset.lairportScreen", null)
        // The screen had the focus, which blurs the page's window, and toasts wait for it to come
        // back before they count down. The page gets it back now that it shows.
        webView?.requestFocus()
    }

    private val screenActions = ScreenActions(
        visit = { url, replace, keepState ->
            val options = "{ replace: $replace, preserveState: $keepState, preserveScroll: $keepState }"
            webView?.let { visit(it, serverUrl(it, url), false, options) }
            keepsState = keepState
        },
        post = { url, data, files, replace -> sendForm(url, data, files, replace) },
        back = { goBack() },
        reload = { only -> reloadPage(only) },
        loadMore = { prop ->
            webView?.evaluateJavascript("window.__lairportMore && window.__lairportMore(${org.json.JSONObject.quote(prop)})", null)
        },
        showWebPage = {
            webView?.let {
                webPage = it.url?.let(::decoded)
                follow(it)
            }
        },
        forgetPages = { forgetPages() },
        fail = { status -> showFailure(status) },
        theme = { preferences.getString("theme", "system") ?: "system" },
        setTheme = { theme -> changeTheme(theme) },
        title = { webView?.title.orEmpty().ifEmpty { activity.title.toString() } },
    )

    private fun sendForm(url: String, data: String, files: String, replace: Boolean) {
        val webView = webView ?: return
        keepsState = false
        if (offlinePage(webView) != null) return queueForm(webView, url, data, files)
        val server = appOrigin
        if (server == null || !onServer(webView.url)) return hideScreen()
        if (!onServer(resolve(webView.url, url))) {
            endVisit()
            android.util.Log.e("Lairport", "The form for $url wasn't sent, because it isn't on the app's server. Use a path, such as `/login`.")
            return
        }
        // The WebView can give the address of a page on its way while the last one still runs, so the
        // script checks where it is too. It also reads the form's address as the page does, which
        // takes `/\evil.com` for another host.
        val quote = org.json.JSONObject::quote
        webView.evaluateJavascript(
            "location.origin === ${quote(server)} && new URL(${quote(url)}, location.href).origin === location.origin && window.__lairportPost && window.__lairportPost(${quote(url)}, $data, $files, { replace: $replace })"
        ) { started ->
            // Without the page's hook, or when it refuses the form, nothing says that it ended.
            if (started != "true") endVisit()
        }
    }

    // A saved screen on the offline page has no server to send its form to. With the `offline` plugin,
    // the page keeps the form on the phone, but not its files, and `formQueued` says if it did.
    // `@lairport/core` sends it only for its owner: the one that `native.offline.as()` named, or else
    // `auth.user`. A page with neither keeps none.
    private fun queueForm(webView: WebView, url: String, data: String, files: String) {
        if (files != "[]" || savedUser == null) return showQueued(false)
        val quoted = org.json.JSONArray(listOf(url, savedUser))
        webView.evaluateJavascript(
            "!!window.__lairportQueue && window.__lairportQueue($quoted[0], $data, $quoted[1])"
        ) { taken ->
            if (taken != "true") showQueued(false)
        }
    }

    @Command
    fun formQueued(invoke: Invoke) {
        val args = invoke.parseArgs(FormQueuedArgs::class.java)
        invoke.resolve()
        activity.runOnUiThread { showQueued(args.saved) }
    }

    private fun showQueued(saved: Boolean) {
        endVisit()
        val offline = lairportText("You're offline. Connect to the internet, then try again.")
        val text = if (saved) lairportText("Saved. It will send when you're back online.") else offline
        if (!saved) screens?.fail(text)
        webView?.let { showSnackbar(it, text, Snackbar.LENGTH_LONG) }
    }

    // On the offline page, a pull asks the server first, as Try again does. Your own offline page has
    // no hook for that, so there it opens the page.
    private fun reloadPage(only: List<String>) {
        val webView = webView ?: return
        val to = offlinePage(webView)
        if (to != null) webView.evaluateJavascript("window.__lairportRetry ? window.__lairportRetry() : location.assign(${org.json.JSONObject.quote(to)})", null)
        else webView.evaluateJavascript("window.__lairportReload ? window.__lairportReload(${org.json.JSONArray(only)}) : location.reload()", null)
    }

    // The web pages keep the setting too, as when a page calls `native.setTheme`.
    private fun changeTheme(theme: String) {
        preferences.edit().putString("theme", theme).apply()
        paint(activity.resources.configuration)
        // The screen draws again in the new mode.
        webView?.let { webView -> webView.url?.let { showScreen(webView, it) } }
        val detail = org.json.JSONObject.quote(theme)
        webView?.evaluateJavascript("window.dispatchEvent(new CustomEvent('lairport:theme', { detail: $detail }))", null)
    }

    // The page the offline page stands in for, while it shows.
    private fun offlinePage(webView: WebView): String? {
        val page = Uri.parse(webView.url ?: return null)
        return if (page.host == "lairport.localhost") page.getQueryParameter("to") else null
    }

    // The `save_offline` pages as they were last shown, by their URL, in storage that backups leave
    // out, as they leave out the WebView's. Call these on `pageQueue`.
    private fun savedPages() = java.io.File(activity.noBackupFilesDir, "lairport-pages")

    // Every address of one server gives the same file, so a page that a redirect led to, such as on
    // `server.next_url`, is found by the address the app opened.
    private fun savedPageFile(url: String): java.io.File {
        val server = origin(url).orEmpty()
        val address = listOf(serverAddresses, pickedAddresses).firstOrNull { server in it }?.first() ?: server
        val page = address + decoded(url).removePrefix(server)
        val digest = java.security.MessageDigest.getInstance("SHA-256").digest(page.toByteArray())
        return java.io.File(savedPages(), digest.joinToString("") { "%02x".format(it) } + ".json")
    }

    // Seven days at most. An older version of the app kept every native page, in files without `.json`.
    private fun stillKept(file: java.io.File): Boolean =
        file.extension == "json" && System.currentTimeMillis() - file.lastModified() in 0 until 7 * 24 * 60 * 60_000L

    private fun dropOldPages() {
        val (kept, old) = savedPages().listFiles().orEmpty().partition { stillKept(it) }
        (old + kept.sortedByDescending { it.lastModified() }.drop(50)).forEach { it.delete() }
    }

    private fun keepPage(url: String, page: String) {
        val owner = namedOwner
        pageQueue.execute {
            runCatching {
                savedPages().mkdirs()
                // In front of the page's own keys, so the rest stays as the page wrote it.
                val kept = owner?.let { page.replaceFirst("{", "{\"$PAGE_OWNER\":${jsonOf(it)},") } ?: page
                savedPageFile(url).writeText(kept)
                dropOldPages()
            }
        }
    }

    // An owner as JSON: the text of an ID, or null for nobody.
    private fun jsonOf(owner: Any): String =
        if (owner === org.json.JSONObject.NULL) "null" else org.json.JSONObject.quote(owner.toString())

    private fun savedPage(url: String): String? = runCatching {
        pageQueue.submit<String?> { savedPageFile(url).takeIf { stillKept(it) }?.readText() }.get()
    }.getOrNull()

    // A saved screen on the offline page opens its links on the server the page came from, not
    // on the offline page's own origin, where nothing would bring them back once it answers.
    private fun serverUrl(webView: WebView, url: String): String {
        val to = offlinePage(webView) ?: return url
        return resolve(to, url) ?: url
    }

    // The page, with its pull to refresh, moves into a sheet that slides up over a picture of the
    // page before it. Close, or a tap above the sheet, goes back to that page, and Back goes back
    // one page, which can be another one in the sheet.
    private fun present(webView: WebView, path: String) {
        if (sheet != null) {
            webView.title?.let { titleSheet(it) }
            return
        }
        val column = column ?: return
        val refresh = refresh ?: return
        val parent = column.parent as? ViewGroup ?: return
        val backdrop = ImageView(activity).apply {
            scaleType = ImageView.ScaleType.FIT_XY
            setBackgroundColor(barColor)
            nextBackdrop?.takeIf { it.first == path }?.let { setImageBitmap(it.second) }
        }
        nextBackdrop = null
        val index = column.indexOfChild(refresh)
        column.removeView(refresh)
        column.addView(backdrop, index, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))

        val bar = MaterialToolbar(activity).apply {
            navigationIcon = androidx.core.content.ContextCompat.getDrawable(activity, androidx.appcompat.R.drawable.abc_ic_clear_material)?.mutate()
            navigationContentDescription = lairportText("Close")
            setNavigationOnClickListener { closeToPage() }
        }
        val card = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            clipToOutline = true
            isClickable = true
            addView(bar, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
            addView(refresh, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
        }
        val scrim = View(activity).apply {
            setBackgroundColor(Color.argb(0x66, 0, 0, 0))
            // The Close button does the same, and has a name.
            importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            setOnClickListener { closeToPage() }
        }
        val sheet = FrameLayout(activity).apply {
            addView(scrim, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
            addView(card, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT).apply {
                topMargin = (24 * activity.resources.displayMetrics.density).toInt()
            })
        }
        this.sheet = sheet
        this.sheetCard = card
        this.sheetBar = bar
        this.backdrop = backdrop
        titleSheet(webView.title.orEmpty())
        // TalkBack stays in the sheet, not in the header, tabs, and page it covers.
        column.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        parent.addView(sheet, parent.indexOfChild(column) + 1, ViewGroup.LayoutParams(column.layoutParams))
        webView.requestFocus()
        paintSheet()
        scrim.alpha = 0f
        scrim.animate().alpha(1f).setDuration(250).start()
        card.translationY = parent.height.toFloat()
        card.animate().translationY(0f).setDuration(250).withEndAction {
            // The bar's own buttons are in a view of their own, so its only image button is Close.
            val close = (0 until bar.childCount).map { bar.getChildAt(it) }.firstOrNull { it is android.widget.ImageButton }
            if (this.sheet === sheet) close?.performAccessibilityAction(AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS, null)
        }.start()
    }

    // The sheet's title, which TalkBack also says as the sheet opens.
    private fun titleSheet(title: String) {
        sheetBar?.title = title
        sheetCard?.let { ViewCompat.setAccessibilityPaneTitle(it, title) }
    }

    // Goes back past every page the sheet showed, to the last one before it that isn't a sheet's.
    private fun closeToPage() {
        val webView = webView ?: return
        val history = webView.copyBackForwardList()
        val pages = (0 until history.currentIndex).map { history.getItemAtIndex(it).url }
        val under = pages.indexOfLast { url ->
            Uri.parse(url).host != "lairport.localhost" && !ruleOf(url).modal
        }
        if (under >= 0 && origin(pages[under]) != null) {
            webView.evaluateJavascript("history.go(${under - history.currentIndex})", null)
        } else {
            openFirstTab(webView)
        }
    }

    // The app opened on the sheet's page, from a link, so there is no page under it.
    private fun openFirstTab(webView: WebView) {
        address(webView, tabs.firstOrNull()?.path ?: "/")?.let { visit(webView, it, false) }
    }

    // The page moves back in place of the picture, and the sheet slides away.
    private fun closeSheet() {
        val sheet = sheet ?: return
        val card = sheetCard ?: return
        val column = column ?: return
        val refresh = refresh ?: return
        val backdrop = backdrop ?: return
        this.sheet = null
        sheetCard = null
        sheetBar = null
        this.backdrop = null
        card.removeView(refresh)
        val index = column.indexOfChild(backdrop)
        column.removeView(backdrop)
        column.addView(refresh, index, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
        if (!screenShown) webView?.requestFocus()
        // The page itself stays hidden from TalkBack while a native screen covers it.
        column.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
        sheet.getChildAt(0).animate().alpha(0f).setDuration(200).start()
        card.animate().translationY(card.height.toFloat()).setDuration(200).withEndAction {
            (sheet.parent as? ViewGroup)?.removeView(sheet)
            // A page that a native screen covers, or is about to, is transparent.
            webView?.takeIf { this.sheet == null && it.alpha > 0f }
                ?.performAccessibilityAction(AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS, null)
        }.start()
    }

    private fun paintSheet() {
        val foreground = if (ColorUtils.calculateLuminance(barColor) > 0.5) Color.BLACK else Color.WHITE
        val radius = 16 * activity.resources.displayMetrics.density
        sheetCard?.background = GradientDrawable().apply {
            setColor(barColor)
            cornerRadii = floatArrayOf(radius, radius, radius, radius, 0f, 0f, 0f, 0f)
        }
        sheetBar?.apply {
            setBackgroundColor(barColor)
            setTitleTextColor(foreground)
            navigationIcon?.setTint(foreground)
        }
    }

    private fun showTabBar() {
        tabBar?.visibility = if (onTabPage && !keyboardOpen) View.VISIBLE else View.GONE
    }

    // Back closes an open sheet, menu, or dialog first, as it does in Chrome, then lets the page's
    // own `native.app.onBack` handlers take it, such as to close a menu. On the offline page it also skips the
    // visit that failed, which would only show the offline page again, so each Back goes one page
    // back and the first page leaves the app. A failed Inertia visit leaves no entry to skip.
    private fun goBack() {
        val webView = webView ?: return leave()
        webView.evaluateJavascript(CLOSE_DIALOG) { closed ->
            if (closed == "true") return@evaluateJavascript
            val page = Uri.parse(webView.url ?: "")
            val history = webView.copyBackForwardList()
            val previous = history.getItemAtIndex(history.currentIndex - 1)?.url
            val failedVisitBehind = page.host == "lairport.localhost" &&
                previous != null && previous == page.getQueryParameter("to")
            val steps = if (failedVisitBehind) -2 else -1
            when {
                onConnectPage(webView) -> leave()
                sheet == null && page.host != "lairport.localhost" && backInTab(webView, history) -> Unit
                // Back on a server's first page returns to the connect page.
                currentTab == 0 && sheet == null && page.host != "lairport.localhost" ->
                    if (picksServer) changeServer(webView) else leave()
                // The page's own history.go, because Chromium's goBackOrForward skips entries a page
                // added without a tap, which every visit a tab starts is.
                history.currentIndex + steps >= 0 -> {
                    if (sheet == null) turn = Turn(page.toString(), previous)
                    webView.evaluateJavascript("${UNTOUCHED}history.go($steps)", null)
                }
                sheet != null -> openFirstTab(webView)
                else -> leave()
            }
        }
    }

    // Each tab keeps its own stack of pages: a tab's own page starts it, a visit pushes, and Back
    // pops, so Back never leaves the tab the page is under. A page that `replaced` the top one, which
    // is off the stack by now, is no step back, even to the address of the page before.
    private fun stacked(url: String, stack: List<String>, root: Boolean, replaced: Boolean): List<String> = when {
        root -> listOf(url)
        !replaced && stack.size >= 2 && stack[stack.size - 2] == url -> stack.dropLast(1)
        stack.lastOrNull() == url -> stack
        else -> stack + url
    }

    // Back on a tab's page goes down that tab's stack, then from another tab's own page to the
    // first tab, as Material apps do, and from the first tab's own page out of the app.
    private fun backInTab(webView: WebView, history: WebBackForwardList): Boolean {
        val tab = currentTab ?: return false
        val stack = stacks[tab].orEmpty()
        if (stack.size > 1) {
            stacks[tab] = stack.dropLast(1)
            val page = stack[stack.size - 2]
            turn = webView.url?.let { Turn(it, page) }
            // The WebView's own history keeps the page's scroll position, so it goes back when it has the
            // page. Other pages can be between, such as a form that led back to the page it came from.
            val steps = stepsBack(history, page)
            if (steps != null) webView.evaluateJavascript("history.go($steps)", null) else returnTo(webView, page)
            return true
        }
        if (tab == 0) return false
        val first = stacks[0]?.lastOrNull()
        if (first != null) returnTo(webView, first) else open(webView, tabs[0])
        return true
    }

    // How far behind this page the history last had `page`, such as -1, or null when it has it nowhere.
    private fun stepsBack(history: WebBackForwardList, page: String): Int? =
        (history.currentIndex - 1 downTo 0).firstOrNull { history.getItemAtIndex(it)?.url == page }
            ?.let { it - history.currentIndex }

    private fun returnTo(webView: WebView, page: String) {
        visit(webView, page, false)
        backTo = page
    }

    // What Back does on an app's first page since Android 12: the app goes to the background.
    private fun leave() {
        activity.moveTaskToBack(true)
    }

    // The bundled connect page, which Tauri serves from tauri.localhost and the app opens on.
    private fun onConnectPage(webView: WebView): Boolean =
        picksServer && Uri.parse(webView.url ?: "").host == "tauri.localhost"

    // Loads the connect page, the first page the app loaded, again. Going back to it through
    // history did nothing once a tab's visit had added entries without a tap in the page. Back on
    // the connect page leaves the app, so the server's pages under it are never reached again.
    private fun changeServer(webView: WebView) {
        restorePage = null
        webView.copyBackForwardList().getItemAtIndex(0)?.url?.let { webView.loadUrl(it) }
    }

    // Where a tab or menu link opens: on the app's own server, whatever page shows. When no page of
    // the server has shown yet, that is the server the offline page waits for.
    private fun address(webView: WebView, path: String): String? =
        (appOrigin ?: pickedAddresses.firstOrNull() ?: offlinePage(webView)?.let { origin(it) })?.let { it + filled(path) }

    // `@lairport/core` takes a visit without options for a tap on a tab, which moves no page in.
    private fun open(webView: WebView, tab: Tab) {
        restorePage = null
        val target = address(webView, tab.path) ?: return
        val fromTab = tabs.contains(tab)
        val landedHere = fromTab && webView.url == tabLanding && tabs.indexOf(tab) == currentTab
        if (target == webView.url || landedHere) return webView.reload()
        visit(webView, target, fromTab, if (fromTab) "undefined" else "{}")
    }

    private fun segments(path: String): List<String> = path.split('/').filter { it.isNotEmpty() }

    private fun plainSegments(pattern: String): Int = segments(pattern).count { !it.startsWith("{") }

    // The values a tab's path takes from a page under it, such as {household=sunny-house} for
    // /{household}/lists and /sunny-house/lists/7, or null when the page isn't under it.
    private fun parameters(pattern: String, page: String): Map<String, String>? {
        val (want, have) = segments(pattern) to segments(page)
        if (want.size > have.size) return null
        val values = mutableMapOf<String, String>()
        for ((part, segment) in want.zip(have)) {
            if (part.startsWith("{") && part.endsWith("}")) values[part.removeSurrounding("{", "}")] = segment
            else if (part != segment) return null
        }
        return values
    }

    // A tab's path with its route parameters filled from the pages seen so far, or the start
    // page while one is still unknown.
    private fun filled(pattern: String): String {
        val parts = segments(pattern).map { part ->
            if (part.startsWith("{") && part.endsWith("}")) routeValues[part.removeSurrounding("{", "}")] ?: return "/"
            else part
        }
        return "/" + parts.joinToString("/")
    }

    // An Inertia visit when the page has `@lairport/core` set up, so the layout and its state
    // stay, as with a `<Link>`; a full load otherwise. A tap on the bars before the first page has
    // loaded wins over the last page.
    private fun visit(webView: WebView, url: String, fromTab: Boolean, options: String = "undefined") {
        restorePage = null
        tabTapped = fromTab
        backTo = null
        keepsState = false
        val script = "(u => window.__lairportVisit ? window.__lairportVisit(u, $options) : location.assign(u))"
        webView.evaluateJavascript("$script(${org.json.JSONObject.quote(url)})", null)
    }

    private companion object {
        // The page's items in a bar's menu, and the app's own.
        const val PAGE_GROUP = 1
        const val APP_GROUP = 2

        // The key of a saved page that keeps `namedOwner`.
        const val PAGE_OWNER = "lairportOwner"

        // Closes the top open popover (a sheet or menu), else the top modal <dialog>, the way Escape
        // does, else asks the page's `native.app.onBack` handlers, and says whether any of them
        // took the Back. WebViews older than popover support have neither popovers nor dialogs.
        // Manual popovers (such as @ui-sdk / Radix menus and sheets) count only when they are
        // dialogs or menus, so toast stacks stay out of Back's way. A dialog on a page that Back
        // opened, and that the user hasn't touched since, is the page itself. Closing it can visit
        // the page before, and Back would go between the two without end.
        // Packages such as Radix also draw dialogs, menus and the lists of selects as plain
        // elements, which close on Escape. One that is still open half a second later keeps no other Back.
        const val CLOSE_DIALOG = """(() => {
            const isOverlay = (el) => {
                if (el.getAttribute('popover') !== 'manual') return true;
                const role = el.getAttribute('role');
                return role === 'dialog' || role === 'menu' || el.getAttribute('aria-modal') === 'true';
            };
            // A manual popover's library closes it on Escape, often after an animation, and
            // cancels the key when it handles it.
            const escape = new KeyboardEvent('keydown', { key: 'Escape', code: 'Escape', keyCode: 27, bubbles: true, cancelable: true });
            let popovers = [];
            try { popovers = [...document.querySelectorAll(':popover-open')]; } catch {}
            const popover = popovers.filter(isOverlay).pop();
            if (popover) {
                // Hide it only when nothing handled the key.
                const manual = popover.getAttribute('popover') === 'manual';
                if (!manual || popover.dispatchEvent(escape)) popover.hidePopover();
                return true;
            }
            const dialog = [...document.querySelectorAll('dialog:modal')].pop();
            const isOpen = (el) => el.getClientRects().length > 0 && el.getAttribute('data-state') !== 'closed'
                && (el.getAttribute('data-state') === 'open' || el.hasAttribute('data-open') || el.getAttribute('aria-modal') === 'true');
            const layer = [...(dialog || document).querySelectorAll('[role="dialog"], [role="alertdialog"], [role="menu"], [role="listbox"]')].filter(isOpen).pop();
            if (layer && layer !== window.__lairportStuck && !window.__lairportUntouched) {
                layer.dispatchEvent(escape);
                setTimeout(() => { window.__lairportStuck = isOpen(layer) ? layer : null; }, 500);
                return true;
            }
            if (!dialog || window.__lairportUntouched) return window.__lairportBack ? window.__lairportBack() === true : false;
            if (dialog.requestClose) dialog.requestClose();
            else if (dialog.dispatchEvent(new Event('cancel', { cancelable: true }))) dialog.close();
            return true;
        })()"""

        // Says whether the page keeps a pull that starts at this point of the screen: when a list there
        // can scroll up, or when the page takes the touch itself with `touch-action`, as a canvas or a
        // map does. As in a browser, `touch-action` counts up to the nearest element that scrolls.
        const val KEEPS_PULL = """((x, y) => {
            const view = window.visualViewport;
            if (view) {
                x = x / view.scale + view.offsetLeft;
                y = y / view.scale + view.offsetTop;
            }
            let el = document.elementFromPoint(x, y);
            for (let inner; (inner = el?.shadowRoot?.elementFromPoint(x, y)) && inner !== el;) el = inner;
            let inScroller = false;
            for (; el; el = el.assignedSlot ?? el.parentElement ?? el.getRootNode().host) {
                const style = getComputedStyle(el);
                if (!inScroller && !/auto|manipulation|pan-y|pan-up/.test(style.touchAction)) return true;
                if (el === document.scrollingElement || !/auto|scroll/.test(style.overflowY)) continue;
                inScroller = true;
                const reversed = style.display.includes('flex') && style.flexDirection === 'column-reverse';
                if (el.scrollTop + (reversed ? el.scrollHeight - el.clientHeight : 0) >= 1) return true;
            }
            return false;
        })"""

        // Runs as Back goes through the history. TalkBack sends only the click.
        const val UNTOUCHED = """(() => {
            const kinds = ['pointerdown', 'keydown', 'click'];
            const touched = (event) => {
                if (!event.isTrusted) return;
                window.__lairportUntouched = false;
                for (const kind of kinds) removeEventListener(kind, touched, true);
            };
            window.__lairportUntouched = true;
            for (const kind of kinds) addEventListener(kind, touched, true);
        })();"""
    }

    // Asks the page whether it keeps a pull that starts at `event`, because `canScrollVertically`
    // knows only the page itself, not a list that scrolls inside it.
    private fun askAboutPull(webView: WebView, event: MotionEvent) {
        if (refresh?.isEnabled != true) return
        val asked = SystemClock.uptimeMillis()
        pullAskedAt = asked
        val density = activity.resources.displayMetrics.density
        webView.evaluateJavascript("$KEEPS_PULL(${event.x / density}, ${event.y / density})") { keeps ->
            // A later touch has its own answer.
            if (pullAskedAt == asked) {
                pageKeepsPull = keeps == "true"
                pullAskedAt = null
            }
        }
    }

    // A page that hasn't answered in a second is stuck, and pulling down may reload it.
    private fun waitsAboutPull(): Boolean = pullAskedAt?.let { SystemClock.uptimeMillis() - it < 1000 } ?: false

    // Whether the page shows a modal <dialog> or a popover, which each page sends as it changes.
    @Command
    fun pageDialog(invoke: Invoke) {
        dialogOnPage = invoke.parseArgs(PageDialogArgs::class.java).open
        invoke.resolve()
    }

    // The page's title, which the header or a sheet's bar shows: each page sends it when it changes, since
    // Inertia sets it after the visit, and only Tauri hears the WebView's own title changes.
    @Command
    fun title(invoke: Invoke) {
        val args = invoke.parseArgs(TitleArgs::class.java)
        activity.runOnUiThread { if (sheet != null) titleSheet(args.title.orEmpty()) else header?.title = args.title.orEmpty() }
        invoke.resolve()
    }

    // Android's WebView has no Web Share API, so `native.share` opens the system sheet here.
    @Command
    fun share(invoke: Invoke) {
        val args = invoke.parseArgs(ShareArgs::class.java)
        val intent = Intent(Intent.ACTION_SEND).apply {
            type = "text/plain"
            putExtra(Intent.EXTRA_TEXT, listOfNotNull(args.text, args.url).joinToString("\n"))
            // EXTRA_TITLE is the sheet's preview title; EXTRA_SUBJECT fills an email's subject.
            args.title?.let { putExtra(Intent.EXTRA_TITLE, it); putExtra(Intent.EXTRA_SUBJECT, it) }
        }
        activity.startActivity(Intent.createChooser(intent, args.title))
        invoke.resolve()
    }

    // Whether the phone has a PIN, pattern, or password, which `native.biometrics` can fall back to.
    @Command
    fun deviceSecure(invoke: Invoke) {
        val keyguard = activity.getSystemService(Context.KEYGUARD_SERVICE) as KeyguardManager
        val result = JSObject()
        result.put("secure", keyguard.isDeviceSecure)
        invoke.resolve(result)
    }

    // `native.app.onPause` and `onResume`: the app leaving the screen and coming back, as iOS's
    // background and foreground. A permission prompt over the app pauses the activity but doesn't
    // stop it, so it sends neither.
    override fun onStop(activity: AppCompatActivity) {
        rememberPage()
        trigger("pause", JSObject())
    }

    override fun onRestart(activity: AppCompatActivity) {
        forgetPage()
        trigger("resume", JSObject())
    }

    // `native.toast`: a Snackbar at the bottom of the page, above the tab bar.
    @Command
    fun toast(invoke: Invoke) {
        val args = invoke.parseArgs(ToastArgs::class.java)
        activity.runOnUiThread {
            val view = webView ?: return@runOnUiThread invoke.resolve()
            val length = if (args.duration == "long") Snackbar.LENGTH_LONG else Snackbar.LENGTH_SHORT
            showSnackbar(view, args.message, length)
            invoke.resolve()
        }
    }

    private fun showSnackbar(view: WebView, message: String, length: Int) {
        Snackbar.make(view, message, length).apply {
            tabBar?.takeIf { it.visibility == View.VISIBLE }?.let { anchorView = it }
        }.show()
    }

    // Tells TalkBack that a line of text is a button.
    private val buttonRole = object : AccessibilityDelegateCompat() {
        override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfoCompat) {
            super.onInitializeAccessibilityNodeInfo(host, info)
            info.className = android.widget.Button::class.java.name
        }
    }

    // `native.dialog.actionSheet`: a bottom sheet of choices. Resolves the chosen one's index, or
    // null when the user taps outside it, swipes it away, or presses Back.
    @Command
    fun actionSheet(invoke: Invoke) {
        val args = invoke.parseArgs(ActionSheetArgs::class.java)
        activity.runOnUiThread {
            val density = activity.resources.displayMetrics.density
            val dialog = BottomSheetDialog(activity)
            var chosen: Int? = null
            val list = LinearLayout(activity).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(0, (8 * density).toInt(), 0, (16 * density).toInt())
            }
            fun line(text: String, size: Float, alpha: Float) = TextView(activity).apply {
                this.text = text
                textSize = size
                this.alpha = alpha
                setPadding((24 * density).toInt(), (12 * density).toInt(), (24 * density).toInt(), (4 * density).toInt())
            }
            args.title?.let { list.addView(line(it, 16f, 0.9f).apply { setTypeface(typeface, android.graphics.Typeface.BOLD) }) }
            args.message?.let { list.addView(line(it, 14f, 0.7f)) }
            val ripple = android.util.TypedValue().also {
                activity.theme.resolveAttribute(android.R.attr.selectableItemBackground, it, true)
            }.resourceId
            args.actions.forEachIndexed { index, action ->
                list.addView(TextView(activity).apply {
                    text = action.label
                    textSize = 16f
                    minHeight = (52 * density).toInt()
                    gravity = android.view.Gravity.CENTER_VERTICAL
                    setPadding((24 * density).toInt(), 0, (24 * density).toInt(), 0)
                    setBackgroundResource(ripple)
                    // Material's error red.
                    if (action.destructive) setTextColor(Color.rgb(0xB3, 0x26, 0x1E))
                    setOnClickListener {
                        chosen = index
                        dialog.dismiss()
                    }
                    ViewCompat.setAccessibilityDelegate(this, buttonRole)
                })
            }
            dialog.setContentView(list)
            dialog.setOnDismissListener {
                invoke.resolve(JSObject().apply { put("index", chosen ?: org.json.JSONObject.NULL) })
            }
            dialog.show()
        }
    }

    // The way the app turns from lairport.toml, which `native.screen.unlock` goes back to.
    private val appOrientation = activity.requestedOrientation

    // `native.screen.lock` and `unlock`. A lock stays within the ways lairport.toml allows, as
    // it must on iOS.
    @Command
    fun lockOrientation(invoke: Invoke) {
        val args = invoke.parseArgs(OrientationArgs::class.java)
        val wanted = when (args.orientation) {
            "portrait" -> ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
            "landscape" -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
            else -> appOrientation
        }
        val allowed = appOrientation == ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED || wanted == appOrientation
        if (!allowed) {
            return invoke.reject("The app only turns one way. Set `orientation = \"any\"` under [app] in lairport.toml to lock it at runtime, then run `lairport sync` and rebuild the app.")
        }
        activity.runOnUiThread {
            activity.requestedOrientation = wanted
            invoke.resolve()
        }
    }

    // `native.screen.keepAwake` and `allowSleep`. The next full page load lets the screen sleep,
    // as the page that asked is gone. Inertia's visits keep the page, and its mark in `window`.
    private var keptAwake = false

    @Command
    fun keepAwake(invoke: Invoke) {
        val args = invoke.parseArgs(KeepAwakeArgs::class.java)
        activity.runOnUiThread {
            keepAwake(args.on)
            webView?.evaluateJavascript("window.__lairportAwake = ${args.on}", null)
            invoke.resolve()
        }
    }

    private fun keepAwake(on: Boolean) {
        keptAwake = on
        if (on) activity.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        else activity.window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }

    private fun sleepOnNewPage(webView: WebView) {
        if (!keptAwake) return
        webView.evaluateJavascript("window.__lairportAwake === true") { marked -> if (marked != "true") keepAwake(false) }
    }

    // `native.dialog.alert` and `confirm`, whose buttons are always English in the dialog plugin.
    // Resolves whether the user chose OK. Without a `cancelLabel` it has only OK.
    @Command
    fun messageDialog(invoke: Invoke) {
        val args = invoke.parseArgs(MessageDialogArgs::class.java)
        activity.runOnUiThread {
            var ok = false
            val dialog = androidx.appcompat.app.AlertDialog.Builder(activity)
                .setTitle(args.title)
                .setMessage(args.message)
                .setPositiveButton(args.okLabel ?: lairportText("OK")) { _, _ -> ok = true }
                .setOnDismissListener { invoke.resolve(JSObject().apply { put("ok", ok) }) }
            args.cancelLabel?.let { dialog.setNegativeButton(lairportText(it), null) }
            dialog.show()
        }
    }

    // Only iOS needs this one, so here `@lairport/core` uses the haptics plugin, as it does in an app
    // without the command.
    @Command
    fun haptic(invoke: Invoke) = invoke.reject("Command haptic not found on Android. Use `native.haptics`.")

    // On Android the camera shows behind the page, which has its own way out.
    @Command
    fun scannerCancelButton(invoke: Invoke) = invoke.resolve()

    // The connect page draws behind no bar, so it hands the shell its background for the strips
    // behind the status and navigation bars, such as the introduction's navy.
    @Command
    fun connectBars(invoke: Invoke) {
        val args = invoke.parseArgs(ConnectBarsArgs::class.java)
        val color = runCatching { Color.parseColor(args.color) }.getOrNull()
            ?: return invoke.reject("connect_bars takes a color such as #0b1020.")
        activity.runOnUiThread {
            if (webView?.let(::onConnectPage) == true) {
                connectBars = color
                paint(activity.resources.configuration)
            }
        }
        invoke.resolve()
    }

    // Android 17 blocks the local network, the WebView's traffic included, until the user allows
    // it, so the connect page asks before it opens a server on this Wi-Fi, such as `lairport dev`.
    @Command
    fun localNetwork(invoke: Invoke) {
        if (localNetworkAllowed()) return localNetworkAnswered(invoke)
        requestPermissionForAlias("localNetwork", invoke, "localNetworkAnswered")
    }

    @PermissionCallback
    private fun localNetworkAnswered(invoke: Invoke) {
        invoke.resolve(JSObject().put("granted", localNetworkAllowed()))
    }

    private fun localNetworkAllowed() = Build.VERSION.SDK_INT < 37 ||
        activity.checkSelfPermission(localNetworkPermission) == PackageManager.PERMISSION_GRANTED

    // At launch, a build that declares the permission, such as `lairport dev android`'s debug build,
    // asks for it when its first page is on this Wi-Fi, then loads that page again. Store builds
    // don't declare it, so they never ask. The connect page asks for itself, above.
    private val localNetworkPermission = "android.permission.ACCESS_LOCAL_NETWORK"
    private var localNetworkAsked = false
    private var localNetworkPage: String? = null
    private var localNetworkDialogShown = false

    private fun askForLocalNetwork(webView: WebView, url: String) {
        if (localNetworkAsked) return
        localNetworkAsked = true
        val host = Uri.parse(url).host?.lowercase() ?: return
        if (!onLocalNetwork(host) || localNetworkAllowed()) return
        val declared = runCatching {
            activity.packageManager.getPackageInfo(activity.packageName, PackageManager.GET_PERMISSIONS).requestedPermissions
        }.getOrNull()?.contains(localNetworkPermission) == true
        if (!declared) return
        localNetworkPage = url
        activity.requestPermissions(arrayOf(localNetworkPermission), 0x4C4E)
    }

    // A private, link-local, or `.local` address, such as the computer running `lairport dev`.
    private fun onLocalNetwork(host: String) = host == "localhost" || host.endsWith(".local") ||
        Regex("^(10|127)\\.|^192\\.168\\.|^172\\.(1[6-9]|2\\d|3[01])\\.|^169\\.254\\.").containsMatchIn(host)

    // The permission dialog pauses the activity, and the answer arrives as it resumes.
    override fun onPause(activity: AppCompatActivity) {
        onScreen = false
        if (localNetworkPage != null) localNetworkDialogShown = true
    }

    override fun onResume(activity: AppCompatActivity) {
        onScreen = true
        refreshRules()
        val page = localNetworkPage ?: return
        if (!localNetworkDialogShown) return
        localNetworkPage = null
        if (localNetworkAllowed()) {
            webView?.loadUrl(page)
        } else {
            Toast.makeText(activity, lairportText("Allow Nearby devices for this app in Settings to reach your computer."), Toast.LENGTH_LONG).show()
        }
    }
}
"#;

/// The Android project's resources inside `apps/native`.
const ANDROID_RES: &str = "gen/android/app/src/main/res";

fn android_tab_drawable(icon: &str) -> String {
    format!("lairport_tab_{icon}")
}

/// The `window` label of the app's single WebView.
pub const MAIN_WINDOW: &str = "main";

/// The icons the app's bundles use. `tauri icon`, which `lairport dev` and `build` run,
/// writes every one but the first from it. The first PNG is also the window icon on Linux. Linux
/// packages file each PNG under its size, so these are plain sizes up to the 512 px that menus and
/// launchers use: Tauri would file a `@2x` image under twice its size.
const DESKTOP_ICONS: [&str; 8] = [
    "icons/icon.png",
    "icons/32x32.png",
    "icons/64x64.png",
    "icons/128x128.png",
    "icons/256x256.png",
    "icons/512x512.png",
    "icons/icon.icns",
    "icons/icon.ico",
];

impl Config {
    /// Every file `lairport sync` writes into `apps/native`. `commands` are the app's own
    /// Tauri commands, from its `generate_handler!` calls. One that not every system has keeps its
    /// attribute, as in `#[cfg(desktop)] open_window`.
    pub fn generated_files(&self, commands: &[String]) -> Vec<GeneratedFile> {
        let mut files = vec![
            GeneratedFile { path: "tauri.conf.json".into(), contents: pretty(&self.tauri_config()) },
            GeneratedFile {
                path: "tauri.macos.conf.json".into(),
                contents: pretty(&self.desktop_tauri_config("macos")),
            },
            GeneratedFile {
                path: "tauri.windows.conf.json".into(),
                contents: pretty(&self.desktop_tauri_config("windows")),
            },
            GeneratedFile {
                path: "tauri.linux.conf.json".into(),
                contents: pretty(&self.desktop_tauri_config("linux")),
            },
            GeneratedFile { path: "tauri.ios.conf.json".into(), contents: pretty(&self.ios_tauri_config()) },
            GeneratedFile { path: "Info.ios.plist".into(), contents: self.info_plist() },
            GeneratedFile { path: "PrivacyInfo.xcprivacy".into(), contents: self.ios_privacy_manifest() },
            GeneratedFile { path: "Info.plist".into(), contents: self.macos_info_plist() },
            GeneratedFile { path: "Entitlements.plist".into(), contents: self.macos_entitlements() },
            GeneratedFile { path: "path-configuration.json".into(), contents: pretty(&self.path_configuration()) },
            GeneratedFile { path: "src/plugins.rs".into(), contents: self.plugins_rs_for(commands) },
            GeneratedFile { path: "lairport.schema.json".into(), contents: pretty(&crate::json_schema()) },
            GeneratedFile {
                path: APP_COMMANDS_PERMISSION_FILE.into(),
                contents: app_commands_permission(&self.open_commands(commands)),
            },
            GeneratedFile { path: "build.rs".into(), contents: BUILD_RS.to_owned() },
            GeneratedFile { path: IOS_PLUGIN_PATH.into(), contents: self.ios_plugin() },
            GeneratedFile { path: crate::screens::IOS_SCREENS_PATH.into(), contents: self.ios_screens() },
            GeneratedFile { path: OFFLINE_PAGE_PATH.into(), contents: self.offline_page() },
        ];
        files.extend(self.capability_files().into_iter().map(|(name, capability)| GeneratedFile {
            path: format!("capabilities/{name}.json"),
            contents: pretty(&capability),
        }));
        if let Some(page) = self.connect_page() {
            files.push(GeneratedFile { path: CONNECT_PAGE_PATH.into(), contents: page });
        }
        files
    }

    /// The app's own `commands` that pages may call: all but `server.blocked_commands`.
    fn open_commands<'a>(&self, commands: &'a [String]) -> Vec<&'a str> {
        let blocked = |command: &str| self.server.blocked_commands.iter().any(|name| name == command_name(command));
        commands.iter().map(String::as_str).filter(|command| !blocked(command)).collect()
    }

    /// Whether the app picks its server on the phone, as a `development` profile build and
    /// Lairport Preview do.
    pub fn picks_server(&self) -> bool {
        self.server.connect.is_some() || self.server.preview
    }

    /// The page a build that picks its server opens on, with the servers to offer first: a
    /// development build's, else the app's own server, as Lairport Preview offers its demo.
    pub fn connect_page(&self) -> Option<String> {
        if !self.picks_server() {
            return None;
        }
        let servers = self.server.connect.clone().unwrap_or_else(|| vec![self.server.url.clone()]);
        let settings =
            json!({ "servers": servers, "startPath": self.server.start_path, "preview": self.server.preview });
        // `</` can't end the script early inside a JSON string.
        let script =
            format!("<script>window.__LAIRPORT_CONNECT__ = {};</script>", settings.to_string().replace("</", "<\\/"));
        Some(CONNECT_PAGE.replace("<!-- LAIRPORT_CONNECT -->", &script))
    }

    /// The server's host, such as `acme.com`.
    pub fn server_host(&self) -> String {
        Url::parse(&self.server.url).ok().and_then(|url| url.host_str().map(str::to_owned)).unwrap_or_default()
    }

    /// The URL pattern that may call native code, such as `https://acme.com/*`.
    pub fn origin_pattern(&self) -> String {
        format!("{}/*", self.server.url.trim_end_matches('/'))
    }

    /// The URL patterns whose pages may call native code from the start: the server's own, and
    /// `server.next_url`'s while the site moves. An app that picks its server on the phone adds each
    /// one the user opens, with `open_server`.
    pub fn native_origins(&self) -> Vec<String> {
        let next = self.next_url().map(|url| format!("{}/*", url.origin().ascii_serialization()));
        std::iter::once(self.origin_pattern()).chain(next).collect()
    }

    fn next_url(&self) -> Option<Url> {
        Url::parse(self.server.next_url.as_ref()?).ok()
    }

    /// The addresses of [`Self::native_origins`] as quoted text, written as `location.origin` is.
    fn server_addresses(&self) -> String {
        let patterns = self.native_origins();
        let urls = patterns.iter().filter_map(|pattern| Url::parse(pattern).ok());
        urls.map(|url| format!("{:?}", url.origin().ascii_serialization())).collect::<Vec<_>>().join(", ")
    }

    /// The hosts whose pages open inside the app.
    fn hosts_in_app(&self) -> Vec<String> {
        let next = self.next_url().and_then(|url| url.host_str().map(str::to_owned));
        std::iter::once(self.server_host()).chain(next).chain(self.server.allowed_hosts.iter().cloned()).collect()
    }

    /// The app's one window. Phones ignore its size.
    pub fn main_window(&self) -> Value {
        json!({
            "label": MAIN_WINDOW,
            "title": self.app.name,
            "url": if self.picks_server() { "index.html" } else { self.server.start_path.as_str() },
            "width": self.desktop.width,
            "height": self.desktop.height,
            "minWidth": LOWEST_WINDOW_WIDTH,
            "minHeight": LOWEST_WINDOW_HEIGHT,
            "center": true,
            // Files dropped on the window reach the page, as in a browser, rather than Tauri.
            "dragDropEnabled": false,
        })
    }

    /// The desktop app's user agent on `os` (`macos`, `windows`, or `linux`), with its marker.
    /// Tauri can only replace a desktop webview's user agent, not add to it, so this starts with
    /// what that system's webview says without its version numbers, which never change on macOS
    /// and would go stale on Windows and Linux.
    pub fn desktop_user_agent(&self, os: &str) -> String {
        // WebView2 on Windows is Chromium, which says 537.36; WebKit on macOS and Linux says 605.1.15.
        let (system, engine) = match os {
            "macos" => ("Macintosh; Intel Mac OS X 10_15_7", "605.1.15"),
            "windows" => ("Windows NT 10.0; Win64; x64", "537.36"),
            _ => ("X11; Linux x86_64", "605.1.15"),
        };
        format!("Mozilla/5.0 ({system}) AppleWebKit/{engine} (KHTML, like Gecko) {}", self.user_agent_marker(os))
    }

    /// `tauri.<os>.conf.json`, which Tauri merges into `tauri.conf.json` on that system: the
    /// window with the desktop app's user agent, and the files the `updater` plugin needs.
    /// `src/plugins.rs` opens the window, because Tauri's own opening of it can't save downloads.
    ///
    /// Tauri merges `--config` after this file, and it replaces the whole list of windows. So a caller
    /// that passes its own window there must start from this one, which holds `create`,
    /// `zoomHotkeysEnabled`, and the user agent.
    pub fn desktop_tauri_config(&self, os: &str) -> Value {
        let mut window = self.main_window();
        window["userAgent"] = json!(self.desktop_user_agent(os));
        window["create"] = json!(false);
        window["zoomHotkeysEnabled"] = json!(true);
        let mut config = json!({ "app": { "windows": [window] } });
        if self.plugins.updater {
            // Only here: a phone build has no such files, and would ask for the key that signs them.
            config["bundle"] = json!({ "createUpdaterArtifacts": true });
        }
        config
    }

    /// The user agent of the iPhone app's first request, with its marker: what WebKit says on an
    /// iPhone, with one iOS version for every device. The app gives its own from then on, and on an
    /// iPad, WebKit's Macintosh form.
    pub fn ios_user_agent(&self) -> String {
        format!(
            "Mozilla/5.0 (iPhone; CPU iPhone OS 18_6 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Mobile/15E148 {}",
            self.user_agent_marker("ios")
        )
    }

    /// `tauri.ios.conf.json`, which Tauri merges into `tauri.conf.json` for an iOS build: the window
    /// with its user agent, which must be there before the first page loads.
    pub fn ios_tauri_config(&self) -> Value {
        let mut window = self.main_window();
        window["userAgent"] = json!(self.ios_user_agent());
        json!({ "app": { "windows": [window] } })
    }

    /// The address the desktop app asks for its newest version, with `{{target}}` and `{{arch}}` for
    /// the app to fill in: `updater.url`, or `/updates` on `server.url`.
    pub fn updater_url(&self) -> String {
        self.updater.url.clone().unwrap_or_else(|| {
            format!("{}/updates/{{{{target}}}}-{{{{arch}}}}.json", self.server.url.trim_end_matches('/'))
        })
    }

    /// The settings of the `cli` plugin, which stops the app at launch when it gets none.
    fn cli_settings(&self) -> Value {
        let mut args: Vec<Value> = self
            .cli
            .args
            .iter()
            .map(|arg| {
                let mut settings = json!({ "name": arg.name, "takesValue": arg.takes_value });
                if let Some(short) = &arg.short {
                    settings["short"] = json!(short);
                }
                if let Some(description) = &arg.description {
                    settings["description"] = json!(description);
                }
                settings
            })
            .collect();
        if !self.deep_links.schemes.is_empty() {
            // Windows and Linux open the app with the link as an argument, and the plugin refuses one
            // it doesn't know. It can't hide one from `--help` either, so this says what it is.
            args.push(json!({
                "name": DEEP_LINK_ARGUMENT,
                "index": 1,
                "takesValue": true,
                "description": "The link that opens the app.",
            }));
        }
        json!({ "args": args })
    }

    /// `tauri.conf.json`. The app loads the live server, so `frontendDist` is `server.url`;
    /// `lairport dev` points the window at this machine on the command line instead.
    /// Phones ignore the window's size, and the desktop app ignores the `iOS` and `android` tables.
    pub fn tauri_config(&self) -> Value {
        let capabilities: Vec<String> = self.capability_files().into_iter().map(|(name, _)| name).collect();
        let mut config = json!({
            "$schema": "https://schema.tauri.app/config/2",
            "productName": self.product_name(),
            "mainBinaryName": self.binary_name(),
            "version": self.app.version,
            "identifier": self.app.id,
            // A build that picks its server opens on the connect page bundled beside this file.
            "build": { "frontendDist": if self.picks_server() { "connect" } else { self.server.url.as_str() } },
            "app": {
                "windows": [self.main_window()],
                "security": { "capabilities": capabilities },
            },
            "bundle": {
                "active": true,
                "targets": "all",
                // `icons/icon.png` is the source; `lairport dev` and `build` generate the rest.
                "icon": DESKTOP_ICONS,
                "iOS": {
                    "minimumSystemVersion": self.ios.minimum_version,
                    "bundleVersion": self.app.build.to_string(),
                },
                "android": { "minSdkVersion": self.android.min_sdk, "versionCode": self.app.build },
                // An ad-hoc signature seals the bundle, so a downloaded app asks to be allowed in
                // Privacy & Security instead of showing as damaged. `APPLE_SIGNING_IDENTITY`
                // replaces it with a Developer ID.
                "macOS": {
                    "bundleVersion": self.app.build.to_string(),
                    "signingIdentity": "-",
                    "entitlements": "Entitlements.plist",
                },
            },
        });
        // Linux menus, package managers, and macOS's Finder show these.
        config["bundle"]["category"] = json!(self.app.category);
        if let Some(description) = &self.app.description {
            config["bundle"]["shortDescription"] = json!(description);
        }
        if let Some(license) = &self.app.license {
            config["bundle"]["license"] = json!(license);
        }
        if let Ok(url) = Url::parse(&self.server.url)
            && !crate::validate::is_local(&url)
        {
            config["bundle"]["homepage"] = json!(self.server.url);
        }
        // The signing method that Lairport Cloud passes with `--config` wins over these, because
        // Tauri merges it last, after `tauri.windows.conf.json` too.
        let signing = &self.desktop.windows;
        if let Some(thumbprint) = &signing.certificate_thumbprint {
            config["bundle"]["windows"]["certificateThumbprint"] = json!(thumbprint);
        }
        if let Some(url) = &signing.timestamp_url {
            config["bundle"]["windows"]["timestampUrl"] = json!(url);
        }
        if let Some([program, args @ ..]) = signing.sign_command.as_deref() {
            config["bundle"]["windows"]["signCommand"] = json!({ "cmd": program, "args": args });
        }
        if let Some(team_id) = &self.ios.team_id {
            config["bundle"]["iOS"]["developmentTeam"] = json!(team_id);
        }
        // Not an empty table: a plugin without settings refuses one, and the app stops at launch.
        for (name, plugin) in self.custom_plugins().filter(|(_, plugin)| !plugin.config.is_empty()) {
            config["plugins"][plugin.tauri_name(name)] = json!(plugin.config);
        }
        if self.plugins.cli {
            config["plugins"]["cli"] = self.cli_settings();
        }
        if self.plugins.http {
            // Without it, a server that pages may reach can send them on to one that they may not.
            config["plugins"]["http"] = json!({ "scopeRedirects": true });
        }
        if self.plugins.updater {
            config["plugins"]["updater"] = json!({
                "endpoints": [self.updater_url()],
                "pubkey": self.updater.public_key,
                // Without it, an old version signed with the same key passes for a new one.
                "requireSignedVersion": true,
            });
        }
        // Only here: the plugins look elsewhere for their data with it, so the users of an app with one
        // server would lose theirs.
        if self.picks_server() {
            let plugins = &self.plugins;
            for (on, name) in [
                (plugins.secure_storage, "lairport-secure-storage"),
                (plugins.sqlite, "lairport-sqlite"),
                (plugins.offline, "lairport-offline"),
            ] {
                if on {
                    config["plugins"][name] = json!({ "perServer": true });
                }
            }
        }
        if !self.deep_links.is_empty() {
            let schemes = (!self.deep_links.schemes.is_empty())
                .then(|| json!({ "scheme": self.deep_links.schemes, "appLink": false }));
            let hosts =
                self.deep_links.hosts.iter().map(|host| json!({ "scheme": ["https"], "host": host, "appLink": true }));
            let mobile: Vec<Value> = schemes.into_iter().chain(hosts).collect();
            config["plugins"]["deep-link"] = json!({ "mobile": mobile });
            // The desktop app opens custom schemes; `https` links open in the browser there.
            if !self.deep_links.schemes.is_empty() {
                config["plugins"]["deep-link"]["desktop"] = json!({ "schemes": self.deep_links.schemes });
            }
        }
        config
    }

    /// The Tauri capabilities that let `urls` call native code on `systems`. The first one, named
    /// `name`, has the few core commands pages need, the app's own commands, and the plugins that
    /// all of `systems` have. Each system with a plugin that another one lacks gets one more, such as
    /// `desktop-macos`, because Tauri refuses a permission of a plugin that isn't in the build.
    /// Other origins, including `server.allowed_hosts`, cannot call native code.
    pub fn capabilities(&self, name: &str, urls: &[String], systems: &[Os]) -> Vec<Value> {
        let custom = self.custom_plugins().map(|(_, plugin)| {
            let permissions = plugin.permissions.iter().map(|permission| json!(permission)).collect();
            (plugin.platforms.as_slice(), permissions)
        });
        let (shared, partial): (Vec<_>, Vec<_>) = self
            .enabled_plugins()
            .into_iter()
            .map(|plugin| (self.platforms_of(plugin), self.plugin_permissions(plugin, urls, systems)))
            .chain(custom)
            .partition(|(platforms, _)| systems.iter().all(|os| platforms.contains(os)));
        // No `"local": false`: Tauri counts the window's start URL, the server, as local on
        // every platform, so that would leave the app's own pages without native code.
        let capability = |identifier: &str, systems: &[Os], permissions: Vec<Value>| {
            json!({
                "identifier": identifier,
                "description": "Generated by lairport from lairport.toml. Do not edit.",
                "windows": [MAIN_WINDOW],
                "platforms": systems.iter().map(|os| os.tauri_name()).collect::<Vec<_>>(),
                "remote": { "urls": urls },
                "permissions": permissions,
            })
        };

        let desktop: &[&str] =
            if systems.iter().any(|os| DESKTOPS.contains(os)) { &DESKTOP_CORE_PERMISSIONS } else { &[] };
        let permissions = CORE_PERMISSIONS
            .iter()
            .chain(desktop)
            .map(|permission| json!(permission))
            .chain(shared.into_iter().flat_map(|(_, permissions)| permissions))
            .chain([LAIRPORT_PERMISSION, FILES_PERMISSION, APP_COMMANDS_PERMISSION].map(|permission| json!(permission)))
            .collect();
        let mut capabilities = vec![capability(name, systems, permissions)];
        for os in systems {
            let own: Vec<Value> = partial
                .iter()
                .filter(|(platforms, _)| platforms.contains(os))
                .flat_map(|(_, permissions)| permissions.clone())
                .collect();
            if !own.is_empty() {
                capabilities.push(capability(&format!("{name}-{}", os.name()), &[*os], own));
            }
        }
        capabilities
    }

    /// The permissions of `plugin` as a capability for `systems` lists them: a name, or a name with
    /// what it allows.
    fn plugin_permissions(&self, plugin: &Plugin, urls: &[String], systems: &[Os]) -> Vec<Value> {
        plugin
            .permissions
            .iter()
            .map(|permission| {
                let Some((_, scope)) = plugin.scopes.iter().find(|(name, _)| name == permission) else {
                    return json!(permission);
                };
                let allow = match scope {
                    Scope::Servers => self.reachable_servers(urls),
                    Scope::Files => {
                        let mut folders = vec![json!({ "path": "$APPDATA/lairport-files/**" })];
                        if systems.iter().all(|os| PHONES.contains(os)) {
                            folders.push(json!({ "path": "$DOCUMENT/**" }));
                        }
                        folders
                    }
                    Scope::Commands => self.shell_commands(),
                };
                json!({ "identifier": permission, "allow": allow })
            })
            .collect()
    }

    /// The servers a page may send requests to: its own, one of `urls`, on any port, and
    /// `network.hosts`. The guard also looks at which page asks.
    fn reachable_servers(&self, urls: &[String]) -> Vec<Value> {
        let own = urls.iter().filter_map(|pattern| Url::parse(pattern).ok()).flat_map(|url| {
            let schemes: &[&str] = if url.scheme() == "http" { &["http", "https"] } else { &["https"] };
            let host = url.host_str().unwrap_or_default().to_owned();
            schemes.iter().map(move |scheme| format!("{scheme}://{host}:*"))
        });
        let listed = self.network.hosts.iter().map(|host| format!("https://{}", host.to_ascii_lowercase()));
        own.chain(listed).map(|url| json!({ "url": url })).collect()
    }

    /// `[shell.commands]` as the `shell` plugin takes it.
    fn shell_commands(&self) -> Vec<Value> {
        let argument = |arg: &ShellArg| match arg {
            ShellArg::Fixed(text) => json!(text),
            ShellArg::Pattern { pattern } => json!({ "validator": whole_argument(pattern) }),
        };
        self.shell
            .commands
            .iter()
            .map(|(name, command)| {
                let args: Vec<Value> = command.args.iter().map(argument).collect();
                json!({ "name": name, "cmd": command.program, "args": args })
            })
            .collect()
    }

    /// The capabilities in `apps/native/capabilities`, each named as its file: [`Self::server_capabilities`]
    /// and, in an app that picks its server, `connect`. That one has no `remote`, so only the bundled
    /// connect page can open a server.
    fn capability_files(&self) -> Vec<(String, Value)> {
        let mut files = self.server_capabilities();
        if self.picks_server() {
            let connect = json!({
                "identifier": "connect",
                "description": "Generated by lairport from lairport.toml. Do not edit.",
                "windows": [MAIN_WINDOW],
                "permissions": ["lairport:allow-open-server", "lairport:allow-server-opened"],
            });
            files.push(("connect".to_owned(), connect));
        }
        files
    }

    /// What the server's pages may call: `mobile`, `desktop`, and one for each system with plugins of
    /// its own, such as `macos`.
    fn server_capabilities(&self) -> Vec<(String, Value)> {
        [("mobile", PHONES), ("desktop", DESKTOPS)]
            .into_iter()
            .flat_map(|(family, systems)| {
                self.capabilities(family, &self.native_origins(), systems).into_iter().map(move |mut capability| {
                    let identifier = capability["identifier"].as_str().unwrap_or(family);
                    let name = identifier.rsplit('-').next().unwrap_or(family).to_owned();
                    capability["identifier"] = json!(name);
                    (name, capability)
                })
            })
            .collect()
    }

    /// What the app adds to its user agent on `platform`, such as
    /// `Lairport/1.2.0 (android; header; tabs; actions; lairport/0.14.0)`, so the server can tell the
    /// app, its platform, its version, the chrome it draws natively, and the Lairport version that
    /// made it from a browser. `actions` says that the header draws a page's own buttons, and
    /// `preview` that the version is Lairport Preview's own and not the developer's. An app
    /// that draws neither a header nor tabs says `none`, as apps from before the chrome was reported
    /// say only their platform. The desktop app, on `macos`, `windows`, or `linux`, draws
    /// no header or tab bar.
    pub fn user_agent_marker(&self, platform: &str) -> String {
        let mut parts = vec![platform];
        let phone = matches!(platform, "ios" | "android");
        if phone && self.header.is_some() {
            parts.push("header");
        }
        if phone && !self.tabs.is_empty() {
            parts.push("tabs");
        }
        if phone && self.header.is_some() {
            parts.push("actions");
        }
        if parts.len() == 1 {
            parts.push("none");
        }
        if self.server.preview {
            parts.push("preview");
        }
        let made_by = format!("lairport/{}", self.made_by);
        parts.push(&made_by);
        format!("Lairport/{} ({})", self.app.version, parts.join("; "))
    }

    /// The desktop app's executable, such as `receipts` for `Receipts`: `app.name` in lowercase
    /// with dashes. Every app's Cargo package is `native` (`mobile` before 0.5), so without it two apps installed on one
    /// Linux machine would both be `/usr/bin/native`.
    pub fn binary_name(&self) -> String {
        let name: String = self
            .app
            .name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { ' ' })
            .collect();
        let name = name.split_whitespace().collect::<Vec<_>>().join("-");
        if name.is_empty() { self.app.id.rsplit('.').next().unwrap_or("app").to_lowercase() } else { name }
    }

    /// `app.name` without the characters Tauri refuses in `productName`, which also names files:
    /// `/ \ : * ? " < > |`. The home screen still shows the full name: Android's from
    /// `strings.xml` and iOS's from `CFBundleDisplayName` (catalog GEN-01).
    pub fn product_name(&self) -> String {
        let kept: String = self.app.name.chars().filter(|c| !r#"/\:*?"<>|"#.contains(*c)).collect();
        let name = kept.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() { self.app.id.rsplit('.').next().unwrap_or("app").to_owned() } else { name }
    }

    /// `Info.ios.plist`, which Tauri merges into the iOS app's `Info.plist`.
    pub fn info_plist(&self) -> String {
        plist_file("sync", &json!(self.info_plist_entries()))
    }

    /// The `Info.plist` keys and values that [`Self::info_plist`] prints.
    pub fn info_plist_entries(&self) -> BTreeMap<String, Value> {
        let p = &self.permissions;
        let reasons = [
            ("NSCameraUsageDescription", &p.camera),
            ("NSMicrophoneUsageDescription", &p.microphone),
            ("NSPhotoLibraryUsageDescription", &p.photos),
            ("NSPhotoLibraryAddUsageDescription", &p.save_photos),
            ("NSLocationWhenInUseUsageDescription", &p.location),
            ("NSContactsUsageDescription", &p.contacts),
            ("NSFaceIDUsageDescription", &p.biometrics),
            ("NFCReaderUsageDescription", &p.nfc),
        ];
        let mut entries = BTreeMap::from([("CFBundleDisplayName".to_owned(), json!(self.app.name))]);
        entries.extend(reasons.into_iter().filter_map(|(key, reason)| Some((key.to_owned(), json!(reason.as_ref()?)))));
        // The iPhone's ways; the iPad's own key keeps every way, as iPadOS expects. `any` lists
        // the three that Tauri's template does, because its merge would keep an earlier `portrait`.
        let orientations: &[&str] = match self.app.orientation {
            crate::Orientation::Portrait => &["UIInterfaceOrientationPortrait"],
            crate::Orientation::Landscape => {
                &["UIInterfaceOrientationLandscapeLeft", "UIInterfaceOrientationLandscapeRight"]
            }
            crate::Orientation::Any => &[
                "UIInterfaceOrientationPortrait",
                "UIInterfaceOrientationLandscapeLeft",
                "UIInterfaceOrientationLandscapeRight",
            ],
        };
        entries.insert("UISupportedInterfaceOrientations".into(), json!(orientations));
        if self.picks_server() {
            // The connect page takes an http address on any host, such as `lairport dev` on the
            // local network. Next to `NSAllowsLocalNetworking`, iOS would ignore this key.
            entries.insert("NSAppTransportSecurity".into(), json!({ "NSAllowsArbitraryLoads": true }));
            // iOS asks before the app first reaches this Wi-Fi, such as `lairport dev` on a
            // computer, and shows this reason.
            entries.insert(
                "NSLocalNetworkUsageDescription".into(),
                json!("Opens apps from servers on your Wi-Fi, such as lairport dev on your computer."),
            );
        }
        if !self.translations.is_empty() {
            // iOS mirrors the app, and lists its languages in Settings, only for these.
            let mut languages = self.languages();
            languages.insert("en".into(), "en".into());
            entries.insert("CFBundleLocalizations".into(), json!(languages.into_values().collect::<Vec<_>>()));
        }
        entries.extend(self.ios.info_plist.clone());
        // `media` plays on with the app in the background, which iOS allows only in the `audio`
        // mode. It joins any modes the app sets itself.
        if self.plugins.media
            && let Some(modes) = list_in(&mut entries, "UIBackgroundModes")
            && !modes.contains(&json!("audio"))
        {
            modes.push(json!("audio"));
        }
        // The same entry as the deep-link plugin's build script writes, so a build in which Cargo
        // skips that script still opens the links.
        if let Some(first) = self.deep_links.schemes.first()
            && let Some(types) = list_in(&mut entries, "CFBundleURLTypes")
        {
            let ours = json!({
                "CFBundleURLSchemes": self.deep_links.schemes,
                "CFBundleURLName": format!("$(PRODUCT_BUNDLE_IDENTIFIER).{first}"),
            });
            types.insert(0, ours);
        }
        entries
    }

    /// The `Info.plist` entries `lairport dev` adds when an iPhone loads the app from this
    /// computer over plain http: local network access, which iOS 17 and later refuse for an IP
    /// address by default, and the reason iOS shows. The app's own entries stay.
    pub fn dev_info_plist(&self) -> String {
        let mut entries = self.info_plist_entries();
        let mut security = match entries.remove("NSAppTransportSecurity") {
            Some(Value::Object(security)) => security,
            _ => Default::default(),
        };
        // iOS ignores `NSAllowsArbitraryLoads` next to any of the narrower keys. Alone, it already
        // allows this computer, and the app's other http addresses need it to keep working.
        let allows_all = security.get("NSAllowsArbitraryLoads") == Some(&json!(true))
            && !["NSAllowsArbitraryLoadsForMedia", "NSAllowsArbitraryLoadsInWebContent", "NSAllowsLocalNetworking"]
                .iter()
                .any(|key| security.contains_key(*key));
        if !allows_all {
            security.insert("NSAllowsLocalNetworking".into(), json!(true));
        }
        let reason = entries
            .remove("NSLocalNetworkUsageDescription")
            .unwrap_or_else(|| json!("Loads your app from lairport dev on your computer."));
        plist_file("dev", &json!({ "NSAppTransportSecurity": security, "NSLocalNetworkUsageDescription": reason }))
    }

    /// Every entitlement the iOS app needs: `[ios.entitlements]`, those of its plugins, push
    /// notifications, and the `deep_links.hosts` whose links open the app and, with `oauth`, end a
    /// sign-in over https.
    pub fn ios_entitlements(&self) -> BTreeMap<String, Value> {
        let mut entitlements = self.ios.entitlements.clone();
        for (key, values) in self.enabled_plugins().iter().flat_map(|plugin| plugin.entitlements) {
            if let Some(list) = list_in(&mut entitlements, key) {
                let missing: Vec<Value> =
                    values.iter().map(|value| json!(value)).filter(|value| !list.contains(value)).collect();
                list.extend(missing);
            }
        }
        if self.push_notifications() {
            // Xcode turns it into `production` when it signs a build for the App Store.
            entitlements.insert("aps-environment".into(), json!("development"));
        }
        if !self.deep_links.hosts.is_empty()
            && let Some(domains) = list_in(&mut entitlements, "com.apple.developer.associated-domains")
        {
            let hosts = &self.deep_links.hosts;
            if self.plugins.oauth {
                let sign_in: Vec<Value> = hosts.iter().map(|host| json!(format!("webcredentials:{host}"))).collect();
                domains.retain(|domain| !sign_in.contains(domain));
                domains.splice(0..0, sign_in);
            }
            domains.splice(0..0, hosts.iter().map(|host| json!(format!("applinks:{host}"))));
        }
        entitlements
    }

    /// `PrivacyInfo.xcprivacy`, the iOS app's privacy manifest: the reasons for the APIs Apple asks
    /// about, for the shell, the plugins, and the app itself, and what `[ios.privacy]` declares.
    pub fn ios_privacy_manifest(&self) -> String {
        let privacy = &self.ios.privacy;
        let plugins = self.enabled_plugins();
        let own = privacy
            .accessed_apis
            .iter()
            .flat_map(|(category, reasons)| reasons.iter().map(move |reason| (category.as_str(), reason.as_str())));
        let mut apis: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (category, reason) in BASE_REASONS
            .iter()
            .copied()
            .chain(plugins.iter().flat_map(|plugin| plugin.required_reasons.iter().copied()))
            .chain(own)
        {
            let reasons = apis.entry(category).or_default();
            if !reasons.contains(&reason) {
                reasons.push(reason);
            }
        }
        let apis: Vec<Value> = apis
            .into_iter()
            .map(|(category, reasons)| {
                json!({
                    "NSPrivacyAccessedAPIType": format!("{ACCESSED_API_PREFIX}{category}"),
                    "NSPrivacyAccessedAPITypeReasons": reasons,
                })
            })
            .collect();
        let collected: Vec<Value> = privacy
            .collected_data
            .iter()
            .map(|data| {
                let purposes: Vec<String> =
                    data.purposes.iter().map(|purpose| format!("{PURPOSE_PREFIX}{purpose}")).collect();
                json!({
                    "NSPrivacyCollectedDataType": format!("{DATA_TYPE_PREFIX}{}", data.kind),
                    "NSPrivacyCollectedDataTypeLinked": data.linked,
                    "NSPrivacyCollectedDataTypeTracking": data.tracking,
                    "NSPrivacyCollectedDataTypePurposes": purposes,
                })
            })
            .collect();
        let manifest = json!({
            "NSPrivacyTracking": privacy.tracking,
            "NSPrivacyTrackingDomains": privacy.tracking_domains,
            "NSPrivacyAccessedAPITypes": apis,
            "NSPrivacyCollectedDataTypes": collected,
        });
        plist_file("sync", &manifest)
    }

    /// `Info.plist`, which Tauri merges into the macOS app's: the reasons macOS shows when a
    /// page asks for the camera, microphone, location, or contacts.
    pub fn macos_info_plist(&self) -> String {
        let p = &self.permissions;
        let entries = [
            ("NSCameraUsageDescription", &p.camera),
            ("NSMicrophoneUsageDescription", &p.microphone),
            ("NSLocationUsageDescription", &p.location),
            ("NSLocationWhenInUseUsageDescription", &p.location),
            ("NSContactsUsageDescription", &p.contacts),
        ];
        let mut plist = String::from(concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<!-- Generated by `lairport sync` from lairport.toml for the macOS app. Do not edit. -->\n",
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

    /// `Entitlements.plist` for the signed macOS app. Its hardened runtime denies the camera,
    /// microphone, location, and contacts to an app without these, even after the user allows them.
    pub fn macos_entitlements(&self) -> String {
        let p = &self.permissions;
        let entries = [
            ("com.apple.security.device.camera", &p.camera),
            ("com.apple.security.device.audio-input", &p.microphone),
            ("com.apple.security.personal-information.location", &p.location),
            ("com.apple.security.personal-information.addressbook", &p.contacts),
        ];
        let mut plist = String::from(concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<!-- Generated by `lairport sync` from lairport.toml for the macOS app. Do not edit. -->\n",
            "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
            "<plist version=\"1.0\">\n<dict>\n",
        ));
        for (key, reason) in entries {
            if reason.is_some() {
                plist.push_str(&format!("    <key>{key}</key>\n    <true/>\n"));
            }
        }
        plist.push_str("</dict>\n</plist>\n");
        plist
    }

    /// `/.well-known/assetlinks.json`, which Android fetches from each `deep_links.hosts` domain
    /// before letting its links open the app, and before the app's WebView uses the site's passkeys
    /// and saved passwords, unless `deep_links.credentials` is off. `None` without hosts or signing
    /// key fingerprints.
    pub fn asset_links(&self) -> Option<Value> {
        let fingerprints = &self.deep_links.android_fingerprints;
        let mut relations = vec!["delegate_permission/common.handle_all_urls"];
        if self.deep_links.credentials {
            relations.push("delegate_permission/common.get_login_creds");
        }
        (!self.deep_links.hosts.is_empty() && !fingerprints.is_empty()).then(|| {
            json!([{
                "relation": relations,
                "target": {
                    "namespace": "android_app",
                    "package_name": self.app.id,
                    "sha256_cert_fingerprints": fingerprints,
                },
            }])
        })
    }

    /// `/.well-known/apple-app-site-association`, which iOS fetches from each `deep_links.hosts`
    /// domain before letting its links open the app and, with the `oauth` plugin, before handing it
    /// an https redirect. `None` without hosts or `ios.team_id`.
    pub fn apple_app_site_association(&self) -> Option<Value> {
        let team_id = self.ios.team_id.as_ref().filter(|_| !self.deep_links.hosts.is_empty())?;
        let app_id = format!("{team_id}.{}", self.app.id);
        let mut association = json!({
            "applinks": { "details": [{ "appIDs": [&app_id], "components": [{ "/": "/*" }] }] },
        });
        if self.plugins.oauth {
            association["webcredentials"] = json!({ "apps": [&app_id] });
        }
        Some(association)
    }

    /// `path-configuration.json`, which the native tab bar and the JS adapter read, with the rules
    /// for `app.version`.
    pub fn path_configuration(&self) -> Value {
        self.path_configuration_for(Some(&self.app.version))
    }

    /// The `path-configuration.json` for the app at `app_version`, which the server answers with. It
    /// leaves out each rule whose `minimum_version` is newer, and without a version, such as from
    /// an app that doesn't send its own, every rule that has the key.
    pub fn path_configuration_for(&self, app_version: Option<&str>) -> Value {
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
        let menu: Vec<Value> = self
            .menu
            .iter()
            .map(|link| {
                let (ios, android) = link.icon.platform_names();
                json!({ "title": link.title, "path": link.path, "icon": { "ios": ios, "android": android } })
            })
            .collect();
        let default_rule = json!({
            "patterns": [".*"],
            "properties": {
                "presentation": "push",
                "pull_to_refresh": true,
                "header": true,
                "large_title": false,
                "save_offline": false,
            },
        });
        // Only the keys a rule sets: a page merges the properties of every rule that matches it, in
        // order, so the ones left out come from the rules before.
        let rules = std::iter::once(default_rule).chain(self.rules_for(app_version).map(|rule| {
            let mut properties = serde_json::Map::new();
            for (key, value) in [
                ("presentation", rule.presentation.map(|presentation| json!(presentation))),
                ("pull_to_refresh", rule.pull_to_refresh.map(Value::from)),
                ("header", rule.header.map(Value::from)),
                ("large_title", rule.large_title.map(Value::from)),
                ("save_offline", rule.save_offline.map(Value::from)),
            ] {
                if let Some(value) = value {
                    properties.insert(key.into(), value);
                }
            }
            json!({ "patterns": rule.patterns, "properties": properties })
        }));
        json!({
            "version": 1,
            "settings": {
                "start_path": self.server.start_path,
                "allowed_hosts": self.hosts_in_app(),
                "tabs": tabs,
                "header": self.header.is_some(),
                "menu": menu,
            },
            "rules": rules.collect::<Vec<_>>(),
        })
    }

    /// The `<uses-permission>` and `<queries>` elements for `[permissions]`, in the order of that
    /// table, then the `<uses-feature>` elements of [`Self::android_features`].
    pub fn android_permissions(&self) -> Vec<String> {
        let p = &self.permissions;
        let mut permissions: Vec<String> = Vec::new();
        let mut add = |enabled: bool, elements: &[&'static str]| {
            if enabled {
                permissions.extend(elements.iter().map(|element| (*element).to_owned()));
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
            self.android.photo_library,
            &[
                r#"<uses-permission android:name="android.permission.READ_MEDIA_IMAGES" />"#,
                r#"<uses-permission android:name="android.permission.READ_EXTERNAL_STORAGE" android:maxSdkVersion="32" />"#,
            ],
        );
        // Android 10 and later add to the photo library without a permission.
        add(
            p.save_photos.is_some(),
            &[
                r#"<uses-permission android:name="android.permission.WRITE_EXTERNAL_STORAGE" android:maxSdkVersion="28" />"#,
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
        // An app that picks its server on the phone opens servers on the local network, which
        // Android 17 blocks until the user allows it.
        add(self.picks_server(), &[r#"<uses-permission android:name="android.permission.ACCESS_LOCAL_NETWORK" />"#]);
        permissions.extend(self.android_features());
        permissions
    }

    /// The hardware that Google Play thinks an app with these permissions can't do without, and
    /// `android.required_features`. Only those are required. `tools:replace` lets that win over a
    /// plugin's manifest: the barcode scanner's requires a camera. `tools:ignore_warning` keeps
    /// Gradle quiet when no plugin names the feature.
    fn android_features(&self) -> Vec<String> {
        let p = &self.permissions;
        let required: Vec<&str> = self.android.required_features.iter().map(String::as_str).collect();
        let mut features: Vec<&str> = Vec::new();
        for (enabled, names) in [
            (
                p.camera.is_some(),
                &["android.hardware.camera", "android.hardware.camera.autofocus", "android.hardware.camera.any"][..],
            ),
            (p.microphone.is_some(), &["android.hardware.microphone"]),
            (
                p.location.is_some(),
                &["android.hardware.location", "android.hardware.location.gps", "android.hardware.location.network"],
            ),
            (true, &required),
        ] {
            for name in names.iter().filter(|_| enabled) {
                if !features.contains(name) {
                    features.push(name);
                }
            }
        }
        features
            .into_iter()
            .map(|name| {
                format!(
                    r#"<uses-feature xmlns:tools="http://schemas.android.com/tools" android:name="{name}" android:required="{}" tools:replace="android:required" tools:ignore_warning="true" />"#,
                    required.contains(&name)
                )
            })
            .collect()
    }

    /// Fills in each `${NAME}` in `android.meta_data` with `env(NAME)`, and returns the names `env`
    /// doesn't have. The values only reach the Android project under `gen/`, which isn't committed.
    pub fn fill_env(&mut self, env: impl Fn(&str) -> Option<String>) -> Vec<String> {
        let mut missing = Vec::new();
        for value in self.android.meta_data.values_mut() {
            *value = crate::validate::ENV_VARIABLE
                .replace_all(value, |captures: &regex::Captures| {
                    env(&captures[1]).unwrap_or_else(|| {
                        if !missing.contains(&captures[1].to_owned()) {
                            missing.push(captures[1].to_owned());
                        }
                        String::new()
                    })
                })
                .into_owned();
        }
        missing
    }

    /// `manifest`, the `AndroidManifest.xml` that `cargo tauri android init` generated, with the
    /// permissions from `[permissions]` in a marked block before `<application`, and
    /// `android.meta_data` in one inside it. Each block ends with the app's own elements, from
    /// `android_overlay`. Replaces the blocks from an earlier sync, so running it again changes
    /// nothing.
    pub fn patch_android_manifest(&self, manifest: &str) -> String {
        let lines = outside_blocks(manifest);
        let outside = lines.join("\n");
        // Gradle refuses a manifest that names a feature twice, so an entry for TVs of the app's own
        // sets Tauri's instead of standing beside it.
        let (own_elements, own_tv) = match features_in(&outside).contains(&TV_FEATURE) {
            true => without_tv_feature(&self.android_overlay.manifest),
            false => (self.android_overlay.manifest.clone(), None),
        };
        let needs_tv =
            own_tv.unwrap_or_else(|| self.android.required_features.iter().any(|feature| feature == TV_FEATURE));

        // Changing the system font, bold text, or display size would otherwise recreate the
        // activity and lose the page, anything typed into it (catalog EDGE-06), and the header,
        // tabs, and native screen, which Tauri doesn't load again for a new activity.
        let mut handled: Vec<String> = lines
            .iter()
            .filter(|line| !APPLICATION_ATTRIBUTES.contains(&line.trim()))
            .map(|line| {
                let line = with_config_changes(line, &["fontScale", "density", "fontWeightAdjustment"]);
                with_tv_feature(&with_orientation(&line, self.app.orientation), needs_tv)
            })
            .collect();
        // Point the application at the backup rules from `android_backup_rules`, and mirror its
        // native views in right to left languages.
        if let Some(index) = handled.iter().position(|line| line.trim_start().starts_with(APPLICATION_TAG)) {
            let tag = handled[index].trim_end();
            if tag.ends_with('>') {
                // The whole tag on one line, such as `<application android:label="Acme">`: the
                // attributes go inside it, once, not on the lines after it.
                let close = if tag.ends_with("/>") { tag.len() - 2 } else { tag.len() - 1 };
                let missing: String = APPLICATION_ATTRIBUTES
                    .iter()
                    .filter(|attribute| !tag.contains(*attribute))
                    .map(|attribute| format!(" {attribute}"))
                    .collect();
                handled[index] = format!("{}{missing}{}", tag[..close].trim_end(), &tag[close..]);
            } else {
                let indent: String = handled
                    .get(index + 1)
                    .unwrap_or(&handled[index])
                    .chars()
                    .take_while(|c| c.is_whitespace())
                    .collect();
                handled.splice(
                    index + 1..index + 1,
                    APPLICATION_ATTRIBUTES.iter().map(|attribute| format!("{indent}{attribute}")),
                );
            }
        }

        // `android.meta_data` goes inside `<application>`, after its opening tag, in its own block.
        let meta_data = self.android_meta_data();
        let own = own_lines(&self.android_overlay.application);
        if !(meta_data.is_empty() && own.is_empty())
            && let Some(start) = handled.iter().position(|line| line.trim_start().starts_with(APPLICATION_TAG))
            && let Some(close) = (start..handled.len()).find(|&at| {
                let line = handled[at].trim_end();
                line.ends_with('>') && !line.ends_with("/>")
            })
        {
            let indent: String = handled[start].chars().take_while(|c| c.is_whitespace()).collect();
            let inner = format!("{indent}    ");
            let mut block = vec![format!("{inner}{ANDROID_BLOCK_START}")];
            block.extend(meta_data.iter().map(|(name, value)| {
                let attribute = if value.starts_with('@') { "resource" } else { "value" };
                format!(
                    "{inner}<meta-data android:name=\"{}\" android:{attribute}=\"{}\" />",
                    xml_escape(name),
                    xml_escape(value)
                )
            }));
            block.extend(own);
            block.push(format!("{inner}{ANDROID_BLOCK_END}"));
            handled.splice(close + 1..close + 1, block);
        }
        let lines: Vec<&str> = handled.iter().map(String::as_str).collect();

        // The app's own entry for a feature, or Tauri's for TVs, stands alone too.
        let own = own_lines(&own_elements);
        let taken = [features_in(&own_elements), features_in(&outside)].concat();
        let mut permissions = self.android_permissions();
        permissions.retain(|element| !features_in(element).iter().any(|feature| taken.contains(feature)));
        let application = lines.iter().position(|line| line.trim_start().starts_with(APPLICATION_TAG));
        if let (false, Some(index)) = (permissions.is_empty() && own.is_empty(), application) {
            let indent: String = lines[index].chars().take_while(|c| c.is_whitespace()).collect();
            let mut block = vec![format!("{indent}{ANDROID_BLOCK_START}")];
            block.extend(permissions.iter().map(|element| format!("{indent}{element}")));
            block.extend(own);
            block.push(format!("{indent}{ANDROID_BLOCK_END}"));
            let mut out: Vec<String> = lines[..index].iter().map(|line| (*line).to_owned()).collect();
            out.extend(block);
            out.extend(lines[index..].iter().map(|line| (*line).to_owned()));
            return out.join("\n") + "\n";
        }
        lines.join("\n") + "\n"
    }

    /// Where a patch adds to `file`, the path of an Android project file inside `apps/native`, but
    /// `contents` has no such place, because Tauri's template changed. The places for Firebase and
    /// Compose count only in an app that uses them.
    pub fn missing_anchors(&self, file: &str, contents: &str) -> Vec<&'static str> {
        let mut missing = Vec::new();
        let mut need = |anchor: &'static str, found: bool| {
            if !found {
                missing.push(anchor);
            }
        };
        match file {
            ANDROID_MANIFEST => {
                let lines = outside_blocks(contents);
                need(APPLICATION_TAG, lines.iter().any(|line| line.trim_start().starts_with(APPLICATION_TAG)));
                need(CONFIG_CHANGES, lines.iter().any(|line| line.contains(CONFIG_CHANGES)));
            }
            ANDROID_STRINGS => {
                for key in STRING_KEYS {
                    need(key, contents.contains(key));
                }
            }
            ANDROID_ROOT_GRADLE => {
                if self.push_notifications() {
                    let found = |line: &str| line.trim_start().starts_with(ANDROID_PLUGIN_CLASSPATH);
                    need(ANDROID_PLUGIN_CLASSPATH, contents.lines().any(found));
                }
                if self.native_screens.android {
                    need(KOTLIN_PLUGIN, Self::finds_kotlin_plugin(contents));
                }
            }
            _ if file == self.android_activity_path() => {
                need(ACTIVITY_ON_CREATE, contents.contains(ACTIVITY_ON_CREATE));
                need(ACTIVITY_CLASS, contents.lines().any(opens_activity));
            }
            _ => {}
        }
        missing
    }

    /// Backup rules that keep the WebView's cookies and storage, which hold the login session,
    /// out of Android's cloud backups and device transfers (catalog SEC-11): one file for Android
    /// 11 and older, one for 12 and newer. [`Self::patch_android_manifest`] points at both.
    pub fn android_backup_rules(&self) -> Vec<GeneratedFile> {
        // Plugins add files that only decrypt on this device, such as secure storage's.
        let entries: Vec<String> = std::iter::once("root:app_webview")
            .chain(self.enabled_plugins().iter().flat_map(|plugin| plugin.backup_excludes.iter().copied()))
            .filter_map(|entry| entry.split_once(':'))
            .map(|(domain, path)| format!(r#"<exclude domain="{domain}" path="{path}" />"#))
            .collect();
        let exclude = |indent: &str| entries.join(&format!("\n{indent}"));
        let (shallow, deep) = (exclude("    "), exclude("        "));
        vec![
            GeneratedFile {
                path: "gen/android/app/src/main/res/xml/lairport_backup_rules.xml".into(),
                contents: format!(
                    "{BACKUP_RULES_HEADER}<full-backup-content>\n    {shallow}\n</full-backup-content>\n"
                ),
            },
            GeneratedFile {
                path: "gen/android/app/src/main/res/xml/lairport_data_extraction_rules.xml".into(),
                contents: format!(
                    "{BACKUP_RULES_HEADER}<data-extraction-rules>\n    <cloud-backup>\n        {deep}\n    </cloud-backup>\n    <device-transfer>\n        {deep}\n    </device-transfer>\n</data-extraction-rules>\n"
                ),
            },
        ]
    }

    /// The debug build's own manifest, which Gradle merges into debug builds only. `lairport dev
    /// android` loads this machine's address on the Wi-Fi, which Android 17 blocks until the user
    /// allows the local network, and store builds shouldn't ask for it.
    pub fn android_debug_manifest(&self) -> GeneratedFile {
        GeneratedFile {
            path: "gen/android/app/src/debug/AndroidManifest.xml".into(),
            contents: concat!(
                "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n",
                "<!-- Generated by `lairport sync` from lairport.toml. Do not edit. -->\n",
                "<manifest xmlns:android=\"http://schemas.android.com/apk/res/android\">\n",
                "    <uses-permission android:name=\"android.permission.ACCESS_LOCAL_NETWORK\" />\n",
                "</manifest>\n",
            )
            .to_owned(),
        }
    }

    /// The R8 rules that release builds add to Tauri's own, through [`Self::patch_android_gradle`].
    /// The barcode scanner's ML Kit finds its parts by reflection, and without these rules R8
    /// strips them, so a release build crashes on the scanner's first frame.
    pub fn android_proguard_rules(&self) -> GeneratedFile {
        // Upstream: https://github.com/tauri-apps/plugins-workspace/issues/3842. Remove when the
        // barcode scanner's own rules keep ML Kit, as plugins-workspace pull request 3851 does.
        GeneratedFile {
            path: format!("gen/android/app/{ANDROID_PROGUARD_RULES}"),
            contents: concat!(
                "# Generated by `lairport sync` from lairport.toml. Do not edit.\n",
                "\n",
                "# ML Kit, for the barcode scanner.\n",
                "-keep class com.google.mlkit.** { *; }\n",
                "-keep class com.google.android.gms.internal.mlkit_vision_** { *; }\n",
                "-keep class * implements com.google.firebase.components.ComponentRegistrar { *; }\n",
            )
            .to_owned(),
        }
    }

    /// `strings`, the `res/values/strings.xml` that `cargo tauri android init` wrote, with the
    /// launcher label and activity title set to `app.name`. Tauri writes them only once, so a
    /// renamed app would otherwise keep its old name under the icon (catalog GEN-01).
    pub fn patch_android_strings(&self, strings: &str) -> String {
        // Quoted, so apostrophes and leading `@` or `?` are literal; aapt still reads `\` and `"`.
        let name = format!("\"{}\"", xml_escape(&self.app.name.replace('\\', "\\\\")).replace("&quot;", "\\&quot;"));
        let lines: Vec<String> = strings
            .lines()
            .map(|line| {
                for open in STRING_KEYS {
                    if let Some(start) = line.find(open) {
                        return format!("{}{open}{name}</string>", &line[..start]);
                    }
                }
                line.to_owned()
            })
            .collect();
        lines.join("\n") + "\n"
    }

    /// Where the Android upload key's properties live, outside the repository, relative to the
    /// home directory: `storeFile`, `storePassword`, `keyAlias`, and `keyPassword`.
    pub fn android_key_file(&self) -> String {
        format!(".lairport/keystores/{}.properties", self.app.id)
    }

    /// `gradle`, the `app/build.gradle.kts` that `cargo tauri android init` generated, with a
    /// marked block at the end that signs release builds with the upload key from the
    /// environment or [`Self::android_key_file`]. The native project is regenerated (D3), so
    /// signing lives here rather than in a hand edit. The block ends with the app's own
    /// `android_overlay`. Patching again changes nothing.
    pub fn patch_android_gradle(&self, gradle: &str) -> String {
        let kept = outside_blocks(gradle).join("\n");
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
val lairportSigning = Properties().apply {{
    val keyFile = File(System.getProperty("user.home"), "{key_file}")
    if (keyFile.exists()) keyFile.inputStream().use {{ load(it) }}
{overrides}}}
if (lairportSigning.getProperty("storeFile") != null) {{
    {ANDROID_EXTENSION} {{
        signingConfigs {{
            create("release") {{
                storeFile = file(lairportSigning.getProperty("storeFile"))
                storePassword = lairportSigning.getProperty("storePassword")
                keyAlias = lairportSigning.getProperty("keyAlias")
                keyPassword = lairportSigning.getProperty("keyPassword") ?: storePassword
            }}
        }}
        buildTypes {{
            getByName("release") {{ signingConfig = signingConfigs.getByName("release") }}
        }}
    }}
}}
{sdk}{push}{cleartext}{screens}// Release builds keep what the native plugins find by reflection, and carry the native
// libraries' symbol tables in the AAB, so Google Play can read crash reports and doesn't warn.
{ANDROID_EXTENSION} {{
    buildTypes {{
        getByName("release") {{
            proguardFiles("{ANDROID_PROGUARD_RULES}")
            ndk {{ debugSymbolLevel = "SYMBOL_TABLE" }}
        }}
    }}
}}
// Pull to refresh and WebView WebAuthn (passkeys), from lairport.toml.
dependencies {{
    implementation("androidx.swiperefreshlayout:swiperefreshlayout:1.1.0")
    implementation("androidx.webkit:webkit:1.14.0")
}}
{own}{GRADLE_BLOCK_END}
"#,
            kept = kept.trim_end_matches('\n'),
            key_file = self.android_key_file(),
            sdk = self.android_sdk_levels(),
            own = own_lines(&self.android_overlay.gradle).iter().map(|line| format!("{line}\n")).collect::<String>(),
            screens = self.android_screens_gradle(),
            cleartext = if self.picks_server() {
                format!(
                    "// A development build reaches `lairport dev` over plain http on the local network.\n\
                     {ANDROID_EXTENSION} {{\n    buildTypes {{\n        getByName(\"release\") {{ manifestPlaceholders[\"usesCleartextTraffic\"] = \"true\" }}\n    }}\n}}\n"
                )
            } else {
                String::new()
            },
            push = if self.push_notifications() {
                "// Firebase, for push notifications, once resources/native/google-services.json exists.\n\
                 if (file(\"google-services.json\").exists()) apply(plugin = \"com.google.gms.google-services\")\n"
            } else {
                ""
            },
        )
    }

    /// Whether `[plugins] push-notifications` is on.
    pub fn push_notifications(&self) -> bool {
        self.plugins.push_notifications
    }

    /// The plugin that shows notifications on Android: the push plugin when push is on, which
    /// replaces `notification` on phones. Neither takes settings in `tauri.conf.json`, so pages
    /// name the small icon with each notification instead.
    pub fn android_notification_plugin(&self) -> Option<&'static str> {
        if self.push_notifications() {
            Some("notifications")
        } else if self.plugins.notification {
            Some("notification")
        } else {
            None
        }
    }

    /// `android.meta_data`, plus the icon and channel Firebase shows a push with while the app is
    /// in the background, unless the app sets them itself.
    fn android_meta_data(&self) -> std::collections::BTreeMap<String, String> {
        let mut meta_data = self.android.meta_data.clone();
        if self.push_notifications() {
            meta_data
                .entry("com.google.firebase.messaging.default_notification_icon".into())
                .or_insert(format!("@drawable/{ANDROID_NOTIFICATION_ICON}"));
            // The push plugin creates this channel when the app starts.
            meta_data
                .entry("com.google.firebase.messaging.default_notification_channel_id".into())
                .or_insert("default".into());
        }
        meta_data
    }

    /// `gen/android/gradle.properties`, with the settings that quiet Gradle's warnings about
    /// Tauri's template. Other settings stay as they are.
    pub fn patch_gradle_properties(&self, properties: &str) -> String {
        let ours =
            |line: &str| GRADLE_PROPERTIES.iter().any(|(key, _)| line.split('=').next().map(str::trim) == Some(*key));
        let mut lines: Vec<String> = properties.lines().filter(|line| !ours(line)).map(str::to_owned).collect();
        while lines.last().is_some_and(|line| line.trim().is_empty()) {
            lines.pop();
        }
        lines.extend(GRADLE_PROPERTIES.iter().map(|(key, value)| format!("{key}={value}")));
        lines.join("\n") + "\n"
    }

    /// `gradle`, the Android project's top-level `build.gradle.kts`, with the Google Services
    /// classpath when push notifications are on, and without it when they are off.
    pub fn patch_android_root_gradle(&self, gradle: &str) -> String {
        let mut lines: Vec<String> =
            gradle.lines().filter(|line| *line != GOOGLE_SERVICES_CLASSPATH).map(str::to_owned).collect();
        if self.push_notifications()
            && let Some(at) = lines.iter().position(|line| line.trim_start().starts_with(ANDROID_PLUGIN_CLASSPATH))
        {
            lines.insert(at + 1, GOOGLE_SERVICES_CLASSPATH.to_owned());
        }
        self.patch_compose_classpath(&mut lines);
        let mut patched = lines.join("\n");
        if gradle.ends_with('\n') {
            patched.push('\n');
        }
        patched
    }

    /// `project_yml`, the `gen/apple/project.yml` that `cargo tauri ios init` generated, with the
    /// devices the app's target builds for, from `ios.ipad`. Patching again changes nothing.
    pub fn patch_ios_project(&self, project_yml: &str) -> String {
        const KEY: &str = "TARGETED_DEVICE_FAMILY:";
        let mut lines: Vec<String> = project_yml.lines().map(str::to_owned).collect();
        let after = |from: usize, wanted: &str| {
            lines[from..].iter().position(|line| line.trim_end() == wanted).map(|at| from + at + 1)
        };
        let Some(start) =
            after(0, "targets:").and_then(|at| after(at, "    settings:")).and_then(|at| after(at, "      base:"))
        else {
            return project_yml.to_owned();
        };
        // Quoted, because YAML reads a bare `1,2` as the number 12.
        let family = format!("        {KEY} \"{}\"", if self.ios.ipad { "1,2" } else { "1" });
        let own = lines[start..]
            .iter()
            .take_while(|line| line.starts_with("        "))
            .position(|line| line.trim_start().starts_with(KEY));
        match own {
            Some(at) => lines[start + at] = family,
            None => lines.insert(start, family),
        }
        lines.join("\n") + "\n"
    }

    /// The levels in `[android]` for the Gradle block, which override the values in Tauri's
    /// template because they come after them. Tauri writes `min_sdk` only when it makes the project.
    fn android_sdk_levels(&self) -> String {
        let android = &self.android;
        let compile = android.compile_sdk.map(|sdk| format!("    compileSdk = {sdk}\n")).unwrap_or_default();
        let target =
            android.target_sdk.map(|sdk| format!("    defaultConfig {{ targetSdk = {sdk} }}\n")).unwrap_or_default();
        format!(
            "// SDK levels, from [android] in lairport.toml.\n{ANDROID_EXTENSION} {{\n{compile}    defaultConfig {{ minSdk = {} }}\n{target}}}\n",
            android.min_sdk
        )
    }

    /// The `MainActivity.kt` that `cargo tauri android init` generated, inside `apps/native`.
    pub fn android_activity_path(&self) -> String {
        format!("gen/android/app/src/main/java/{}/MainActivity.kt", self.app.id.replace('.', "/"))
    }

    /// `app.id` as Kotlin's `package` and `import` lines write it, with backticks around Kotlin's
    /// own keywords: `` `in`.acme.app ``. File paths and Java class names keep the plain ID.
    pub fn kotlin_package(&self) -> String {
        const KEYWORDS: [&str; 10] = ["as", "fun", "in", "is", "object", "typealias", "typeof", "val", "var", "when"];
        let escaped = |segment: &str| match KEYWORDS.contains(&segment) {
            true => format!("`{segment}`"),
            false => segment.to_owned(),
        };
        self.app.id.split('.').map(escaped).collect::<Vec<_>>().join(".")
    }

    /// The path of the app's native Android plugin, next to `MainActivity.kt`.
    pub fn android_plugin_path(&self) -> String {
        format!("gen/android/app/src/main/java/{}/LairportPlugin.kt", self.app.id.replace('.', "/"))
    }

    /// The native Android side of the app: the tab bar and pull to refresh from `[[tabs]]` and
    /// `[[rules]]`, and for `@lairport/core` the system share sheet and whether the
    /// phone has a PIN, pattern, or password, which Android's WebView cannot tell a page.
    pub fn android_plugin(&self) -> String {
        let quote = |text: &str| serde_json::Value::from(text).to_string().replace('$', "\\$");
        let tabs: Vec<String> = self
            .tabs
            .iter()
            .map(|tab| {
                format!(
                    "        Tab({}, {}, R.drawable.{}),",
                    quote(&tab.title),
                    quote(&tab.path),
                    android_tab_drawable(self.android_icon(tab))
                )
            })
            .collect();
        let rules: Vec<String> = self
            .rules_for(Some(&self.app.version))
            .map(|rule| {
                let patterns: Vec<String> =
                    rule.patterns.iter().map(|pattern| format!("pattern({})", quote(pattern))).collect();
                format!(
                    "        Rule(listOfNotNull<Regex>({}), {}, {}, {}, {}),",
                    patterns.join(", "),
                    optional(rule.pull_to_refresh, "null"),
                    optional(rule.header, "null"),
                    rule.presentation.map_or_else(|| "null".to_owned(), |presentation| quote(presentation.as_str())),
                    optional(rule.save_offline, "null")
                )
            })
            .collect();
        let links: Vec<String> = self
            .menu
            .iter()
            .map(|link| {
                format!(
                    "        Tab({}, {}, R.drawable.{}),",
                    quote(&link.title),
                    quote(&link.path),
                    android_tab_drawable(link.icon.platform_names().1)
                )
            })
            .collect();
        // Only the header draws a page's buttons, so an app without one ships no icons for them.
        let icons: String = crate::TabIcon::ALL
            .iter()
            .filter(|_| self.header.is_some())
            .map(|icon| {
                let drawable = android_tab_drawable(icon.platform_names().1);
                format!("        {} to R.drawable.{drawable},\n", quote(&icon.name()))
            })
            .collect();
        let failures: String = VISIT_FAILURES
            .iter()
            .map(|(status, text)| {
                let status = status.map_or_else(|| "else".to_owned(), |status| status.to_string());
                format!("        {status} -> lairportText({})\n", quote(text))
            })
            .collect();
        ANDROID_PLUGIN
            .replace("        ICONS\n", &icons)
            .replace("        FAILURES\n", &failures)
            .replace("SCREENS", if self.native_screens.android { "LairportScreens(activity)" } else { "null" })
            .replace("PACKAGE", &self.kotlin_package())
            .replace("HAS_HEADER", if self.header.is_some() { "true" } else { "false" })
            .replace("PICKS_SERVER", if self.picks_server() { "true" } else { "false" })
            .replace("SERVER_ADDRESSES", &self.server_addresses())
            .replace("        TABS\n", &tabs.iter().map(|line| format!("{line}\n")).collect::<String>())
            .replace("        MENU\n", &links.iter().map(|line| format!("{line}\n")).collect::<String>())
            .replace("        RULES\n", &rules.iter().map(|line| format!("{line}\n")).collect::<String>())
            // Without `dark_background`, the bars take Material's dark surface, as iOS takes the system's.
            .replace("DARK_BACKGROUND", self.splash.dark_background.as_deref().unwrap_or("#121212"))
            .replace("BACKGROUND", &self.splash.background)
            // Last, so no other word is looked for in a translation.
            .replacen("TRANSLATIONS", &self.translations_literal(quote, " to ", ["mapOf(", "mapOf()", ")"]), 1)
    }

    /// The native iOS side of the app: the tab bar and pull to refresh from `[[tabs]]` and
    /// `[[rules]]`, and the user agent of every request after the first.
    pub fn ios_plugin(&self) -> String {
        let quote = |text: &str| serde_json::Value::from(text).to_string();
        let tabs: Vec<String> = self
            .tabs
            .iter()
            .map(|tab| {
                let symbol = tab.sf_symbol.as_deref().unwrap_or(tab.icon.platform_names().0);
                format!(
                    "        LairportTab(title: {}, path: {}, symbol: {}),",
                    quote(&tab.title),
                    quote(&tab.path),
                    quote(symbol)
                )
            })
            .collect();
        let rules: Vec<String> = self
            .rules_for(Some(&self.app.version))
            .map(|rule| {
                let patterns: Vec<String> = rule.patterns.iter().map(|pattern| quote(pattern)).collect();
                format!(
                    "        LairportRule(patterns: lairportPatterns([{}]), pullToRefresh: {}, header: {}, largeTitle: {}, presentation: {}, saveOffline: {}),",
                    patterns.join(", "),
                    optional(rule.pull_to_refresh, "nil"),
                    optional(rule.header, "nil"),
                    optional(rule.large_title, "nil"),
                    rule.presentation.map_or_else(|| "nil".to_owned(), |presentation| quote(presentation.as_str())),
                    optional(rule.save_offline, "nil")
                )
            })
            .collect();
        let links: Vec<String> = self
            .menu
            .iter()
            .map(|link| {
                format!(
                    "        LairportTab(title: {}, path: {}, symbol: {}),",
                    quote(&link.title),
                    quote(&link.path),
                    quote(link.icon.platform_names().0)
                )
            })
            .collect();
        let light = &self.splash.background;
        // Without `dark_background`, the header takes the system's dark colors, because iOS keeps the
        // status bar's text light in dark mode, which a light header would hide.
        let (dark_background, dark_text) = match &self.splash.dark_background {
            Some(dark) => (format!("lairportColor(\"{dark}\")"), format!("lairportColor(\"{}\")", text_on(dark))),
            None => ("UIColor.systemBackground".to_owned(), "UIColor.label".to_owned()),
        };
        let icons: String = crate::TabIcon::ALL
            .iter()
            .map(|icon| format!("        {}: {},\n", quote(&icon.name()), quote(icon.platform_names().0)))
            .collect();
        let failures: String = VISIT_FAILURES
            .iter()
            .map(|(status, text)| {
                let case = status.map_or_else(|| "default".to_owned(), |status| format!("case {status}"));
                format!("        {case}: return lairportText({})\n", quote(text))
            })
            .collect();
        // Tauri keeps the app's data in a folder named after `app.id`.
        let backup_excludes: Vec<String> = self
            .enabled_plugins()
            .iter()
            .flat_map(|plugin| plugin.ios_backup_excludes)
            .map(|folder| quote(&format!("{}/{folder}", self.app.id)))
            .collect();
        IOS_PLUGIN
            .replace("BACKUP_EXCLUDES", &backup_excludes.join(", "))
            .replace("        ICONS\n", &icons)
            .replace("        FAILURES\n", &failures)
            .replace("SCREENS", if self.native_screens.ios { "LairportScreens()" } else { "nil" })
            .replace("HAS_HEADER", if self.header.is_some() { "true" } else { "false" })
            .replace("PICKS_SERVER", if self.picks_server() { "true" } else { "false" })
            .replace("SERVER_ADDRESSES", &self.server_addresses())
            .replace(
                "HAS_HAPTICS",
                if self.enabled_plugins().iter().any(|plugin| plugin.key == "haptics") { "true" } else { "false" },
            )
            .replace("LIGHT_BG", light)
            .replace("DARK_BG", &dark_background)
            .replace("LIGHT_FG", text_on(light))
            .replace("DARK_FG", &dark_text)
            .replace("        MENU\n", &links.iter().map(|line| format!("{line}\n")).collect::<String>())
            .replace("        TABS\n", &tabs.iter().map(|line| format!("{line}\n")).collect::<String>())
            .replace("        RULES\n", &rules.iter().map(|line| format!("{line}\n")).collect::<String>())
            .replace("MARKER", &self.user_agent_marker("ios"))
            // Last, so no other word is looked for in a translation.
            .replacen("TRANSLATIONS", &self.translations_literal(quote, ": ", ["[", "[:]", "]"]), 1)
    }

    /// `offline.html`, the page the app shows when it can't reach the server, in the splash
    /// screen's colors, with text that stays readable on them.
    pub fn offline_page(&self) -> String {
        let light = &self.splash.background;
        let dark = self.splash.dark_background.as_ref().unwrap_or(light);
        let texts = self.offline_strings(|strings| pretty(strings).trim_end().to_owned());
        OFFLINE_HTML
            .replace("LIGHT_BACKGROUND", light)
            .replace("LIGHT_TEXT", text_on(light))
            .replace("DARK_BACKGROUND", dark)
            .replace("DARK_TEXT", text_on(dark))
            .replace("APP_NAME", &xml_escape(&self.app.name))
            .replace("OFFLINE_STRINGS", &texts.replace('\n', "\n    "))
            .replace("</body>", &format!("{}</body>", self.queue_script()))
    }

    /// What the offline page needs to keep a saved native screen's form, with the `offline` plugin.
    fn queue_script(&self) -> String {
        if !self.plugins.offline {
            return String::new();
        }
        format!("<script id=\"lairport-queue\">\n{}</script>\n", include_str!("queue.js"))
    }

    /// Your own `offline.html`, with the `[splash]` colors as CSS variables at the start of its
    /// `<head>`, so it sets its colors once in lairport.toml: `--lairport-background`,
    /// `--lairport-text`, `--lairport-dark-background`, and `--lairport-dark-text`. The generated
    /// page's texts come with them, as `window.lairportStrings`, and with the `offline` plugin the
    /// script that keeps a saved native screen's form. Your page's own styles and scripts come after,
    /// so they can still override them.
    pub fn own_offline_page(&self, page: &str) -> String {
        let light = &self.splash.background;
        let dark = self.splash.dark_background.as_ref().unwrap_or(light);
        let added = format!(
            "<style id=\"lairport-colors\">:root {{ --lairport-background: {light}; --lairport-text: {}; --lairport-dark-background: {dark}; --lairport-dark-text: {}; }}</style>\n\
             <script id=\"lairport-strings\">window.lairportStrings = {};</script>\n{}",
            text_on(light),
            text_on(dark),
            self.offline_strings(Value::to_string),
            self.queue_script()
        );
        let head = page
            .to_ascii_lowercase()
            .find("<head")
            .and_then(|start| page[start..].find('>').map(|end| start + end + 1));
        match head {
            Some(at) => format!("{}\n{added}{}", &page[..at], &page[at..]),
            None => format!("{added}\n{page}"),
        }
    }

    /// What `lairport verify browser` draws around a page as a stand-in for the Android header and
    /// tab bar: whether there is a header, the tabs with their icons' paths (in the `0 -960 960 960`
    /// view box), and the colors, light and dark, as the app draws them.
    pub fn chrome_preview(&self) -> Value {
        let light = &self.splash.background;
        // Without `dark_background`, the header and tab bar take the system's dark surface.
        let dark = self.splash.dark_background.as_deref().unwrap_or("#1C1B1F");
        let icon =
            |name: &str| crate::icons::MATERIAL_ICONS.iter().find(|(known, _)| *known == name).map(|(_, path)| *path);
        let tabs: Vec<Value> = self
            .tabs
            .iter()
            .map(|tab| json!({ "title": tab.title, "path": tab.path, "icon": icon(self.android_icon(tab)) }))
            .collect();
        json!({
            "header": self.header.is_some(),
            "menu": !self.menu.is_empty(),
            "tabs": tabs,
            "light": { "background": light, "text": text_on(light) },
            "dark": { "background": dark, "text": text_on(dark) },
        })
    }

    /// The Material Symbols name a tab shows on Android: its `material_icon` when we ship that
    /// icon, and otherwise its built-in `icon`'s.
    fn android_icon<'a>(&self, tab: &'a crate::Tab) -> &'a str {
        let builtin = tab.icon.platform_names().1;
        tab.material_icon
            .as_deref()
            .filter(|name| crate::icons::MATERIAL_ICONS.iter().any(|(known, _)| known == name))
            .unwrap_or(builtin)
    }

    /// The tab bar's icons, as vector drawables in the Android project. An app with a header has
    /// every built-in icon, because its pages can put any of them in the header.
    pub fn android_tab_icons(&self) -> Vec<GeneratedFile> {
        let mut names: Vec<&str> = self.tabs.iter().map(|tab| self.android_icon(tab)).collect();
        if self.header.is_some() {
            names.extend(crate::TabIcon::ALL.iter().map(|icon| icon.platform_names().1));
        }
        names.sort_unstable();
        names.dedup();
        names
            .into_iter()
            .filter_map(|name| crate::icons::MATERIAL_ICONS.iter().find(|(known, _)| *known == name))
            .map(|(name, path)| GeneratedFile {
                path: format!("{ANDROID_RES}/drawable/{}.xml", android_tab_drawable(name)),
                contents: format!(
                    "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
                     <!-- Generated by `lairport sync` from the Material Symbols icon `{name}`. -->\n\
                     <vector xmlns:android=\"http://schemas.android.com/apk/res/android\"\n\
                     \x20   android:width=\"24dp\" android:height=\"24dp\"\n\
                     \x20   android:viewportWidth=\"960\" android:viewportHeight=\"960\">\n\
                     \x20   <group android:translateY=\"960\">\n\
                     \x20       <path android:fillColor=\"@android:color/white\" android:pathData=\"{path}\" />\n\
                     \x20   </group>\n\
                     </vector>\n"
                ),
            })
            .collect()
    }

    /// A warning for each `material_icon` the Android tab bar has no icon for, which falls back to
    /// `icon`'s, naming the ones Lairport ships.
    pub fn material_icon_warnings(&self) -> Vec<String> {
        let shipped: Vec<&str> = crate::icons::MATERIAL_ICONS.iter().map(|(name, _)| *name).collect();
        self.tabs
            .iter()
            .filter_map(|tab| tab.material_icon.as_deref().map(|name| (tab, name)))
            .filter(|(_, name)| !shipped.contains(name))
            .map(|(tab, name)| {
                format!(
                    "The Android tab bar has no `{name}` icon, so the {} tab shows its `icon` instead. Use one Lairport ships: {}.",
                    tab.title,
                    shipped.join(", ")
                )
            })
            .collect()
    }

    /// `activity`, Tauri's `MainActivity.kt`, with a marked block after `super.onCreate` that
    /// pads the WebView by the status bar, display cutout, navigation bar, and keyboard. Tauri
    /// turns on edge-to-edge (Android 15 forces it), so without this the page draws under the
    /// clock and the keyboard covers inputs. iOS already keeps the WebView in the safe area.
    /// Patching again changes nothing; an unrecognized file is left as is.
    pub fn patch_android_activity(&self, activity: &str) -> String {
        let lines = outside_blocks(activity);
        let Some(index) = lines.iter().position(|line| line.contains(ACTIVITY_ON_CREATE)) else {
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
            "// The WebView reads the system font size only when it is created (catalog EDGE-06).",
            "registerComponentCallbacks(object : android.content.ComponentCallbacks {",
            "  override fun onConfigurationChanged(config: android.content.res.Configuration) {",
            "    fun zoom(view: android.view.View) {",
            "      if (view is android.webkit.WebView) view.settings.textZoom = (config.fontScale * 100).toInt()",
            "      else if (view is android.view.ViewGroup) for (i in 0 until view.childCount) zoom(view.getChildAt(i))",
            "    }",
            "    zoom(findViewById(android.R.id.content))",
            "  }",
            "  override fun onLowMemory() {}",
            "})",
            "// Android keeps the link or notification that first opened the app, and gives it again after it",
            "// closed the app for memory. Plugins read it as they load, so it goes, and a new one takes its place.",
            "val fromRecents = (intent.flags and android.content.Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0",
            "if (savedInstanceState != null || fromRecents) {",
            "  setIntent(android.content.Intent(android.content.Intent.ACTION_MAIN))",
            "}",
            "addOnNewIntentListener { setIntent(it) }",
            GRADLE_BLOCK_END,
        ];
        let mut out: Vec<String> = lines[..=index].iter().map(|line| (*line).to_owned()).collect();
        out.extend(block.iter().map(|line| format!("{indent}{line}")));
        out.extend(lines[index + 1..].iter().map(|line| (*line).to_owned()));

        // Every request from the app says so in its user agent, before the first page loads, so
        // the server can tell the app from a browser. The login cookie is saved on pause.
        if let Some(class) = out.iter().position(|line| opens_activity(line)) {
            let indent: String = match out.get(class + 1) {
                Some(next) => next.chars().take_while(|c| c.is_whitespace()).collect(),
                None => "    ".to_owned(),
            };
            let marker = [
                USER_AGENT_BLOCK_START.to_owned(),
                "override fun onWebViewCreate(webView: android.webkit.WebView) {".to_owned(),
                "  super.onWebViewCreate(webView)".to_owned(),
                "  // A recreated activity's WebView gets the header, tabs, and native screens again.".to_owned(),
                "  reattachLairport(this, webView)".to_owned(),
                format!("  webView.settings.userAgentString += \" {}\"", self.user_agent_marker("android")),
                "  if (androidx.webkit.WebViewFeature.isFeatureSupported(androidx.webkit.WebViewFeature.WEB_AUTHENTICATION)) {".to_owned(),
                "    androidx.webkit.WebSettingsCompat.setWebAuthenticationSupport(".to_owned(),
                "      webView.settings,".to_owned(),
                "      androidx.webkit.WebSettingsCompat.WEB_AUTHENTICATION_SUPPORT_FOR_APP,".to_owned(),
                "    )".to_owned(),
                "  }".to_owned(),
                "}".to_owned(),
                "// Chromium saves cookies to disk only every 30 seconds or so. Save them when the app leaves"
                    .to_owned(),
                "// the screen, so a login survives the app being swiped away or killed right after.".to_owned(),
                "override fun onPause() {".to_owned(),
                "  super.onPause()".to_owned(),
                "  android.webkit.CookieManager.getInstance().flush()".to_owned(),
                "}".to_owned(),
                GRADLE_BLOCK_END.to_owned(),
            ];
            out.splice(class + 1..class + 1, marker.iter().map(|line| format!("{indent}{line}")));
        }
        out.join("\n") + "\n"
    }

    /// `src/plugins.rs` for an app with no commands of its own.
    pub fn plugins_rs(&self) -> String {
        self.plugins_rs_for(&[])
    }

    /// `src/plugins.rs`, which registers every enabled plugin with the Tauri builder, and tells
    /// pages which plugins and which of the app's own `commands` they may call.
    pub fn plugins_rs_for(&self, commands: &[String]) -> String {
        let mut source = String::from(concat!(
            "// @generated by `lairport sync` from lairport.toml. Do not edit.\n",
            "// Enable plugins in the [plugins] table of lairport.toml, then run `lairport sync`.\n\n",
            "pub fn register<R: tauri::Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {\n",
        ));
        let renamed = self.renamed_plugins();
        if !renamed.is_empty() {
            source.push_str("    let builder = builder.append_invoke_initialization_script(OLD_NAMES);\n");
        }
        source.push_str(SINGLE_INSTANCE_RS);
        source.push_str(WINDOW_STATE_RS);
        let mut keys = String::new();
        for plugin in self.enabled_plugins() {
            // A plugin is left out of the app on the systems it doesn't run on.
            let only = cfg_attribute(self.platforms_of(plugin)).map(|cfg| format!("    {cfg}\n")).unwrap_or_default();
            source.push_str(&register_line(plugin, &only));
            let key = format!("{only}    {:?},\n", plugin.key);
            // Two crates can have one key.
            if !keys.ends_with(&key) {
                keys.push_str(&key);
            }
        }
        for (name, plugin) in self.custom_plugins() {
            let only = cfg_attribute(&plugin.platforms).map(|cfg| format!("    {cfg}\n")).unwrap_or_default();
            if let Some(init) = plugin.init_code(name) {
                // The developer's own code, so it may not be as rustfmt writes it.
                let line = format!("    #[rustfmt::skip]\n    let builder = builder.plugin({init});\n");
                source.push_str(&format!("{only}{line}"));
            }
            keys.push_str(&format!("{only}    {name:?},\n"));
        }
        let deep_links = self.enabled_plugins().iter().any(|plugin| plugin.key == "deep-link");
        source.push_str("    let builder = builder.plugin(lairport());\n");
        source.push_str("    let builder = builder.plugin(offline());\n");
        // Clippy refuses a last `let` that the function only returns.
        source.push_str(match deep_links {
            true => "    let builder = builder.plugin(files());\n    builder.plugin(deep_links())\n}\n",
            false => "    builder.plugin(files())\n}\n",
        });
        let guarded: Vec<(&str, &[Os])> = self
            .enabled_plugins()
            .iter()
            .filter_map(|plugin| Some((plugin.guard?, self.platforms_of(plugin))))
            .collect();
        source.push_str(&guards_rs(&guarded, &self.network.hosts));
        if source.contains(QUEUED_LINES) {
            source.push_str(QUEUED_RS);
        }
        let hosts: Vec<String> = self.hosts_in_app().iter().map(|host| format!("{host:?}")).collect();
        let commands: String = self
            .open_commands(commands)
            .iter()
            .map(|command| {
                let name = command_name(command);
                match command.trim().strip_suffix(name).map(str::trim) {
                    Some(attributes) if !attributes.is_empty() => format!("    {attributes}\n    {name:?},\n"),
                    _ => format!("    {name:?},\n"),
                }
            })
            .collect();
        source.push_str(
            &LINKS_RS
                .replace("ORIGINS_PLACEHOLDER", &self.server_addresses())
                .replace("VERSION_PLACEHOLDER", &format!("{:?}", self.app.version))
                .replace("MADE_BY_PLACEHOLDER", &format!("{:?}", self.made_by))
                .replace("    PLUGINS_PLACEHOLDER\n", &keys)
                .replace("    COMMANDS_PLACEHOLDER\n", &commands)
                .replace("HOSTS_PLACEHOLDER", &hosts.join(", "))
                .replace("    OPEN_SERVER\n", if self.picks_server() { REGISTER_OPEN_SERVER } else { "" })
                .replace("    IS_NATIVE\n", if self.picks_server() { IS_OPENED } else { IS_NATIVE })
                .replace("PREVIEW_PLACEHOLDER", if self.picks_server() { "true" } else { "false" })
                .replace("PACKAGE", &self.app.id)
                .replace("        FILES_FOLDER\n", if self.plugins.fs { FILES_FOLDER } else { "" })
                .replace(
                    "        VAULTS\n",
                    if self.plugins.stronghold { "        vaults::prepare(_app)?;\n" } else { "" },
                )
                .replace("    HEADER_TITLES\n", HEADER_TITLES),
        );
        if self.picks_server() {
            let files: String = self
                .server_capabilities()
                .iter()
                .map(|(name, _)| format!("        include_str!(\"../capabilities/{name}.json\"),\n"))
                .collect();
            let rules = SERVERS.split("\n#[cfg(test)]\n").next().unwrap_or(SERVERS);
            let rules = rules.split_once("use url::Url;\n").map_or(rules, |(_, rules)| rules);
            source.push_str(&OPEN_SERVER_RS.replacen("        CAPABILITY_FILES\n", &files, 1).replacen(
                "SERVER_RULES\n",
                &indented(rules),
                1,
            ));
        }
        if self.plugins.log {
            source.push_str(LOGGED_RS);
        }
        if self.plugins.stronghold {
            source.push_str(VAULTS_RS);
        }
        if !renamed.is_empty() {
            let script = include_str!("old_names.js").replacen("OLD_NAMES", &format!("{renamed:?}"), 1);
            source.push_str(&OLD_NAMES_RS.replacen("OLD_NAMES_JS", script.trim_end(), 1));
        }
        source.push_str(WINDOW_RS);
        source.push_str(&OFFLINE_RS.replace("OFFLINE_JS", include_str!("offline.js")).replacen(
            "TRANSLATIONS",
            &self.form_translations().replace('\n', "\n    "),
            1,
        ));
        source.push_str(&files_rs(&self.enabled_plugins()));
        if deep_links {
            let list = |items: &[String]| items.iter().map(|item| format!("{item:?}")).collect::<Vec<_>>().join(", ");
            let [server, no_server] = if self.picks_server() { PICKED_SERVER } else { OWN_SERVER };
            source.push_str(
                &DEEP_LINKS_RS
                    .replace("    PAGE_SERVER\n", server)
                    .replace("    NO_SERVER_YET\n", no_server)
                    .replace("        OAUTH_REDIRECT\n", if self.plugins.oauth { OAUTH_REDIRECT } else { "" })
                    .replace("SCHEMES_PLACEHOLDER", &list(&self.deep_links.schemes))
                    .replace("LINK_HOSTS_PLACEHOLDER", &list(&self.deep_links.hosts)),
            );
        } else {
            source.push_str(NO_DEEP_LINKS_RS);
        }
        source
    }
}

/// The script that answers to the plugin names from before 0.14, in `src/plugins.rs`.
const OLD_NAMES_RS: &str = r##"
/// Runs before Tauri's own script. A web app that is still on `@lairport/core` 0.13 keeps its plugins
/// in this app.
const OLD_NAMES: &str = r#"
OLD_NAMES_JS
"#;
"##;

/// The lines in `src/plugins.rs` that register `plugin`, behind its guard if it has one, each after
/// `only`. A guarded plugin takes two lines, because one can be too long for rustfmt.
fn register_line(plugin: &crate::Plugin, only: &str) -> String {
    let init = plugin.init;
    // No other plugin looks for a folder before its command runs.
    let on_android = only.is_empty() || only.contains("mobile") || only.contains("android");
    let queued = if plugin.key == "fs" && on_android { QUEUED_LINES } else { "" };
    match plugin.guard {
        Some(guard) => format!(
            "{only}    let plugin = {init};\n{queued}{only}    let builder = builder.plugin(guarded(plugin, {guard}));\n"
        ),
        None => format!("{only}    let builder = builder.plugin({init});\n"),
    }
}

/// Puts [`QUEUED_RS`] around a plugin on Android.
const QUEUED_LINES: &str = "    #[cfg(target_os = \"android\")]\n    let plugin = queued(plugin);\n";

/// The wrapper in `src/plugins.rs` for a plugin that needs the main thread before its command runs.
/// Tauri holds the lock of all plugins while a page's call starts, and the main thread takes it for
/// each page that finishes loading, so each could wait for the other and the app would freeze.
const QUEUED_RS: &str = r#"
#[cfg(target_os = "android")]
use queued::queued;

/// Answers a plugin's calls from pages on a thread of its own, one after the other. The first call
/// looks for the folders of the plugin's scope on the main thread, which a page that has just loaded
/// can keep waiting for the call to end.
#[cfg(target_os = "android")]
mod queued {
    use std::error::Error;
    use std::sync::mpsc::{self, Sender};
    use std::sync::{Arc, Mutex, PoisonError};

    use serde_json::Value;
    use tauri::ipc::Invoke;
    use tauri::plugin::Plugin;
    use tauri::{AppHandle, Runtime};

    /// The plugin's name, the plugin, and the way its calls go to its thread.
    pub struct Queued<P, R: Runtime>(&'static str, Arc<Mutex<P>>, Sender<Invoke<R>>);

    pub fn queued<P: Plugin<R> + 'static, R: Runtime>(plugin: P) -> Queued<P, R> {
        let name = plugin.name();
        let plugin = Arc::new(Mutex::new(plugin));
        let (calls, waiting) = mpsc::channel::<Invoke<R>>();
        let answers = plugin.clone();
        std::thread::spawn(move || {
            for invoke in waiting {
                let command = invoke.message.command().to_owned();
                let resolver = invoke.resolver.clone();
                let mut plugin = answers.lock().unwrap_or_else(PoisonError::into_inner);
                if !plugin.extend_api(invoke) {
                    resolver.reject(format!("Command {command} not found"));
                }
            }
        });
        Queued(name, plugin, calls)
    }

    /// The plugin does nothing else on Android, such as when a page loads.
    impl<P: Plugin<R>, R: Runtime> Plugin<R> for Queued<P, R> {
        fn name(&self) -> &'static str {
            self.0
        }

        fn initialize(&mut self, app: &AppHandle<R>, config: Value) -> Result<(), Box<dyn Error>> {
            let mut plugin = self.1.lock().unwrap_or_else(PoisonError::into_inner);
            plugin.initialize(app, config)
        }

        fn extend_api(&mut self, invoke: Invoke<R>) -> bool {
            if let Err(unsent) = self.2.send(invoke) {
                let stopped = format!("The {} plugin stopped.", self.0);
                unsent.0.resolver.reject(stopped);
            }
            true
        }
    }
}
"#;

/// The wrapper in `src/plugins.rs` around each plugin with a [`crate::Plugin::guard`].
/// It forwards every method of `tauri::plugin::Plugin` but the two for a script that runs in pages.
/// Of the guarded plugins only `shell` has one. It sends links that open a new window to `shell`'s own
/// `open`, which pages may not call, so they would do nothing. `opener`, in every app, opens them.
const GUARDED_RS: &str = r#"
use guarded::guarded;

mod guarded {
    use std::error::Error;

    use serde_json::Value;
    use tauri::http::HeaderMap;
    use tauri::ipc::{Invoke, InvokeBody};
    use tauri::plugin::Plugin;
    use tauri::webview::PageLoadPayload;
    use tauri::{AppHandle, RunEvent, Runtime, Url, Webview, Window};

    /// Looks at a page's call to a plugin: the page's WebView, the command, its arguments, and
    /// the request's headers. An error refuses the call, and is what the page gets back.
    pub type Check<R> = fn(&Webview<R>, &str, &InvokeBody, &HeaderMap) -> Result<(), String>;

    /// A plugin that pages can call only as its check allows. The app's own Rust isn't limited.
    pub struct Guarded<P, R: Runtime>(P, Check<R>);

    pub fn guarded<P: Plugin<R>, R: Runtime>(plugin: P, check: Check<R>) -> Guarded<P, R> {
        Guarded(plugin, check)
    }

    impl<P: Plugin<R>, R: Runtime> Plugin<R> for Guarded<P, R> {
        fn name(&self) -> &'static str {
            self.0.name()
        }

        fn initialize(&mut self, app: &AppHandle<R>, config: Value) -> Result<(), Box<dyn Error>> {
            self.0.initialize(app, config)
        }

        fn window_created(&mut self, window: Window<R>) {
            self.0.window_created(window);
        }

        fn webview_created(&mut self, webview: Webview<R>) {
            self.0.webview_created(webview);
        }

        fn on_navigation(&mut self, webview: &Webview<R>, url: &Url) -> bool {
            self.0.on_navigation(webview, url)
        }

        fn on_page_load(&mut self, webview: &Webview<R>, payload: &PageLoadPayload<'_>) {
            self.0.on_page_load(webview, payload);
        }

        fn on_event(&mut self, app: &AppHandle<R>, event: &RunEvent) {
            self.0.on_event(app, event);
        }

        fn extend_api(&mut self, invoke: Invoke<R>) -> bool {
            let call = &invoke.message;
            let webview = call.webview_ref();
            match (self.1)(webview, call.command(), call.payload(), call.headers()) {
                Ok(()) => self.0.extend_api(invoke),
                Err(reason) => {
                    invoke.resolver.reject(reason);
                    true
                }
            }
        }
    }
}
"#;

/// The first plugin `src/plugins.rs` registers: on the desktop, opening the app again, or a deep
/// link to it, shows the window that is already open instead of starting a second app.
const SINGLE_INSTANCE_RS: &str = r#"    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
        use tauri::Manager as _;
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    }));
"#;

/// The plugin that opens the desktop window where the user left it. It's registered before the window
/// opens, and doesn't keep whether the window was hidden, or a hidden one would never show again.
const WINDOW_STATE_RS: &str = r#"    #[cfg(desktop)]
    let builder = builder.plugin({
        use tauri_plugin_window_state::{Builder, StateFlags};
        let place = StateFlags::SIZE | StateFlags::POSITION;
        let kept = place | StateFlags::MAXIMIZED | StateFlags::FULLSCREEN;
        Builder::new().with_state_flags(kept).build()
    });
"#;

/// The desktop window and macOS's Go menu in `src/plugins.rs`.
const WINDOW_RS: &str = r#"
/// Opens the desktop window, which tauri.conf.json leaves to this file, because only a window made
/// in Rust can save downloads. It isn't there yet in your own `setup`, nor in `RunEvent::Ready`, so
/// use a plugin's `on_window_ready`.
#[cfg(desktop)]
fn open_window<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use tauri::webview::WebviewWindowBuilder;

    let app = app.clone();
    // Windows can't open a window from inside an event, so it opens from another thread.
    std::thread::spawn(move || {
        #[cfg(target_os = "macos")]
        if let Err(error) = go_menu(&app) {
            eprintln!("The Go menu can't be added: {error}");
        }
        let mut windows = app.config().app.windows.iter();
        let Some(config) = windows.find(|window| window.label == "main" && !window.create) else {
            return;
        };
        let window = WebviewWindowBuilder::from_config(&app, config)
            .and_then(|window| window.on_download(app_files::save_download).build());
        match window {
            Ok(window) => {
                // The page can start to load before Tauri knows the window, and then no plugin hears
                // of it. Nothing would check that first load.
                let missed = LOAD.load(Ordering::SeqCst) == 0;
                if let (true, Ok(url)) = (missed, window.url()) {
                    check_server(window.as_ref(), &url);
                }
            }
            Err(error) => {
                eprintln!("The app's window can't open: {error}");
                app.exit(1);
            }
        }
    });
}

/// Adds Back, Forward, and Reload to the menu bar, since the window has no buttons for them.
#[cfg(target_os = "macos")]
fn go_menu<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> tauri::Result<()> {
    use tauri::Manager as _;
    use tauri::menu::{MenuItem, Submenu};

    let Some(menu) = app.menu() else {
        return Ok(());
    };
    let back = MenuItem::with_id(app, "lairport-back", "Back", true, Some("Cmd+["))?;
    let forward = MenuItem::with_id(app, "lairport-forward", "Forward", true, Some("Cmd+]"))?;
    let reload = MenuItem::with_id(app, "lairport-reload", "Reload", true, Some("Cmd+R"))?;
    let go = Submenu::with_items(app, "Go", true, &[&back, &forward, &reload])?;
    menu.append(&go)?;
    app.on_menu_event(|app, event| {
        let Some(window) = app.get_webview_window("main") else {
            return;
        };
        let _ = match event.id().as_ref() {
            "lairport-back" => window.eval("history.back()"),
            "lairport-forward" => window.eval("history.forward()"),
            "lairport-reload" => window.reload(),
            _ => Ok(()),
        };
    });
    Ok(())
}
"#;

/// The stand-in for [`DEEP_LINKS_RS`] in an app without `[deep_links]`.
const NO_DEEP_LINKS_RS: &str = r#"
fn page_for(_config: &tauri::Config, _link: &tauri::Url) -> Option<tauri::Url> {
    None
}
"#;

/// The deep link routing in `src/plugins.rs`, when the `deep-link` plugin is installed.
const DEEP_LINKS_RS: &str = r#"
/// `deep_links.schemes` and `deep_links.hosts`: the only links that open a page of the app.
#[rustfmt::skip]
const SCHEMES: &[&str] = &[SCHEMES_PLACEHOLDER];
#[rustfmt::skip]
const LINK_HOSTS: &[&str] = &[LINK_HOSTS_PLACEHOLDER];

/// Opens deep links, such as `acme://receipts/42` or an app link to `https://acme.com/receipts/42`,
/// on that page of the app, so an OAuth provider that sends people back with one signs them in.
fn deep_links<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    use tauri::Manager as _;
    use tauri_plugin_deep_link::DeepLinkExt as _;

    // A link that launches the app arrives both as an event and through `get_current`, in either
    // order around the start page's first load. One state decides who opens it, so it opens once.
    #[derive(Default)]
    struct Launch {
        // The start page has loaded, so links open as they arrive.
        loaded: bool,
        // A link that arrived before then, which the first load opens.
        pending: Option<tauri::Url>,
        // The link the first load opened, and when, so its own event, arriving late, opens nothing.
        opened: Option<(tauri::Url, std::time::Instant)>,
    }
    let launch = std::sync::Arc::new(std::sync::Mutex::new(Launch::default()));
    let first_load = std::sync::atomic::AtomicBool::new(true);
    let on_load = launch.clone();
    tauri::plugin::Builder::new("lairport-deep-links")
        .setup(move |app, _api| {
            // Desktop installers register `deep_links.schemes` with the system, except an AppImage,
            // which is not installed. While you develop, the app registers them itself.
            #[cfg(any(target_os = "linux", windows))]
            if cfg!(debug_assertions) || std::env::var_os("APPIMAGE").is_some() {
                let _ = app.deep_link().register_all();
                #[cfg(target_os = "linux")]
                unquote_link_handler(app);
            }
            let handle = app.clone();
            app.deep_link().on_open_url(move |event| {
                let Some(link) = event.urls().first().cloned() else {
                    return;
                };
                {
                    let mut launch = launch.lock().unwrap_or_else(|error| error.into_inner());
                    if !launch.loaded {
                        launch.pending = Some(link);
                        return;
                    }
                    // Later, the user has opened the same link again.
                    if let Some((opened, at)) = launch.opened.take() {
                        if opened == link && at.elapsed().as_secs() < 5 {
                            return;
                        }
                    }
                }
                let page = page_for(handle.config(), &link);
                if let (Some(page), Some(webview)) = (page, handle.get_webview_window("main")) {
                    let _ = webview.navigate(page);
                }
            });
            Ok(())
        })
        // A link that arrives while the start page is still loading would be replaced by it, so
        // the first load opens it, or the link the app was launched with.
        .on_page_load(move |webview, payload| {
            if payload.event() != tauri::webview::PageLoadEvent::Finished
                || !first_load.swap(false, std::sync::atomic::Ordering::SeqCst)
            {
                return;
            }
            let webview = webview.clone();
            let launch = on_load.clone();
            // Asking the plugin waits on the native side, which runs on this thread.
            std::thread::spawn(move || {
                let current = webview.deep_link().get_current().ok().flatten();
                let current = current.unwrap_or_default();
                let link = {
                    let mut launch = launch.lock().unwrap_or_else(|error| error.into_inner());
                    launch.loaded = true;
                    let link = launch.pending.take().or_else(|| current.first().cloned());
                    let now = std::time::Instant::now();
                    launch.opened = link.clone().map(|link| (link, now));
                    link
                };
                let Some(page) = link.and_then(|link| page_for(webview.config(), &link)) else {
                    return;
                };
                if webview.url().ok().as_ref() != Some(&page) {
                    let _ = webview.navigate(page);
                }
            });
        })
        .build()
}

/// Takes the quotes off the app's path in the link handler `register_all` writes, when the path
/// needs none. xdg-open, which Chrome hands links to on desktops other than GNOME and KDE, cannot
/// run a quoted `Exec`, and opens the link in the browser instead.
#[cfg(target_os = "linux")]
fn unquote_link_handler<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use tauri::Manager as _;

    let (Ok(exe), Ok(data)) = (tauri::utils::platform::current_exe(), app.path().data_dir()) else {
        return;
    };
    let Some(name) = exe.file_name() else { return };
    let file = format!("{}-handler.desktop", name.to_string_lossy());
    let handler = data.join("applications").join(file);
    let Ok(text) = std::fs::read_to_string(&handler) else {
        return;
    };
    // The characters the Desktop Entry spec requires quotes for.
    let needs_quotes = |path: &str| path.contains(|c: char| " \t\n\"'\\><~|&;$*?#()`".contains(c));
    let unquoted: String = text
        .lines()
        .map(|line| {
            let quoted = line.strip_prefix("Exec=\"");
            match quoted.and_then(|rest| rest.split_once("\" ")) {
                Some((path, args)) if !needs_quotes(path) => format!("Exec={path} {args}\n"),
                _ => format!("{line}\n"),
            }
        })
        .collect();
    if unquoted != text {
        let _ = std::fs::write(&handler, unquoted);
    }
}

/// The app's page for a deep link: the link's path, query, and fragment on the app's server,
/// which is this machine's address under `lairport dev`. An app that picks its server on the
/// phone opens a link that names a server, such as `https://preview.lairport.app/open#url=…`, on
/// its connect page, which asks before loading it.
fn page_for(config: &tauri::Config, link: &tauri::Url) -> Option<tauri::Url> {
    // `acme://receipts/42` names the page in its host and path, an app link in its path alone.
    // Anything else, such as a shared `file://` URL, is not a page of the app.
    let ours = |scheme: &str| SCHEMES.contains(&scheme);
    let plugins = |host: &str| host.eq_ignore_ascii_case("lairport");
    let app_link = |host: &str| LINK_HOSTS.iter().any(|own| own.eq_ignore_ascii_case(host));
    if PREVIEW {
        // After the `#`, no web server gets to see the address. Older links have it in the query.
        let mut fragment = link.clone();
        fragment.set_query(link.fragment());
        let mut names = fragment.query_pairs().chain(link.query_pairs());
        let named = names.find(|(key, server)| key == "url" && !server.is_empty());
        let https = link.scheme() == "https" && link.host_str().is_some_and(app_link);
        if let (true, Some((_, server))) = (ours(link.scheme()) || https, named) {
            let mut page = connect_page();
            page.query_pairs_mut().append_pair("open", &server);
            return Some(page);
        }
        // Any other link to Lairport Preview's website is not a page of a server.
        if https {
            return None;
        }
    }
    PAGE_SERVER
    let path = match (link.scheme(), link.host_str()) {
        // `acme://lairport/…` comes back to the app's own plugins, such as OAuth sign-in.
        (scheme, Some(host)) if ours(scheme) && plugins(host) => return None,
        OAUTH_REDIRECT
        ("https", Some(host)) if app_link(host) => link.path().to_owned(),
        (scheme, host) if ours(scheme) => match host {
            Some(host) => format!("/{host}{}", link.path()),
            None => link.path().to_owned(),
        },
        _ => return None,
    };
    page.set_path(&path);
    page.set_query(link.query());
    page.set_fragment(link.fragment());
    NO_SERVER_YET
    Some(page)
}
"#;

/// How `page_for` finds the app's server, in place of `PAGE_SERVER`, and what it answers when there
/// is none yet, in place of `NO_SERVER_YET`: in an app with its own server, and in one that picks it.
const OWN_SERVER: [&str; 2] = ["    let mut page = start_page(config)?;\n", ""];
const PICKED_SERVER: [&str; 2] = [
    "    // The server the user opened last, or none when the link starts the app.
    let server = servers::last().or_else(|| start_page(config));
    let mut page = server.clone().unwrap_or_else(connect_page);
",
    "    if server.is_none() {
        // The connect page asks before it opens this page on the first server it offers.
        let mut connect = connect_page();
        connect.query_pairs_mut().append_pair(\"page\", page.as_str());
        return Some(connect);
    }
",
];

/// The arm of `page_for` that leaves an https redirect to the `oauth` plugin.
const OAUTH_REDIRECT: &str = r#"        // The same, for a provider that only sends people back to an https address.
        ("https", Some(host)) if app_link(host) && link.path() == "/lairport/oauth" => return None,
"#;

/// The page the app shows when it can't reach the server, which `sync` writes and `plugins.rs`
/// bundles. Put your own at `resources/native/offline.html` to replace it.
pub const OFFLINE_PAGE_PATH: &str = "offline.html";
/// Where a build that picks its server keeps its connect page, inside `apps/native`.
pub const CONNECT_PAGE_PATH: &str = "connect/index.html";
const CONNECT_PAGE: &str = include_str!("connect.html");

/// `native.files.move`, `.copy`, `.list`, and `.delete` in `src/plugins.rs`, with [`APP_FILES`] in place of
/// `APP_FILES`.
const FILES_RS: &str = r#"
/// Moves, copies, lists, and deletes files in the app's own folders: `lairport-files` in its data and
/// cache folders and, on phones, its documents and recordings. On the desktop a download goes to
/// Downloads, where a page reaches only the files this app saved. Every other path is refused, so
/// a page can't reach the rest of the device.
fn files<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    app_files::plugin()
}

mod app_files {
APP_FILES
    use std::sync::{Mutex, MutexGuard, PoisonError};

    use serde_json::{Value, json};
    use tauri::{AppHandle, Manager as _, Runtime};

    pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
        tauri::plugin::Builder::new("lairport-files")
            .invoke_handler(tauri::generate_handler![
                // The same as in `build.rs`, which gives pages a permission for each.
                move_file,
                copy_file,
                list,
                delete_file
            ])
            .setup(|app, _api| {
                app.manage(find_folders(app));
                let app = app.clone();
                // A folder can hold many files, and this thread opens the app.
                std::thread::spawn(move || places(&app).map(|places| places.delete_old_parts()));
                Ok(())
            })
            .build()
    }

    /// The names in Downloads that this run of the app gave to a file.
    fn given() -> MutexGuard<'static, Given> {
        static GIVEN: Mutex<Given> = Mutex::new(Given(BTreeMap::new()));
        GIVEN.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The folders a page may reach, Downloads on the desktop, and the list of files the app saved
    /// there, which is in a folder that no page can reach.
    struct Folders {
        own: Vec<PathBuf>,
        downloads: Option<PathBuf>,
        saved: PathBuf,
    }

    /// Finds the folders before the first page. Android's main thread names them, and it can be
    /// waiting for a page's call to a guarded plugin to end, so [`transfer`] can't ask.
    fn find_folders<R: Runtime>(app: &AppHandle<R>) -> Answer<Folders> {
        let path = app.path();
        let data = path.app_data_dir().map_err(fail)?;
        let cache = path.app_cache_dir().map_err(fail)?;
        let mut own = vec![data.join("lairport-files"), cache.join("lairport-files")];
        if cfg!(mobile) {
            own.insert(0, path.document_dir().map_err(fail)?);
            let temporary = if cfg!(target_os = "ios") {
                path.temp_dir().map_err(fail)?
            } else {
                cache
            };
            own.push(temporary.join("lairport-microphone"));
        }
        // A Linux system without a desktop's folder settings names no Downloads.
        let home = || path.home_dir().map(|home| home.join("Downloads"));
        let downloads = path.download_dir().or_else(|_| home());
        let downloads = downloads.ok().filter(|_| cfg!(desktop));
        Ok(Folders {
            own,
            downloads,
            saved: data.join("lairport").join("saved.json"),
        })
    }

    fn folders<R: Runtime>(app: &AppHandle<R>) -> Answer<&Folders> {
        let folders = app.state::<Answer<Folders>>().inner();
        folders.as_ref().map_err(Clone::clone)
    }

    fn places<R: Runtime>(app: &AppHandle<R>) -> Answer<Places> {
        let folders = folders(app)?;
        let saved = fs::read(&folders.saved).ok();
        let saved = saved.and_then(|list| serde_json::from_slice(&list).ok());
        Places::new(folders.own.clone(), folders.downloads.clone(), saved)
    }

    /// Adds the file the app just wrote at `path` to the list, if it's in Downloads.
    fn remember<R: Runtime>(app: &AppHandle<R>, path: &Path) -> Answer<()> {
        static LIST: Mutex<()> = Mutex::new(());
        let _one_at_a_time = LIST.lock().unwrap_or_else(PoisonError::into_inner);
        let mut places = places(app)?;
        if !places.remember(path) {
            return Ok(());
        }
        given().add(path);
        let list = &folders(app)?.saved;
        create_folder(list.parent().unwrap_or(list))?;
        let json = serde_json::to_vec(&places.saved).map_err(fail)?;
        replace(list, true, |part| fs::write(part, json)).map_err(fail)
    }

    /// Does work on the disk away from the main thread, which draws the app.
    async fn on_disk<T, W>(work: W) -> Answer<T>
    where
        T: Send + 'static,
        W: FnOnce() -> Answer<T> + Send + 'static,
    {
        let work = tauri::async_runtime::spawn_blocking(work);
        work.await.map_err(fail)?
    }

    #[tauri::command]
    async fn move_file<R: Runtime>(
        app: AppHandle<R>,
        from: String,
        to: String,
        overwrite: Option<bool>,
    ) -> Answer<String> {
        on_disk(move || {
            let overwrite = overwrite.unwrap_or(false);
            let path = places(&app)?.move_file(&from, &to, overwrite)?;
            remember(&app, &path)?;
            Ok(shown(&path))
        })
        .await
    }

    #[tauri::command]
    async fn copy_file<R: Runtime>(
        app: AppHandle<R>,
        from: String,
        to: String,
        overwrite: Option<bool>,
    ) -> Answer<String> {
        on_disk(move || {
            let overwrite = overwrite.unwrap_or(false);
            let path = places(&app)?.copy_file(&from, &to, overwrite)?;
            remember(&app, &path)?;
            Ok(shown(&path))
        })
        .await
    }

    #[tauri::command]
    async fn delete_file<R: Runtime>(app: AppHandle<R>, path: String) -> Answer<()> {
        on_disk(move || places(&app)?.delete_file(&path)).await
    }

    /// One file or folder, for `native.files.list`.
    fn entry(path: &Path) -> Option<Value> {
        let meta = fs::symlink_metadata(path).ok()?;
        let since = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH);
        Some(json!({
            "name": path.file_name()?.to_string_lossy(),
            "path": shown(path),
            "size": meta.len(),
            "folder": meta.is_dir(),
            "modified": since.ok()?.as_millis() as u64,
        }))
    }

    #[tauri::command]
    async fn list<R: Runtime>(app: AppHandle<R>, folder: Option<String>) -> Answer<Vec<Value>> {
        on_disk(move || {
            let files = places(&app)?.list(folder.as_deref())?;
            Ok(files.iter().filter_map(|path| entry(path)).collect())
        })
        .await
    }
GUARDS
}
"#;

/// The downloads of the desktop window in `mod app_files`, such as a link to a file.
const DOWNLOADS_RS: &str = r#"
    #[cfg(desktop)]
    use tauri::webview::DownloadEvent;

    #[cfg(desktop)]
DOWNLOAD_RULES
    /// Saves a file the page downloads in Downloads under a free name, and tells the page when it's
    /// there, with the window event `lairport:download` and its `{ url, path, success }`.
    #[cfg(desktop)]
    pub fn save_download<R: Runtime>(webview: tauri::Webview<R>, event: DownloadEvent<'_>) -> bool {
        // macOS doesn't say where it saved a file, so each path is kept from the start.
        static COMING: Mutex<Vec<(tauri::Url, PathBuf)>> = Mutex::new(Vec::new());
        let mut coming = COMING.lock().unwrap_or_else(PoisonError::into_inner);
        match event {
            DownloadEvent::Requested { url, destination } => {
                let name = destination.file_name().unwrap_or_default();
                let name = name.to_string_lossy();
                let places = places(webview.app_handle());
                let mut given = given();
                match places.and_then(|places| places.new_download(&name, &given)) {
                    Ok(path) => {
                        given.add(&path);
                        destination.clone_from(&path);
                        coming.push((url, path));
                    }
                    Err(error) => {
                        eprintln!("{name} can't be downloaded: {error}");
                        return false;
                    }
                }
            }
            DownloadEvent::Finished { url, path, success } => {
                // One address can have two downloads, which only the path tells apart.
                let same_path = coming.iter().position(|(_, to)| Some(to) == path.as_ref());
                let same_url = || coming.iter().position(|(from, _)| *from == url);
                let index = same_path.or_else(same_url);
                let started = index.map(|index| coming.remove(index).1);
                if let Some(path) = started.as_ref().filter(|_| !success) {
                    given().0.remove(&file_name(path));
                }
                let path = started.or(path).filter(|_| success);
                // The list of saved files is on the disk, and this thread draws the app.
                std::thread::spawn(move || download_ended(&webview, url.as_str(), path.as_deref()));
            }
            _ => {}
        }
        true
    }

    /// Adds the file to the ones a page may reach, and tells the page. A failed download has no path.
    #[cfg(desktop)]
    fn download_ended<R: Runtime>(webview: &tauri::Webview<R>, url: &str, path: Option<&Path>) {
        if let Some(Err(error)) = path.map(|path| remember(webview.app_handle(), path)) {
            eprintln!("The app can't keep track of a download: {error}");
        }
        // Another website's page has no use for a path on this computer.
        if webview.url().is_ok_and(|page| super::is_native(&page)) {
            let (path, success) = (path.map(shown), path.is_some());
            let detail = json!({ "url": url, "path": path, "success": success });
            let event = format!("new CustomEvent('lairport:download', {{ detail: {detail} }})");
            let _ = webview.eval(format!("dispatchEvent({event})"));
        }
    }
"#;

/// The rules of `lairport-transfer` in `mod app_files`, and the check on Tauri's upload plugin, which
/// opens any path a page names.
const TRANSFER_RS: &str = r#"
TRANSFER_RULES
    /// The files that `native.files.upload` and `.download` may reach.
    pub fn rules<R: Runtime>() -> lairport_transfer::Rules<R> {
        lairport_transfer::Rules {
            upload: |app, path| places(app)?.file(path),
            download: |app, name, overwrite| {
                let given = given();
                places(app)?.new_transfer(name, overwrite, &given)
            },
            saved: |app, path| remember(app, path),
        }
    }

    /// Checks the path of a call from an older `@lairport/core` before Tauri's upload plugin opens it.
    pub fn transfer<R: Runtime>(
        webview: &tauri::Webview<R>,
        command: &str,
        body: &tauri::ipc::InvokeBody,
        _headers: &tauri::http::HeaderMap,
    ) -> Answer<()> {
        let path = match body {
            tauri::ipc::InvokeBody::Json(arguments) => arguments["filePath"].as_str(),
            tauri::ipc::InvokeBody::Raw(_) => None,
        };
        let path = path.unwrap_or("undefined");
        let app = webview.app_handle();
        if command != "download" {
            return places(app)?.upload(path).map(drop);
        }
        let Some(new) = places(app)?.download(path)? else {
            return Ok(());
        };
        remember(app, &new).inspect_err(|_| {
            let _ = fs::remove_file(&new);
        })
    }
"#;

/// The check on Tauri's store plugin in `mod app_files`, which opens any path a page names.
const STORE_RS: &str = r#"
STORE_RULES
    /// Checks the name of the file that `native.storage` opens. Its other commands name none.
    pub fn store<R: Runtime>(
        _webview: &tauri::Webview<R>,
        command: &str,
        body: &tauri::ipc::InvokeBody,
        _headers: &tauri::http::HeaderMap,
    ) -> Answer<()> {
        let tauri::ipc::InvokeBody::Json(arguments) = body else {
            return Err("This plugin takes no raw bytes from a page.".to_owned());
        };
        if !matches!(command, "load" | "get_store") {
            return Ok(());
        }
        store_file(arguments["path"].as_str().unwrap_or_default())
    }
"#;

/// The rules of `mod app_files` in `src/plugins.rs`, with their tests, which the app doesn't get.
const APP_FILES: &str = include_str!("app_files.rs");

/// The guards in `mod guards` of `src/plugins.rs`, by plugin: what each does with a page's call. The
/// checks they use are in [`GUARDS`]. Tauri holds the lock on its plugins meanwhile, which on Android
/// both the event loop and the main thread take, so a guard that waits for either, as `webview.url()`
/// and `webview.path()` do, can stop the app for good.
const GUARD_BODIES: [(&str, &str); 8] = [
    (
        "fs",
        r#"let arguments = match body {
            tauri::ipc::InvokeBody::Json(arguments) => Some(arguments),
            tauri::ipc::InvokeBody::Raw(_) => None,
        };
        check_files(arguments, headers.get("path").map(|path| path.as_bytes()))"#,
    ),
    (
        "global-shortcut",
        r#"let arguments = arguments(body)?;
        if command != "register" {
            return Ok(());
        }
        check_shortcuts(&arguments["shortcuts"])"#,
    ),
    (
        "http",
        r#"if command != "fetch" {
            return Ok(());
        }
        let options = headers.get("client-config").map(|value| value.as_bytes());
        let page = page(webview);
        check_request(options.unwrap_or_default(), page.as_ref(), NETWORK_HOSTS)"#,
    ),
    (
        "shell",
        r#"let arguments = arguments(body)?;
        if !matches!(command, "execute" | "spawn") {
            return Ok(());
        }
        check_options(&arguments["options"])"#,
    ),
    ("sql", "check_query(command, arguments(body)?)"),
    (
        "stronghold",
        r#"use tauri::Manager as _;
        let path = &arguments(body)?["snapshotPath"];
        let path = path.as_str().unwrap_or_default();
        check_vault(path, &webview.state::<super::vaults::Folder>().0)"#,
    ),
    ("updater", "check_update(arguments(body)?)"),
    (
        "websocket",
        r#"let arguments = arguments(body)?;
        if command != "connect" {
            return Ok(());
        }
        let address = arguments["url"].as_str().unwrap_or_default();
        check_socket(address, page(webview).as_ref(), NETWORK_HOSTS)"#,
    ),
];

/// What the guards check, with its tests, which the app doesn't get.
const GUARDS: &str = include_str!("guards.rs");

const NETWORK_HOSTS_RS: &str = r#"
    /// `network.hosts`: the servers that pages reach besides their own.
    #[rustfmt::skip]
    const NETWORK_HOSTS: &[&str] = &[HOSTS];
"#;

const PAGES_RS: &str = r#"
    /// The page that each WebView shows, by the WebView's label.
    static PAGES: Mutex<BTreeMap<String, Url>> = Mutex::new(BTreeMap::new());

    /// Keeps the address of a page that starts to load, for [`page`].
    pub fn page_loads<R: Runtime>(webview: &tauri::Webview<R>, url: &Url) {
        let mut pages = PAGES.lock().unwrap_or_else(PoisonError::into_inner);
        pages.insert(webview.label().to_owned(), url.clone());
    }

    /// The address of the page that calls. On Android the WebView can't be asked during a call:
    /// the thread that answers can be waiting for the call to end.
    fn page<R: Runtime>(webview: &tauri::Webview<R>) -> Option<Url> {
        let pages = PAGES.lock().unwrap_or_else(PoisonError::into_inner);
        let page = pages.get(webview.label()).cloned();
        if cfg!(target_os = "android") {
            return page;
        }
        // A desktop window's first page can load before any plugin hears of it.
        page.or_else(|| webview.url().ok())
    }
"#;

/// The line in [`GUARDED_RS`] that tells [`PAGES_RS`] about a page.
const PAGE_LOADS: &str = "            super::guards::page_loads(webview, payload.url());\n";

const ARGUMENTS_RS: &str = r#"
    /// The arguments of a call. Only `fs` and `http` take raw bytes instead.
    fn arguments(body: &tauri::ipc::InvokeBody) -> Result<&Value, String> {
        let tauri::ipc::InvokeBody::Json(arguments) = body else {
            return Err("This plugin takes no raw bytes from a page.".to_owned());
        };
        Ok(arguments)
    }
"#;

/// The wrapper for the plugins of `guarded`, and `mod guards` with those of its guards that they name,
/// such as `guards::fs`. Each comes with the systems the app has its plugin on.
fn guards_rs(guarded: &[(&str, &[Os])], hosts: &[String]) -> String {
    if guarded.is_empty() {
        return String::new();
    }
    let systems: Vec<Os> = guarded.iter().flat_map(|(_, systems)| systems.iter().copied()).collect();
    let only = cfg_attribute(&systems).map(|cfg| cfg + "\n").unwrap_or_default();
    let mut wrapper = GUARDED_RS.to_owned();
    for item in ["use guarded", "mod guarded"] {
        wrapper = wrapper.replacen(&format!("\n{item}"), &format!("\n{only}{item}"), 1);
    }

    let has = |plugin: &str| guarded.iter().any(|(guard, _)| *guard == format!("guards::{}", plugin.replace('-', "_")));
    let mut code = String::new();
    for (plugin, body) in GUARD_BODIES.iter().filter(|(plugin, _)| has(plugin)) {
        let name = plugin.replace('-', "_");
        let argument = |name: &str| if body.contains(name) { name.to_owned() } else { format!("_{name}") };
        code.push_str(&format!(
            "
    pub fn {name}<R: Runtime>(
        {}: &tauri::Webview<R>,
        {}: &str,
        {}: &tauri::ipc::InvokeBody,
        {}: &tauri::http::HeaderMap,
    ) -> Answer {{
        {body}
    }}
",
            argument("webview"),
            argument("command"),
            argument("body"),
            argument("headers"),
        ));
    }
    if code.is_empty() {
        return wrapper;
    }
    let mut uses = "use serde_json::Value;\n    ".to_owned();
    if code.contains("page(webview)") {
        code.push_str(PAGES_RS);
        let forwards = "            self.0.on_page_load(webview, payload);\n";
        wrapper = wrapper.replacen(forwards, &format!("{PAGE_LOADS}{forwards}"), 1);
        uses = format!("use std::collections::BTreeMap;\n    use std::sync::{{Mutex, PoisonError}};\n\n    {uses}");
    }
    if code.contains("arguments(body)?") {
        code.push_str(ARGUMENTS_RS);
    }
    let rules = GUARDS.split("\n#[cfg(test)]\n").next().unwrap_or(GUARDS);
    for part in rules.split("\n// For ").skip(1) {
        let (plugins, rules) = part.split_once('\n').unwrap_or_default();
        if plugins.split(", ").any(has) {
            code.push('\n');
            code.push_str(&indented(rules.trim_end()));
        }
    }

    let types = if code.contains("Url::parse") { "{Runtime, Url}" } else { "Runtime" };
    let hosts: Vec<String> = hosts.iter().map(|host| format!("{host:?}")).collect();
    let hosts = if code.contains("NETWORK_HOSTS") {
        NETWORK_HOSTS_RS.replacen("HOSTS]", &(hosts.join(", ") + "]"), 1)
    } else {
        String::new()
    };
    // A phone builds the guards of the desktop's plugins too, and calls none of them.
    let on_phones = |systems: &[Os]| PHONES.iter().all(|os| systems.contains(os));
    let unused = if only.is_empty() && guarded.iter().any(|(_, systems)| !on_phones(systems)) {
        "#[cfg_attr(mobile, allow(dead_code))]\n"
    } else {
        ""
    };
    format!(
        "{wrapper}
/// What pages may ask of plugins that have no limits of their own, or limits with a gap.
{only}{unused}mod guards {{
    {uses}use tauri::{types};

    type Answer = Result<(), String>;
{hosts}{code}}}
"
    )
}

/// `code` for a module, four spaces in.
fn indented(code: &str) -> String {
    code.lines().map(|line| if line.is_empty() { "\n".to_owned() } else { format!("    {line}\n") }).collect()
}

/// [`FILES_RS`] with the rules in it, and the checks of the `plugins` that are guarded by them.
fn files_rs(plugins: &[&crate::Plugin]) -> String {
    let rules = APP_FILES.split("\n#[cfg(test)]\n").next().unwrap_or(APP_FILES);
    let guards: String = plugins
        .iter()
        .filter_map(|plugin| match plugin.guard? {
            "app_files::transfer" => {
                Some(TRANSFER_RS.replacen("TRANSFER_RULES\n", &(indented(include_str!("transfer_rules.rs")) + "\n"), 1))
            }
            "app_files::store" => {
                Some(STORE_RS.replacen("STORE_RULES\n", &(indented(include_str!("store_rules.rs")) + "\n"), 1))
            }
            _ => None,
        })
        .collect();
    let downloads = DOWNLOADS_RS.replacen("DOWNLOAD_RULES\n", &indented(include_str!("download_rules.rs")), 1);
    FILES_RS.replacen("APP_FILES\n", &indented(rules), 1).replacen("GUARDS\n", &(downloads + &guards), 1)
}

/// What the `log` plugin writes down, in `src/plugins.rs`.
const LOGGED_RS: &str = r#"
/// Everything a page logs, and the app's own lines from `info` up. Below that, the crates in the app
/// write each SQL statement and request, which would fill the file and may hold private data. A slow
/// statement is a warning, so `sqlx::query` is left out at every level.
fn logged(line: &tauri_plugin_log::log::Metadata) -> bool {
    use tauri_plugin_log::{WEBVIEW_TARGET, log::Level};
    let own = line.level() <= Level::Info && line.target() != "sqlx::query";
    own || line.target().starts_with(WEBVIEW_TARGET)
}
"#;

/// The part of [`LINKS_RS`]'s setup for the `fs` plugin.
const FILES_FOLDER: &str = r#"        // The folder of bare names. Pages may write in it, and can't make it themselves.
        let files = _app.path().app_data_dir()?.join("lairport-files");
        let _ = std::fs::create_dir_all(files);
"#;

/// The key of a vault in `src/plugins.rs`, for the `stronghold` plugin.
const VAULTS_RS: &str = r#"
/// Turns the password of a vault into its key.
mod vaults {
    use std::path::{Path, PathBuf};
    use std::sync::{LazyLock, Mutex, PoisonError};

    use tauri::{AppHandle, Manager as _, Runtime};
    use tauri_plugin_stronghold::kdf::KeyDerivation;

    /// The file with the salt of every vault. Without it, no vault opens again.
    static SALT: LazyLock<Mutex<PathBuf>> = LazyLock::new(Mutex::default);

    /// The folder of the vaults, which the guard on `stronghold` can't look up during a call.
    pub struct Folder(pub PathBuf);

    /// Finds the folder of the vaults and their salt, before a page can open one.
    pub fn prepare<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
        let folder = app.path().app_local_data_dir()?;
        let _ = std::fs::create_dir_all(&folder);
        *SALT.lock().unwrap_or_else(PoisonError::into_inner) = folder.join("salt.txt");
        app.manage(Folder(folder));
        Ok(())
    }

    /// Makes one key at a time, or two first vaults could each write a salt.
    pub fn key(password: &str) -> Vec<u8> {
        let salt = SALT.lock().unwrap_or_else(PoisonError::into_inner);
        let salt: &Path = &salt;
        if !needs_salt(salt) {
            return argon2(password, salt);
        }
        // `argon2` makes a salt where there is none. It gets its name once all of it is on the disk,
        // because a write that stops partway would leave a salt that never works.
        let new = salt.with_extension("new");
        let _ = std::fs::remove_file(&new);
        let key = argon2(password, &new);
        if key.is_empty() || keep(&new, salt).is_err() {
            return Vec::new();
        }
        key
    }

    /// When the salt can't be read or written, the plugin panics, and the page would wait forever. No
    /// key is an error instead.
    fn argon2(password: &str, salt: &Path) -> Vec<u8> {
        std::panic::catch_unwind(|| KeyDerivation::argon2(password, salt)).unwrap_or_default()
    }

    /// Whether there is no salt yet, or only a damaged one that no vault was made with.
    fn needs_salt(salt: &Path) -> bool {
        match std::fs::read(salt) {
            Ok(bytes) => bytes.len() != 32 && !salt.parent().is_some_and(has_vault),
            Err(error) => error.kind() == std::io::ErrorKind::NotFound,
        }
    }

    /// Whether `folder` has a vault, or can't be read to find out.
    fn has_vault(folder: &Path) -> bool {
        let Ok(mut files) = std::fs::read_dir(folder) else {
            return true;
        };
        files.any(|file| file.map_or(true, |file| file.path().extension().is_some_and(is_hold)))
    }

    fn is_hold(extension: &std::ffi::OsStr) -> bool {
        extension == "hold"
    }

    fn keep(new: &Path, salt: &Path) -> std::io::Result<()> {
        use std::fs::OpenOptions;
        OpenOptions::new().append(true).open(new)?.sync_all()?;
        std::fs::rename(new, salt)
    }
}
"#;

/// The offline page in `src/plugins.rs`.
const OFFLINE_RS: &str = r##"
/// Shows `offline.html`, bundled in the app, instead of the system's error page when a page of the
/// app can't load because the device is offline or the server can't be reached. The page tries
/// again when asked, and on its own as soon as the server answers. Inertia visits that fail the
/// same way, such as a tapped link, go there too.
fn offline<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("lairport-offline-page")
        .js_init_script(OFFLINE_SCRIPT.replace("OFFLINE_PAGE", offline_page()))
        .register_asynchronous_uri_scheme_protocol("lairport", |context, request, responder| {
            let empty = |status| tauri::http::Response::builder().status(status).body(Vec::new());
            // The page returns to `?to=`, so only a page of the app may be named there.
            let page = tauri::Url::parse(&request.uri().to_string()).ok();
            let to: Vec<tauri::Url> = page
                .iter()
                .flat_map(|page| page.query_pairs())
                .filter(|(key, _)| key == "to")
                .filter_map(|(_, to)| tauri::Url::parse(&to).ok())
                .collect();
            let config = context.app_handle().config();
            let is_web = |to: &tauri::Url| matches!(to.scheme(), "http" | "https");
            let in_app = to.iter().all(|to| is_web(to) && stays_in_app(config, to));
            if page.is_none() || !in_app {
                return responder.respond(empty(404).expect("a static response"));
            }
            // The offline page reached the server through the WebView. When a direct connection
            // still can't, as behind a proxy, the direct check stops deciding for this session.
            if request.uri().path() == "/reachable" {
                std::thread::spawn(move || {
                    if to.iter().any(|to| !reachable(to)) {
                        WEBVIEW_REACHES_SERVER.store(true, Ordering::Relaxed);
                    }
                    responder.respond(empty(204).expect("a static response"));
                });
                return;
            }
            // The WebView can't tell a server that hides its answers from one that is down.
            if request.uri().path() == "/answers" {
                std::thread::spawn(move || {
                    let status = if to.iter().all(reachable) { 204 } else { 504 };
                    responder.respond(empty(status).expect("a static response"));
                });
                return;
            }
            // With no page to return to, there is nothing to wait for, so the app starts again. When
            // the server can't be reached, that leads back here with the start page in `?to=`.
            let body = if to.is_empty() {
                let start = serde_json::Value::from(start_page(config).unwrap_or_else(connect_page).as_str());
                format!("<!doctype html><script>location.replace({start})</script>").into_bytes()
            } else {
                include_bytes!("../offline.html").to_vec()
            };
            let page = tauri::http::Response::builder()
                .header("Content-Type", "text/html; charset=utf-8")
                // The page is bundled and shown offline, so it loads nothing from elsewhere; it
                // only checks whether the server answers.
                .header(
                    "Content-Security-Policy",
                    "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; \
                     font-src data:; connect-src 'self' http: https:; base-uri 'none'; form-action 'none'",
                )
                .body(body)
                .expect("a static response");
            responder.respond(page);
        })
        // On macOS and Linux a load is `Started` only once the server has answered, so on the desktop
        // the check starts with the navigation.
        .on_navigation(|webview, url| {
            if cfg!(desktop) {
                check_server(webview, url);
            }
            true
        })
        .on_page_load(|webview, payload| {
            // On iOS the app's own plugin hears a page fail.
            if cfg!(target_os = "ios") {
                return;
            }
            match payload.event() {
                tauri::webview::PageLoadEvent::Started if cfg!(mobile) => check_server(webview, payload.url()),
                tauri::webview::PageLoadEvent::Started => SHOWN.store(LOAD.load(Ordering::SeqCst), Ordering::SeqCst),
                tauri::webview::PageLoadEvent::Finished => {
                    if cfg!(mobile) {
                        SHOWN.store(LOAD.load(Ordering::SeqCst), Ordering::SeqCst);
                    }
                    leave_error_page(webview, payload.url());
                }
            }
        })
        .build()
}

/// Each full load gets the next number. `SHOWN` is the last one that put a page on screen.
static LOAD: AtomicUsize = AtomicUsize::new(0);
static SHOWN: AtomicUsize = AtomicUsize::new(0);

/// Opens the offline page when a direct connection to the server behind `url` fails, which is
/// sooner than the WebView's own time limit. It acts only while that load is still the present
/// one and has shown no page, so it never takes a page away.
fn check_server<R: tauri::Runtime>(webview: &tauri::Webview<R>, url: &tauri::Url) {
    use tauri::Manager as _;

    let load = LOAD.fetch_add(1, Ordering::SeqCst) + 1;
    // Behind a proxy, the WebView reaches the server where a direct connection can't, so once the
    // offline page has seen it answer, the WebView's own error handling decides.
    if !on_a_server(url) || WEBVIEW_REACHES_SERVER.load(Ordering::Relaxed) {
        return;
    }
    // The browser opens this one, and the app stays on the page before it.
    if !stays_in_app(webview.config(), url) {
        return;
    }
    // A link to a place on the same page is a navigation too on the desktop, but loads nothing.
    if cfg!(desktop) && url.fragment().is_some() {
        return;
    }
    // Checking waits on the network, so it happens off the main thread.
    let (webview, url) = (webview.clone(), url.clone());
    std::thread::spawn(move || {
        if reachable(&url) || LOAD.load(Ordering::SeqCst) != load {
            return;
        }
        if SHOWN.load(Ordering::SeqCst) == load {
            return leave_error_page(&webview, &url);
        }
        // On the desktop a download is a navigation too, and on macOS and Linux an iframe's page. Both
        // start from a page of a server, which then stays, unless the WebView says it is loading
        // `url` itself. A link that fails gets the WebView's own error page, which `Finished` leaves.
        let is_another = |page: tauri::Url| on_a_server(&page) && page != url;
        let stays = || webview.url().is_ok_and(is_another);
        if cfg!(mobile) || !stays() {
            let _ = webview.navigate(offline_page_for(&url));
        }
    });
}

/// Goes from the WebView's own error page to the offline page. Any other page stays.
fn leave_error_page<R: tauri::Runtime>(webview: &tauri::Webview<R>, url: &tauri::Url) {
    if !on_a_server(url) {
        return;
    }
    let to = serde_json::Value::from(offline_page_for(url).as_str());
    // Chromium's error page is the only page served as `chrome-error:`. WebKit's on Linux is an
    // `about:` page.
    let is_error = "['chrome-error:', 'about:'].includes(location.protocol)";
    let script = format!("if ({is_error}) location.replace({to});");
    // A script sent as the error page finishes is often dropped, so it goes again; once the
    // offline page shows, the later ones do nothing.
    let webview = webview.clone();
    std::thread::spawn(move || {
        for wait in [0, 250, 750] {
            std::thread::sleep(std::time::Duration::from_millis(wait));
            let _ = webview.eval(&script);
        }
    });
}

/// Whether `url` is a server's page, not one the app serves itself.
fn on_a_server(url: &tauri::Url) -> bool {
    let host = url.host_str().unwrap_or_default();
    matches!(url.scheme(), "http" | "https") && !host.ends_with(".localhost")
}

/// The offline page's address, standing in for the page at `url`.
fn offline_page_for(url: &tauri::Url) -> tauri::Url {
    let mut page = tauri::Url::parse(offline_page()).expect("a valid address");
    page.query_pairs_mut().append_pair("to", url.as_str());
    page
}

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Whether the offline page reached the server through the WebView while a direct connection
/// couldn't, as on a network that only allows its HTTP proxy.
static WEBVIEW_REACHES_SERVER: AtomicBool = AtomicBool::new(false);

/// Where the app serves `offline.html`.
fn offline_page() -> &'static str {
    if cfg!(any(target_os = "android", target_os = "windows")) {
        "http://lairport.localhost/"
    } else {
        "lairport://localhost/"
    }
}

/// The page the app opens on, or `None` for a build that opens on its connect page.
fn start_page(config: &tauri::Config) -> Option<tauri::Url> {
    let window = config.app.windows.first().map(|window| &window.url);
    if let Some(tauri::WebviewUrl::External(url)) = window {
        return Some(url.clone());
    }
    let Some(tauri::utils::config::FrontendDist::Url(server)) = &config.build.frontend_dist else {
        return None;
    };
    match window {
        Some(tauri::WebviewUrl::App(path)) => server.join(&path.to_string_lossy()).ok(),
        _ => Some(server.clone()),
    }
}

/// Where Tauri serves the bundled connect page.
fn connect_page() -> tauri::Url {
    let page = if cfg!(any(target_os = "android", target_os = "windows")) {
        "http://tauri.localhost/index.html"
    } else {
        "tauri://localhost/index.html"
    };
    tauri::Url::parse(page).expect("a valid address")
}

/// Sends a page the user asked for to the offline page when the server can't be reached or a proxy
/// answers for it. A form that fails stays as it is, with a message, and a failed refresh in the
/// background changes nothing.
const OFFLINE_SCRIPT: &str = r#"
OFFLINE_JS"#;

/// Whether the server behind `url` accepts a connection within a few seconds.
fn reachable(url: &tauri::Url) -> bool {
    use std::net::{TcpStream, ToSocketAddrs as _};

    let (Some(host), Some(port)) = (url.host_str(), url.port_or_known_default()) else {
        return true;
    };
    let Ok(addresses) = (host, port).to_socket_addrs() else {
        return false;
    };
    let timeout = std::time::Duration::from_secs(5);
    addresses
        .into_iter()
        .any(|address| TcpStream::connect_timeout(&address, timeout).is_ok())
}
"##;

const OFFLINE_HTML: &str = include_str!("offline.html");

/// Android tells only Tauri when a page's title changes, and Inertia changes it after each visit,
/// so each page sends its title to the native header, or to a sheet's bar. Every app sends it: the
/// server's `[[rules]]` can open any page in a sheet without a new build.
const HEADER_TITLES: &str = r"    // The native header or sheet shows the page's title, which each page sends, as Android tells only Tauri.
    if ('PLATFORM' === 'android') {
        let sent = null;
        const send = () => {
            if (document.title === sent || !window.__TAURI_INTERNALS__) return;
            sent = document.title;
            window.__TAURI_INTERNALS__.invoke('plugin:lairport|title', { title: sent }).catch(() => {});
        };
        // Only the head holds the title, so the page's own changes go unwatched.
        const watch = () => {
            new MutationObserver(send).observe(document.head, { subtree: true, childList: true, characterData: true });
            send();
        };
        if (document.head) watch();
        else document.addEventListener('DOMContentLoaded', watch, { once: true });
    }
";

/// The link routing in `src/plugins.rs`. Hosts come from `server.url`, `server.next_url` and
/// `server.allowed_hosts`.
const LINKS_RS: &str = r#"
#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_lairport);

/// The hosts whose pages open inside the app: `server.url`'s, `server.next_url`'s, and
/// `server.allowed_hosts`.
#[rustfmt::skip]
const HOSTS: &[&str] = &[HOSTS_PLACEHOLDER];

/// The app picks its server on the phone: every server's pages stay in the app. Only those of a
/// server the user opened may call native code.
const PREVIEW: bool = PREVIEW_PLACEHOLDER;

/// The addresses whose pages may call native code, and so learn what the app has.
#[rustfmt::skip]
const ORIGINS: &[&str] = &[ORIGINS_PLACEHOLDER];

/// A debug build, and an app that picks its server, may open pages from any address.
const EVERYWHERE: bool = PREVIEW || cfg!(debug_assertions);

/// Whether the page at `url` may call native code.
#[cfg(desktop)]
fn is_native(url: &tauri::Url) -> bool {
    IS_NATIVE
}

/// `app.version`, and the Lairport version that made this file.
const VERSION: &str = VERSION_PLACEHOLDER;
const MADE_BY: &str = MADE_BY_PLACEHOLDER;

/// The plugins on this system, by their keys in lairport.toml.
#[rustfmt::skip]
const PLUGINS: &[&str] = &[
    PLUGINS_PLACEHOLDER
];

/// Your own commands, from `tauri::generate_handler!`.
#[rustfmt::skip]
const COMMANDS: &[&str] = &[
    COMMANDS_PLACEHOLDER
];

/// The app's own plugin. It keeps the app's pages in the app and opens every other link with the
/// system: other websites in the browser, `mailto:` in the mail app, and `tel:` in the phone app.
/// It also loads the native side of the app and `@lairport/core`: `LairportPlugin.kt`
/// on Android and `ios/LairportPlugin.swift` on iOS.
fn lairport<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    use tauri::Manager as _;

    let builder = tauri::plugin::Builder::new("lairport").setup(|_app, _api| {
        #[cfg(target_os = "android")]
        _api.register_android_plugin("PACKAGE", "LairportPlugin")?;
        #[cfg(target_os = "ios")]
        _api.register_ios_plugin(init_plugin_lairport)?;
        FILES_FOLDER
        VAULTS
        Ok(())
    });
    OPEN_SERVER
    let list = |items: &[&str]| serde_json::Value::from(items.to_vec()).to_string();
    #[cfg(desktop)]
    let builder = builder.on_event(|app, event| {
        if let tauri::RunEvent::Ready = event {
            open_window(app);
        }
    });
    let builder = builder.js_init_script(
        NEW_TAB_LINKS
            .replace("EVERYWHERE", if EVERYWHERE { "true" } else { "false" })
            .replace("ORIGINS", &list(ORIGINS))
            .replace("MADE_BY", MADE_BY)
            .replace("VERSION", VERSION)
            .replace("PLUGINS", &list(PLUGINS))
            .replace("COMMANDS", &list(COMMANDS))
            .replace("HOSTS", &list(HOSTS))
            .replace("PLATFORM", std::env::consts::OS)
            .replace("DESKTOP", &cfg!(desktop).to_string())
            .replace("DEBUG", &cfg!(debug_assertions).to_string()),
    );
    // Android asks about links, but not about a form that posts, so its page has started by now.
    #[cfg(target_os = "android")]
    let builder = builder.on_page_load(|webview, payload| {
        let url = payload.url();
        let is_web = matches!(url.scheme(), "http" | "https");
        if payload.event() != tauri::webview::PageLoadEvent::Started || !is_web {
            return;
        }
        if !stays_in_app(webview.config(), url) {
            leave_page(webview, url);
        }
    });
    builder
        .on_navigation(|webview, url| {
            if stays_in_app(webview.config(), url) {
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
            // While you develop, say how to keep a website in the app instead. Vite shows the
            // page's console in the `lairport dev` output.
            #[cfg(debug_assertions)]
            if let (Some(host), "http" | "https") = (url.host_str(), url.scheme()) {
                let message = format!(
                    "Opened {host} in the browser. To keep it in the app, add it to server.allowed_hosts in lairport.toml."
                );
                let _ = webview.eval(format!("console.warn({})", serde_json::Value::from(message)));
            }
            // Only web, mail, and phone links go to the system. Others, such as `file:` or `smb:`,
            // would let a page start other apps or reach the local network.
            if !matches!(url.scheme(), "http" | "https" | "mailto" | "tel") {
                return false;
            }
            open_with_system(webview, url);
            false
        })
        .build()
}

fn open_with_system<R: tauri::Runtime>(webview: &tauri::Webview<R>, url: &tauri::Url) {
    use tauri::Manager as _;
    use tauri_plugin_opener::OpenerExt as _;

    // Opening waits on the native side, which runs on this thread, so ask from another.
    let (app, url) = (webview.app_handle().clone(), url.to_string());
    std::thread::spawn(move || {
        let _ = app.opener().open_url(url, None::<&str>);
    });
}

/// Goes back from another website's page, which a form posted to, and opens its address with the
/// system. What the form sent has reached that website, but the browser doesn't send it again.
#[cfg(target_os = "android")]
fn leave_page<R: tauri::Runtime>(webview: &tauri::Webview<R>, url: &tauri::Url) {
    use std::sync::{Mutex, PoisonError};
    use std::time::{Duration, Instant};

    // Back can lead to a page that posts its form by itself, which would open the browser again and
    // again. So a host that comes back within 10 seconds stays in the app.
    static LAST: Mutex<Option<(String, Instant)>> = Mutex::new(None);
    let host = url.host_str().unwrap_or_default().to_owned();
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    let last = last.replace((host.clone(), Instant::now()));
    if last.is_some_and(|(left, at)| left == host && at.elapsed() < Duration::from_secs(10)) {
        return;
    }
    // An older WebView says so while the form's page still shows, and then stopping is enough.
    let origin = serde_json::Value::from(url.origin().ascii_serialization());
    let back = format!("if (location.origin === {origin}) history.back();");
    let _ = webview.eval(format!("window.stop(); {back}"));
    open_with_system(webview, url);
}

/// `target="_blank"` links, which Android hands to the browser without a navigation the plugin
/// sees. An app has no tabs, so links to its own pages open in place; while you develop, links to
/// other websites print the same notice as other links. `window.open` reaches the plugin already
/// on phones. The desktop app opens no new windows, so there both kinds of link navigate, and the
/// plugin opens links that leave the app with the system. It also tells `@lairport/core` which
/// platform the app runs on, its versions, and, on pages that may call native code, the plugins
/// and commands it has. On Linux it adds the keys that go back, forward, and reload, which the
/// WebView has itself on Windows, and the Go menu on macOS.
const NEW_TAB_LINKS: &str = r"(() => {
    const native = EVERYWHERE || ORIGINS.includes(location.origin);
    window.__LAIRPORT__ = Object.freeze({
        platform: 'PLATFORM',
        version: 'VERSION',
        lairport: 'MADE_BY',
        plugins: native ? PLUGINS : [],
        commands: native ? COMMANDS : [],
        debug: DEBUG,
    });
    const hosts = HOSTS;
    const inApp = (host) =>
        host === location.hostname || host === 'localhost' || host.endsWith('.localhost') ||
        hosts.some((allowed) => allowed.startsWith('*.') ? host.endsWith(allowed.slice(1)) : allowed.toLowerCase() === host);
    if (DESKTOP) {
        const open = window.open;
        window.open = function (url, ...rest) {
            if (url === undefined || url === null || url === '' || String(url).startsWith('about:')) {
                return open.call(window, url, ...rest);
            }
            location.assign(new URL(url, location.href).href);
            return null;
        };
    }
    addEventListener('click', (event) => {
        const link = event.target instanceof Element ? event.target.closest('a[href][target]') : null;
        if (!link || ['', '_self', '_top', '_parent'].includes(link.target) || event.defaultPrevented) return;
        let url;
        try { url = new URL(link.href, location.href); } catch { return; }
        if (DESKTOP && url.protocol !== 'javascript:') {
            event.preventDefault();
            location.assign(url.href);
            return;
        }
        if (!/^https?:$/.test(url.protocol)) return;
        if (inApp(url.hostname)) {
            event.preventDefault();
            location.assign(url.href);
        } else if (DEBUG) {
            console.warn(`Opened ${url.hostname} in the browser. To keep it in the app, add it to server.allowed_hosts in lairport.toml.`);
        }
    }, true);
    if ('PLATFORM' === 'linux') {
        addEventListener('keydown', (event) => {
            const held = ['ctrl', 'alt', 'shift', 'meta'].filter((key) => event[key + 'Key']).join();
            const key = `${held} ${event.key.toLowerCase()}`;
            const go = {
                'alt arrowleft': () => history.back(),
                'alt arrowright': () => history.forward(),
                ' f5': () => location.reload(),
                'ctrl r': () => location.reload(),
            }[key];
            // The page's own listeners run first, and may use the key.
            if (go) setTimeout(() => event.defaultPrevented || go());
        });
    }
    // A pull down while the page shows a modal <dialog> or a popover, such as a bottom sheet that
    // a swipe closes, is the page's own gesture, so Android's pull to refresh lets it be. The same
    // ones Back closes, so a manual popover, such as a stack of toasts, doesn't count.
    if ('PLATFORM' === 'android') {
        let sent = null;
        const open = () => {
            let popovers = [];
            try { popovers = [...document.querySelectorAll(':popover-open')]; } catch {}
            const isOverlay = (el) => {
                if (el.getAttribute('popover') !== 'manual') return true;
                const role = el.getAttribute('role');
                return role === 'dialog' || role === 'menu' || el.getAttribute('aria-modal') === 'true';
            };
            return popovers.some(isOverlay) || !!document.querySelector('dialog:modal');
        };
        const send = () => {
            const now = open();
            if (now === sent || !window.__TAURI_INTERNALS__) return;
            sent = now;
            window.__TAURI_INTERNALS__.invoke('plugin:lairport|page_dialog', { open: now }).catch(() => {});
        };
        // A dialog's open attribute changes as it opens and closes, and a popover fires toggle,
        // which doesn't bubble.
        const watch = () => {
            new MutationObserver(send).observe(document.documentElement, { subtree: true, childList: true, attributes: true, attributeFilter: ['open'] });
            addEventListener('toggle', send, true);
            send();
        };
        if (document.documentElement) watch();
        else document.addEventListener('DOMContentLoaded', watch, { once: true });
    }
    HEADER_TITLES
})();";

/// Whether `url` is a page of the app, which opens inside it rather than with the system.
fn stays_in_app(config: &tauri::Config, url: &tauri::Url) -> bool {
    match url.scheme() {
        "http" | "https" => {}
        "about" | "blob" | "javascript" | "tauri" | "asset" | "lairport" => return true,
        _ => return false,
    }
    let Some(host) = url.host_str() else {
        return true;
    };
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }
    // `lairport dev` opens the window on this machine's address instead of `server.url`.
    let windows = config.app.windows.iter();
    let mut window_hosts = windows.filter_map(|window| match &window.url {
        tauri::WebviewUrl::External(start) => start.host_str(),
        _ => None,
    });
    if window_hosts.any(|start| start.eq_ignore_ascii_case(host)) || PREVIEW {
        return true;
    }
    // A store build keeps other hosts' pages only over https, so nobody on the network can change them.
    if url.scheme() == "http" && !cfg!(debug_assertions) {
        return false;
    }
    let is_under = |rest: &str| rest.ends_with('.');
    let allows = |allowed: &&str| match allowed.strip_prefix("*.") {
        Some(domain) => host.strip_suffix(domain).is_some_and(is_under),
        None => allowed.eq_ignore_ascii_case(host),
    };
    HOSTS.iter().any(allows)
}
"#;

/// The body of `is_native` in [`LINKS_RS`], and the one for an app that picks its server.
const IS_NATIVE: &str = "    EVERYWHERE || ORIGINS.contains(&url.origin().ascii_serialization().as_str())
";
const IS_OPENED: &str = "    let origin = url.origin().ascii_serialization();
    cfg!(debug_assertions) || ORIGINS.contains(&origin.as_str()) || servers::is_open(url)
";

/// The line in [`LINKS_RS`] that takes the connect page's call.
const REGISTER_OPEN_SERVER: &str =
    "    let builder = builder.invoke_handler(tauri::generate_handler![servers::open_server]);\n";

/// `open_server` in `src/plugins.rs`, in an app that picks its server, with [`SERVERS`] in place of
/// `SERVER_RULES`.
const OPEN_SERVER_RS: &str = r#"
/// The servers the user opened, whose pages may call native code until the app closes. Tauri can't
/// take that back, so each server the user picks adds to the ones before it.
mod servers {
    use std::sync::{Mutex, PoisonError};

    use tauri::{AppHandle, Manager as _, Runtime, Url};

    /// What the pages of the app's own server may call, for each system.
    #[rustfmt::skip]
    const CAPABILITIES: &[&str] = &[
        CAPABILITY_FILES
    ];

    static OPEN: Mutex<Vec<Url>> = Mutex::new(Vec::new());
    static LAST: Mutex<Option<Url>> = Mutex::new(None);

    /// The server the user opened last, where deep links open their page.
    #[allow(dead_code, reason = "an app without deep links doesn't ask")]
    pub fn last() -> Option<Url> {
        LAST.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Whether the user opened the server of the page at `url`.
    #[cfg(desktop)]
    pub fn is_open(url: &Url) -> bool {
        let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        open.iter().any(|server| server.origin() == url.origin())
    }

    /// Gives the pages of the server at `url` what `capabilities` gives the app's own server, and
    /// returns the server's addresses, the one at `url` first. Only the connect page may call it, as
    /// `capabilities/connect.json` says.
    #[tauri::command]
    pub fn open_server<R: Runtime>(app: AppHandle<R>, url: &str) -> Result<Vec<String>, String> {
        let url = Url::parse(url).map_err(|error| format!("{url} isn't an address: {error}."))?;
        let servers = opened_with(&url)?;
        *LAST.lock().unwrap_or_else(PoisonError::into_inner) = Some(url.clone());
        let address = |url: &Url| url.origin().ascii_serialization();
        let addresses = servers.iter().map(address).collect();
        let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        let new = |server: &&Url| !open.iter().any(|open| open.origin() == server.origin());
        let servers: Vec<Url> = servers.iter().filter(new).cloned().collect();
        if servers.is_empty() {
            return Ok(addresses);
        }
        let pages: Vec<String> = servers.iter().map(pages_of).collect();
        for capability in CAPABILITIES {
            let mut capability: serde_json::Value =
                serde_json::from_str(capability).map_err(|error| error.to_string())?;
            // The connect page has these already.
            capability["local"] = false.into();
            capability["remote"]["urls"] = pages.clone().into();
            let permissions = capability["permissions"].as_array_mut();
            for permission in permissions.into_iter().flatten() {
                // Pages may also send requests to their own server, on any port.
                if permission["identifier"] != "http:default" {
                    continue;
                }
                if let Some(allow) = permission["allow"].as_array_mut() {
                    let own = servers.iter().map(any_port_of);
                    allow.extend(own.map(|url| serde_json::json!({ "url": url })));
                }
            }
            app.add_capability(capability.to_string())
                .map_err(|error| error.to_string())?;
        }
        open.extend(servers);
        Ok(addresses)
    }
SERVER_RULES
}
"#;

/// The rules of `mod servers` in `src/plugins.rs`, with their tests, which the app doesn't get.
const SERVERS: &str = include_str!("servers.rs");

/// Black or white, whichever reads better on `background`, a validated `#RRGGBB` color.
fn text_on(background: &str) -> &'static str {
    let channel = |at: usize| u8::from_str_radix(&background[at..at + 2], 16).map_or(0.0, |v| f64::from(v) / 255.0);
    let luminance = 0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5);
    if luminance > 0.5 { "#18181B" } else { "#FAFAFA" }
}

/// The lines of a part of `android_overlay`, without the blank ones around them, and without the
/// comments that open and close a block, which would end its own block early.
fn own_lines(text: &str) -> Vec<String> {
    let marker = |line: &str| BLOCK_STARTS.contains(&line) || BLOCK_ENDS.contains(&line);
    let lines: Vec<&str> = text.lines().filter(|line| !marker(line.trim())).collect();
    let filled = |line: &&str| !line.trim().is_empty();
    let Some(start) = lines.iter().position(filled) else { return Vec::new() };
    let end = lines.iter().rposition(filled).unwrap_or(start);
    lines[start..=end].iter().map(|line| (*line).to_owned()).collect()
}

/// The names in the `<uses-feature>` elements of `xml`, without those in comments.
fn features_in(xml: &str) -> Vec<&str> {
    static NAME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?s)<!--.*?-->|<uses-feature\s[^>]*?\bandroid:name\s*=\s*["']([^"']+)"#).expect("a valid pattern")
    });
    NAME.captures_iter(xml).filter_map(|found| found.get(1)).map(|name| name.as_str()).collect()
}

/// The elements of `xml` without its entry for TVs, and whether that entry requires one, as an entry
/// that doesn't say does.
fn without_tv_feature(xml: &str) -> (String, Option<bool>) {
    static ELEMENT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?s)<!--.*?-->|[ \t]*<uses-feature\s[^>]*?(?:/>|>\s*</uses-feature\s*>)[ \t]*\n?")
            .expect("a valid pattern")
    });
    static OPTIONAL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"\bandroid:required\s*=\s*["']false["']"#).expect("a valid pattern"));
    let mut required = None;
    let kept = ELEMENT.replace_all(xml, |found: &regex::Captures| {
        if features_in(&found[0]).contains(&TV_FEATURE) {
            required = Some(!OPTIONAL.is_match(&found[0]));
            return String::new();
        }
        found[0].to_owned()
    });
    (kept.into_owned(), required)
}

/// The manifest's `line`, with whether the app requires a TV when it is Tauri's entry for them.
fn with_tv_feature(line: &str, wanted: bool) -> String {
    if !(line.contains("<uses-feature ") && line.contains(TV_FEATURE)) {
        return line.to_owned();
    }
    let required = |value: bool| format!("android:required=\"{value}\"");
    line.replace(&required(!wanted), &required(wanted))
}

/// `line` with `changes` added to the `android:configChanges` it sets, if it sets one.
fn with_config_changes(line: &str, changes: &[&str]) -> String {
    let Some(start) = line.find(CONFIG_CHANGES).map(|at| at + CONFIG_CHANGES.len()) else { return line.to_owned() };
    let Some(end) = line[start..].find('"').map(|at| start + at) else { return line.to_owned() };
    let mut values: Vec<&str> = line[start..end].split('|').filter(|value| !value.is_empty()).collect();
    for change in changes {
        if !values.contains(change) {
            values.push(change);
        }
    }
    format!("{}{}{}", &line[..start], values.join("|"), &line[end..])
}

/// The activity's `line` that sets `android:configChanges`, with the `android:screenOrientation`
/// from `app.orientation` after it, or none for `any`.
fn with_orientation(line: &str, orientation: crate::Orientation) -> String {
    const ATTRIBUTE: &str = " android:screenOrientation=\"";
    let mut line = line.to_owned();
    if let Some(start) = line.find(ATTRIBUTE)
        && let Some(end) = line[start + ATTRIBUTE.len()..].find('"')
    {
        line.replace_range(start..start + ATTRIBUTE.len() + end + 1, "");
    }
    let value = match orientation {
        crate::Orientation::Portrait => "portrait",
        crate::Orientation::Landscape => "sensorLandscape",
        crate::Orientation::Any => return line,
    };
    let Some(start) = line.find(CONFIG_CHANGES).map(|at| at + CONFIG_CHANGES.len()) else {
        return line;
    };
    let Some(end) = line[start..].find('"').map(|at| start + at + 1) else { return line };
    line.insert_str(end, &format!("{ATTRIBUTE}{value}\""));
    line
}

fn pretty(value: &Value) -> String {
    let mut text = serde_json::to_string_pretty(value).expect("JSON values always serialize");
    text.push('\n');
    text
}

/// The array under `key`, made when it is missing, or `None` when the app set another kind of value,
/// which `validate` refuses for every key that Lairport adds to.
fn list_in<'a>(entries: &'a mut BTreeMap<String, Value>, key: &str) -> Option<&'a mut Vec<Value>> {
    entries.entry(key.to_owned()).or_insert_with(|| json!([])).as_array_mut()
}

/// A property list file for the iOS app, which `lairport <command>` writes.
fn plist_file(command: &str, value: &Value) -> String {
    let mut plist = format!(
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<!-- Generated by `lairport {}` from lairport.toml. Do not edit. -->\n",
            "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
            "<plist version=\"1.0\">\n",
        ),
        command
    );
    plist_value(&mut plist, value, 0);
    plist.push_str("</plist>\n");
    plist
}

/// Writes `value` as a plist value, indented `depth` levels.
fn plist_value(plist: &mut String, value: &serde_json::Value, depth: usize) {
    use serde_json::Value;

    let indent = "    ".repeat(depth);
    match value {
        Value::Null => {}
        Value::Bool(true) => plist.push_str(&format!("{indent}<true/>\n")),
        Value::Bool(false) => plist.push_str(&format!("{indent}<false/>\n")),
        Value::Number(number) if number.is_f64() => plist.push_str(&format!("{indent}<real>{number}</real>\n")),
        Value::Number(number) => plist.push_str(&format!("{indent}<integer>{number}</integer>\n")),
        Value::String(text) => plist.push_str(&format!("{indent}<string>{}</string>\n", xml_escape(text))),
        Value::Array(items) => {
            plist.push_str(&format!("{indent}<array>\n"));
            for item in items {
                plist_value(plist, item, depth + 1);
            }
            plist.push_str(&format!("{indent}</array>\n"));
        }
        Value::Object(entries) => {
            plist.push_str(&format!("{indent}<dict>\n"));
            // A null has no plist form, so its key is left out rather than left without a value.
            for (key, item) in entries.iter().filter(|(_, item)| !item.is_null()) {
                plist.push_str(&format!("{indent}    <key>{}</key>\n", xml_escape(key)));
                plist_value(plist, item, depth + 1);
            }
            plist.push_str(&format!("{indent}</dict>\n"));
        }
    }
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// A rule's setting in a native shell: its value, or `none` when the rule leaves it to the rules before.
fn optional(value: Option<bool>, none: &str) -> String {
    value.map_or_else(|| none.to_owned(), |value| value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At either width of `generated_rust_is_already_formatted`.
    #[test]
    fn the_wrapper_is_already_formatted() {
        for width in [100, 120] {
            for wrapper in [GUARDED_RS, QUEUED_RS] {
                assert_eq!(rustfmt(wrapper.trim_start(), width), wrapper.trim_start(), "at max_width = {width}");
            }
        }
    }

    fn guards(plugins: &[(&str, &[Os])]) -> String {
        let hosts = ["api.acme.com".to_owned(), "*.acme.dev:8443".to_owned()];
        guards_rs(plugins, &hosts)
    }

    #[test]
    fn an_app_gets_only_the_guards_its_plugins_use() {
        use crate::{DESKTOPS, EVERYWHERE};
        let checks = [
            ("guards::fs", "check_files"),
            ("guards::global_shortcut", "check_shortcuts"),
            ("guards::http", "check_request"),
            ("guards::shell", "check_options"),
            ("guards::sql", "check_query"),
            ("guards::stronghold", "check_vault"),
            ("guards::updater", "check_update"),
            ("guards::websocket", "check_socket"),
        ];
        assert_eq!(checks.len(), GUARD_BODIES.len());
        for (guard, own) in checks {
            let source = guards(&[(guard, EVERYWHERE)]);
            let name = guard.strip_prefix("guards::").unwrap();
            assert!(source.contains(&format!("    pub fn {name}<R: Runtime>(")), "{source}");
            for (_, check) in checks {
                assert_eq!(source.contains(&format!("    fn {check}(")), check == own, "{guard}: {check}");
            }
            let network = matches!(name, "http" | "websocket");
            assert_eq!(source.contains(r#"&["api.acme.com", "*.acme.dev:8443"];"#), network, "{guard}");
            assert_eq!(source.contains("fn arguments("), !matches!(name, "fs" | "http"), "{guard}");
            assert!(!source.contains("// For ") && !source.contains("#[cfg"), "{source}");
        }

        let own = guards(&[("app_files::store", EVERYWHERE)]);
        assert!(own.contains("mod guarded {") && !own.contains("mod guards {"));

        let desktop = guards(&[("guards::shell", DESKTOPS)]);
        assert_eq!(desktop.matches("#[cfg(desktop)]\n").count(), 3, "{desktop}");
        let both = guards(&[("guards::shell", DESKTOPS), ("guards::sql", EVERYWHERE)]);
        assert!(both.contains("#[cfg_attr(mobile, allow(dead_code))]\nmod guards {"), "{both}");
        assert!(!both.contains("#[cfg(desktop)]"));
    }

    /// Only `shell` has a script, which would take over the links that `opener` opens.
    #[test]
    fn a_guarded_plugin_runs_no_script_in_pages() {
        assert!(!GUARDED_RS.contains("initialization_script"));
    }

    #[test]
    fn the_guards_are_already_formatted() {
        let every: Vec<String> =
            GUARD_BODIES.iter().map(|(plugin, _)| format!("guards::{}", plugin.replace('-', "_"))).collect();
        let every: Vec<(&str, &[Os])> = every.iter().map(|guard| (guard.as_str(), crate::EVERYWHERE)).collect();
        for plugins in every.chunks(1).chain([&every[..]]) {
            let source = guards(plugins);
            for width in [100, 120] {
                let formatted = rustfmt(source.trim_start(), width);
                let moved = source.trim_start().lines().zip(formatted.lines()).find(|(ours, theirs)| ours != theirs);
                assert_eq!(moved, None, "{plugins:?} at max_width = {width}");
            }
        }
    }

    /// With rustfmt's own heuristics, as an app has, not those of this repository's `rustfmt.toml`.
    fn rustfmt(source: &str, width: usize) -> String {
        use std::io::Write as _;
        use std::process::{Command, Stdio};
        let mut rustfmt = Command::new("rustfmt")
            .args(["--edition", "2024", "--config", &format!("max_width={width},use_small_heuristics=Default")])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("rustfmt is installed");
        rustfmt.stdin.take().unwrap().write_all(source.as_bytes()).unwrap();
        String::from_utf8(rustfmt.wait_with_output().unwrap().stdout).unwrap()
    }
}

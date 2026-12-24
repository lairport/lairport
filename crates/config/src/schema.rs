//! The `lairport.toml` types. Doc comments here become the JSON Schema descriptions that editors
//! and the docs site show, so write them for app developers.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::plugins::{Os, PHONES};
use crate::validate::{
    APP_ID_PATTERN, APP_STORE_ID_PATTERN, CLI_ARG_PATTERN, CLI_SHORT_PATTERN, COLOR_PATTERN, CRATE_PATTERN,
    FEATURE_PATTERN, HOST_PATTERN, LOWEST_COMPILE_SDK, LOWEST_MIN_SDK, LOWEST_WINDOW_HEIGHT, LOWEST_WINDOW_WIDTH,
    MAJOR_MINOR_PATTERN, MOST_PATTERNS, NETWORK_HOST_PATTERN, PERMISSION_PATTERN, PLUGIN_NAME_PATTERN,
    PROFILE_NAME_PATTERN, REPO_PATH_PATTERN, REPO_PATTERN, SCHEME_PATTERN, SEMVER_PATTERN, SPDX_EXPRESSION_PATTERN,
    TEAM_ID_PATTERN, VARIABLE_PATTERN,
};

/// The configuration of a Laravel Rust app's iOS, Android, and desktop apps, read from
/// `lairport.toml` at the project root.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[schemars(title = "lairport.toml")]
pub struct Config {
    /// The app's name, identifier, and version.
    pub app: App,
    /// The Laravel Rust server the app loads.
    pub server: Server,
    /// How `lairport dev` serves the app to phones and simulators.
    #[serde(default)]
    pub dev: Dev,
    /// iOS settings.
    #[serde(default)]
    pub ios: Ios,
    /// Android settings.
    #[serde(default)]
    pub android: Android,
    /// The desktop app's window, and how its Windows installer is signed.
    #[serde(default)]
    pub desktop: Desktop,
    /// The app icon.
    #[serde(default)]
    pub icon: Icon,
    /// The launch screen shown while the first page loads.
    #[serde(default)]
    pub splash: Splash,
    /// Custom URL schemes and universal or app links that open the app.
    #[serde(default)]
    pub deep_links: DeepLinks,
    /// Device permissions the app asks for.
    #[serde(default)]
    pub permissions: Permissions,
    /// Plugins to install, such as `haptics = true`.
    #[serde(default)]
    pub plugins: Plugins,
    /// The servers that pages reach through the `http` and `websocket` plugins.
    #[serde(default)]
    pub network: Network,
    /// The programs that pages run through the `shell` plugin, on the desktop.
    #[serde(default)]
    pub shell: Shell,
    /// The command line options that the desktop app reads through the `cli` plugin.
    #[serde(default)]
    pub cli: Cli,
    /// Where the desktop app gets its updates, for the `updater` plugin. Phones update through
    /// their stores.
    #[serde(default)]
    pub updater: Updater,
    /// The native tab bar: none, or 2 to 5 tabs. It shows on pages under a tab's path, and hides
    /// on others, such as the login page, and while the keyboard is open. A change needs a new
    /// build. Installed apps keep the tabs they came with, so once you release a tab, keep its
    /// path: the route must still show the page there. A redirect to a new path hides the tab bar
    /// in those apps.
    #[serde(default)]
    pub tabs: Vec<Tab>,
    /// The native header: a title bar above each page, with the page's `<Head title>` and a back
    /// button on pages below a tab's own page. `[header]` alone turns it on; turn it off for some
    /// pages with `header = false` in `[[rules]]`. A change to `[header]` needs a new build.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<Header>,
    /// Links in the native header's menu, such as Help or Settings. Needs `[header]`. A change
    /// needs a new build. Installed apps keep the links they came with, so keep each released path
    /// working.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub menu: Vec<MenuItem>,
    /// Navigation rules, applied in order. A page takes each key from the last matching rule that
    /// sets it, then from the key's default, the way CSS cascades, so a rule that only sets
    /// `pull_to_refresh = false` keeps the header an earlier rule turned off. Apps ask your server
    /// for the rules, so a deploy changes them in installed apps too.
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// How `lairport build --release` builds for the stores. Secrets never go here.
    #[serde(default)]
    pub release: Release,
    /// Lairport Cloud's settings for this app: the GitHub repo it builds, its automations, and the
    /// names of each environment's variables. `lairport link` writes it, and a push to the linked
    /// branch applies it. Dashboard changes come back as a pull request, and this file wins when
    /// the two disagree. Values and secrets never go here: set them in the dashboard or with
    /// `lairport environments set`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud: Option<CloudSettings>,
    /// Build profiles, such as `[profiles.staging]`. Each changes any of the keys above for the
    /// builds that name it with `--profile`, such as `server.url`, `app.id`, and `app.name`, so
    /// a staging app installs beside the production one. Name them in lowercase letters, digits,
    /// and dashes.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    #[schemars(schema_with = "profiles_schema")]
    pub profiles: std::collections::BTreeMap<String, toml::Table>,
    /// Which phones the app has native screens for. `lairport sync` sets it from the files in
    /// `apps/native/ios/Screens` and `apps/native/android/screens`, not from lairport.toml.
    #[serde(skip)]
    #[schemars(skip)]
    pub native_screens: NativeScreens,
    /// The app's own additions to the Android project. They are the files in
    /// `resources/native/android`, not a key in lairport.toml.
    #[serde(skip)]
    #[schemars(skip)]
    pub android_overlay: AndroidOverlay,
    /// The Lairport version the generated files name, which the app reports to its pages and
    /// server. It is this crate's own, not a key in lairport.toml.
    #[serde(skip, default = "this_version")]
    #[schemars(skip)]
    pub made_by: String,
    /// The app's translations by language, such as `es` or `pt_BR`, each by the English text. They
    /// are the files in `lang/`, not a key in lairport.toml. The app takes its own texts and the
    /// titles of its tabs and menu from them.
    #[serde(skip)]
    #[schemars(skip)]
    pub translations: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
}

fn this_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

/// Whether the app has its own SwiftUI and Compose screens, which `presentation = "native"` pages
/// open in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NativeScreens {
    pub ios: bool,
    pub android: bool,
}

/// What the app adds to the Android project itself, as text that goes in as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AndroidOverlay {
    /// Elements for `<manifest>`, before `<application>`. Each declares the XML namespaces it uses,
    /// other than `android`.
    pub manifest: String,
    /// Elements for `<application>`, as in `manifest`.
    pub application: String,
    /// Kotlin for the end of `app/build.gradle.kts`, where `import` lines can't go.
    pub gradle: String,
}

fn profiles_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "object",
        "propertyNames": { "pattern": PROFILE_NAME_PATTERN },
        // `json_schema` adds the definition, which it makes from the keys of the file.
        "additionalProperties": { "$ref": "#/$defs/Profile" }
    })
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct App {
    /// The name shown under the app icon, 1 to 30 characters.
    #[schemars(extend("examples" = ["Acme"]))]
    pub name: String,
    /// The reverse-DNS bundle ID and Android application ID, such as `com.acme.receipts`. Each
    /// segment starts with a letter and uses only letters and digits, because Android rejects `-`
    /// and Tauri rejects `_`. A segment can't be a Java keyword, such as `new`, and the ID can't end
    /// in `java` or `kotlin`.
    #[schemars(regex(pattern = APP_ID_PATTERN), extend("examples" = ["com.acme.receipts"]))]
    pub id: String,
    /// The version users see, as `MAJOR.MINOR.PATCH`.
    #[serde(default = "default_version")]
    #[schemars(regex(pattern = SEMVER_PATTERN))]
    pub version: String,
    /// The oldest version of the app your server still serves, such as `1.2.0`, on routes with the
    /// `lairport::minimum_version` middleware. Older apps get a page that asks the user to update.
    /// A deploy changes it. Raise it only when every store offers that version to everyone, staged
    /// rollouts included. Without it, your server serves every version. For the oldest iOS version,
    /// use `[ios] minimum_version`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = SEMVER_PATTERN), extend("examples" = ["1.2.0"]))]
    pub minimum_version: Option<String>,
    /// The build number. Raise it for every store upload.
    #[serde(default = "default_build")]
    #[schemars(range(min = 1, max = 2_100_000_000))]
    pub build: u32,
    /// One line about the app, at most 80 characters, such as `Keep every receipt with a photo.`
    /// Linux shows it under the app's name in menus and package managers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Where the desktop app is filed: the Linux menu section and the macOS app category.
    #[serde(default)]
    pub category: Category,
    /// The app's license as an SPDX expression, such as `MIT` or `LicenseRef-Proprietary`. Linux
    /// packages list it, and list `unknown` without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = SPDX_EXPRESSION_PATTERN), extend("examples" = ["MIT"]))]
    pub license: Option<String>,
    /// Which way the app turns on a phone: `portrait`, `landscape`, or `any`, which turns with the
    /// phone. iPads always turn with the iPad, as iPadOS expects. A page can lock it further with
    /// `native.screen.lock()`, within the ways this allows.
    #[serde(default)]
    pub orientation: Orientation,
}

/// Which way the app turns on a phone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Orientation {
    /// Upright only.
    Portrait,
    /// On its side only, either way.
    Landscape,
    /// Turns with the phone.
    #[default]
    Any,
}

/// The kind of app, for the Linux menu section and the macOS app category.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Category {
    Business,
    DeveloperTool,
    Education,
    Entertainment,
    Finance,
    Game,
    GraphicsAndDesign,
    HealthcareAndFitness,
    Lifestyle,
    Medical,
    Music,
    News,
    Photography,
    #[default]
    Productivity,
    Reference,
    SocialNetworking,
    Sports,
    Travel,
    Utility,
    Video,
    Weather,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct Server {
    /// The production URL the app loads. Must use `https`, except `localhost`.
    #[schemars(extend("examples" = ["https://acme.com"]))]
    pub url: String,
    /// The address your site is moving to, such as `https://acme.io`. Must use `https`. Its pages
    /// stay in the app and may call native code, as `url`'s do. Release a build with it, wait until
    /// your users have that build, and only then move the site. Leave it out when you aren't
    /// moving. A profile with another `url` doesn't take it from `[server]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("examples" = ["https://acme.io"]))]
    pub next_url: Option<String>,
    /// The first page the app opens, such as `/dashboard`.
    #[serde(default = "default_start_path")]
    pub start_path: String,
    /// Hosts whose pages open inside the app besides `url`'s host, such as `auth.acme.com`, or
    /// `*.acme.com` for every subdomain. Links to every other host open in the system browser,
    /// and `mailto:` and `tel:` links in the mail and phone apps. Pages of these hosts can't call
    /// the app's plugins or commands. For a macOS or Linux app, also
    /// list hosts that pages embed in iframes, such as `*.stripe.com` or `www.youtube.com`. If a
    /// form posts to another host, such as a payment page, list that host too, because the browser
    /// opens the address without what the form sent. A change needs a new build, so release that
    /// build before your site uses a new host.
    #[serde(default)]
    #[schemars(inner(regex(pattern = HOST_PATTERN)), extend("examples" = [["auth.acme.com"]]))]
    pub allowed_hosts: Vec<String>,
    /// Your own commands, from `generate_handler!`, that pages may not call, such as
    /// `reset_cache`. Pages can call every other one, so check its input as you would a request's.
    /// Defaults to none.
    #[serde(default)]
    #[schemars(extend("examples" = [["reset_cache"]]))]
    pub blocked_commands: Vec<String>,
    /// Set by the CLI for a build with the built-in `development` profile, never in the file: the
    /// app opens on a connect screen and picks its server on the phone, offering these first.
    #[serde(skip)]
    #[schemars(skip)]
    pub connect: Option<Vec<String>>,
    /// Lets the app open any server, over plain http too, and gives each one the user opens the
    /// app's plugins and commands. Leave it off in an app for your own server. It is for an app
    /// such as Lairport Preview, which opens other developers' apps. The app takes the server's
    /// `[[rules]]` from its `/.well-known/lairport/path-configuration.json`, but keeps its own tabs
    /// and header. Defaults to `false`.
    #[serde(default)]
    pub preview: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct Dev {
    /// The address phones use to reach this machine. `auto` picks a private address on Wi-Fi or
    /// Ethernet over container bridges, VPNs, and link-local addresses, and `dev` names the
    /// interface it chose. If your phone cannot reach it, set an IP or hostname here or pass
    /// `--host`. With one Android phone plugged in over USB, `dev android` uses `127.0.0.1`.
    #[serde(default = "default_dev_host")]
    pub host: String,
    /// The Laravel Rust server's port. Defaults to `SERVER_PORT` in `.env`, else 8000.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1), extend("examples" = [8000]))]
    pub port: Option<u16>,
    /// The Vite dev server's port.
    #[serde(default = "default_vite_port")]
    #[schemars(range(min = 1))]
    pub vite_port: u16,
    /// Your own tunnel's lasting HTTPS address, such as `https://dev.acme.com` from a Cloudflare
    /// named tunnel, Tailscale Funnel, or an ngrok static domain, forwarding to the server's
    /// port. `dev` loads the app from it and starts no tunnel; `--url` overrides it. Unlike a
    /// quick tunnel's, the address stays the same, so a build may load it too. Alpha.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The Android emulator `dev android --device emulator` starts when none is running, by its
    /// AVD name, such as `lairport_pixel`. Without it, `dev` starts your only emulator, or asks
    /// which one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emulator: Option<String>,
}

impl Default for Dev {
    fn default() -> Self {
        Self { host: default_dev_host(), port: None, vite_port: default_vite_port(), url: None, emulator: None }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct Ios {
    /// The oldest iOS version the app runs on, as `MAJOR.MINOR`. Defaults to `15.0`, the oldest
    /// version current Xcode builds for. Tailwind CSS 4 needs `16.4`.
    #[serde(default = "default_ios_minimum")]
    #[schemars(regex(pattern = MAJOR_MINOR_PATTERN))]
    pub minimum_version: String,
    /// The 10-character Apple Developer team ID. Needed to run on a device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = TEAM_ID_PATTERN), extend("examples" = ["ABCDE12345"]))]
    pub team_id: Option<String>,
    /// The app's Apple ID in App Store Connect, such as `123456789`, under App Information. The
    /// page that asks users of an old version to update links to the App Store with it. Without
    /// it, the page has no link on iOS.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = APP_STORE_ID_PATTERN), extend("examples" = ["123456789"]))]
    pub app_store_id: Option<String>,
    /// Extra `Info.plist` entries, such as `LSApplicationQueriesSchemes = ["comgooglemaps"]` or
    /// `UIBackgroundModes = ["audio"]`. Strings, numbers, booleans, arrays, and tables all work.
    /// The app's name, ID, version, and `[permissions]` set their own keys.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub info_plist: std::collections::BTreeMap<String, serde_json::Value>,
    /// Whether the app fills the screen of an iPad, `true` by default. With `false`, it is an
    /// iPhone app, which an iPad shows in a small window. Choose before your first release: once a
    /// version for iPad is in the App Store, Apple refuses an update that drops it.
    #[serde(default = "default_ipad")]
    pub ipad: bool,
    /// Extra entitlements, such as
    /// `"com.apple.security.application-groups" = ["group.com.acme.receipts"]`. Strings, numbers,
    /// booleans, arrays, and tables all work. `plugins.push-notifications` and `deep_links.hosts`
    /// set their own. Turn on the matching capability for your App ID at
    /// <https://developer.apple.com/account>.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub entitlements: std::collections::BTreeMap<String, serde_json::Value>,
    /// What the app's privacy manifest, `PrivacyInfo.xcprivacy`, tells Apple. Lairport already
    /// declares the APIs that it and its plugins use, so add only what your own app does.
    #[serde(default)]
    pub privacy: Privacy,
}

impl Default for Ios {
    fn default() -> Self {
        Self {
            minimum_version: default_ios_minimum(),
            team_id: None,
            app_store_id: None,
            info_plist: Default::default(),
            ipad: true,
            entitlements: Default::default(),
            privacy: Default::default(),
        }
    }
}

/// The app's own entries in its iOS privacy manifest. Names are Apple's, without the
/// `NSPrivacy...` prefix, such as `DiskSpace` for `NSPrivacyAccessedAPICategoryDiskSpace`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct Privacy {
    /// Whether the app tracks people across other companies' apps and websites, `false` by
    /// default. Needs `tracking_domains`.
    #[serde(default)]
    pub tracking: bool,
    /// The domains the app tracks people with, such as `ads.acme.com`. iOS blocks them until the
    /// person allows tracking.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracking_domains: Vec<String>,
    /// Why your own Swift code or libraries use the APIs Apple asks a reason for, by category,
    /// such as `DiskSpace = ["E174.1"]`. The categories are `FileTimestamp`, `SystemBootTime`,
    /// `DiskSpace`, `ActiveKeyboards`, and `UserDefaults`.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub accessed_apis: std::collections::BTreeMap<String, Vec<String>>,
    /// The data the app or its server collects, one `[[ios.privacy.collected_data]]` for each
    /// type. Give the same answers under App Privacy in App Store Connect.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collected_data: Vec<CollectedData>,
}

/// One type of data the app collects.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct CollectedData {
    /// Apple's name for the data, such as `EmailAddress` or `CrashData`.
    #[serde(rename = "type")]
    #[schemars(extend("examples" = ["EmailAddress"]))]
    pub kind: String,
    /// Whether the data is linked to the person's identity, such as their account. `false` by
    /// default.
    #[serde(default)]
    pub linked: bool,
    /// Whether the data is used to track the person. `false` by default.
    #[serde(default)]
    pub tracking: bool,
    /// Why the app collects it: `AppFunctionality`, `Analytics`, `ProductPersonalization`,
    /// `DeveloperAdvertising`, `ThirdPartyAdvertising`, or `Other`.
    #[schemars(extend("examples" = [["AppFunctionality"]]))]
    pub purposes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct Android {
    /// The oldest Android API level the app runs on, at least 24. Device features also need a recent
    /// Android System WebView. On a phone with an old one your pages still work, and the app asks the
    /// user to update it.
    #[serde(default = "default_min_sdk")]
    #[schemars(range(min = LOWEST_MIN_SDK))]
    pub min_sdk: u32,
    /// The Android API level the app targets. Google Play requires a recent one for new uploads
    /// (36 since 2026-08-31). Without it, the app uses Tauri's, which `doctor --release` checks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = LOWEST_MIN_SDK), extend("examples" = [36]))]
    pub target_sdk: Option<u32>,
    /// The Android API level the app compiles against, at least `target_sdk` and 36, which Tauri's
    /// Android libraries need. Without it, the app uses Tauri's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = LOWEST_COMPILE_SDK))]
    pub compile_sdk: Option<u32>,
    /// What a device must have to run the app, such as `android.hardware.camera`. Google Play hides
    /// the app from devices without it. Empty by default: Google Play then offers the app to
    /// devices without a camera, microphone, or GPS too, even when `[permissions]` asks for them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(regex(pattern = FEATURE_PATTERN)), extend("examples" = [["android.hardware.camera"]]))]
    pub required_features: Vec<String>,
    /// Whether the app may ask to read every photo on the phone, for a plugin of your own that lists
    /// them. Google Play allows it only for an app whose main purpose needs it often, such as a
    /// photo editor, and asks you to declare why. Picking photos with `native.gallery` or a file
    /// input needs no permission.
    #[serde(default)]
    pub photo_library: bool,
    /// `<meta-data>` entries for the app's manifest, such as
    /// `"com.google.android.geo.API_KEY" = "${GOOGLE_MAPS_KEY}"`. `${NAME}` comes from the
    /// environment, then `.env`, so keys stay out of `lairport.toml`. A value starting with `@`,
    /// such as `@xml/config`, refers to a resource.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub meta_data: std::collections::BTreeMap<String, String>,
}

impl Default for Android {
    fn default() -> Self {
        Self {
            min_sdk: default_min_sdk(),
            target_sdk: None,
            compile_sdk: None,
            required_features: Vec::new(),
            photo_library: false,
            meta_data: Default::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct Desktop {
    /// The width of the window when the app first starts, at least 360.
    #[serde(default = "default_desktop_width")]
    #[schemars(range(min = LOWEST_WINDOW_WIDTH))]
    pub width: u32,
    /// The height of the window when the app first starts, at least 480.
    #[serde(default = "default_desktop_height")]
    #[schemars(range(min = LOWEST_WINDOW_HEIGHT))]
    pub height: u32,
    /// How `lairport build desktop` signs the Windows app and its installer: with a certificate on
    /// your machine, or with a command. Without either, Windows warns people who install the app.
    #[serde(default)]
    pub windows: WindowsSigning,
}

impl Default for Desktop {
    fn default() -> Self {
        Self { width: default_desktop_width(), height: default_desktop_height(), windows: WindowsSigning::default() }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct WindowsSigning {
    /// The SHA-1 thumbprint of the code signing certificate, from the certificate's details in
    /// Windows' certificate store.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("examples" = ["A1B2C3D4E5F6A1B2C3D4E5F6A1B2C3D4E5F6A1B2"]))]
    pub certificate_thumbprint: Option<String>,
    /// The timestamp server of the certificate's issuer, which keeps the signature valid after the
    /// certificate expires. Goes with `certificate_thumbprint`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("examples" = ["http://timestamp.digicert.com"]))]
    pub timestamp_url: Option<String>,
    /// A command that signs one file, in place of `certificate_thumbprint`, for a certificate in the
    /// cloud: the program, then each argument. The argument `%1` becomes the file's path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 2), extend("examples" = [["artifact-signing-cli", "-e", "https://eus.codesigning.azure.net", "-a", "acme", "-c", "acme-apps", "%1"]]))]
    pub sign_command: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct Icon {
    /// A square PNG of at least 1024×1024, relative to the project root.
    #[serde(default = "default_icon")]
    pub source: String,
}

impl Default for Icon {
    fn default() -> Self {
        Self { source: default_icon() }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct Splash {
    /// The launch screen color, as `#RRGGBB`. On Android it also colors the tab bar and the strips
    /// behind the status and navigation bars.
    #[serde(default = "default_background")]
    #[schemars(regex(pattern = COLOR_PATTERN))]
    pub background: String,
    /// The launch screen color in dark mode, as `#RRGGBB`, and the header's, tab bar's, and
    /// Android strips'. Without it, the launch screen keeps `background` in dark mode, and the
    /// header, tab bar, and strips take the system's dark colors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = COLOR_PATTERN), extend("examples" = ["#0B0B0F"]))]
    pub dark_background: Option<String>,
}

impl Default for Splash {
    fn default() -> Self {
        Self { background: default_background(), dark_background: None }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct DeepLinks {
    /// Custom URL schemes, such as `acme` for `acme://` links. The app opens `acme://receipts/42`
    /// on `/receipts/42` of `server.url`.
    #[serde(default)]
    #[schemars(inner(regex(pattern = SCHEME_PATTERN)), extend("examples" = [["acme"]]))]
    pub schemes: Vec<String>,
    /// Hosts whose `https` links open the app (iOS universal links, Android app links), on the
    /// link's path of `server.url`.
    #[serde(default)]
    #[schemars(inner(regex(pattern = HOST_PATTERN)), extend("examples" = [["acme.com"]]))]
    pub hosts: Vec<String>,
    /// SHA-256 fingerprints of the keys that sign the Android app, such as `14:6D:E9:…`, from
    /// Play Console under Test and release, App integrity. The Laravel package serves them in
    /// `/.well-known/assetlinks.json`, which Android checks before `hosts` links open the app
    /// and before the app's pages sign in with the site's passkeys. List only the keys of your
    /// release builds: an app signed with any key here, such as a debug key, may use the site's
    /// passkeys and saved passwords too.
    #[serde(default)]
    pub android_fingerprints: Vec<String>,
    /// Lets the Android app use the site's passkeys and saved passwords. With `false`,
    /// `/.well-known/assetlinks.json` only lets `hosts` links open the app. An iOS app with the
    /// `oauth` plugin may always use the site's saved passwords, because iOS returns a sign-in
    /// over `https` only to such an app. Defaults to `true`.
    #[serde(default = "default_credentials")]
    pub credentials: bool,
}

impl Default for DeepLinks {
    fn default() -> Self {
        Self { schemes: Vec::new(), hosts: Vec::new(), android_fingerprints: Vec::new(), credentials: true }
    }
}

impl DeepLinks {
    pub fn is_empty(&self) -> bool {
        self.schemes.is_empty() && self.hosts.is_empty()
    }
}

/// Each text permission is the reason iOS shows in its permission prompt. Setting one also
/// adds the matching Android permission.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct Permissions {
    /// Why the app uses the camera.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("examples" = ["Scan receipts to attach them to expenses."]))]
    pub camera: Option<String>,
    /// Why the app uses the microphone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("examples" = ["Record voice notes."]))]
    pub microphone: Option<String>,
    /// Why the app reads the photo library, which iOS shows. An app that only lets the user pick
    /// photos needs no permission. On Android, set `android.photo_library` too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("examples" = ["Attach photos to expenses."]))]
    pub photos: Option<String>,
    /// Why the app saves photos and videos to the photo library, with `native.gallery.save`. iOS
    /// asks only to add, so the app never sees the user's other photos. Android 9 and earlier ask
    /// for storage, and later versions ask for nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("examples" = ["Save receipts to your photos."]))]
    pub save_photos: Option<String>,
    /// Why the app uses the device's location while it is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("examples" = ["Fill in where you spent."]))]
    pub location: Option<String>,
    /// Why the app reads contacts. No built-in plugin does, so set it only for a command or a
    /// custom plugin of your own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("examples" = ["Share expenses with people you know."]))]
    pub contacts: Option<String>,
    /// Why the app uses Face ID or fingerprint unlock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("examples" = ["Unlock Acme with Face ID."]))]
    pub biometrics: Option<String>,
    /// Why the app reads and writes NFC tags.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("examples" = ["Read the tag on your equipment."]))]
    pub nfc: Option<String>,
    /// Whether the app shows notifications (POST_NOTIFICATIONS on Android).
    #[serde(default)]
    pub notifications: bool,
}

/// Plugins to install. Set one to `true`; `lairport sync` adds its crate, registers it, and grants
/// its permissions.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub struct Plugins {
    /// Opens the desktop app when the user signs in to their computer, for `native.autostart`. It
    /// stays off until your page turns it on, so ask the user first. Alpha.
    #[serde(default)]
    pub autostart: bool,
    /// QR and barcode scanning. Needs `permissions.camera`.
    #[serde(default)]
    pub barcode_scanner: bool,
    /// Face ID, Touch ID, and fingerprint prompts. Needs `permissions.biometrics`.
    #[serde(default)]
    pub biometric: bool,
    /// Signs users back in with Face ID, Touch ID, or a fingerprint after their session ends, for
    /// `native.biometricLogin`. Needs `permissions.biometrics`. A paid plugin, from the
    /// `lairport` Cargo registry.
    #[serde(default)]
    pub biometric_login: bool,
    /// An in-app browser for `native.browser`: web pages such as your terms open over the app, in
    /// a Custom Tab on Android and a Safari view on iOS. Alpha.
    #[serde(default)]
    pub browser: bool,
    /// Photos and videos from the camera and the photo library, for `native.camera` and
    /// `native.gallery`. The camera needs `permissions.camera`, and recording video on iOS also
    /// `permissions.microphone`. Picking from the photo library needs no permission, and saving
    /// to it needs `permissions.save_photos`. Alpha.
    #[serde(default)]
    pub camera: bool,
    /// The options the desktop app was opened with, such as `--open /receipts`, for `native.cli`.
    /// Name them under `[[cli.args]]`. Alpha.
    #[serde(default)]
    pub cli: bool,
    /// Read and write the clipboard.
    #[serde(default)]
    pub clipboard_manager: bool,
    /// Handle deep links. Installed automatically when `[deep_links]` is set.
    #[serde(default)]
    pub deep_link: bool,
    /// The device for `native.device`: an ID for this install, the model, the battery's level
    /// and charging, the flashlight, and opening the app's page in Settings. Needs no permission.
    /// Alpha.
    #[serde(default)]
    pub device: bool,
    /// The system's alert and confirm dialogs, for `native.dialog`. Every app has it, so you needn't set it.
    #[serde(default)]
    pub dialog: bool,
    /// Reading and writing files in the app's own folder, for `native.files`, and on phones in its
    /// documents folder. On the desktop, also the files the user picks with `native.dialog`. Alpha.
    #[serde(default)]
    pub fs: bool,
    /// The device's location. Needs `permissions.location`.
    #[serde(default)]
    pub geolocation: bool,
    /// Keyboard shortcuts that work while another app is in front, on the desktop, for
    /// `native.shortcuts`. Each needs Ctrl, Alt, Cmd, or Super, unless it is a function or media
    /// key. Alpha.
    #[serde(default)]
    pub global_shortcut: bool,
    /// Vibration and haptic feedback.
    #[serde(default)]
    pub haptics: bool,
    /// Requests that the app sends itself, so the browser's cross-origin rules don't apply, for
    /// `native.http`. Pages reach their own server and `network.hosts`. Alpha.
    #[serde(default)]
    pub http: bool,
    /// The on-screen keyboard for `native.keyboard`: when it opens and closes, its height, hiding
    /// it, and the bar above it on iOS. Alpha.
    #[serde(default)]
    pub keyboard: bool,
    /// A log file on the device for what your pages and the app report, for `native.log`. Alpha.
    #[serde(default)]
    pub log: bool,
    /// Audio that keeps playing in the background, such as podcasts, music, and audiobooks, for
    /// `native.media`, with play, pause, and seek on the lock screen and in the notification.
    /// Adds the `audio` background mode to the iOS app. Needs no permission. Alpha.
    #[serde(default)]
    pub media: bool,
    /// Microphone recording for `native.microphone`: start, pause, resume, and stop, with the
    /// sound's level for a meter, saved as AAC in an `.m4a` file. Needs `permissions.microphone`.
    /// Alpha.
    #[serde(default)]
    pub microphone: bool,
    /// Reading and writing NFC tags on phones, for `native.nfc`. Needs `permissions.nfc`, and on iOS
    /// the NFC Tag Reading capability on your App ID. Alpha.
    #[serde(default)]
    pub nfc: bool,
    /// Local notifications your page shows at once, with `native.notifications`. Push (APNs and FCM) is not included. Needs `permissions.notifications`.
    #[serde(default)]
    pub notification: bool,
    /// Push notifications through Firebase on Android and APNs on iOS, for `native.push`. Needs
    /// `permissions.notifications`, and on Android your Firebase project's
    /// `resources/native/google-services.json`.
    #[serde(default)]
    pub push_notifications: bool,
    /// Requests made offline wait on the phone and are sent once it is back online, for
    /// `native.offline`. A paid plugin, from the `lairport` Cargo registry.
    #[serde(default)]
    pub offline: bool,
    /// Sign-in with an OAuth provider in the system's sign-in sheet, for `native.oauth`. The provider
    /// sends people back to `<scheme>://lairport/oauth`, so it needs `deep_links.schemes`. A paid
    /// plugin, from the `lairport` Cargo registry.
    #[serde(default)]
    pub oauth: bool,
    /// Open links in other apps, for `native.opener`. Every app has it, so you needn't set it.
    #[serde(default)]
    pub opener: bool,
    /// The operating system's version and architecture, and the user's locale, for `native.os`. Every
    /// app has it, so you needn't set it.
    #[serde(default)]
    pub os: bool,
    /// Keeps the files the user picked open to `fs` after the desktop app restarts. Needs `fs`.
    /// Alpha.
    #[serde(default)]
    pub persisted_scope: bool,
    /// Moving the desktop app's window to a corner, an edge, or the center of the screen, for
    /// `native.window`. Alpha.
    #[serde(default)]
    pub positioner: bool,
    /// Hides the app in the app switcher, and on Android in screenshots, and locks it after time
    /// away until Face ID, a fingerprint, or the passcode unlocks it, for `native.privacyScreen`.
    /// Needs `permissions.biometrics`. A paid plugin, from the `lairport` Cargo registry.
    #[serde(default)]
    pub privacy_screen: bool,
    /// Quitting and restarting the desktop app, for `native.process`. Alpha.
    #[serde(default)]
    pub process: bool,
    /// The store's own review prompt, for `native.review`: Google Play's in-app review on
    /// Android and StoreKit's on iOS. Needs no permission. Alpha.
    #[serde(default)]
    pub review: bool,
    /// Secrets such as API tokens, kept in the iOS Keychain and the Android Keystore for
    /// `native.secureStorage`. Any script on your app's pages can read a plain secret, so keep
    /// long-lived tokens on your server where you can. A paid plugin, from the `lairport` Cargo
    /// registry.
    #[serde(default)]
    pub secure_storage: bool,
    /// The system share sheet for text, links, and files, for `native.share`. Without it,
    /// `native.share` still shares text and links. Alpha.
    #[serde(default)]
    pub share: bool,
    /// Running the programs named under `[shell.commands]` on the user's computer, for
    /// `native.shell`. Every script on your pages can run them. Desktop only. Alpha.
    #[serde(default)]
    pub shell: bool,
    /// Local SQLite databases that aren't encrypted, for `native.sql`. For migrations and
    /// transactions, see the paid `sqlite`. Alpha.
    #[serde(default)]
    pub sql: bool,
    /// A local SQLite database with migrations, for `native.db`. It goes with the app's backups.
    /// A paid plugin, from the `lairport` Cargo registry.
    #[serde(default)]
    pub sqlite: bool,
    /// A persistent key-value store.
    #[serde(default)]
    pub store: bool,
    /// Encrypted files of small values, for `native.vault`. Your page supplies the password, so a
    /// vault protects a lost or copied disk, but not against a script on your pages. Alpha.
    #[serde(default)]
    pub stronghold: bool,
    /// Downloads to a file and uploads from one, with progress, cancel and resume, for `native.files`.
    /// Alpha.
    #[serde(default)]
    pub transfer: bool,
    /// Updates the desktop app from your own server, for `native.updates`. Needs
    /// `updater.public_key`, which `lairport install updater` writes. Phones update through their
    /// stores. Alpha.
    #[serde(default)]
    pub updater: bool,
    /// WebSocket connections that the app opens itself, so a page can send headers, for
    /// `native.websocket`. Pages reach their own server and `network.hosts`. Alpha.
    #[serde(default)]
    pub websocket: bool,
    /// Plugins without a key of their own: a community plugin, or one you wrote in Swift and
    /// Kotlin. Name each table after the plugin, such as `[plugins.custom.hello]`, and pages call
    /// it with `native.invoke('plugin:hello|greet')`. Every script on your pages may use the
    /// permissions you list, and Lairport doesn't check what they send.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    #[schemars(extend("propertyNames" = { "pattern": PLUGIN_NAME_PATTERN }))]
    pub custom: std::collections::BTreeMap<String, CustomPlugin>,
}

/// A plugin that has no key under `[plugins]`. Get its crate from one of `version`, `path`, and
/// `git`. An entry with only `permissions` serves a plugin you register in `src/lib.rs`, or one
/// more of Tauri's own permissions, such as `core:window:allow-set-title`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct CustomPlugin {
    /// The plugin's crate. Defaults to `tauri-plugin-` and the entry's name.
    #[serde(rename = "crate", default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = CRATE_PATTERN), extend("examples" = ["tauri-plugin-hello"]))]
    pub crate_name: Option<String>,
    /// The crate's version on crates.io. Pin a community crate with `=`, so your app never gets a
    /// release you haven't tested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("examples" = ["=1.0.0"]))]
    pub version: Option<String>,
    /// The crate's folder, relative to the project root, for a plugin you wrote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("examples" = ["plugins/hello"]))]
    pub path: Option<String>,
    /// The crate's Git repository. Needs `rev` or `tag`, so a build can't change by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("examples" = ["https://github.com/acme/hello"]))]
    pub git: Option<String>,
    /// The commit to use from `git`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("examples" = ["4f2a91c"]))]
    pub rev: Option<String>,
    /// The tag to use from `git`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("examples" = ["v1.0.0"]))]
    pub tag: Option<String>,
    /// The crate's Cargo features to turn on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(extend("examples" = [["camera"]]))]
    pub features: Vec<String>,
    /// The Rust code that builds the plugin. Defaults to the crate's `init()`, such as
    /// `tauri_plugin_hello::init()`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("examples" = ["tauri_plugin_hello::Builder::new().build()"]))]
    pub init: Option<String>,
    /// The permissions your pages get, such as `hello:default`. To limit one, write it as
    /// `{ identifier = "hello:allow-open", allow = [{ path = "$APPDATA/*" }] }`, with the `allow`
    /// and `deny` entries that the plugin documents.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(extend("examples" = [["hello:default"]]))]
    pub permissions: Vec<CustomPermission>,
    /// The systems the plugin runs on: `ios`, `android`, `macos`, `windows`, and `linux`. Defaults
    /// to the phones. The plugin is left out of the app on the others.
    #[serde(default = "default_custom_platforms")]
    pub platforms: Vec<Os>,
    /// The plugin's settings, which go under `plugins` in `tauri.conf.json`. A plugin that takes no
    /// settings stops the app at launch when it gets some.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub config: std::collections::BTreeMap<String, serde_json::Value>,
}

/// A permission of a custom plugin: its name, or its name with what it allows and denies.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum CustomPermission {
    Name(String),
    Scoped {
        identifier: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        allow: Vec<serde_json::Value>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        deny: Vec<serde_json::Value>,
    },
}

impl CustomPermission {
    /// The permission's name, such as `hello:default`.
    pub fn identifier(&self) -> &str {
        match self {
            Self::Name(identifier) | Self::Scoped { identifier, .. } => identifier,
        }
    }
}

/// One schema for both forms, not a choice of two, so the parser can say which key is wrong.
impl JsonSchema for CustomPermission {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "CustomPermission".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "A permission's name, or its name with what it allows and denies.",
            "type": ["string", "object"],
            "pattern": PERMISSION_PATTERN,
            "properties": {
                "identifier": {
                    "description": "The permission's name, such as `hello:allow-open`.",
                    "type": "string",
                    "pattern": PERMISSION_PATTERN,
                    "examples": ["hello:allow-open"]
                },
                "allow": { "description": "What the permission allows, as the plugin documents it.", "type": "array" },
                "deny": { "description": "What the permission denies, as the plugin documents it.", "type": "array" }
            },
            "required": ["identifier"]
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct Network {
    /// Hosts that pages reach besides their own, over `https` and `wss`, such as `api.acme.com`,
    /// or `*.acme.dev` for every subdomain. Add a port as `api.acme.com:8443`. Defaults to none:
    /// the page's own host always works.
    #[serde(default)]
    #[schemars(inner(regex(pattern = NETWORK_HOST_PATTERN)), extend("examples" = [["api.acme.com"]]))]
    pub hosts: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct Shell {
    /// Each program that pages may run, in a table named after it, such as
    /// `[shell.commands.convert]`. Pages run it by that name, with `native.shell.run('convert')`.
    /// Defaults to none, so pages can run nothing.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub commands: std::collections::BTreeMap<String, ShellCommand>,
}

/// A program that pages may run.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct ShellCommand {
    /// The program, by its name or its full path. It must be installed on the user's computer.
    #[schemars(extend("examples" = ["ffmpeg"]))]
    pub program: String,
    /// The arguments the program gets, in order. Text is always sent as written, and
    /// `{ pattern = "[a-z]+" }` takes an argument from the page. Defaults to none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(extend("examples" = [["-version"]]))]
    pub args: Vec<ShellArg>,
}

/// An argument of a shell command: fixed text, or a pattern for what a page may send.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum ShellArg {
    Fixed(String),
    Pattern { pattern: String },
}

/// One schema for both forms, as for [`CustomPermission`].
impl JsonSchema for ShellArg {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "ShellArg".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "An argument as fixed text, or a pattern for what a page may send.",
            "type": ["string", "object"],
            "properties": {
                "pattern": {
                    "description": "A regular expression that the page's whole argument must match.",
                    "type": "string",
                    "examples": ["[a-z]+"]
                }
            },
            "required": ["pattern"]
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct Cli {
    /// The options, each under its own `[[cli.args]]`. Pages read them with
    /// `native.cli.matches()`. Defaults to none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<CliArg>,
}

/// An option of the desktop app's command line, such as `--open /receipts`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct CliArg {
    /// The option's name, without the dashes: `open` for `--open`.
    #[schemars(regex(pattern = CLI_ARG_PATTERN), extend("examples" = ["open"]))]
    pub name: String,
    /// One letter or digit that also sets the option: `o` for `-o`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = CLI_SHORT_PATTERN), extend("examples" = ["o"]))]
    pub short: Option<String>,
    /// Whether a value follows the option, as in `--open /receipts`. Defaults to `false`.
    #[serde(default)]
    pub takes_value: bool,
    /// What the option does, for the app's `--help`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("examples" = ["The page to open."]))]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct Updater {
    /// The public half of the key that signs your updates. `lairport install updater` writes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("examples" = ["dW50cnVzdGVk..."]))]
    pub public_key: Option<String>,
    /// The address of the file that describes the newest version. The app fills in `{{target}}`,
    /// such as `windows`, and `{{arch}}`, such as `x86_64`. Must use `https`, except
    /// `localhost` in a debug build. Defaults to `/updates/{{target}}-{{arch}}.json` on `server.url`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("examples" = ["https://acme.com/updates/{{target}}-{{arch}}.json"]))]
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct Tab {
    /// The tab's label.
    #[schemars(extend("examples" = ["Home"]))]
    pub title: String,
    /// The page the tab opens, such as `/dashboard`. The tab shows on this page and the pages
    /// under it. A segment in braces, such as `/{household}/lists`, is a route parameter: it
    /// matches any value, and the tab opens with the value from the last page that had one. When
    /// two tabs match a page, the one with more segments wins, then the one with fewer parameters,
    /// then the first.
    #[schemars(extend("examples" = ["/dashboard"]))]
    pub path: String,
    /// A built-in icon that maps to an SF Symbol on iOS and a Material Symbol on Android.
    pub icon: TabIcon,
    /// An SF Symbol name that overrides `icon` on iOS.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sf_symbol: Option<String>,
    /// A Material Symbols name that overrides `icon` on Android. Only the names of the built-in
    /// icons ship with the app, so another name shows `icon` instead, and `sync` warns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_icon: Option<String>,
}

/// A built-in tab icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum TabIcon {
    Bell,
    Book,
    Bookmark,
    Calendar,
    Camera,
    Cart,
    Chart,
    Chat,
    Check,
    Edit,
    Filter,
    Folder,
    Heart,
    Home,
    Inbox,
    List,
    Map,
    Money,
    Plus,
    Search,
    Settings,
    Share,
    Star,
    Trash,
    User,
    Wallet,
}

impl TabIcon {
    pub(crate) const ALL: [Self; 26] = [
        Self::Bell,
        Self::Book,
        Self::Bookmark,
        Self::Calendar,
        Self::Camera,
        Self::Cart,
        Self::Chart,
        Self::Chat,
        Self::Check,
        Self::Edit,
        Self::Filter,
        Self::Folder,
        Self::Heart,
        Self::Home,
        Self::Inbox,
        Self::List,
        Self::Map,
        Self::Money,
        Self::Plus,
        Self::Search,
        Self::Settings,
        Self::Share,
        Self::Star,
        Self::Trash,
        Self::User,
        Self::Wallet,
    ];

    /// The icon's name in lairport.toml, such as `home`.
    pub(crate) fn name(self) -> String {
        serde_json::to_value(self).ok().and_then(|name| name.as_str().map(str::to_owned)).expect("an icon is a string")
    }

    /// The SF Symbol (iOS) and Material Symbol (Android) names for this icon.
    pub fn platform_names(self) -> (&'static str, &'static str) {
        match self {
            Self::Bell => ("bell", "notifications"),
            Self::Book => ("book", "menu_book"),
            Self::Bookmark => ("bookmark", "bookmark"),
            Self::Calendar => ("calendar", "calendar_month"),
            Self::Camera => ("camera", "photo_camera"),
            Self::Cart => ("cart", "shopping_cart"),
            Self::Chart => ("chart.bar", "bar_chart"),
            Self::Chat => ("bubble.left", "chat"),
            Self::Check => ("checkmark", "check"),
            Self::Edit => ("pencil", "edit"),
            Self::Filter => ("line.3.horizontal.decrease", "filter_list"),
            Self::Folder => ("folder", "folder"),
            Self::Heart => ("heart", "favorite"),
            Self::Home => ("house", "home"),
            Self::Inbox => ("tray", "inbox"),
            Self::List => ("list.bullet", "list"),
            Self::Map => ("map", "map"),
            Self::Money => ("banknote", "payments"),
            Self::Plus => ("plus", "add"),
            Self::Search => ("magnifyingglass", "search"),
            Self::Settings => ("gearshape", "settings"),
            Self::Share => ("square.and.arrow.up", "share"),
            Self::Star => ("star", "star"),
            Self::Trash => ("trash", "delete"),
            Self::User => ("person", "person"),
            Self::Wallet => ("creditcard", "account_balance_wallet"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct Rule {
    /// Regular expressions matched against the URL path, such as `/edit$`, in the syntax that iOS
    /// and Android share.
    #[schemars(extend("examples" = [["/edit$"]]))]
    pub patterns: Vec<String>,
    /// How matching pages open: `push`, the default; `modal`, which opens them in a sheet over the
    /// page before, such as a form for a new record; or `native`, which shows the app's own
    /// SwiftUI or Compose screen for the page.
    // Each key is unset when a rule leaves it out, so it comes from the rules before; the schema
    // shows the default a page ends up with when no rule sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Presentation", extend("default" = "push"))]
    pub presentation: Option<Presentation>,
    /// Whether pulling down reloads matching pages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "bool", extend("default" = true))]
    pub pull_to_refresh: Option<bool>,
    /// Whether matching pages show the native header from `[header]`. Set `false` for pages with
    /// their own branding, such as the login page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "bool", extend("default" = true))]
    pub header: Option<bool>,
    /// iOS only: show matching pages' titles large, as the top page of an iOS app does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "bool", extend("default" = false))]
    pub large_title: Option<bool>,
    /// Whether the phone keeps the props of matching `native` pages, so their screens open without
    /// a connection. It keeps the last 50 pages for 7 days at most, and deletes them when the user
    /// logs out. Props can hold private data, so set `true` only for pages that need it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "bool", extend("default" = false))]
    pub save_offline: Option<bool>,
    /// The oldest version of the app that gets this rule, such as `1.2.0`, for a page that needs
    /// something new in the app, such as a native screen. Your server leaves the rule out for older
    /// versions. Without it, every version gets the rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = SEMVER_PATTERN), extend("examples" = ["1.2.0"]))]
    pub minimum_version: Option<String>,
}

/// The native header. It has no settings yet: its title comes from each page, and its colors
/// from `[splash]`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize, JsonSchema)]
#[schemars(extend("properties" = {}))]
pub struct Header {}

/// A link in the native header's menu.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct MenuItem {
    /// The link's label.
    #[schemars(extend("examples" = ["Help"]))]
    pub title: String,
    /// The page it opens, such as `/help`.
    #[schemars(extend("examples" = ["/help"]))]
    pub path: String,
    /// A built-in icon, the same names as `[[tabs]]`.
    pub icon: TabIcon,
}

/// How a page opens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Presentation {
    /// Push onto the navigation stack.
    #[default]
    Push,
    /// Open in a sheet that slides up over the page before it. Close, a swipe down on iOS, or Back
    /// on Android goes back to that page, and a page that isn't `modal`, such as where the sheet's
    /// form redirects, closes the sheet and opens under it.
    Modal,
    /// Show the app's own SwiftUI or Compose screen for the page's Inertia component, with the
    /// page's props, in place of the web page. Register the screen in
    /// `apps/native/ios/Screens/Screens.swift` and `apps/native/android/screens/Screens.kt`, which
    /// `lairport install native-screens` creates. A component with no screen opens as a web page.
    Native,
}

impl Presentation {
    /// The name lairport.toml and path-configuration.json use, such as `modal`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Push => "push",
            Self::Modal => "modal",
            Self::Native => "native",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct CloudSettings {
    /// The GitHub repo Lairport Cloud builds the app from, as `owner/name`, such as `acme/notes`.
    #[schemars(regex(pattern = REPO_PATTERN), extend("examples" = ["acme/notes"]))]
    pub repo: String,
    /// The branch whose pushes apply this section and that the dashboard's builds use. Defaults to
    /// the repo's default branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// Builds Lairport Cloud starts on each push to a matching branch, or from its trigger URL.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub automations: Vec<Automation>,
    /// Lairport Cloud environments, such as `[cloud.environments.staging]`, with the names of the
    /// variables and secrets each build gets. A build uses the environment named like its profile.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub environments: std::collections::BTreeMap<String, CloudEnvironment>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct Automation {
    /// The name the dashboard shows, such as `Staging builds`. Each automation has its own.
    #[schemars(extend("examples" = ["Staging builds"]))]
    pub name: String,
    /// The branch whose pushes start a build. `*` matches anything, as in `release/*`.
    #[schemars(extend("examples" = ["main"]))]
    pub branch: String,
    /// What it builds: `android` (the default) or `desktop`.
    #[serde(default, skip_serializing_if = "AutomationPlatform::is_android")]
    pub platform: AutomationPlatform,
    /// `apk` (the default) or `aab` for Android; `linux`, `windows`, or `linux,windows` (the
    /// default) for the desktop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// The build profile: one under `[profiles]`, or the built-in `development` or `staging`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// The environment whose values the build gets. Defaults to the one named like the profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,
    /// The files whose changes start a build, such as `apps/native/**`: `*` matches inside one
    /// folder, and `**` matches any depth. A push that changes none of them starts nothing.
    /// Defaults to every push. The trigger URL always builds. Up to 100 patterns, with 10,000
    /// characters together.
    // Not a plain list, because `paths = []` clears the dashboard's paths and no key keeps them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("items" = { "type": "string", "pattern": REPO_PATH_PATTERN }, "maxItems" = MOST_PATTERNS, "examples" = [["apps/native/**", "lairport.toml"]]))]
    pub paths: Option<Vec<String>>,
    /// Files that never start a build, written like `paths`, such as `**/*.md`. Defaults to none.
    /// Up to 100 patterns, with 10,000 characters together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("items" = { "type": "string", "pattern": REPO_PATH_PATTERN }, "maxItems" = MOST_PATTERNS, "examples" = [["**/*.md"]]))]
    pub ignore_paths: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AutomationPlatform {
    #[default]
    Android,
    Desktop,
}

impl AutomationPlatform {
    fn is_android(&self) -> bool {
        *self == Self::Android
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct CloudEnvironment {
    /// Names of the variables a build gets, such as `["SENTRY_DSN"]`. Set their values in the
    /// dashboard or with `lairport environments set`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(regex(pattern = VARIABLE_PATTERN)), extend("examples" = [["SENTRY_DSN"]]))]
    pub variables: Vec<String>,
    /// Names of the secrets a build gets, such as `["STRIPE_SECRET"]`. Their values are sealed in
    /// Lairport Cloud and never read back.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(regex(pattern = VARIABLE_PATTERN)), extend("examples" = [["STRIPE_SECRET"]]))]
    pub secrets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
pub struct Release {
    /// The Android CPU architectures in a release bundle. Fewer architectures build faster;
    /// `aarch64` and `armv7` cover nearly every phone on Google Play.
    #[serde(default = "default_android_targets")]
    pub android_targets: Vec<AndroidTarget>,
    /// The Google Play track `lairport submit android` uploads to.
    #[serde(default)]
    pub play_track: PlayTrack,
    /// TestFlight groups that get each build `lairport submit ios` uploads.
    #[serde(default)]
    pub testflight_groups: Vec<String>,
}

impl Default for Release {
    fn default() -> Self {
        Self { android_targets: default_android_targets(), play_track: PlayTrack::default(), testflight_groups: vec![] }
    }
}

/// An Android CPU architecture, named as `cargo tauri android build --target` expects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AndroidTarget {
    /// 64-bit ARM, nearly every phone sold since 2017.
    Aarch64,
    /// 32-bit ARM, older and low-end phones.
    Armv7,
    /// 32-bit Intel, old emulators.
    I686,
    /// 64-bit Intel, emulators on Intel machines.
    X86_64,
}

impl AndroidTarget {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Aarch64 => "aarch64",
            Self::Armv7 => "armv7",
            Self::I686 => "i686",
            Self::X86_64 => "x86_64",
        }
    }
}

/// A Google Play release track.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum PlayTrack {
    /// Up to 100 testers, available within minutes, no review.
    #[default]
    Internal,
    /// Closed testing.
    Alpha,
    /// Open testing.
    Beta,
    /// Everyone on Google Play.
    Production,
}

fn default_android_targets() -> Vec<AndroidTarget> {
    vec![AndroidTarget::Aarch64, AndroidTarget::Armv7]
}
fn default_custom_platforms() -> Vec<Os> {
    PHONES.to_vec()
}
fn default_version() -> String {
    "1.0.0".into()
}
fn default_build() -> u32 {
    1
}
fn default_start_path() -> String {
    "/".into()
}
fn default_dev_host() -> String {
    "auto".into()
}
fn default_vite_port() -> u16 {
    5173
}
fn default_ios_minimum() -> String {
    "15.0".into()
}
fn default_credentials() -> bool {
    true
}
fn default_ipad() -> bool {
    true
}
fn default_desktop_width() -> u32 {
    1200
}
fn default_desktop_height() -> u32 {
    800
}
fn default_min_sdk() -> u32 {
    24
}

fn default_icon() -> String {
    crate::DEFAULT_ICON.into()
}
fn default_background() -> String {
    "#FFFFFF".into()
}

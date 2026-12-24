//! Rules that the types alone cannot express. Every rule here is documented in the key's
//! description in `schema.rs` and in the roadmap's schema table.

use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use semver::Version;
use serde_json::Value;
use url::{Host, Url};

use crate::diagnostic::{Issue, KeyPath, closest, path};
use crate::navigation::version_numbers;
use crate::plugins::{ALWAYS_ON, ALWAYS_ON_DESKTOP, PLUGINS};
use crate::{AutomationPlatform, Config, CustomPlugin, Presentation, ShellArg};

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap()
}

// The patterns below also go in the JSON Schema, so editors flag a bad value as it is typed.
pub(crate) const APP_ID_PATTERN: &str = r"^[A-Za-z][A-Za-z0-9]*(\.[A-Za-z][A-Za-z0-9]*)+$";
pub(crate) const SEMVER_PATTERN: &str = r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$";
pub(crate) const MAJOR_MINOR_PATTERN: &str = r"^(\d+)\.(\d+)$";
pub(crate) const TEAM_ID_PATTERN: &str = r"^[A-Z0-9]{10}$";
pub(crate) const APP_STORE_ID_PATTERN: &str = r"^[0-9]+$";
/// Not empty, and not from the root of the disk. `validate` refuses `..` too.
pub(crate) const REPO_PATH_PATTERN: &str = r"^[^/]";
pub(crate) const COLOR_PATTERN: &str = r"^#[0-9A-Fa-f]{6}$";
pub(crate) const SCHEME_PATTERN: &str = r"^[a-z][a-z0-9+.-]*$";
pub(crate) const HOST_PATTERN: &str = r"^(\*\.)?([A-Za-z0-9-]+\.)*[A-Za-z0-9-]+$";
/// A host with an optional port, for `network.hosts`.
pub(crate) const NETWORK_HOST_PATTERN: &str = r"^(\*\.)?([A-Za-z0-9-]+\.)*[A-Za-z0-9-]+(:[0-9]{1,5})?$";
pub(crate) const CLI_ARG_PATTERN: &str = r"^[A-Za-z0-9][A-Za-z0-9_-]*$";
pub(crate) const CLI_SHORT_PATTERN: &str = r"^[A-Za-z0-9]$";
/// The characters of an SPDX expression: identifiers, `+`, `:`, parentheses, and `AND`, `OR`, `WITH`.
pub(crate) const SPDX_EXPRESSION_PATTERN: &str = r"^[A-Za-z0-9(]([A-Za-z0-9.+:() -]*[A-Za-z0-9+)])?$";
pub(crate) const REPO_PATTERN: &str = r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$";
pub(crate) const PROFILE_NAME_PATTERN: &str = r"^[a-z0-9][a-z0-9-]{0,39}$";
/// The name a plugin registers with Tauri, which pages call it by.
pub(crate) const PLUGIN_NAME_PATTERN: &str = r"^[a-z0-9]+(-[a-z0-9]+)*$";
pub(crate) const CRATE_PATTERN: &str = r"^[A-Za-z][A-Za-z0-9_-]*$";
/// A permission in a Tauri capability. Only Tauri's own have three parts.
pub(crate) const PERMISSION_PATTERN: &str = r"^(core:)?[A-Za-z0-9-]+:[A-Za-z0-9-]+$";
/// A feature in Android's `<uses-feature>`, such as `android.hardware.camera.any`.
pub(crate) const FEATURE_PATTERN: &str = r"^[A-Za-z][A-Za-z0-9_]*(\.[A-Za-z0-9_]+)+$";
pub(crate) const VARIABLE_PATTERN: &str = r"^[A-Za-z_][A-Za-z0-9_]{0,99}$";

static APP_ID: LazyLock<Regex> = LazyLock::new(|| re(APP_ID_PATTERN));
static MAJOR_MINOR: LazyLock<Regex> = LazyLock::new(|| re(MAJOR_MINOR_PATTERN));
static TEAM_ID: LazyLock<Regex> = LazyLock::new(|| re(TEAM_ID_PATTERN));
static APP_STORE_ID: LazyLock<Regex> = LazyLock::new(|| re(APP_STORE_ID_PATTERN));
static COLOR: LazyLock<Regex> = LazyLock::new(|| re(COLOR_PATTERN));
static SCHEME: LazyLock<Regex> = LazyLock::new(|| re(SCHEME_PATTERN));
static HOST: LazyLock<Regex> = LazyLock::new(|| re(HOST_PATTERN));
static NETWORK_HOST: LazyLock<Regex> = LazyLock::new(|| re(NETWORK_HOST_PATTERN));
static CLI_ARG: LazyLock<Regex> = LazyLock::new(|| re(CLI_ARG_PATTERN));
static CLI_SHORT: LazyLock<Regex> = LazyLock::new(|| re(CLI_SHORT_PATTERN));
static FEATURE: LazyLock<Regex> = LazyLock::new(|| re(FEATURE_PATTERN));
static SPDX_EXPRESSION: LazyLock<Regex> = LazyLock::new(|| re(SPDX_EXPRESSION_PATTERN));
/// A `${NAME}` variable in an `android.meta_data` value, filled in from the environment or `.env`.
pub(crate) static ENV_VARIABLE: LazyLock<Regex> = LazyLock::new(|| re(r"\$\{([A-Za-z_][A-Za-z0-9_]*)\}"));

/// The oldest Android API level Tauri runs on.
pub(crate) const LOWEST_MIN_SDK: u32 = 24;
/// androidx.core 1.17 and Tauri's Android libraries refuse to build against less (hardening run).
pub(crate) const LOWEST_COMPILE_SDK: u32 = 36;

/// The smallest window of the desktop app.
pub(crate) const LOWEST_WINDOW_WIDTH: u32 = 360;
pub(crate) const LOWEST_WINDOW_HEIGHT: u32 = 480;

/// Whether `url` is this machine: `localhost` or a loopback address.
pub(crate) fn is_local(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(domain)) => domain == "localhost",
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

/// Java's keywords, which Tauri's Android project refuses in an app ID, as in cargo-mobile2.
const JAVA_KEYWORDS: [&str; 53] = [
    "abstract",
    "assert",
    "boolean",
    "break",
    "byte",
    "case",
    "catch",
    "char",
    "class",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extends",
    "false",
    "final",
    "finally",
    "float",
    "for",
    "goto",
    "if",
    "implements",
    "import",
    "instanceof",
    "int",
    "interface",
    "long",
    "native",
    "new",
    "null",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "short",
    "static",
    "strictfp",
    "super",
    "switch",
    "synchronized",
    "this",
    "throw",
    "throws",
    "transient",
    "true",
    "try",
    "void",
    "volatile",
    "while",
];

/// Why `id` can't be an app's ID on iOS and Android, with one to use instead, or `None` when it can.
///
/// ```
/// let problem = lairport_config::app_id_problem("com.new.app").unwrap();
/// assert_eq!(problem, "`new` is a Java keyword, which Android rejects in app IDs; try `com.newapp.app`");
/// assert_eq!(lairport_config::app_id_problem("com.acme.receipts"), None);
/// ```
pub fn app_id_problem(id: &str) -> Option<String> {
    // Android rejects `-` and Tauri rejects `_`, so an ID that builds everywhere has neither.
    let plain = id.replace(['-', '_'], "");
    if !APP_ID.is_match(&plain) {
        return Some(
            "use reverse-DNS form with at least two segments, such as `com.acme.receipts`; each segment starts with a \
             letter and uses only letters and digits"
                .into(),
        );
    }
    let keyword = plain.split('.').find(|segment| JAVA_KEYWORDS.contains(segment));
    let segments = plain.split('.').map(|segment| match JAVA_KEYWORDS.contains(&segment) {
        true => format!("{segment}app"),
        false => segment.to_owned(),
    });
    let mut suggestion = segments.collect::<Vec<_>>().join(".");
    // Tauri looks at the end of the whole ID, so it refuses `com.acme.notjava` too.
    let reserved = ["java", "kotlin"].into_iter().find(|name| plain.ends_with(name));
    if reserved.is_some() {
        suggestion.push_str("app");
    }
    if plain != id {
        return Some(format!("Android rejects hyphens and Tauri rejects underscores in app IDs; try `{suggestion}`"));
    }
    if let Some(keyword) = keyword {
        return Some(format!("`{keyword}` is a Java keyword, which Android rejects in app IDs; try `{suggestion}`"));
    }
    reserved.map(|name| format!("Tauri rejects app IDs that end in `{name}`; try `{suggestion}`"))
}

impl Config {
    /// What works but needs attention, with the key it is about. Each message is a full sentence
    /// that ends with the fix. The app still builds, so these are no errors. They have no line,
    /// because the config doesn't keep the file. `commands` are the app's own, which may use what no
    /// plugin does.
    pub fn warnings(&self, commands: &[String]) -> Vec<Issue> {
        let mut warnings = Vec::new();
        if self.server.preview {
            warnings.push(Issue::new(
                "lairport_toml::opens_any_server",
                path("server.preview"),
                "`server.preview` lets this app open any server, over plain http too, and gives each one the user opens the app's plugins and commands. Remove it unless your app is for opening other servers.",
            ));
        }
        for (index, host) in self.server.allowed_hosts.iter().enumerate() {
            if covers(host, "accounts.google.com") {
                let message = format!(
                    "`{host}` in `server.allowed_hosts` keeps Google's sign-in page inside the app, where Google refuses it. Remove it, so that the page opens in the system browser, and send people back to the app with a deep link."
                );
                let at = path("server.allowed_hosts").index(index);
                warnings.push(Issue::new("lairport_toml::google_sign_in", at, message));
            }
        }
        if self.permissions.contacts.is_some() && commands.is_empty() && self.plugins.custom.is_empty() {
            warnings.push(Issue::new(
                "lairport_toml::unused_contacts",
                path("permissions.contacts"),
                "`permissions.contacts` asks for the user's contacts, but the app has no command or custom plugin that could read them. Remove it, because Google Play may ask why the app needs them.",
            ));
        }
        warnings.extend(self.navigation_issues());
        warnings.extend(self.native_screen_issues());
        warnings
    }
}

/// Whether `allowed`, a host or `*.` and a domain, matches `host`, as the app matches it.
fn covers(allowed: &str, host: &str) -> bool {
    let allowed = allowed.to_ascii_lowercase();
    match allowed.strip_prefix("*.") {
        Some(domain) => host.strip_suffix(domain).is_some_and(|sub| sub.ends_with('.')),
        None => allowed == host,
    }
}

/// Whether `url` names a user or a password. It reads the text, because a URL with another mistake
/// may not parse, and that error would repeat the password. A password may hold a `/`, `?` or `#`,
/// which ends the server's part: then what follows the `:` is no port, and an `@` comes later.
fn has_credentials(url: &str) -> bool {
    let after_scheme = url.split_once(':').map_or(url, |(_, rest)| rest);
    let server = after_scheme.trim_start_matches(['/', '\\']).split(['/', '\\', '?', '#']).next().unwrap_or_default();
    // An IPv6 address has colons of its own, in brackets.
    let after_address = server.rsplit(']').next().unwrap_or_default();
    let no_port = after_address.split_once(':').is_some_and(|(_, port)| port.parse::<u16>().is_err());
    server.contains('@') || (no_port && url.contains('@'))
}

/// Whether `url` may still hold a password when [`has_credentials`] can't tell, as in
/// `https://meir:12/cret@acme.com`, where `12` may be a port. No message may repeat such a URL.
fn may_have_credentials(url: &str) -> bool {
    let after_scheme = url.split_once(':').and_then(|(_, rest)| rest.strip_prefix("//")).unwrap_or(url);
    after_scheme.rsplit_once('@').is_some_and(|(before, _)| before.contains(':'))
}

/// `url`, or `key` in its place when the URL may hold a password.
fn shown<'a>(key: &'a str, url: &'a str) -> &'a str {
    if may_have_credentials(url) { key } else { url }
}

fn refuse_credentials(key: &str, invalid: &mut Report<'_>) {
    invalid(
        path(key),
        format!("`{key}` cannot hold a user name or password"),
        "has a user name or password",
        Some(
            "use the bare origin, such as `https://acme.com`; everything in lairport.toml ships inside the app".into(),
        ),
    );
}

/// Whether the file has a value for the key at `key`, or in it, that could not be read. A rule about
/// another key can't tell then what the file says here, so it doesn't report a problem.
fn lost(dropped: &[KeyPath], key: &KeyPath) -> bool {
    dropped.iter().any(|dropped| dropped.starts_with(key) || key.starts_with(dropped))
}

/// The rules that the values break. `dropped` has the keys that `config` was read without, because
/// the file has a problem in them already.
pub(crate) fn validate(config: &Config, dropped: &[KeyPath]) -> Vec<Issue> {
    let lost = |key: &KeyPath| lost(dropped, key);
    let mut issues = Vec::new();
    let mut invalid = |path: KeyPath, message: String, label: &str, help: Option<String>| {
        let mut issue = Issue::new("lairport_toml::invalid_value", path, message).label(label);
        issue.help = help;
        issues.push(issue);
    };

    let app = &config.app;
    let name_length = app.name.trim().chars().count();
    if name_length == 0 || app.name.chars().count() > 30 {
        invalid(
            path("app.name"),
            format!("`app.name` must be 1 to 30 characters, but it is {}", app.name.chars().count()),
            "invalid app name",
            Some("the App Store limits app names to 30 characters".into()),
        );
    }

    if let Some(description) = &app.description
        && (description.trim().is_empty() || description.contains(['\n', '\r']) || description.chars().count() > 80)
    {
        invalid(
            path("app.description"),
            "`app.description` must be one line of 1 to 80 characters".into(),
            "invalid description",
            Some("Linux shows it as a one-line summary under the app's name; put longer text on your website".into()),
        );
    }

    if let Some(license) = &app.license
        && !SPDX_EXPRESSION.is_match(license)
    {
        // Cargo once accepted `MIT/Apache-2.0`; SPDX spells it with `OR`.
        let help = if license.contains('/') {
            format!("try `{}`", license.split('/').map(str::trim).collect::<Vec<_>>().join(" OR "))
        } else {
            "use an identifier from https://spdx.org/licenses, such as `MIT` or `Apache-2.0 OR MIT`, or \
             `LicenseRef-Proprietary` for a closed-source app"
                .into()
        };
        invalid(
            path("app.license"),
            format!("`{license}` is not an SPDX license expression"),
            "invalid license",
            Some(help),
        );
    }

    if let Some(help) = app_id_problem(&app.id) {
        invalid(path("app.id"), format!("`{}` is not a valid app ID", app.id), "invalid app ID", Some(help));
    }

    check_version(&app.version, path("app.version"), &mut invalid);

    if let Some(minimum) = &app.minimum_version {
        let at = path("app.minimum_version");
        check_version(minimum, at.clone(), &mut invalid);
        if version_numbers(minimum).zip(version_numbers(&app.version)).is_some_and(|(minimum, app)| minimum > app)
            && !lost(&path("app.version"))
        {
            invalid(
                at,
                format!("`{minimum}` is newer than `app.version`, so no app could open your pages"),
                "newer than the app",
                Some(format!("set `minimum_version` to `{}` or lower", app.version)),
            );
        }
    }

    if !(1..=2_100_000_000).contains(&app.build) {
        invalid(
            path("app.build"),
            "`app.build` must be between 1 and 2100000000".into(),
            "out of range",
            Some("Google Play caps version codes at 2100000000".into()),
        );
    }

    validate_server(config, &mut invalid);

    let dev = &config.dev;
    if dev.host != "auto" && (dev.host.is_empty() || dev.host.contains("://") || dev.host.contains('/')) {
        invalid(
            path("dev.host"),
            format!("`{}` is not a host", dev.host),
            "expected an IP address or hostname",
            Some("use `auto` to pick this machine's LAN address, or an address such as `192.168.1.20`".into()),
        );
    }
    if let Some(text) = &dev.url {
        let shown = shown("dev.url", text);
        let fix = |url: &Url| match may_have_credentials(text) {
            true => "use the bare origin, such as `https://dev.acme.com`".into(),
            false => format!("set `url = \"{}\"` under [dev]", url.origin().ascii_serialization()),
        };
        match Url::parse(text) {
            _ if has_credentials(text) => refuse_credentials("dev.url", &mut invalid),
            Err(error) => invalid(
                path("dev.url"),
                format!("`{shown}` is not a URL: {error}"),
                "invalid URL",
                Some("use your tunnel's public address, such as `https://dev.acme.com`".into()),
            ),
            Ok(url) if url.scheme() != "https" || is_local(&url) => invalid(
                path("dev.url"),
                format!("`{shown}` must be a public https address"),
                "not a public https address",
                Some("use the address your tunnel gives this machine, such as `https://dev.acme.com`".into()),
            ),
            Ok(url) if url.path() != "/" || url.query().is_some() || url.fragment().is_some() => invalid(
                path("dev.url"),
                "`dev.url` must be an origin, without a path".into(),
                "has a path",
                Some(fix(&url)),
            ),
            Ok(_) => {}
        }
    }
    if dev.vite_port == 0 {
        invalid(path("dev.vite_port"), "`dev.vite_port` cannot be 0".into(), "invalid port", None);
    }
    if dev.port == Some(0) {
        invalid(path("dev.port"), "`dev.port` cannot be 0".into(), "invalid port", None);
    }
    if dev.port == Some(dev.vite_port) && !lost(&path("dev.vite_port")) {
        invalid(
            path("dev.vite_port"),
            "`dev.port` and `dev.vite_port` must differ".into(),
            "same port as the server",
            Some("Vite and the Laravel Rust server both listen during `lairport dev`".into()),
        );
    }

    let ios = &config.ios;
    match MAJOR_MINOR.captures(&ios.minimum_version) {
        Some(version)
            if (version[1].parse::<u32>().unwrap_or(0), version[2].parse::<u32>().unwrap_or(0)) >= (15, 0) => {}
        Some(_) => invalid(
            path("ios.minimum_version"),
            format!("iOS {} is older than Xcode can build for", ios.minimum_version),
            "below 15.0",
            Some("current Xcode builds for iOS 15.0 and later; use `15.0`".into()),
        ),
        None => invalid(
            path("ios.minimum_version"),
            format!("`{}` is not an iOS version", ios.minimum_version),
            "expected MAJOR.MINOR",
            Some("use a version such as `15.0`".into()),
        ),
    }
    if let Some(team_id) = &ios.team_id
        && !TEAM_ID.is_match(team_id)
    {
        invalid(
            path("ios.team_id"),
            format!("`{team_id}` is not an Apple team ID"),
            "expected 10 uppercase letters and digits",
            Some("find it under Membership details at https://developer.apple.com/account".into()),
        );
    }
    if let Some(id) = &ios.app_store_id
        && !APP_STORE_ID.is_match(id)
    {
        invalid(
            path("ios.app_store_id"),
            format!("`{id}` is not an App Store ID"),
            "expected digits only",
            Some("use only the digits, such as `123456789`, from App Information in App Store Connect".into()),
        );
    }

    if config.android.min_sdk < LOWEST_MIN_SDK {
        invalid(
            path("android.min_sdk"),
            format!("Android API {} is older than Tauri supports", config.android.min_sdk),
            "below 24",
            Some("Tauri v2 runs on Android 7.0 (API 24) and later".into()),
        );
    }

    let android = &config.android;
    let knows_min_sdk = !lost(&path("android.min_sdk"));
    if let Some(target) = android.target_sdk.filter(|&target| target < android.min_sdk && knows_min_sdk) {
        invalid(
            path("android.target_sdk"),
            format!("`android.target_sdk` is {target}, below `android.min_sdk` ({})", android.min_sdk),
            "below min_sdk",
            Some(format!("set it to at least {}, or remove it to use Tauri's", android.min_sdk)),
        );
    }
    let floor = android.target_sdk.unwrap_or(android.min_sdk).max(android.min_sdk);
    let from_target = android.target_sdk.is_some_and(|target| target >= android.min_sdk);
    if let Some(compile) = android.compile_sdk.filter(|&compile| compile < floor && (from_target || knows_min_sdk)) {
        let below = if from_target { "android.target_sdk" } else { "android.min_sdk" };
        invalid(
            path("android.compile_sdk"),
            format!("`android.compile_sdk` is {compile}, below `{below}` ({floor})"),
            "too low",
            Some(format!("set it to at least {floor}, or remove it to use Tauri's")),
        );
    } else if let Some(compile) = android.compile_sdk.filter(|&compile| compile < LOWEST_COMPILE_SDK) {
        invalid(
            path("android.compile_sdk"),
            format!("`android.compile_sdk` is {compile}, but Tauri and AndroidX need {LOWEST_COMPILE_SDK} or higher"),
            "too low",
            Some(format!("set it to {LOWEST_COMPILE_SDK}, or remove it to use Tauri's")),
        );
    }

    // Keys `lairport.toml` already sets elsewhere, so a second value can't silently win.
    let owned_keys = [
        ("CFBundleIdentifier", "app.id"),
        ("CFBundleShortVersionString", "app.version"),
        ("CFBundleVersion", "app.build"),
        ("CFBundleDisplayName", "app.name"),
        ("CFBundleName", "app.name"),
        ("MinimumOSVersion", "ios.minimum_version"),
        ("NSCameraUsageDescription", "permissions.camera"),
        ("NSMicrophoneUsageDescription", "permissions.microphone"),
        ("NSPhotoLibraryUsageDescription", "permissions.photos"),
        ("NSPhotoLibraryAddUsageDescription", "permissions.save_photos"),
        ("NSLocationWhenInUseUsageDescription", "permissions.location"),
        ("NSContactsUsageDescription", "permissions.contacts"),
        ("NSFaceIDUsageDescription", "permissions.biometrics"),
        ("NFCReaderUsageDescription", "permissions.nfc"),
    ];
    for key in config.ios.info_plist.keys() {
        if let Some((_, instead)) = owned_keys.iter().find(|(owned, _)| owned == key) {
            invalid(
                path("ios.info_plist").key(key),
                format!("`{key}` comes from `{instead}`"),
                "set elsewhere in lairport.toml",
                Some(format!("remove it here and set `{instead}` instead")),
            );
        }
    }

    for (key, value) in &config.ios.info_plist {
        if value.to_string().contains("${") {
            invalid(
                path("ios.info_plist").key(key),
                format!("`{key}` uses a `${{...}}` variable, which only `android.meta_data` fills in"),
                "not filled in",
                Some("Info.ios.plist is committed, so write the value itself here".into()),
            );
        }
    }
    check_list(
        &config.ios.info_plist,
        "ios.info_plist",
        "CFBundleURLTypes",
        "[{ CFBundleURLSchemes = [\"acme\"] }]",
        &mut invalid,
    );
    check_list(&config.ios.info_plist, "ios.info_plist", "UIBackgroundModes", "[\"fetch\"]", &mut invalid);
    validate_entitlements(config, &mut invalid);
    validate_privacy(config, dropped, &mut invalid);
    for (index, feature) in config.android.required_features.iter().enumerate() {
        if !FEATURE.is_match(feature) {
            invalid(
                path("android.required_features").index(index),
                format!("`{feature}` is not the name of an Android feature"),
                "invalid feature",
                Some("use the full name, such as `android.hardware.camera`".into()),
            );
        }
    }
    for (name, value) in &config.android.meta_data {
        if value.matches("${").count() != ENV_VARIABLE.find_iter(value).count() {
            invalid(
                path("android.meta_data").key(name),
                format!("`{value}` has a `${{` that is not a variable"),
                "invalid variable",
                Some("write it as `${NAME}`, with letters, digits, and `_` in the name".into()),
            );
        }
    }

    validate_desktop(config, dropped, &mut invalid);

    if !config.icon.source.to_lowercase().ends_with(".png") {
        invalid(
            path("icon.source"),
            "the app icon must be a PNG".into(),
            "not a .png file",
            Some("export a square 1024×1024 PNG".into()),
        );
    }

    for (key, color) in
        [("background", Some(&config.splash.background)), ("dark_background", config.splash.dark_background.as_ref())]
    {
        if let Some(color) = color
            && !COLOR.is_match(color)
        {
            invalid(
                path("splash").key(key),
                format!("`{color}` is not a color"),
                "expected #RRGGBB",
                Some("use six hex digits, such as `#0B0B0F`".into()),
            );
        }
    }

    for (index, scheme) in config.deep_links.schemes.iter().enumerate() {
        let at = path("deep_links.schemes").index(index);
        if scheme == "http" || scheme == "https" {
            invalid(
                at,
                format!("`{scheme}` cannot be a custom scheme"),
                "reserved scheme",
                Some("list web domains in `deep_links.hosts` instead".into()),
            );
        } else if !SCHEME.is_match(scheme) {
            let help = scheme.strip_suffix("://").map_or_else(
                || "use lowercase letters, digits, `+`, `-`, and `.`, starting with a letter".to_owned(),
                |bare| format!("write the scheme without `://`, as `{bare}`"),
            );
            invalid(at, format!("`{scheme}` is not a valid URL scheme"), "invalid scheme", Some(help));
        }
    }
    check_hosts(&config.deep_links.hosts, path("deep_links.hosts"), &mut invalid);
    for (index, fingerprint) in config.deep_links.android_fingerprints.iter().enumerate() {
        let pairs: Vec<&str> = fingerprint.split(':').collect();
        if pairs.len() != 32 || !pairs.iter().all(|pair| pair.len() == 2 && pair.chars().all(|c| c.is_ascii_hexdigit()))
        {
            invalid(
                path("deep_links.android_fingerprints").index(index),
                format!("`{fingerprint}` is not a SHA-256 fingerprint"),
                "invalid fingerprint",
                Some(
                    "copy the SHA-256 certificate fingerprint from Play Console: 32 hex pairs separated by `:`".into(),
                ),
            );
        }
    }

    let permissions = [
        ("camera", &config.permissions.camera),
        ("microphone", &config.permissions.microphone),
        ("photos", &config.permissions.photos),
        ("save_photos", &config.permissions.save_photos),
        ("location", &config.permissions.location),
        ("contacts", &config.permissions.contacts),
        ("biometrics", &config.permissions.biometrics),
        ("nfc", &config.permissions.nfc),
    ];
    for (key, reason) in permissions {
        if reason.as_ref().is_some_and(|reason| reason.trim().is_empty()) {
            invalid(
                path("permissions").key(key),
                format!("`permissions.{key}` needs a reason"),
                "empty reason",
                Some("App Review rejects empty permission prompts; say why the app needs it".into()),
            );
        }
    }

    for plugin in PLUGINS {
        let Some(required) = plugin.requires else { continue };
        if config.enabled_plugins().contains(&plugin)
            && !config.has_permission(required)
            && !lost(&path("permissions").key(required))
        {
            let example = if required == "notifications" {
                "notifications = true".to_owned()
            } else {
                format!("{required} = \"Why the app uses this.\"")
            };
            invalid(
                path("plugins").key(plugin.key),
                format!("the `{}` plugin needs `permissions.{required}`", plugin.key),
                "needs a permission",
                Some(format!("add `{example}` under [permissions]")),
            );
        }
    }

    if config.plugins.persisted_scope && !config.plugins.fs && !lost(&path("plugins.fs")) {
        invalid(
            path("plugins").key("persisted-scope"),
            "`persisted-scope` needs `fs`".into(),
            "needs another plugin",
            Some("add `fs = true` under [plugins]".into()),
        );
    }

    validate_tabs(config, &mut invalid);
    validate_menu(config, dropped, &mut invalid);
    validate_oauth(config, dropped, &mut invalid);
    validate_network(config, &mut invalid);
    validate_shell(config, &mut invalid);
    validate_cli(config, &mut invalid);
    validate_updater(config, dropped, &mut invalid);
    validate_cloud(config, dropped, &mut invalid);

    let may_have_native_rule = config.rules.iter().enumerate().any(|(index, rule)| {
        rule.presentation == Some(Presentation::Native) || lost(&path("rules").index(index).key("presentation"))
    });
    for (index, rule) in config.rules.iter().enumerate() {
        let at = path("rules").index(index);
        if let Some(version) = &rule.minimum_version {
            check_version(version, at.clone().key("minimum_version"), &mut invalid);
        }
        // Rules merge, so another rule may be the one that makes the page native.
        if rule.save_offline == Some(true) && !may_have_native_rule {
            invalid(
                at.clone().key("save_offline"),
                "`save_offline` needs a native screen".into(),
                "no rule is native",
                Some("add `presentation = \"native\"` to a rule, or remove `save_offline`".into()),
            );
        }
        if rule.patterns.is_empty() {
            invalid(
                at.clone().key("patterns"),
                "a rule needs at least one pattern".into(),
                "empty",
                Some("add a regular expression, such as `\"/edit$\"`".into()),
            );
        }
        for (pattern_index, pattern) in rule.patterns.iter().enumerate() {
            if let Err(reason) = compiles(pattern) {
                invalid(
                    at.clone().key("patterns").index(pattern_index),
                    format!("`{pattern}` is not a valid regular expression"),
                    &reason,
                    Some("use a regular expression that works on iOS and Android, such as `/edit$`".into()),
                );
            }
        }
    }

    let release = &config.release;
    if release.android_targets.is_empty() {
        invalid(
            path("release.android_targets"),
            "`release.android_targets` cannot be empty".into(),
            "no architectures",
            Some("use `[\"aarch64\", \"armv7\"]`, which covers nearly every phone on Google Play".into()),
        );
    }
    for (index, target) in release.android_targets.iter().enumerate() {
        if release.android_targets[..index].contains(target) {
            invalid(
                path("release.android_targets").index(index),
                format!("`{}` is listed twice", target.as_str()),
                "duplicate architecture",
                None,
            );
        }
    }
    for (index, group) in release.testflight_groups.iter().enumerate() {
        if group.trim().is_empty() {
            invalid(
                path("release.testflight_groups").index(index),
                "a TestFlight group name cannot be empty".into(),
                "empty group name",
                Some("use the group's name as it appears in App Store Connect".into()),
            );
        }
    }

    for (name, plugin) in config.custom_plugins() {
        validate_custom_plugin(name, plugin, dropped, &mut issues);
    }
    issues
}

/// Whether `pattern` is a regular expression, or else why not.
fn compiles(pattern: &str) -> Result<(), String> {
    Regex::new(pattern).map(drop).map_err(|error| {
        let detail = error.to_string();
        detail.lines().last().unwrap_or("invalid").trim().trim_start_matches("error: ").to_owned()
    })
}

type Report<'a> = dyn FnMut(KeyPath, String, &str, Option<String>) + 'a;

fn validate_custom_plugin(name: &str, plugin: &CustomPlugin, dropped: &[KeyPath], issues: &mut Vec<Issue>) {
    let entry = path("plugins.custom").key(name);
    let lost = |key: &KeyPath| lost(dropped, key);
    let complete = !lost(&entry);
    let table = format!("plugins.custom.{name}");
    if let Some(issue) = built_in(name, plugin, &entry).filter(|_| complete) {
        issues.push(issue);
        return;
    }
    let mut invalid = |at: KeyPath, message: String, label: &str, help: String| {
        issues.push(Issue::new("lairport_toml::invalid_value", at, message).label(label).help(help));
    };

    if !PLUGIN_NAME.is_match(name) {
        invalid(
            entry.clone(),
            format!("`{name}` is not a plugin name"),
            "invalid name",
            "use the plugin's own name, in lowercase letters, digits, and dashes, such as `hello`".into(),
        );
    }
    if let Some(crate_name) = plugin.crate_name.as_ref().filter(|name| !CRATE.is_match(name)) {
        invalid(
            entry.clone().key("crate"),
            format!("`{crate_name}` is not a crate name"),
            "invalid crate name",
            "copy the name from the plugin's own Cargo.toml, such as `tauri-plugin-hello`".into(),
        );
    }

    let sources = [&plugin.version, &plugin.path, &plugin.git].into_iter().flatten().count();
    if sources > 1 {
        invalid(
            entry.clone(),
            format!("`{table}` has more than one source"),
            "more than one source",
            "keep one of `version`, `path`, and `git`".into(),
        );
    }
    let keys = [
        ("version", &plugin.version, "=1.0.0"),
        ("path", &plugin.path, "plugins/hello"),
        ("git", &plugin.git, "https://github.com/acme/hello"),
        ("rev", &plugin.rev, "4f2a91c"),
        ("tag", &plugin.tag, "v1.0.0"),
    ];
    for (key, value, example) in keys {
        if value.as_ref().is_some_and(|value| value.trim().is_empty()) {
            invalid(
                entry.clone().key(key),
                format!("`{table}.{key}` is empty"),
                "no value",
                format!("write it, such as `{key} = \"{example}\"`, or remove the line"),
            );
        }
    }
    match (&plugin.git, &plugin.rev, &plugin.tag) {
        // An empty address is the problem to fix first.
        (Some(git), ..) if git.trim().is_empty() => {}
        (Some(_), None, None) if !lost(&entry.clone().key("rev")) && !lost(&entry.clone().key("tag")) => invalid(
            entry.clone().key("git"),
            format!("`{table}` follows a git branch, so builds can change by themselves"),
            "no commit or tag",
            "add `rev = \"<commit>\"` or `tag = \"<tag>\"`".into(),
        ),
        (Some(_), Some(_), Some(_)) => invalid(
            entry.clone().key("tag"),
            format!("`{table}` has both a commit and a tag"),
            "second version",
            "keep one of `rev` and `tag`".into(),
        ),
        (None, rev, tag) if (rev.is_some() || tag.is_some()) && !lost(&entry.clone().key("git")) => {
            let key = if rev.is_some() { "rev" } else { "tag" };
            invalid(
                entry.clone().key(key),
                format!("`{table}.{key}` needs `git`"),
                "no repository",
                "add `git` with the address of the plugin's repository, or remove this line".into(),
            );
        }
        _ => {}
    }

    let no_source = sources == 0 && complete;
    if no_source && (plugin.crate_name.is_some() || !plugin.features.is_empty()) {
        invalid(
            entry.clone(),
            format!("`{table}` doesn't say where its crate comes from"),
            "no source",
            "add `version = \"=1.0.0\"`, `path = \"plugins/hello\"`, or `git` with a `rev`".into(),
        );
    } else if no_source && plugin.init.is_none() && plugin.permissions.is_empty() && plugin.config.is_empty() {
        invalid(
            entry.clone(),
            format!("`{table}` does nothing"),
            "nothing to install or allow",
            format!("add the crate's `version`, or a permission, such as `permissions = [\"{name}:default\"]`"),
        );
    }
    if plugin.init.as_ref().is_some_and(|init| init.trim().is_empty()) {
        invalid(
            entry.clone().key("init"),
            format!("`{table}.init` is empty"),
            "no code",
            "write the Rust code that builds the plugin, or remove the line to use the crate's `init()`".into(),
        );
    }
    if plugin.platforms.is_empty() {
        invalid(
            entry.clone().key("platforms"),
            format!("`{table}` runs on no system"),
            "no systems",
            "list its systems, such as `[\"ios\", \"android\"]`, or remove the line for both phones".into(),
        );
    }
    for (index, permission) in plugin.permissions.iter().enumerate() {
        let identifier = permission.identifier();
        // Tauri names a permission by the plugin, not by its crate.
        if !PERMISSION.is_match(identifier) || identifier.starts_with("tauri-plugin-") {
            invalid(
                entry.clone().key("permissions").index(index),
                format!("`{identifier}` is not a permission"),
                "invalid permission",
                format!("write it as `<plugin>:<name>`, such as `{name}:default`"),
            );
        }
    }
}

/// The problem with a custom plugin that Lairport already has: a second copy would replace the
/// first, without its guard, or stop the app from building. An entry can't have the key of one
/// either, because pages ask for both by that name.
fn built_in(name: &str, plugin: &CustomPlugin, entry: &KeyPath) -> Option<Issue> {
    let package = plugin.package(name);
    let same_crate = |crate_name: &str| package.as_ref().is_some_and(|own| own.replace('_', "-") == crate_name);
    // Tauri keeps one plugin of each name, and its own crates are named after theirs, such as
    // `notifications`, which `push-notifications` turns on. Permissions alone replace nothing.
    let registers = package.is_some() || plugin.init.is_some();
    let same_name =
        |crate_name: &str| registers && crate_name.strip_prefix("tauri-plugin-").is_some_and(|own| own == name);
    let same = |crate_name: &str| same_crate(crate_name) || same_name(crate_name);
    // The crate when it's the same one, or else the name.
    let clash = |crate_name: &str| package.clone().filter(|_| same_crate(crate_name)).unwrap_or_else(|| name.into());
    let known = PLUGINS.iter().find(|known| known.key == name || same(known.crate_name));
    let (what, help) = if let Some(known) = known {
        let help = if package.is_none() && plugin.init.is_none() {
            format!("to only add permissions, give the entry another name, such as `[plugins.custom.{name}-extras]`")
        } else if ALWAYS_ON.contains(&known.key) {
            "remove this entry; every app has the plugin".into()
        } else if !same(known.crate_name) {
            // Lairport's own has another name in Tauri, so the app can have both.
            let own = package.as_ref().map(|own| format!(", with `crate = \"{own}\"`")).unwrap_or_default();
            format!(
                "set `{name} = true` under [plugins] for Lairport's plugin, or rename this entry, such as to \
                 `[plugins.custom.my-{name}]`{own}"
            )
        } else {
            format!("set `{} = true` under [plugins]", known.key)
        };
        (if known.key == name { name.to_owned() } else { clash(known.crate_name) }, help)
    } else if let Some(crate_name) = ALWAYS_ON_DESKTOP.iter().find(|crate_name| same(crate_name)) {
        (clash(crate_name), "remove this entry; every desktop app has the plugin".into())
    } else if name == "lairport" || name.starts_with("lairport-") {
        (name.to_owned(), "names that start with `lairport` are Lairport's own; choose another".into())
    } else {
        return None;
    };
    let message = format!("`{what}` is built in, so it can't be a custom plugin");
    Some(Issue::new("lairport_toml::plugin_built_in", entry.clone(), message).label("built in").help(help))
}

/// Refuses what Tauri's own check would, and a suffix, which the App Store doesn't take.
fn check_version(version: &str, at: KeyPath, invalid: &mut Report<'_>) {
    let is_plain = |version: &str| Version::parse(version).is_ok_and(|v| v.pre.is_empty() && v.build.is_empty());
    if is_plain(version) {
        return;
    }
    // A date such as `2026.01.05`.
    let parts = version.split('.').map(|part| match part.trim_start_matches('0') {
        "" if !part.is_empty() => "0",
        number => number,
    });
    let without_zeros = parts.collect::<Vec<_>>().join(".");
    let help = match is_plain(&without_zeros) {
        true => format!("use `{without_zeros}`"),
        false => "use three numbers, such as `1.2.0`".into(),
    };
    invalid(at, format!("`{version}` is not a version"), "expected MAJOR.MINOR.PATCH", Some(help));
}

fn validate_server(config: &Config, invalid: &mut Report<'_>) {
    let server = &config.server;
    let shown_url = shown("server.url", &server.url);
    match Url::parse(&server.url) {
        _ if has_credentials(&server.url) => refuse_credentials("server.url", invalid),
        Err(error) => invalid(
            path("server.url"),
            format!("`{shown_url}` is not a URL: {error}"),
            "invalid URL",
            Some("use the full URL of your production app, such as `https://acme.com`".into()),
        ),
        Ok(url) => {
            if url.scheme() != "https" && !(url.scheme() == "http" && is_local(&url)) {
                let help = if url.scheme() == "http" {
                    "iOS App Transport Security blocks plain HTTP; serve the app over https".to_owned()
                } else {
                    "use an https URL".to_owned()
                };
                invalid(path("server.url"), format!("`{shown_url}` must use https"), "not https", Some(help));
            } else if url.path() != "/" || url.query().is_some() || url.fragment().is_some() {
                invalid(
                    path("server.url"),
                    "`server.url` must be the app's origin, without a path".into(),
                    "has a path",
                    Some(match may_have_credentials(&server.url) {
                        true => "use the bare origin, such as `https://acme.com`".into(),
                        false => format!(
                            "set `url = \"{}\"` and `start_path = \"{}\"`",
                            url.origin().ascii_serialization(),
                            &url[url::Position::BeforePath..]
                        ),
                    }),
                );
            }
        }
    }

    if let Some(text) = &server.next_url {
        let at = path("server.next_url");
        let shown = shown("server.next_url", text);
        match Url::parse(text) {
            _ if has_credentials(text) => refuse_credentials("server.next_url", invalid),
            Err(error) => invalid(
                at,
                format!("`{shown}` is not a URL: {error}"),
                "invalid URL",
                Some("use the full address, such as `https://acme.io`".into()),
            ),
            Ok(url) if url.scheme() != "https" => invalid(
                at,
                format!("`{shown}` must use https"),
                "not https",
                Some("use an https URL, such as `https://acme.io`".into()),
            ),
            Ok(url) if url.path() != "/" || url.query().is_some() || url.fragment().is_some() => invalid(
                at,
                "`server.next_url` must be an origin, without a path".into(),
                "has a path",
                Some(match may_have_credentials(text) {
                    true => "use the bare origin, such as `https://acme.io`".into(),
                    false => format!("set `next_url = \"{}\"`", url.origin().ascii_serialization()),
                }),
            ),
            Ok(url) if Url::parse(&server.url).is_ok_and(|now| now.origin() == url.origin()) => invalid(
                at,
                "`next_url` has the same address as `url`".into(),
                "the same address",
                Some("remove `next_url`, or set it to the new address".into()),
            ),
            Ok(_) => {}
        }
    }

    if !server.start_path.starts_with('/') {
        invalid(
            path("server.start_path"),
            format!("`{}` must start with `/`", server.start_path),
            "not an absolute path",
            Some(format!("use `/{}`", server.start_path)),
        );
    }

    check_hosts(&server.allowed_hosts, path("server.allowed_hosts"), invalid);
}

fn check_hosts(hosts: &[String], at: KeyPath, invalid: &mut Report<'_>) {
    for (index, host) in hosts.iter().enumerate() {
        if HOST.is_match(host) {
            continue;
        }
        let bare = Url::parse(host).ok().and_then(|url| url.host_str().map(str::to_owned));
        let help = match bare {
            Some(bare) => format!("list the host only, as `{bare}`"),
            None => "use a hostname such as `auth.acme.com`, or `*.acme.com` for every subdomain".into(),
        };
        invalid(at.clone().index(index), format!("`{host}` is not a hostname"), "invalid host", Some(help));
    }
}

/// Refuses a single value for `key`, which Apple reads as a list and Lairport adds its own values
/// to. `example` is a list in TOML.
fn check_list(entries: &BTreeMap<String, Value>, table: &str, key: &str, example: &str, invalid: &mut Report<'_>) {
    if entries.get(key).is_none_or(Value::is_array) {
        return;
    }
    let name = if key.contains('.') { format!("\"{key}\"") } else { key.to_owned() };
    invalid(
        path(table).key(key),
        format!("`{key}` must be a list"),
        "not a list",
        Some(format!("write it as `{name} = {example}`")),
    );
}

const ASSOCIATED_DOMAINS: &str = "com.apple.developer.associated-domains";

fn validate_entitlements(config: &Config, invalid: &mut Report<'_>) {
    let entitlements = &config.ios.entitlements;
    check_list(entitlements, "ios.entitlements", ASSOCIATED_DOMAINS, "[\"webcredentials:acme.com\"]", invalid);
    for (key, values) in PLUGINS.iter().flat_map(|plugin| plugin.entitlements) {
        check_list(entitlements, "ios.entitlements", key, &format!("{values:?}"), invalid);
    }
    for (key, value) in &config.ios.entitlements {
        let at = path("ios.entitlements").key(key);
        let owner = match key.as_str() {
            "aps-environment" if config.plugins.push_notifications => Some("`plugins.push-notifications`"),
            "application-identifier" | "com.apple.developer.team-identifier" => Some("signing"),
            _ => None,
        };
        if let Some(owner) = owner {
            invalid(
                at.clone(),
                format!("`{key}` comes from {owner}"),
                "set elsewhere",
                Some("remove it here; Lairport and Xcode fill it in".into()),
            );
        }
        if value.to_string().contains("${") {
            invalid(
                at.clone(),
                format!("`{key}` uses a `${{...}}` variable, which only `android.meta_data` fills in"),
                "not filled in",
                Some("write the value itself here".into()),
            );
        }
        if key == ASSOCIATED_DOMAINS {
            let domains = match value {
                Value::Array(domains) => {
                    domains.iter().enumerate().map(|(index, domain)| (at.clone().index(index), domain)).collect()
                }
                single => vec![(at.clone(), single)],
            };
            for (at, domain) in domains {
                let Some(domain) = domain.as_str() else { continue };
                if let Some(host) = domain.strip_prefix("applinks:") {
                    let host = host.split('?').next().unwrap_or(host);
                    invalid(
                        at,
                        format!("`{domain}` comes from `deep_links.hosts`"),
                        "set elsewhere in lairport.toml",
                        Some(format!(
                            "remove it here and add `{host}` to `deep_links.hosts`; `webcredentials:` entries may stay"
                        )),
                    );
                }
            }
        }
    }
}

/// What Apple's names start with in a privacy manifest. `[ios.privacy]` leaves these out.
pub(crate) const ACCESSED_API_PREFIX: &str = "NSPrivacyAccessedAPICategory";
pub(crate) const DATA_TYPE_PREFIX: &str = "NSPrivacyCollectedDataType";
pub(crate) const PURPOSE_PREFIX: &str = "NSPrivacyCollectedDataTypePurpose";

/// Apple's categories of APIs that need a reason, with the reasons an app may give. `0A2A.1` and
/// `C56D.1` are missing because Apple accepts them only from SDKs.
const ACCESSED_APIS: [(&str, &[&str]); 5] = [
    ("FileTimestamp", &["DDA9.1", "C617.1", "3B52.1"]),
    ("SystemBootTime", &["35F9.1", "8FFB.1", "3D61.1"]),
    ("DiskSpace", &["85F4.1", "E174.1", "7D9E.1", "B728.1"]),
    ("ActiveKeyboards", &["3EC4.1", "54BD.1"]),
    ("UserDefaults", &["CA92.1", "1C8F.1", "AC6B.1"]),
];

/// Apple's data types, spelled as Apple spells them.
const DATA_TYPES: [&str; 35] = [
    "Name",
    "EmailAddress",
    "PhoneNumber",
    "PhysicalAddress",
    "OtherUserContactInfo",
    "Health",
    "Fitness",
    "PaymentInfo",
    "CreditInfo",
    "OtherFinancialInfo",
    "PreciseLocation",
    "CoarseLocation",
    "SensitiveInfo",
    "Contacts",
    "EmailsOrTextMessages",
    "PhotosorVideos",
    "AudioData",
    "GameplayContent",
    "CustomerSupport",
    "OtherUserContent",
    "BrowsingHistory",
    "SearchHistory",
    "UserID",
    "DeviceID",
    "PurchaseHistory",
    "ProductInteraction",
    "AdvertisingData",
    "OtherUsageData",
    "CrashData",
    "PerformanceData",
    "OtherDiagnosticData",
    "EnvironmentScanning",
    "Hands",
    "Head",
    "OtherDataTypes",
];

const PURPOSES: [&str; 6] = [
    "ThirdPartyAdvertising",
    "DeveloperAdvertising",
    "Analytics",
    "ProductPersonalization",
    "AppFunctionality",
    "Other",
];

fn validate_privacy(config: &Config, dropped: &[KeyPath], invalid: &mut Report<'_>) {
    let privacy = &config.ios.privacy;
    let tracking_is_off = !privacy.tracking && !lost(dropped, &path("ios.privacy.tracking"));
    if privacy.tracking && privacy.tracking_domains.is_empty() && !lost(dropped, &path("ios.privacy.tracking_domains"))
    {
        invalid(
            path("ios.privacy.tracking"),
            "`ios.privacy.tracking` needs at least one domain in `ios.privacy.tracking_domains`".into(),
            "no tracking domains",
            Some("add the domains your app tracks with, such as `tracking_domains = [\"ads.acme.com\"]`".into()),
        );
    }
    if tracking_is_off && !privacy.tracking_domains.is_empty() {
        invalid(
            path("ios.privacy.tracking_domains"),
            "`ios.privacy.tracking_domains` needs `ios.privacy.tracking = true`".into(),
            "tracking is off",
            Some("add `tracking = true` under [ios.privacy], or remove the domains".into()),
        );
    }
    // Apple documents no wildcard here, unlike for the hosts that `check_hosts` takes.
    let is_domain = |domain: &str| HOST.is_match(domain) && !domain.starts_with("*.");
    for (index, domain) in privacy.tracking_domains.iter().enumerate() {
        if is_domain(domain) {
            continue;
        }
        let bare = Url::parse(domain).ok().and_then(|url| url.host_str().map(str::to_owned));
        let help = match bare.filter(|bare| is_domain(bare)) {
            Some(bare) => format!("list the domain only, as `{bare}`"),
            None => "use a domain such as `ads.acme.com`, without a scheme, port, path, or `*`".into(),
        };
        invalid(
            path("ios.privacy.tracking_domains").index(index),
            format!("`{domain}` is not a domain"),
            "invalid domain",
            Some(help),
        );
    }

    let categories = ACCESSED_APIS.map(|(category, _)| category);
    for (category, reasons) in &privacy.accessed_apis {
        let at = path("ios.privacy.accessed_apis").key(category);
        let Some((_, known)) = ACCESSED_APIS.iter().find(|(name, _)| name == category) else {
            invalid(
                at,
                format!("`{category}` is not a required-reason API category"),
                "unknown category",
                Some(closest_or_all(category, ACCESSED_API_PREFIX, &categories)),
            );
            continue;
        };
        if reasons.is_empty() {
            invalid(
                at.clone(),
                format!("`{category}` needs at least one reason"),
                "no reason",
                Some(format!("use one of {}", quoted(known))),
            );
        }
        for (index, reason) in reasons.iter().enumerate() {
            if !known.contains(&reason.as_str()) {
                invalid(
                    at.clone().index(index),
                    format!("`{reason}` is not a reason for `{category}`"),
                    "unknown reason",
                    Some(format!("use one of {}", quoted(known))),
                );
            }
        }
    }

    for (index, data) in privacy.collected_data.iter().enumerate() {
        let at = path("ios.privacy.collected_data").index(index);
        if !DATA_TYPES.contains(&data.kind.as_str()) {
            invalid(
                at.clone().key("type"),
                format!("`{}` is not a data type Apple knows", data.kind),
                "unknown data type",
                Some(closest_or_all(&data.kind, DATA_TYPE_PREFIX, &DATA_TYPES)),
            );
        }
        if data.tracking && tracking_is_off {
            invalid(
                at.clone().key("tracking"),
                format!("`{}` tracks people, which needs `ios.privacy.tracking = true`", data.kind),
                "tracking is off",
                Some("add `tracking = true` under [ios.privacy], or remove it here".into()),
            );
        }
        if data.purposes.is_empty() {
            invalid(
                at.clone().key("purposes"),
                format!("`{}` needs at least one purpose", data.kind),
                "no purpose",
                Some(format!("use one of {}", quoted(&PURPOSES))),
            );
        }
        for (purpose_index, purpose) in data.purposes.iter().enumerate() {
            if !PURPOSES.contains(&purpose.as_str()) {
                invalid(
                    at.clone().key("purposes").index(purpose_index),
                    format!("`{purpose}` is not a purpose Apple knows"),
                    "unknown purpose",
                    Some(closest_or_all(purpose, PURPOSE_PREFIX, &PURPOSES)),
                );
            }
        }
    }
}

/// The closest of Apple's names to `name`, which may still have Apple's prefix, or all of them.
fn closest_or_all(name: &str, prefix: &str, known: &[&str]) -> String {
    match closest(name.strip_prefix(prefix).unwrap_or(name), known.iter().copied()) {
        Some(suggestion) => format!("did you mean `{suggestion}`?"),
        None => format!("use one of {}", quoted(known)),
    }
}

fn quoted(names: &[&str]) -> String {
    names.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ")
}

fn validate_desktop(config: &Config, dropped: &[KeyPath], invalid: &mut Report<'_>) {
    let desktop = &config.desktop;
    for (key, size, lowest) in
        [("width", desktop.width, LOWEST_WINDOW_WIDTH), ("height", desktop.height, LOWEST_WINDOW_HEIGHT)]
    {
        if size < lowest {
            invalid(
                path("desktop").key(key),
                format!("`desktop.{key}` must be at least {lowest}"),
                "too small",
                Some("the page needs that much room".into()),
            );
        }
    }

    let windows = &desktop.windows;
    if let Some(thumbprint) = &windows.certificate_thumbprint
        && !(thumbprint.len() == 40 && thumbprint.bytes().all(|byte| byte.is_ascii_hexdigit()))
    {
        invalid(
            path("desktop.windows.certificate_thumbprint"),
            format!("`{thumbprint}` is not a certificate's SHA-1 thumbprint"),
            "invalid thumbprint",
            Some("use the 40 hexadecimal digits in the certificate's details, without spaces".into()),
        );
    }
    let no_certificate =
        windows.certificate_thumbprint.is_none() && !lost(dropped, &path("desktop.windows.certificate_thumbprint"));
    if windows.timestamp_url.is_some() && no_certificate {
        let help = if windows.sign_command.is_some() {
            "remove it, and name the timestamp server in the arguments of `sign_command`"
        } else {
            "add `certificate_thumbprint`, or remove `timestamp_url`"
        };
        invalid(
            path("desktop.windows.timestamp_url"),
            "`desktop.windows.timestamp_url` needs `certificate_thumbprint`".into(),
            "no certificate",
            Some(help.into()),
        );
    }

    let Some(command) = &windows.sign_command else { return };
    let at = path("desktop.windows.sign_command");
    if windows.certificate_thumbprint.is_some() {
        invalid(
            at.clone(),
            "`desktop.windows` has a certificate and a sign command".into(),
            "second way to sign",
            Some("keep one of them".into()),
        );
    }
    // Tauri replaces only an argument that is exactly `%1`, and never the program.
    if !command.iter().skip(1).any(|arg| arg == "%1") {
        invalid(
            at,
            "`desktop.windows.sign_command` never names the file to sign".into(),
            "no `%1`",
            Some("add `%1` where the file's path goes".into()),
        );
    }
}

fn validate_oauth(config: &Config, dropped: &[KeyPath], invalid: &mut Report<'_>) {
    if config.plugins.oauth && config.deep_links.schemes.is_empty() && !lost(dropped, &path("deep_links.schemes")) {
        invalid(
            path("plugins").key("oauth"),
            "the `oauth` plugin needs `deep_links.schemes`, for the provider to send people back to the app".into(),
            "no scheme to come back to",
            Some("add `schemes = [\"acme\"]` under [deep_links], with your app's own scheme".into()),
        );
    }
}

fn validate_network(config: &Config, invalid: &mut Report<'_>) {
    for (index, host) in config.network.hosts.iter().enumerate() {
        let at = path("network.hosts").index(index);
        if host == "*" {
            invalid(
                at,
                "`*` in `network.hosts` lets pages reach every server".into(),
                "every server",
                Some("name each host, such as `api.acme.com`".into()),
            );
            continue;
        }
        let port = host.split_once(':').map(|(_, port)| port);
        if NETWORK_HOST.is_match(host) && port.is_none_or(|port| port.parse::<u16>().is_ok_and(|port| port > 0)) {
            continue;
        }
        let bare = Url::parse(host).ok().and_then(|url| {
            let name = url.host_str()?;
            Some(url.port().map_or_else(|| name.to_owned(), |port| format!("{name}:{port}")))
        });
        let help = match bare {
            Some(bare) => format!("list the host only, as `{bare}`"),
            None => "use a hostname such as `api.acme.com`, `*.acme.dev` for every subdomain, or `api.acme.com:8443` \
                     for a port"
                .into(),
        };
        invalid(at, format!("`{host}` is not a hostname"), "invalid host", Some(help));
    }
}

/// Programs that run any code they are given, so a pattern can't limit what a page does with them.
const INTERPRETERS: [&str; 17] = [
    "sh",
    "bash",
    "zsh",
    "fish",
    "dash",
    "cmd",
    "powershell",
    "pwsh",
    "env",
    "sudo",
    "python",
    "pythonw",
    "node",
    "nodejs",
    "perl",
    "ruby",
    "osascript",
];

/// Whether `program` is one of [`INTERPRETERS`], also by its path, as `bash.exe`, or as `python3.12`.
fn is_interpreter(program: &str) -> bool {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program).trim().to_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    INTERPRETERS.contains(&name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.'))
}

fn validate_shell(config: &Config, invalid: &mut Report<'_>) {
    for (name, command) in &config.shell.commands {
        let at = path("shell.commands").key(name);
        let takes_text = command.args.iter().any(|arg| matches!(arg, ShellArg::Pattern { .. }));
        if command.program.trim().is_empty() {
            invalid(
                at.clone().key("program"),
                format!("`shell.commands.{name}` needs a program"),
                "no program",
                Some("name the program to run, such as `ffmpeg`".into()),
            );
        } else if takes_text && is_interpreter(&command.program) {
            invalid(
                at.clone().key("program"),
                format!("`{}` with a pattern runs any command a page sends", command.program),
                "runs any command",
                Some("set `program` to the tool itself, or give fixed `args`".into()),
            );
        }
        for (index, arg) in command.args.iter().enumerate() {
            let ShellArg::Pattern { pattern } = arg else { continue };
            // Alone first, so that a stray `)` can't close the group.
            if let Err(reason) = compiles(pattern).and_then(|()| compiles(&format!("^{}$", whole_argument(pattern)))) {
                invalid(
                    at.clone().key("args").index(index).key("pattern"),
                    format!("`{pattern}` is not a valid regular expression"),
                    &reason,
                    Some("patterns use Rust regex syntax: https://docs.rs/regex/#syntax".into()),
                );
            }
        }
    }
}

/// `pattern` as the `shell` plugin must get it to match a whole argument. The plugin adds only `^`
/// and `$`, which without a group leave each side of `a|b` open at one end.
pub(crate) fn whole_argument(pattern: &str) -> String {
    format!("(?:{pattern})")
}

/// The desktop app's argument for a link of `deep_links.schemes`. `@lairport/core` knows this name.
pub(crate) const DEEP_LINK_ARGUMENT: &str = "deep-link";

fn validate_cli(config: &Config, invalid: &mut Report<'_>) {
    // The app stops at launch when two options share a name, also with its own `--help` and `--version`.
    // `native.cli.matches()` leaves out `deep-link`, the argument for a link that opens the app.
    let mut names = HashSet::from(["help", "version", DEEP_LINK_ARGUMENT]);
    let mut shorts = HashSet::from(["h", "V"]);
    for (index, arg) in config.cli.args.iter().enumerate() {
        let at = path("cli.args").index(index);
        if !CLI_ARG.is_match(&arg.name) {
            invalid(
                at.clone().key("name"),
                format!("`{}` is not an option name", arg.name),
                "invalid name",
                Some(
                    "use letters, digits, and dashes, without the dashes in front, such as `open` for `--open`".into(),
                ),
            );
        } else if !names.insert(&arg.name) {
            let help = if arg.name == DEEP_LINK_ARGUMENT {
                "choose another name; Lairport uses this one for the link that opens the app"
            } else {
                "choose another name; every app has `--help` and `--version`"
            };
            invalid(
                at.clone().key("name"),
                format!("`--{}` is already an option", arg.name),
                "duplicate name",
                Some(help.into()),
            );
        }
        let Some(short) = &arg.short else { continue };
        if !CLI_SHORT.is_match(short) {
            invalid(
                at.clone().key("short"),
                format!("`{short}` is not one letter or digit"),
                "invalid short name",
                Some("use one letter or digit without the dash, such as `o` for `-o`".into()),
            );
        } else if !shorts.insert(short) {
            invalid(
                at.clone().key("short"),
                format!("`-{short}` is already an option"),
                "duplicate short name",
                Some("choose another letter; every app has `-h` and `-V`".into()),
            );
        }
    }
}

fn validate_updater(config: &Config, dropped: &[KeyPath], invalid: &mut Report<'_>) {
    let key = config.updater.public_key.as_deref().unwrap_or_default();
    if config.plugins.updater && key.trim().is_empty() && !lost(dropped, &path("updater.public_key")) {
        invalid(
            path("plugins").key("updater"),
            "the `updater` plugin needs `updater.public_key`".into(),
            "no key to check updates with",
            Some("run `lairport install updater`".into()),
        );
    }
    let Some(text) = &config.updater.url else { return };
    match Url::parse(text) {
        Err(error) => invalid(
            path("updater.url"),
            format!("`{text}` is not a URL: {error}"),
            "invalid URL",
            Some("use the full address, such as `https://acme.com/updates/{{target}}-{{arch}}.json`".into()),
        ),
        Ok(url) if url.scheme() != "https" && !(url.scheme() == "http" && is_local(&url)) => invalid(
            path("updater.url"),
            "`updater.url` must use https".into(),
            "not https",
            Some(
                "a release build refuses to update over plain http; set `updater.url` to an https address, or remove it \
                 to use `server.url`"
                    .into(),
            ),
        ),
        Ok(_) => {}
    }
}

/// Profiles Lairport Cloud builds without a `[profiles]` table: production is the file itself, and
/// `preview` is staging's name until 0.10.
const BUILT_IN_PROFILES: [&str; 4] = ["production", "development", "staging", "preview"];

/// The most patterns that `paths` or `ignore_paths` of an automation takes, and their characters
/// together: `MAX_PATHS` and `MAX_CHARACTERS` in Lairport Cloud's `paths.ts`.
pub(crate) const MOST_PATTERNS: usize = 100;
const MOST_PATTERN_CHARACTERS: usize = 10_000;

fn validate_cloud(config: &Config, dropped: &[KeyPath], invalid: &mut Report<'_>) {
    let lost = |key: &KeyPath| lost(dropped, key);
    let Some(cloud) = &config.cloud else { return };
    if !REPO.is_match(&cloud.repo) {
        let bare = cloud.repo.trim().trim_end_matches('/').trim_end_matches(".git");
        let bare = ["https://github.com/", "git@github.com:"].iter().find_map(|prefix| bare.strip_prefix(prefix));
        let help = match bare {
            Some(bare) if REPO.is_match(bare) => format!("try `{bare}`"),
            _ => "write it as `owner/name`, such as `acme/notes`".into(),
        };
        invalid(path("cloud.repo"), format!("`{}` is not a GitHub repo", cloud.repo), "invalid repo", Some(help));
    }
    if let Some(branch) = &cloud.branch
        && (branch.trim().is_empty() || branch.contains(char::is_whitespace) || branch.contains('*'))
    {
        invalid(
            path("cloud.branch"),
            format!("`{branch}` is not a branch name"),
            "invalid branch",
            Some("name one branch, such as `main`".into()),
        );
    }

    let mut names = HashSet::new();
    for (index, automation) in cloud.automations.iter().enumerate() {
        let at = path("cloud.automations").index(index);
        let name = automation.name.trim();
        if name.is_empty() || name.chars().count() > 100 {
            invalid(
                at.clone().key("name"),
                "an automation needs a name of 1 to 100 characters".into(),
                "invalid name",
                None,
            );
        } else if !names.insert(name) {
            invalid(
                at.clone().key("name"),
                format!("two automations are named `{name}`"),
                "duplicate name",
                Some("give each automation its own name".into()),
            );
        }
        if automation.branch.trim().is_empty() || automation.branch.contains(char::is_whitespace) {
            invalid(
                at.clone().key("branch"),
                format!("`{}` is not a branch name", automation.branch),
                "invalid branch",
                Some("name a branch, such as `main`, or a pattern, such as `release/*`".into()),
            );
        }
        if let Some(format) = &automation.format {
            let (known, valid): (&[&str], bool) = match automation.platform {
                AutomationPlatform::Android => (&["apk", "aab"], ["apk", "aab"].contains(&format.as_str())),
                AutomationPlatform::Desktop => (
                    &["linux", "windows", "linux,windows"],
                    !format.is_empty() && format.split(',').all(|each| ["linux", "windows"].contains(&each.trim())),
                ),
            };
            if !valid && !lost(&at.clone().key("platform")) {
                invalid(
                    at.clone().key("format"),
                    format!("`{format}` is not a format this automation builds"),
                    "invalid format",
                    Some(format!(
                        "use {}",
                        known.iter().map(|each| format!("`{each}`")).collect::<Vec<_>>().join(" or ")
                    )),
                );
            }
        }
        if let Some(profile) = &automation.profile
            && !BUILT_IN_PROFILES.contains(&profile.as_str())
            && !config.profiles.contains_key(profile)
            && !lost(&path("profiles").key(profile))
        {
            invalid(
                at.clone().key("profile"),
                format!("there is no profile named `{profile}`"),
                "unknown profile",
                Some(format!("add `[profiles.{profile}]` with the keys it changes")),
            );
        }
        // A development build picks its server on the phone, unless the file's own profile names one.
        let picks_server = automation.profile.as_deref() == Some("development")
            && !config
                .profiles
                .get("development")
                .is_some_and(|table| table.get("server").and_then(|server| server.get("url")).is_some())
            && !lost(&path("profiles.development.server.url"));
        if picks_server && automation.format.as_deref() == Some("aab") {
            invalid(
                at.clone().key("format"),
                "a development build picks its server on the phone, so it can't go to Google Play".into(),
                "development build for the stores",
                Some("use `format = \"apk\"`, or build the bundle with a profile that has its own server".into()),
            );
        }
        for (key, patterns) in [("paths", &automation.paths), ("ignore_paths", &automation.ignore_paths)] {
            for (index, pattern) in patterns.iter().flatten().enumerate() {
                if pattern.trim().is_empty() || pattern.starts_with('/') || pattern.split('/').any(|part| part == "..")
                {
                    invalid(
                        at.clone().key(key).index(index),
                        format!("`{pattern}` is not a path in the repository"),
                        "invalid path",
                        Some("write it from the repository's root, such as `apps/native/**`".into()),
                    );
                }
            }
            let patterns = patterns.as_deref().unwrap_or_default();
            // As JavaScript counts them there.
            let characters: usize = patterns.iter().map(|pattern| pattern.encode_utf16().count()).sum();
            let problem = if patterns.len() > MOST_PATTERNS {
                format!("`{key}` has {} patterns, and Lairport Cloud takes up to {MOST_PATTERNS}", patterns.len())
            } else if characters > MOST_PATTERN_CHARACTERS {
                format!(
                    "the patterns of `{key}` have {characters} characters together, and Lairport Cloud takes up to \
                     {MOST_PATTERN_CHARACTERS}"
                )
            } else {
                continue;
            };
            invalid(
                at.clone().key(key),
                problem,
                "too many paths",
                Some("use a pattern for a whole folder, such as `apps/native/**`".into()),
            );
        }
        if let Some(environment) = &automation.environment
            && !cloud.environments.contains_key(environment)
            && !lost(&path("cloud.environments").key(environment))
        {
            invalid(
                at.clone().key("environment"),
                format!("there is no environment named `{environment}`"),
                "unknown environment",
                Some(format!("add `[cloud.environments.{environment}]` with the names of its variables")),
            );
        }
    }

    for (name, environment) in &cloud.environments {
        let at = path("cloud.environments").key(name);
        if !PROFILE_NAME.is_match(name) {
            invalid(
                at.clone(),
                format!("`{name}` is not a valid environment name"),
                "invalid environment name",
                Some("use lowercase letters, digits, and dashes, such as `staging`".into()),
            );
        }
        let mut seen = HashSet::new();
        for (list, keys) in [("variables", &environment.variables), ("secrets", &environment.secrets)] {
            for (index, key) in keys.iter().enumerate() {
                let at = at.clone().key(list).index(index);
                if !VARIABLE.is_match(key) {
                    invalid(
                        at,
                        format!("`{key}` is not a variable name"),
                        "invalid name",
                        Some(
                            "use letters, digits, and underscores, not starting with a digit, such as `API_URL`".into(),
                        ),
                    );
                } else if RESERVED_VARIABLE.is_match(key) {
                    invalid(
                        at,
                        format!("`{key}` is set by the build itself"),
                        "reserved name",
                        Some("choose another name".into()),
                    );
                } else if !seen.insert(key.as_str()) {
                    invalid(
                        at,
                        format!("`{key}` is listed twice in `{name}`"),
                        "duplicate name",
                        Some("list each name once, as a variable or as a secret".into()),
                    );
                }
            }
        }
    }
}

static REPO: LazyLock<Regex> = LazyLock::new(|| re(REPO_PATTERN));
pub(crate) static PROFILE_NAME: LazyLock<Regex> = LazyLock::new(|| re(PROFILE_NAME_PATTERN));
static PLUGIN_NAME: LazyLock<Regex> = LazyLock::new(|| re(PLUGIN_NAME_PATTERN));
static CRATE: LazyLock<Regex> = LazyLock::new(|| re(CRATE_PATTERN));
static PERMISSION: LazyLock<Regex> = LazyLock::new(|| re(PERMISSION_PATTERN));
static VARIABLE: LazyLock<Regex> = LazyLock::new(|| re(VARIABLE_PATTERN));
/// Names a cloud build sets itself, or that its image depends on, as Lairport Cloud refuses them.
static RESERVED_VARIABLE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(LRM_|SCCACHE_|ANDROID_|NDK_|JAVA_|RUSTUP_|CARGO_|GRADLE_)|^(PATH|HOME|RUSTC_WRAPPER|CI)$"));

fn validate_menu(config: &Config, dropped: &[KeyPath], invalid: &mut Report<'_>) {
    if !config.menu.is_empty() && config.header.is_none() && !lost(dropped, &path("header")) {
        invalid(
            path("menu").index(0),
            "the menu opens from the native header, which is off".into(),
            "menu without a header",
            Some("add `[header]` to lairport.toml".into()),
        );
    }
    for (index, item) in config.menu.iter().enumerate() {
        let at = path("menu").index(index);
        if item.title.trim().is_empty() {
            invalid(at.clone().key("title"), "a menu link needs a title".into(), "empty title", None);
        }
        if !item.path.starts_with('/') {
            invalid(
                at.clone().key("path"),
                format!("menu path `{}` must start with `/`", item.path),
                "not an absolute path",
                Some(format!("use `/{}`", item.path)),
            );
        }
    }
}

fn validate_tabs(config: &Config, invalid: &mut Report<'_>) {
    let tabs = &config.tabs;
    if tabs.len() == 1 || tabs.len() > 5 {
        invalid(
            path("tabs").index(if tabs.len() == 1 { 0 } else { 5 }),
            format!("a tab bar needs 2 to 5 tabs, but lairport.toml has {}", tabs.len()),
            if tabs.len() == 1 { "only tab" } else { "sixth tab" },
            Some(if tabs.len() == 1 {
                "add another [[tabs]] entry, or remove the tab bar".into()
            } else {
                "iOS shows at most 5 tabs; move the rest into a page".into()
            }),
        );
    }

    let mut seen = HashSet::new();
    for (index, tab) in tabs.iter().enumerate() {
        let at = path("tabs").index(index);
        if tab.title.trim().is_empty() {
            invalid(at.clone().key("title"), "a tab needs a title".into(), "empty title", None);
        }
        if !tab.path.starts_with('/') {
            invalid(
                at.clone().key("path"),
                format!("tab path `{}` must start with `/`", tab.path),
                "not an absolute path",
                Some(format!("use `/{}`", tab.path)),
            );
        } else if let Some(segment) = tab.path.split('/').find(|segment| !route_segment(segment)) {
            let name: String = segment.chars().filter(|c| !matches!(c, '{' | '}')).collect();
            invalid(
                at.clone().key("path"),
                format!("`{segment}` in tab path `{}` isn't a route parameter", tab.path),
                "braces must wrap a whole segment",
                Some(format!("use `{{{name}}}` as its own segment, such as `/{{{name}}}/lists`")),
            );
        } else if !seen.insert(tab.path.as_str()) {
            invalid(
                at.clone().key("path"),
                format!("two tabs open `{}`", tab.path),
                "duplicate path",
                Some("each tab needs its own path".into()),
            );
        }
    }
}

/// Whether a path segment is plain text, or a whole `{name}` route parameter such as `{household}`.
fn route_segment(segment: &str) -> bool {
    match segment.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')) {
        Some(name) => !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
        None => !segment.contains(['{', '}']),
    }
}

use indoc::indoc;
use lairport_config::{
    ALWAYS_ON_DESKTOP, AndroidOverlay, AndroidTarget, Category, Config, ConfigError, DESKTOPS, EVERYWHERE, Issue,
    Maintainer, Os, PHONES, PLUGINS, PlayTrack, Presentation, ShellArg, TabIcon, app_id_problem, plugins_reference,
    unclosed_block,
};
use serde_json::json;

const FULL: &str = include_str!("full.toml");

const MINIMAL: &str = indoc! {r#"
    [app]
    name = "Acme"
    id = "com.acme.app"

    [server]
    url = "https://acme.com"
"#};

fn errors(source: &str) -> ConfigError {
    Config::parse(source, "lairport.toml").expect_err("expected lairport.toml to be invalid")
}

/// `(path, line, message, help)` for every issue, for compact assertions.
fn summary(error: &ConfigError) -> Vec<(String, Option<usize>, String, Option<String>)> {
    error
        .issues()
        .iter()
        .map(|issue| (issue.path(), issue.line(), issue.message().to_owned(), issue.help_text().map(str::to_owned)))
        .collect()
}

#[test]
fn a_minimal_config_fills_in_defaults() {
    let config = Config::parse(MINIMAL, "lairport.toml").unwrap();

    assert_eq!(config.app.version, "1.0.0");
    assert_eq!(config.app.build, 1);
    assert_eq!(config.server.start_path, "/");
    assert_eq!(config.dev.host, "auto");
    assert_eq!(config.dev.port, None);
    assert_eq!(config.dev.vite_port, 5173);
    assert_eq!(config.ios.minimum_version, "15.0");
    assert_eq!(config.android.min_sdk, 24);
    assert!(config.tabs.is_empty());
    assert_eq!(config.app.category, Category::Productivity);
    let bundle = &config.tauri_config()["bundle"];
    assert_eq!(bundle["category"], "productivity");
    assert_eq!(bundle.get("shortDescription"), None);
    assert_eq!(bundle.get("license"), None, "Linux packages say `unknown` rather than guess");

    // A server on this machine is no homepage for a package.
    let local = Config::parse(&MINIMAL.replace("https://acme.com", "http://localhost:8000"), "lairport.toml");
    assert_eq!(local.unwrap().tauri_config()["bundle"].get("homepage"), None);
}

#[test]
fn the_description_is_one_short_line_the_license_is_spdx_and_a_misspelled_category_gets_a_suggestion() {
    let long = "x".repeat(81);
    for description in [long.as_str(), "First line\\nsecond line", " "] {
        let error = errors(&MINIMAL.replace("id = ", &format!("description = \"{description}\"\nid = ")));
        assert_eq!(error.issues()[0].path(), "app.description", "{description}");
        assert_eq!(error.issues()[0].line(), Some(3));
    }
    let exactly_80 = MINIMAL.replace("id = ", &format!("description = \"{}\"\nid = ", "x".repeat(80)));
    assert!(Config::parse(&exactly_80, "lairport.toml").is_ok());

    for license in ["MIT License, 2026", "MIT\\n", " MIT", "MIT ", "", "GPL-3.0-or-later'"] {
        let error = errors(&MINIMAL.replace("id = ", &format!("license = \"{license}\"\nid = ")));
        assert_eq!(summary(&error)[0].0, "app.license", "{license}");
        assert_eq!(error.issues()[0].line(), Some(3));
    }
    let error = errors(&MINIMAL.replace("id = ", "license = \"MIT/Apache-2.0\"\nid = "));
    assert_eq!(error.issues()[0].help_text(), Some("try `MIT OR Apache-2.0`"));
    for license in ["MIT", "Apache-2.0 OR MIT", "(MIT AND BSD-3-Clause)", "GPL-2.0+", "LicenseRef-Proprietary"] {
        let config =
            Config::parse(&MINIMAL.replace("id = ", &format!("license = \"{license}\"\nid = ")), "lairport.toml");
        assert_eq!(config.unwrap().tauri_config()["bundle"]["license"], license);
    }

    let error = errors(&MINIMAL.replace("id = ", "category = \"finanse\"\nid = "));
    assert_eq!(error.issues()[0].line(), Some(3));
    assert_eq!(error.issues()[0].help_text(), Some("did you mean `finance`?"));
    let tool = Config::parse(&MINIMAL.replace("id = ", "category = \"developer-tool\"\nid = "), "lairport.toml");
    assert_eq!(tool.unwrap().app.category, Category::DeveloperTool);
}

#[test]
fn the_full_example_parses() {
    let config = Config::parse(FULL, "lairport.toml").unwrap();

    assert_eq!(config.app.build, 7);
    assert_eq!(config.tabs[1].icon, TabIcon::Settings);
    assert_eq!(config.rules[0].presentation, Some(Presentation::Modal));
    let native = Config::parse(
        &format!("{MINIMAL}\n[[rules]]\npatterns = [\"^/dashboard$\"]\npresentation = \"native\"\n"),
        "lairport.toml",
    )
    .unwrap();
    assert_eq!(native.rules[0].presentation, Some(Presentation::Native));
    assert_eq!(native.path_configuration()["rules"][1]["properties"]["presentation"], "native");
    // Both apps keep the presentation itself, so a native page isn't read as "not modal".
    assert!(native.ios_plugin().contains(r#"largeTitle: nil, presentation: "native", saveOffline: nil),"#));
    assert!(
        native
            .android_plugin()
            .contains(r#"Rule(listOfNotNull<Regex>(pattern("^/dashboard\$")), null, null, "native", null),"#)
    );
    // Presentations the apps can't show yet are refused rather than quietly opening as `push`.
    let external = Config::parse(
        &format!("{MINIMAL}\n[[rules]]\npatterns = [\"^/docs\"]\npresentation = \"external\"\n"),
        "lairport.toml",
    );
    assert!(external.is_err());
    let plugins: Vec<&str> = config.enabled_plugins().iter().map(|plugin| plugin.key).collect();
    assert_eq!(plugins, ["biometric", "deep-link", "dialog", "haptics", "opener", "os"]);
}

#[test]
fn every_unknown_key_is_reported_with_its_line_and_a_suggestion() {
    let error = errors(indoc! {r#"
        [app]
        name = "Acme"
        id = "com.acme.app"
        verison = "1.0.0"

        [server]
        url = "https://acme.com"

        [permission]
        camera = "Scan receipts."

        [[tabs]]
        title = "Home"
        path = "/"
        icon = "home"
        colour = "red"
    "#});

    assert_eq!(
        summary(&error),
        [
            ("app.verison".into(), Some(4), "unknown key `app.verison`".into(), Some("did you mean `version`?".into())),
            (
                "permission".into(),
                Some(9),
                "unknown key `permission`".into(),
                Some("did you mean `permissions`?".into())
            ),
            (
                "tabs[0].colour".into(),
                Some(16),
                "unknown key `tabs[0].colour`".into(),
                Some("valid keys here: title, path, icon, sf_symbol, material_icon".into())
            ),
            (
                "tabs[0]".into(),
                Some(12),
                "a tab bar needs 2 to 5 tabs, but lairport.toml has 1".into(),
                Some("add another [[tabs]] entry, or remove the tab bar".into())
            ),
        ]
    );
    assert_eq!(error.to_string(), "lairport.toml has 4 problems");
}

#[test]
fn release_settings_default_to_phones_and_the_internal_track() {
    let config = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert_eq!(config.release.android_targets, [AndroidTarget::Aarch64, AndroidTarget::Armv7]);
    assert_eq!(config.release.play_track, PlayTrack::Internal);

    let error = errors(&format!(
        "{MINIMAL}\n[release]\nandroid_targets = [\"aarch64\", \"aarch64\"]\ntestflight_groups = [\" \"]\n"
    ));
    assert_eq!(
        summary(&error).into_iter().map(|(path, line, message, _)| (path, line, message)).collect::<Vec<_>>(),
        [
            ("release.android_targets[1]".into(), Some(9), "`aarch64` is listed twice".into()),
            ("release.testflight_groups[0]".into(), Some(10), "a TestFlight group name cannot be empty".into()),
        ]
    );

    let error = errors(&format!("{MINIMAL}\n[release]\nplay_track = \"prod\"\n"));
    assert_eq!(error.issues()[0].line(), Some(9));
    assert_eq!(error.issues()[0].help_text(), Some("did you mean `production`?"));
}

#[test]
fn unknown_plugins_are_unknown_keys() {
    let error = errors(&format!("{MINIMAL}\n[plugins]\nhaptic = true\n"));

    assert_eq!(error.issues()[0].path(), "plugins.haptic");
    assert_eq!(error.issues()[0].help_text(), Some("did you mean `haptics`?"));
}

#[test]
fn syntax_errors_point_at_the_line() {
    let error = errors("[app]\nname = \"Acme\nid = \"x\"\n");

    assert_eq!(error.issues()[0].code(), "lairport_toml::syntax");
    assert_eq!(error.issues()[0].line(), Some(2));
}

#[test]
fn a_missing_required_key_is_reported() {
    let error = errors("[app]\nname = \"Acme\"\n\n[server]\nurl = \"https://acme.com\"\n");

    assert_eq!(error.issues()[0].code(), "lairport_toml::invalid_type");
    let missing = |path: &str, line, help: &str| (path.into(), line, format!("`{path}` is missing"), Some(help.into()));
    assert_eq!(summary(&error), [missing("app.id", Some(1), "add it, such as `id = \"com.acme.receipts\"`")]);

    // Each missing key is listed, and one that is only misspelled is listed once.
    let error = errors("[app]\nnme = \"Acme\"\n\n[[tabs]]\ntitle = \"Home\"\nicon = \"home\"\n");
    assert_eq!(
        summary(&error),
        [
            ("app.nme".into(), Some(2), "unknown key `app.nme`".into(), Some("did you mean `name`?".into())),
            missing("app.id", Some(1), "add it, such as `id = \"com.acme.receipts\"`"),
            missing("tabs[0].path", Some(4), "add it, such as `path = \"/dashboard\"`"),
            missing("server", None, "add `[server]` to lairport.toml"),
        ]
    );
}

#[test]
fn every_problem_is_reported_in_one_run() {
    let error = errors(indoc! {r##"
        [app]
        name = "Acme"
        id = "com.acme.app"
        version = 1.2

        [server]
        url = "https://acme.com"
        allowed_hosts = "auth.acme.com"

        [plugins]
        haptic = true

        [splash]
        background = "white"
    "##});

    assert_eq!(
        summary(&error),
        [
            (
                "app.version".into(),
                Some(4),
                "`app.version` must be text".into(),
                Some("write text in quotes, such as `version = \"1.0.0\"`".into())
            ),
            (
                "server.allowed_hosts".into(),
                Some(8),
                "`server.allowed_hosts` must be a list of text".into(),
                Some("write it as a list, as `allowed_hosts = [\"auth.acme.com\"]`".into())
            ),
            (
                "plugins.haptic".into(),
                Some(11),
                "unknown key `plugins.haptic`".into(),
                Some("did you mean `haptics`?".into())
            ),
            (
                "splash.background".into(),
                Some(14),
                "`white` is not a color".into(),
                Some("use six hex digits, such as `#0B0B0F`".into())
            ),
        ]
    );
}

#[test]
fn each_wrong_type_says_what_to_write() {
    let cases = [
        (
            "[dev]\nport = \"8000\"",
            "`dev.port` must be a whole number from 1 to 65535",
            "write it without quotes, as `port = 8000`",
        ),
        (
            "[dev]\nport = 70000",
            "`dev.port` must be a whole number from 1 to 65535",
            "use a whole number in that range, such as `port = 8000`",
        ),
        (
            "[android]\nmin_sdk = -1",
            "`android.min_sdk` must be a whole number of 24 or more",
            "use a whole number in that range, such as `min_sdk = 24`",
        ),
        (
            "[plugins]\nhaptics = \"yes\"",
            "`plugins.haptics` must be `true` or `false`",
            "use `haptics = true` or `haptics = false`, without quotes",
        ),
        (
            "[permissions]\ncamera = true",
            "`permissions.camera` must be text",
            "write text in quotes, such as `camera = \"Scan receipts to attach them to expenses.\"`",
        ),
        (
            "[server.allowed_hosts]",
            "`server.allowed_hosts` must be a list of text",
            "write a list in square brackets, such as `allowed_hosts = [\"auth.acme.com\"]`",
        ),
        (
            "[deep_links]\nschemes = [\"acme\", 5]",
            "`deep_links.schemes[1]` must be text",
            "write text in quotes, such as `\"acme\"`",
        ),
        (
            "[ios]\nminimum_version = 16.0",
            "`ios.minimum_version` must be text",
            "write it in quotes, as `minimum_version = \"16.0\"`",
        ),
        (
            "[deep_links]\nhosts = \"https://acme.com\"",
            "`deep_links.hosts` must be a list of text",
            "write a list in square brackets, such as `hosts = [\"acme.com\"]`",
        ),
        (
            "[desktop.windows]\nsign_command = \"sign %1\"",
            "`desktop.windows.sign_command` must be a list of text",
            "write a list in square brackets, such as `sign_command = [\"artifact-signing-cli\",\"-e\",\"https://eus.codesigning.azure.net\",\"-a\",\"acme\",\"-c\",\"acme-apps\",\"%1\"]`",
        ),
        ("[tabs]\ntitle = \"Home\"", "`tabs` must be a list of tables", "write each one under its own `[[tabs]]`"),
        (
            "[android.meta_data]\n\"com.acme.KEY\" = 5",
            "`android.meta_data.com.acme.KEY` must be text",
            "write it in quotes, as `\"com.acme.KEY\" = \"5\"`",
        ),
        (
            "[release]\nplay_track = 1",
            "`release.play_track` must be text",
            "use one of: internal, alpha, beta, production",
        ),
        (
            "[release]\nplay_track = \"zzz\"",
            "`release.play_track` can't be `zzz`",
            "use one of: internal, alpha, beta, production",
        ),
        ("[header]\ntitle = 1", "unknown key `header.title`", "`[header]` takes no keys; remove it"),
        (
            "[cloud]\nrepo = \"acme/notes\"\n[cloud.environments.qa]\nsecret = []",
            "unknown key `cloud.environments.qa.secret`",
            "did you mean `secrets`?",
        ),
        (
            "[profiles]\nstaging = 1",
            "`profiles.staging` must be a table",
            "write it as `[profiles.staging]`, on a line of its own",
        ),
    ];
    for (table, message, help) in cases {
        let issues = summary(&errors(&format!("{MINIMAL}\n{table}\n")));
        assert_eq!(issues.len(), 1, "{table}: {issues:#?}");
        assert_eq!((issues[0].2.as_str(), issues[0].3.as_deref()), (message, Some(help)), "{table}");
        assert!(issues[0].1.is_some(), "{table}");
    }

    // `header = true` is a table too, and needs no second error about the menu it opens.
    let error =
        errors(&format!("header = true\n{MINIMAL}\n[[menu]]\ntitle = \"Help\"\npath = \"/help\"\nicon = \"book\"\n"));
    let issues = summary(&error);
    assert_eq!(issues.len(), 1, "{issues:#?}");
    assert_eq!(issues[0].3.as_deref(), Some("write it as `[header]`, on a line of its own"));
}

#[test]
fn a_broken_key_brings_no_errors_about_the_keys_that_need_it() {
    // Each plugin has what it needs, in a key that can't be read.
    let error = errors(&format!(
        "{MINIMAL}\n[deep_links]\nscheme = [\"acme\"]\n\n[permissions]\ncamera = true\n\n\
         [plugins]\nbarcode-scanner = true\noauth = true\nbiometric = true\n"
    ));
    let paths: Vec<String> = error.issues().iter().map(|issue| issue.path()).collect();
    assert_eq!(paths, ["deep_links.scheme", "permissions.camera", "plugins.biometric"]);

    // None of these rules names the whole key that it needs.
    let cloud = "[cloud]\nrepo = \"acme/notes\"\n[[cloud.automations]]\nname = \"Builds\"\nbranch = \"main\"\n";
    for (table, broken) in [
        ("[[rules]]\npatterns = [\"/a\"]\npresentation = \"natve\"\nsave_offline = true", "rules[0].presentation"),
        ("[[rules]]\npatterns = [\"/a\"]\npresentaton = \"native\"\nsave_offline = true", "rules[0].presentaton"),
        ("[plugins]\nfs = \"yes\"\npersisted-scope = true", "plugins.fs"),
        (&format!("{cloud}platfrm = \"desktop\"\nformat = \"linux\""), "cloud.automations[0].platfrm"),
        (
            &format!(
                "{cloud}profile = \"development\"\nformat = \"aab\"\n\
                 [profiles.development]\nserver.url = 1"
            ),
            "profiles.development.server.url",
        ),
        ("[plugins.custom.hello]\ngit = \"https://github.com/acme/hello\"\nrev = 4", "plugins.custom.hello.rev"),
        ("[plugins.custom.hello]\ngit = 1\nrev = \"4f2a91c\"", "plugins.custom.hello.git"),
    ] {
        let issues = summary(&errors(&format!("{MINIMAL}\n{table}\n")));
        assert_eq!(issues.len(), 1, "{table}: {issues:#?}");
        assert_eq!(issues[0].0, broken);
    }

    // A rule that doesn't need the broken key still reports its problem.
    let error =
        errors(&format!("{MINIMAL}\n[plugins]\nfs = \"yes\"\n[[rules]]\npatterns = [\"/a\"]\nsave_offline = true\n"));
    let paths: Vec<String> = error.issues().iter().map(|issue| issue.path()).collect();
    assert_eq!(paths, ["plugins.fs", "rules[0].save_offline"]);

    // An automation's profile that can't be read is one problem, whichever profile is checked.
    let source = format!("{MINIMAL}\n{cloud}profile = \"qa\"\n[profiles]\nqa = 1\nbeta = {{ app.build = 2 }}\n");
    let issues = summary(&Config::parse_all(&source, "lairport.toml").unwrap_err());
    assert_eq!(issues.len(), 1, "{issues:#?}");
    assert_eq!(issues[0].0, "profiles.qa");
}

#[test]
fn wrong_types_in_a_profile_point_at_its_line() {
    let error = errors(&format!(
        "{MINIMAL}\n[profiles.staging]\napp.build = \"7\"\ntabs = [{{ title = \"Home\", path = \"/\" }}]\n"
    ));
    let issues = summary(&error);
    assert_eq!(issues.len(), 2, "{issues:#?}");
    assert_eq!((issues[0].0.as_str(), issues[0].1), ("profiles.staging.app.build", Some(9)));
    // A profile replaces the whole list, so its entries need every key.
    assert_eq!((issues[1].0.as_str(), issues[1].1), ("profiles.staging.tabs[0].icon", Some(10)));
}

#[test]
fn an_unknown_tab_icon_suggests_the_closest_one() {
    let error = errors(&format!("{MINIMAL}\n[[tabs]]\ntitle = \"Home\"\npath = \"/\"\nicon = \"hom\"\n"));

    assert_eq!(error.issues()[0].line(), Some(11));
    assert_eq!(error.issues()[0].help_text(), Some("did you mean `home`?"));
}

#[test]
fn every_broken_rule_is_reported_at_once() {
    let error = errors(indoc! {r#"
        [app]
        name = "Acme"
        id = "com.acme-corp.app"
        version = "1.0"

        [server]
        url = "http://acme.com/app"
        allowed_hosts = ["https://auth.acme.com"]

        [ios]
        minimum_version = "13.0"

        [plugins]
        biometric = true
        oauth = true
    "#});

    assert_eq!(
        summary(&error),
        [
            (
                "app.id".into(),
                Some(3),
                "`com.acme-corp.app` is not a valid app ID".into(),
                Some("Android rejects hyphens and Tauri rejects underscores in app IDs; try `com.acmecorp.app`".into())
            ),
            (
                "app.version".into(),
                Some(4),
                "`1.0` is not a version".into(),
                Some("use three numbers, such as `1.2.0`".into())
            ),
            (
                "server.url".into(),
                Some(7),
                "`http://acme.com/app` must use https".into(),
                Some("iOS App Transport Security blocks plain HTTP; serve the app over https".into())
            ),
            (
                "server.allowed_hosts[0]".into(),
                Some(8),
                "`https://auth.acme.com` is not a hostname".into(),
                Some("list the host only, as `auth.acme.com`".into())
            ),
            (
                "ios.minimum_version".into(),
                Some(11),
                "iOS 13.0 is older than Xcode can build for".into(),
                Some("current Xcode builds for iOS 15.0 and later; use `15.0`".into())
            ),
            (
                "plugins.biometric".into(),
                Some(14),
                "the `biometric` plugin needs `permissions.biometrics`".into(),
                Some("add `biometrics = \"Why the app uses this.\"` under [permissions]".into())
            ),
            (
                "plugins.oauth".into(),
                Some(15),
                "the `oauth` plugin needs `deep_links.schemes`, for the provider to send people back to the app".into(),
                Some("add `schemes = [\"acme\"]` under [deep_links], with your app's own scheme".into())
            ),
        ]
    );
}

#[test]
fn a_server_url_with_a_path_suggests_start_path() {
    let error = errors(&MINIMAL.replace("https://acme.com", "https://acme.com/app/home?x=1"));

    assert_eq!(
        error.issues()[0].help_text(),
        Some("set `url = \"https://acme.com\"` and `start_path = \"/app/home?x=1\"`")
    );
}

#[test]
fn a_url_with_credentials_is_refused() {
    let refused = |source: &str, profile: Option<&str>, at: &str| {
        let error = Config::parse_profile(source, "lairport.toml", profile).unwrap_err();
        let issue = &error.issues()[0];
        assert_eq!((error.issues().len(), issue.path().as_str()), (1, at), "{source}");
        let text = format!("{} {}", issue.message(), issue.help_text().unwrap());
        assert!(text.contains("cannot hold a user name or password"), "{text}");
        assert!(!text.contains("meir") && !text.contains("s3cret"), "{text}");
    };
    for url in [
        "https://meir:s3cret@acme.com",
        "https://meir@acme.com",
        "https://:s3cret@acme.com",
        // Broken in another way too, so the password can't come out in that message.
        "https://meir:s3cret@acme.com/app",
        "http://meir:s3cret@acme.com",
        "https://meir:s3cret@acme.com:99999",
        "https:meir:s3cret@acme.com",
        // A password with a character that ends the server's part of a URL.
        "https://meir:s3cret/x@acme.com",
        "https://meir:s3cret#x@acme.com",
        "https://meir:s3cret?x@acme.com",
        "https://meir:/s3cret@acme.com",
    ] {
        refused(&MINIMAL.replace("https://acme.com", url), None, "server.url");
        refused(&format!("{MINIMAL}\n[dev]\nurl = \"{url}\"\n"), None, "dev.url");
        let staging = format!("{MINIMAL}\n[profiles.staging]\nserver.url = \"{url}\"\ndev.url = \"https://a.dev\"\n");
        refused(&staging, Some("staging"), "profiles.staging.server.url");
    }
    let error = errors(&MINIMAL.replace("https://acme.com", "https://meir:s3cret@acme.com"));
    assert_eq!(error.issues()[0].message(), "`server.url` cannot hold a user name or password");
    assert_eq!(
        error.issues()[0].help_text(),
        Some("use the bare origin, such as `https://acme.com`; everything in lairport.toml ships inside the app")
    );

    // An `@` in the path is no user name.
    let error = errors(&MINIMAL.replace("https://acme.com", "https://acme.com/@meir"));
    assert_eq!(error.issues()[0].message(), "`server.url` must be the app's origin, without a path");
    assert_eq!(error.issues()[0].help_text(), Some("set `url = \"https://acme.com\"` and `start_path = \"/@meir\"`"));

    // `12` may be a port or the start of a password, so the message says neither.
    for (url, message) in [
        ("https://meir:12/s3cret@acme.com", "must be"),
        ("https://acme.com:8443/@meir", "must be"),
        ("https://[::1]:8443/@meir", "must be"),
        ("http://meir:12/s3cret@acme.com", "must"),
        ("https://:12/s3cret@acme.com", "is not a URL"),
        ("meir:12/s3cret@acme.com", "must"),
    ] {
        let sources = [
            ("server.url", MINIMAL.replace("https://acme.com", url)),
            ("dev.url", format!("{MINIMAL}\n[dev]\nurl = \"{url}\"\n")),
            (
                "server.next_url",
                MINIMAL.replace("https://acme.com\"", &format!("https://acme.com\"\nnext_url = \"{url}\"")),
            ),
        ];
        for (key, source) in sources {
            let error = errors(&source);
            let issue = &error.issues()[0];
            assert_eq!((error.issues().len(), issue.path().as_str()), (1, key), "{url}");
            assert!(issue.message().starts_with(&format!("`{key}` {message}")), "{}", issue.message());
            let text = format!("{} {}", issue.message(), issue.help_text().unwrap());
            assert!(!text.contains("meir") && !text.contains("12") && !text.contains("s3cret"), "{text}");
        }
    }
}

#[test]
fn http_is_allowed_for_localhost_only() {
    assert!(Config::parse(&MINIMAL.replace("https://acme.com", "http://localhost:8000"), "m").is_ok());
    assert!(Config::parse(&MINIMAL.replace("https://acme.com", "http://127.0.0.1:8000"), "m").is_ok());
    assert!(Config::parse(&MINIMAL.replace("https://acme.com", "http://192.168.1.2:8000"), "m").is_err());
}

#[test]
fn tab_bars_need_two_to_five_unique_tabs() {
    let tab = |path: &str| format!("\n[[tabs]]\ntitle = \"T\"\npath = \"{path}\"\nicon = \"home\"\n");

    let one = errors(&format!("{MINIMAL}{}", tab("/")));
    assert_eq!(one.issues()[0].path(), "tabs[0]");
    assert_eq!(one.issues()[0].message(), "a tab bar needs 2 to 5 tabs, but lairport.toml has 1");

    let six: String = (0..6).map(|i| tab(&format!("/{i}"))).collect();
    let six = errors(&format!("{MINIMAL}{six}"));
    assert_eq!(six.issues()[0].path(), "tabs[5]");
    assert_eq!(six.issues()[0].line(), Some(33));

    let duplicate = errors(&format!("{MINIMAL}{}{}", tab("/a"), tab("/a")));
    assert_eq!(duplicate.issues()[0].path(), "tabs[1].path");
    assert_eq!(duplicate.issues()[0].line(), Some(15));

    assert!(Config::parse(&format!("{MINIMAL}{}{}", tab("/a"), tab("/b")), "m").is_ok());

    // Route parameters wrap a whole segment.
    assert!(
        Config::parse(&format!("{MINIMAL}{}{}", tab("/{household}/lists"), tab("/{household}/notes")), "m").is_ok()
    );
    let partial = errors(&format!("{MINIMAL}{}{}", tab("/house-{id}/lists"), tab("/b")));
    assert_eq!(partial.issues()[0].path(), "tabs[0].path");
    assert_eq!(partial.issues()[0].message(), "`house-{id}` in tab path `/house-{id}/lists` isn't a route parameter");
}

#[test]
fn invalid_rule_patterns_and_inline_arrays_point_at_the_element() {
    let error = errors(&format!("{MINIMAL}\n[[rules]]\npatterns = [\"/ok$\", \"/edit(\"]\n"));

    assert_eq!(error.issues()[0].path(), "rules[0].patterns[1]");
    assert_eq!(error.issues()[0].line(), Some(9));
    assert_eq!(
        error.issues()[0].help_text(),
        Some("use a regular expression that works on iOS and Android, such as `/edit$`")
    );
}

#[test]
fn rule_patterns_use_syntax_phones_share() {
    let warnings = |pattern: &str| {
        let source = format!("{MINIMAL}\n[[rules]]\npatterns = ['{pattern}']\n");
        Config::parse(&source, "lairport.toml").unwrap().navigation_warnings()
    };
    for shared in [
        "/edit$",
        r"^/(?<id>\d+)$",
        r"\A/a\z",
        r"\x{2F}a",
        r"caf\u00e9\U000000e9",
        "[a-z&&[^b]]",
        "[a-z--b]",
        "(?i)/a",
        "(?ismx:a)",
        "(?-i)a",
        r"\p{Greek}",
        r"\bnew\b",
        r"a\}",
        "[}]",
        "a{2,3}",
        r"\(\?P<id>",
        r"a~~b",
    ] {
        assert!(warnings(shared).is_empty(), "{shared}: {:?}", warnings(shared));
    }
    for (pattern, fix) in [
        (r"(?P<id>\d+)", r"Write `(?<id>\d+)`."),
        (r"/(?<user_id>\d+)/(?P<id>\d+)", r"Write `/(\d+)/(?<id>\d+)`."),
        (r"(?P<a>(?P<b>x)\})", r"Write `(?<a>(?<b>x)\})`."),
        ("[a-g~~b-h]", "Write it without `~~`."),
        ("(?u)a", "Write it without the flag `u`."),
        ("(?U:a+)", "Write it without the flag `U`."),
        ("(?R)a$", "Write it without the flag `R`."),
        ("(?U)(?P<id>a+)", "Write `(?U)(?<id>a+)`, but without the flag `U`."),
        ("(?U)a+(?i)[a~~b](?U:b+)", "Write it without the flag `U` and `~~`."),
        (r"\<new\b{end}", r"Write `\bnew\b`."),
        ("/a}", r"Write `/a\}`."),
        (r"^/caf\u{e9}$", r"Write `^/caf\x{e9}$`."),
        (r"\U{1F600}[\u{41}\u{61}-\U{7a}]", r"Write `\x{1f600}[\x{41}\x{61}-\x{7a}]`."),
        (r"\pL[\PN]", r"Write `\p{L}[\P{N}]`."),
    ] {
        assert_eq!(warnings(pattern), [format!("`{pattern}` is not a pattern every phone can read. {fix}")]);
    }
}

#[test]
fn navigation_warnings_name_tabs_that_overlap() {
    let warnings = |paths: &[&str]| {
        let tabs: String = paths
            .iter()
            .map(|path| format!("\n[[tabs]]\ntitle = \"T\"\npath = \"{path}\"\nicon = \"home\"\n"))
            .collect();
        Config::parse(&format!("{MINIMAL}{tabs}"), "lairport.toml").unwrap().navigation_warnings()
    };
    assert_eq!(
        warnings(&["/{team}", "/settings", "/{user}"]),
        ["`/{team}` and `/{user}` can both match one page. The first one wins; make one path longer."]
    );
    assert_eq!(warnings(&["/{team}/members", "/acme/{page}"]).len(), 1);
    assert!(warnings(&["/{team}", "/settings"]).is_empty(), "a plain segment wins");
    assert!(warnings(&["/{team}/lists", "/{team}/notes"]).is_empty());
    assert!(warnings(&["/", "/{team}", "/{team}/lists"]).is_empty(), "the longer path wins");
}

/// `(code, path, message)` of each of the config's warnings.
fn warnings(source: &str) -> Vec<(&'static str, String, String)> {
    let warnings = Config::parse(source, "lairport.toml").unwrap().warnings(&[]);
    warnings.iter().map(|issue| (issue.code(), issue.path(), issue.message().to_owned())).collect()
}

#[test]
fn preview_warns_that_every_page_can_call_native_code() {
    assert_eq!(warnings(MINIMAL), []);
    assert_eq!(
        warnings(&format!("{MINIMAL}preview = true\n")),
        [(
            "lairport_toml::opens_any_server",
            "server.preview".into(),
            "`server.preview` lets this app open any server, over plain http too, and gives each one the user opens the app's plugins and commands. Remove it unless your app is for opening other servers.".into()
        )]
    );
}

#[test]
fn an_allowed_host_that_covers_googles_sign_in_warns() {
    let hosts = |hosts: &str| warnings(&format!("{MINIMAL}allowed_hosts = {hosts}\n"));
    assert_eq!(
        hosts(r#"["auth.acme.com", "accounts.google.com"]"#),
        [(
            "lairport_toml::google_sign_in",
            "server.allowed_hosts[1]".into(),
            "`accounts.google.com` in `server.allowed_hosts` keeps Google's sign-in page inside the app, where Google refuses it. Remove it, so that the page opens in the system browser, and send people back to the app with a deep link.".into()
        )]
    );
    for covers in ["Accounts.Google.com", "*.google.com", "*.Google.com", "*.com"] {
        assert_eq!(hosts(&format!("[{covers:?}]")).len(), 1, "{covers}");
    }
    assert_eq!(hosts(r#"["google.com", "maps.google.com", "*.accounts.google.com", "*.notgoogle.com"]"#), []);
}

#[test]
fn warnings_hold_those_of_navigation_and_native_screens() {
    let tab = |path: &str| format!("\n[[tabs]]\ntitle = \"T\"\npath = \"{path}\"\nicon = \"home\"\n");
    let rules = "\n[[rules]]\npatterns = [\"^/a$\", \"/a}\"]\npresentation = \"native\"\n";
    let source = format!("{MINIMAL}{}{}{rules}", tab("/{team}"), tab("/{user}"));
    let config = Config::parse(&source, "lairport.toml").unwrap();
    let all = warnings(&source);

    let places: Vec<(&str, &str)> = all.iter().map(|(code, path, _)| (*code, path.as_str())).collect();
    assert_eq!(
        places,
        [
            ("lairport_toml::phone_pattern", "rules[0].patterns[1]"),
            ("lairport_toml::overlapping_tabs", "tabs[1].path"),
            ("lairport_toml::no_native_screens", "rules[0].presentation"),
            ("lairport_toml::no_native_screens", "rules[0].presentation"),
        ]
    );
    let messages: Vec<String> = all.into_iter().map(|(_, _, message)| message).collect();
    assert_eq!(messages, [config.navigation_warnings(), config.native_screen_warnings()].concat());
}

#[test]
fn page_chrome_follows_the_rules_and_tabs() {
    let source = format!(
        "{MINIMAL}\n{}",
        indoc! {r#"
            [header]

            [[tabs]]
            title = "Home"
            path = "/dashboard"
            icon = "home"

            [[tabs]]
            title = "Chat"
            path = "/chat"
            icon = "chat"

            [[rules]]
            patterns = ["^/chat", "^/login$"]
            header = false

            [[rules]]
            patterns = ["/new$"]
            presentation = "modal"

            [[rules]]
            patterns = ["^/chat/help$"]
            header = true

            [[rules]]
            patterns = ["^/import/new$"]
            presentation = "push"
        "#}
    );
    let config = Config::parse(&source, "lairport.toml").unwrap();
    for (page, header, tabs) in [
        ("/dashboard", true, true),
        ("/chat/7", false, true),
        // The last rule that sets a key wins.
        ("/chat/help", true, true),
        ("/login", false, false),
        ("", true, false),
        // The sheet has its own bar, also over a page with neither.
        ("/chat/new", true, true),
        ("/teams/new", true, true),
        ("/import/new", true, false),
    ] {
        let chrome = config.page_chrome(page, Some("1.0.0"));
        assert_eq!((chrome.header, chrome.tabs), (header, tabs), "{page}");
    }
    let plain = Config::parse(MINIMAL, "lairport.toml").unwrap().page_chrome("/dashboard", None);
    assert!(!plain.header && !plain.tabs);
}

/// The order itself is tested against `tabs.json` in `navigation.rs`.
#[test]
fn the_apps_rank_tabs_by_segments_and_learn_from_the_chosen_one() {
    let config = Config::parse(FULL, "lairport.toml").unwrap();
    let ios = config.ios_plugin();
    assert!(ios.contains(".max { rank(tabs[$0].path) < rank(tabs[$1].path) }"), "{ios}");
    assert!(ios.contains(r#"return (parts.count, parts.filter { !$0.hasPrefix("{") }.count)"#), "{ios}");
    assert_eq!(ios.matches("routeValues.merge(").count(), 1);
    assert!(ios.contains("routeValues.merge(parameters(tabs[current].path, page)"), "{ios}");
    let android = config.android_plugin();
    assert!(
        android.contains("compareBy<Int>({ segments(tabs[it].path).size }, { plainSegments(tabs[it].path) })"),
        "{android}"
    );
    assert_eq!(android.matches("routeValues.putAll(").count(), 1);
    assert!(android.contains("if (current != null) parameters(tabs[current].path, path)"), "{android}");
}

#[test]
fn every_icon_ships_for_both_phones() {
    for (name, ios, android) in [
        ("check", "checkmark", "check"),
        ("edit", "pencil", "edit"),
        ("filter", "line.3.horizontal.decrease", "filter_list"),
        ("share", "square.and.arrow.up", "share"),
        ("trash", "trash", "delete"),
    ] {
        let source = FULL.replace("icon = \"home\"", &format!("icon = \"{name}\""));
        let config = Config::parse(&source, "lairport.toml").unwrap();
        assert!(config.ios_plugin().contains(&format!("symbol: \"{ios}\"")), "{name}");
        assert!(config.android_plugin().contains(&format!("R.drawable.lairport_tab_{android}")), "{name}");
    }

    // Every name in the schema has a drawing for Android.
    let icons = lairport_config::json_schema()["$defs"]["TabIcon"]["enum"].as_array().unwrap().clone();
    assert_eq!(icons.len(), 26);
    for icon in icons {
        let source = FULL
            .replace("icon = \"home\"", &format!("icon = {icon}"))
            .replace("icon = \"settings\"", &format!("icon = {icon}"));
        assert_eq!(Config::parse(&source, "lairport.toml").unwrap().android_tab_icons().len(), 1, "{icon}");
    }
}

#[test]
fn the_desktop_window_starts_at_its_own_size() {
    let size = |config: &Config| {
        let window = config.desktop_tauri_config("linux")["app"]["windows"][0].clone();
        (window["width"].clone(), window["height"].clone())
    };
    assert_eq!(size(&Config::parse(MINIMAL, "lairport.toml").unwrap()), (json!(1200), json!(800)));
    let source = format!("{MINIMAL}\n[desktop]\nwidth = 360\n");
    assert_eq!(size(&Config::parse(&source, "lairport.toml").unwrap()), (json!(360), json!(800)));

    let help = "the page needs that much room".to_owned();
    assert_eq!(
        only_problem("[desktop]\nwidth = 359"),
        ("desktop.width".into(), 9, "`desktop.width` must be at least 360".into(), help.clone())
    );
    assert_eq!(
        only_problem("[desktop]\nheight = 479"),
        ("desktop.height".into(), 9, "`desktop.height` must be at least 480".into(), help)
    );
}

/// A window that Tauri opens itself has no download handler, and macOS then drops every download.
#[test]
fn plugins_rs_opens_the_desktop_window() {
    let config = Config::parse(FULL, "lairport.toml").unwrap();
    let phones = &config.tauri_config()["app"]["windows"][0];
    assert_eq!((phones.get("create"), phones.get("zoomHotkeysEnabled")), (None, None), "{phones}");
    for os in ["macos", "windows", "linux"] {
        let window = &config.desktop_tauri_config(os)["app"]["windows"][0];
        assert_eq!((&window["create"], &window["zoomHotkeysEnabled"]), (&json!(false), &json!(true)), "{os}");
    }
    // The zoom keys on macOS and Linux call this command.
    let grants = |capability: &serde_json::Value| {
        capability["permissions"].as_array().unwrap().contains(&json!("core:webview:allow-set-webview-zoom"))
    };
    let files = config.generated_files(&[]);
    let capability = |path: &str| {
        let file = files.iter().find(|file| file.path == path).unwrap();
        serde_json::from_str::<serde_json::Value>(&file.contents).unwrap()
    };
    assert!(grants(&capability("capabilities/desktop.json")));
    assert!(!grants(&capability("capabilities/mobile.json")));

    let plugins = config.plugins_rs();
    let desktop = |item: &str| assert!(plugins.contains(&format!("#[cfg(desktop)]\n{item}")), "{item}: {plugins}");
    desktop("fn open_window<");
    desktop("    impl Places {\n        /// Where the WebView saves");
    desktop("    pub fn save_download<");
    desktop("    let builder = builder.on_event(|app, event| {\n        if let tauri::RunEvent::Ready = event {");
    assert!(plugins.contains("window.on_download(app_files::save_download).build()"), "{plugins}");
    assert!(plugins.contains("new CustomEvent('lairport:download', {{ detail: {detail} }})"), "{plugins}");
}

/// The WebView loses the picker's answer once the page that asked is gone, and then opens no other.
#[test]
fn a_page_that_loads_behind_a_file_picker_answers_it_first() {
    let plugin = Config::parse(MINIMAL, "lairport.toml").unwrap().android_plugin();
    assert!(plugin.contains("webView.webChromeClient = FilePicking(it)"), "{plugin}");
    let client = between(&plugin, "    private inner class FilePicking(", "\n    }\n");
    let field = between(client, "override fun onShowFileChooser(", "\n        }\n");
    assert!(field.contains("if (open) {") && field.contains("tauri.onShowFileChooser(view, once, field)"), "{field}");
    let loads = between(&plugin, "private fun loads(request: WebResourceRequest) {", "\n        }\n");
    let page_only = loads.find("if (!request.isForMainFrame) return").unwrap();
    assert!(page_only < loads.find("webView?.post { closePicker?.invoke() }").unwrap(), "{loads}");
    // Everything else Tauri's client answers has to reach it.
    for name in [
        "onPermissionRequest",
        "onGeolocationPermissionsShowPrompt",
        "onJsConfirm",
        "onConsoleMessage",
        "onReceivedTitle",
    ] {
        assert!(client.contains(&format!("tauri.{name}(")), "{name}");
    }
}

/// Android's WebView drops a link to a file unless the app takes it.
#[test]
fn the_android_app_downloads_a_link_to_a_file() {
    let plugin = Config::parse(MINIMAL, "lairport.toml").unwrap().android_plugin();
    let load = plugin.split("override fun load(webView: WebView) {").nth(1).unwrap();
    assert!(load.split("webView.post {").next().unwrap().contains("webView.setDownloadListener"), "{plugin}");
    for part in [
        r#"request.addRequestHeader("Cookie", it)"#,
        r#"Regex("filename\\*\\s*=\\s*UTF-8''([^;\\s]+)""#,
        r#"Regex("[\\\\/:*?\"<>|\\p{Cntrl}]")"#,
        "if (origin(webView.url ?: return) != appOrigin) return",
        "new CustomEvent('lairport:download', { detail: $detail })",
    ] {
        assert!(plugin.contains(part), "{part}");
    }
}

/// A server that is still on `@lairport/core` 0.13 sends its pages the old plugin names.
#[test]
fn plugins_rs_answers_the_names_from_before_0_14() {
    let names = |plugins: &str| {
        let config = Config::parse(&format!("{MINIMAL}\n{plugins}"), "lairport.toml").unwrap();
        let source = config.plugins_rs();
        let script = source.split("const plugins = ").nth(1).map(|rest| rest.split(';').next().unwrap().to_owned());
        assert_eq!(script.is_some(), source.contains(".append_invoke_initialization_script(OLD_NAMES)"), "{source}");
        script
    };
    assert_eq!(names(""), None);
    assert_eq!(names("[plugins]\ntransfer = true"), None);
    assert_eq!(names("[plugins]\nshare = true\ndevice = true").as_deref(), Some(r#"["device", "share"]"#));
}

#[test]
fn the_desktop_window_opens_where_it_was_left() {
    let plugins = Config::parse(MINIMAL, "lairport.toml").unwrap().plugins_rs();
    let first = plugins.find("tauri_plugin_single_instance::init(").unwrap();
    let state = plugins
        .find("    #[cfg(desktop)]\n    let builder = builder.plugin({\n        use tauri_plugin_window_state::");
    assert!(state.unwrap() > first, "{plugins}");
    for flag in ["SIZE", "POSITION", "MAXIMIZED", "FULLSCREEN"] {
        assert!(plugins.contains(&format!("StateFlags::{flag}")), "{flag}");
    }
    // A window that was hidden when the app closed would stay hidden.
    assert!(!plugins.contains("StateFlags::VISIBLE") && !plugins.contains("StateFlags::all"), "{plugins}");
}

#[test]
fn macos_has_a_go_menu() {
    let plugins = Config::parse(MINIMAL, "lairport.toml").unwrap().plugins_rs();
    let menu =
        plugins.split("#[cfg(target_os = \"macos\")]\nfn go_menu<").nth(1).unwrap().split("\n}\n").next().unwrap();
    for (id, title, key) in [
        ("lairport-back", "Back", "Cmd+["),
        ("lairport-forward", "Forward", "Cmd+]"),
        ("lairport-reload", "Reload", "Cmd+R"),
    ] {
        assert!(menu.contains(&format!("\"{id}\", \"{title}\", true, Some(\"{key}\")")), "{menu}");
        assert!(menu.contains(&format!("\"{id}\" => window.")), "{menu}");
    }
    // Added to the app's own menu, not in its place.
    assert!(menu.contains("menu.append(") && !menu.contains("set_menu"), "{menu}");
}

#[test]
fn windows_signing() {
    let config =
        |keys: &str| Config::parse(&format!("{MINIMAL}\n[desktop.windows]\n{keys}\n"), "lairport.toml").unwrap();
    let certificate = config(
        "certificate_thumbprint = \"A1B2C3D4E5F6A1B2C3D4E5F6A1B2C3D4E5F6A1B2\"\ntimestamp_url = \"http://timestamp.digicert.com\"",
    );
    assert_eq!(
        certificate.tauri_config()["bundle"]["windows"],
        json!({ "certificateThumbprint": "A1B2C3D4E5F6A1B2C3D4E5F6A1B2C3D4E5F6A1B2", "timestampUrl": "http://timestamp.digicert.com" })
    );
    let command = config(r#"sign_command = ["trusted-signing-cli", "-d", "Acme Notes", "%1"]"#);
    assert_eq!(
        command.tauri_config()["bundle"]["windows"],
        json!({ "signCommand": { "cmd": "trusted-signing-cli", "args": ["-d", "Acme Notes", "%1"] } })
    );
    // Tauri merges the Windows file last, so a method there would win over Lairport Cloud's.
    for config in [&certificate, &command] {
        assert_eq!(config.desktop_tauri_config("windows").get("bundle"), None);
    }
    let unsigned = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert_eq!(unsigned.tauri_config()["bundle"].get("windows"), None);

    assert_eq!(
        only_problem(
            "[desktop.windows]\ncertificate_thumbprint = \"A1B2C3D4E5F6A1B2C3D4E5F6A1B2C3D4E5F6A1B2\"\nsign_command = [\"sign\", \"%1\"]"
        ),
        (
            "desktop.windows.sign_command".into(),
            10,
            "`desktop.windows` has a certificate and a sign command".into(),
            "keep one of them".into()
        )
    );
    // `signtool` would refuse these after the whole build.
    for thumbprint in ["", "A1B2", "A1 B2 C3 D4 E5 F6 A1 B2 C3 D4 E5 F6 A1 B2", &"G".repeat(40)] {
        assert_eq!(
            only_problem(&format!("[desktop.windows]\ncertificate_thumbprint = \"{thumbprint}\"")),
            (
                "desktop.windows.certificate_thumbprint".into(),
                9,
                format!("`{thumbprint}` is not a certificate's SHA-1 thumbprint"),
                "use the 40 hexadecimal digits in the certificate's details, without spaces".into()
            )
        );
    }
    // Tauri uses it only with a certificate.
    for (command, line, help) in [
        ("", 9, "add `certificate_thumbprint`, or remove `timestamp_url`"),
        (
            "sign_command = [\"sign\", \"%1\"]\n",
            10,
            "remove it, and name the timestamp server in the arguments of `sign_command`",
        ),
    ] {
        assert_eq!(
            only_problem(&format!("[desktop.windows]\n{command}timestamp_url = \"http://timestamp.acme.com\"")),
            (
                "desktop.windows.timestamp_url".into(),
                line,
                "`desktop.windows.timestamp_url` needs `certificate_thumbprint`".into(),
                help.into()
            )
        );
    }
    // Tauri fills in only an argument that is `%1` and nothing else.
    for command in [r#"["sign"]"#, "[]", r#"["%1"]"#, r#"["sign", "--in=%1"]"#] {
        assert_eq!(
            only_problem(&format!("[desktop.windows]\nsign_command = {command}")),
            (
                "desktop.windows.sign_command".into(),
                9,
                "`desktop.windows.sign_command` never names the file to sign".into(),
                "add `%1` where the file's path goes".into()
            )
        );
    }
}

#[test]
fn the_rendered_report_shows_the_line_label_and_help() {
    let error = errors(&MINIMAL.replace("com.acme.app", "com.acme-corp.app"));
    let mut rendered = String::new();
    miette::GraphicalReportHandler::new_themed(miette::GraphicalTheme::unicode_nocolor())
        .render_report(&mut rendered, &error)
        .unwrap();

    assert!(rendered.contains("lairport.toml has a problem"), "{rendered}");
    assert!(rendered.contains("[lairport.toml:3:6]"), "{rendered}");
    assert!(rendered.contains("invalid app ID"), "{rendered}");
    assert!(rendered.contains("try `com.acmecorp.app`"), "{rendered}");
}

#[test]
fn path_configuration_merges_defaults_tabs_and_rules() {
    let config = Config::parse(FULL, "lairport.toml").unwrap();

    assert_eq!(
        config.path_configuration(),
        json!({
            "version": 1,
            "settings": {
                "start_path": "/dashboard",
                "allowed_hosts": ["acme.com", "auth.acme.com"],
                "tabs": [
                    { "title": "Home", "path": "/dashboard", "icon": { "ios": "house", "android": "home" } },
                    { "title": "Settings", "path": "/settings", "icon": { "ios": "gear", "android": "settings" } },
                ],
                "header": false,
                "menu": [],
            },
            "rules": [
                {
                    "patterns": [".*"],
                    "properties": {
                        "presentation": "push",
                        "pull_to_refresh": true,
                        "header": true,
                        "large_title": false,
                        "save_offline": false,
                    },
                },
                {
                    "patterns": ["/new$", "/edit$"],
                    "properties": { "presentation": "modal" },
                },
            ],
        })
    );
}

#[test]
fn a_rule_with_a_minimum_version_is_left_out_for_older_apps() {
    let config = |app: &str| {
        let source = MINIMAL.replace("[server]", &format!("version = \"{app}\"\n[server]"));
        let rules = indoc! {r#"
            [header]

            [[rules]]
            patterns = ["^/teams$"]
            header = false
            minimum_version = "2.0.0"

            [[rules]]
            patterns = ["^/notes$"]
            presentation = "native"
            save_offline = true
        "#};
        Config::parse(&format!("{source}\n{rules}"), "lairport.toml").unwrap()
    };
    let old = config("1.10.0");
    for (version, included) in [
        (Some("2.0.0"), true),
        (Some("2.0.0-beta.1"), true),
        (Some("10.0.0"), true),
        (Some("1.0.0"), false),
        (Some("1.99.99"), false),
        (Some("2.0"), false),
        (None, false),
    ] {
        let paths = old.path_configuration_for(version);
        let rules = paths["rules"].as_array().unwrap();
        assert_eq!(rules.len(), if included { 3 } else { 2 }, "{version:?}: {paths}");
        assert!(!paths.to_string().contains("minimum_version"), "{paths}");
        let notes =
            json!({ "patterns": ["^/notes$"], "properties": { "presentation": "native", "save_offline": true } });
        assert_eq!(rules.last(), Some(&notes));
        assert_eq!(old.page_chrome("/teams", version).header, !included, "{version:?}");
    }

    // The app's own files follow the version they are built for.
    let new = config("2.0.0");
    assert_eq!(old.path_configuration(), old.path_configuration_for(None));
    assert_eq!(new.path_configuration(), new.path_configuration_for(Some("2.0.0")));
    for (config, included) in [(&old, false), (&new, true)] {
        let (ios, android) = (config.ios_plugin(), config.android_plugin());
        assert_eq!(ios.contains(r#"patterns: lairportPatterns(["^/teams$"])"#), included);
        assert_eq!(android.contains(r#"pattern("^/teams\$")"#), included);
        assert!(ios.contains(r#"presentation: "native", saveOffline: true),"#), "{ios}");
        assert!(android.contains(r#"null, null, "native", true),"#), "{android}");
    }
}

#[test]
fn a_rule_refuses_a_bad_minimum_version_and_save_offline_without_a_native_rule() {
    let rule = |keys: &str| format!("{MINIMAL}\n[[rules]]\npatterns = [\"^/notes$\"]\n{keys}\n");
    let error = errors(&rule("minimum_version = \"1.2\"\nsave_offline = true"));
    let issues: Vec<_> =
        summary(&error).into_iter().map(|(at, _, message, help)| (at, message, help.unwrap())).collect();
    assert_eq!(
        issues,
        [
            (
                "rules[0].minimum_version".to_owned(),
                "`1.2` is not a version".to_owned(),
                "use three numbers, such as `1.2.0`".to_owned(),
            ),
            (
                "rules[0].save_offline".to_owned(),
                "`save_offline` needs a native screen".to_owned(),
                "add `presentation = \"native\"` to a rule, or remove `save_offline`".to_owned(),
            ),
        ]
    );

    // Another rule may make the page native, and `false` asks for nothing.
    let native = "\n[[rules]]\npatterns = [\"^/\"]\npresentation = \"native\"\n";
    Config::parse(&(rule("save_offline = true") + native), "lairport.toml").unwrap();
    Config::parse(&rule("save_offline = false"), "lairport.toml").unwrap();
}

#[test]
fn the_phones_send_their_user_agent_with_the_rules_request() {
    let config = Config::parse(MINIMAL, "lairport.toml").unwrap();
    let ios = config.ios_plugin();
    let fetch = between(&ios, "    private func fetchRules(", "\n    }\n");
    assert!(fetch.contains(r#"request.setValue(userAgent, forHTTPHeaderField: "User-Agent")"#), "{fetch}");
    assert!(fetch.contains("dataTask(with: request)"), "{fetch}");
    let agent = between(&ios, "    private var userAgent: String {", "\n    }\n");
    assert!(agent.contains(&config.user_agent_marker("ios")), "{agent}");

    let android = config.android_plugin();
    let fetch = between(&android, "    private fun fetchRules(", "\n    }\n");
    let read = fetch.find("val userAgent = webView.settings.userAgentString").unwrap();
    assert!(read < fetch.find("Thread {").unwrap(), "on the main thread: {fetch}");
    assert!(fetch.contains(r#"connection.setRequestProperty("User-Agent", userAgent)"#), "{fetch}");
}

/// One failed request at launch lost the server's rules until the next launch.
#[test]
fn the_phones_keep_the_last_good_rules_and_ask_again() {
    let config = Config::parse(MINIMAL, "lairport.toml").unwrap();
    let (ios, android) = (config.ios_plugin(), config.android_plugin());
    let ios_fetch = between(&ios, "    private func fetchRules(", "\n    }\n");
    let android_fetch = between(&android, "    private fun fetchRules(", "\n    }\n");

    // The app counts as answered only by good rules or a 404. Anything else is asked again.
    for (fetch, failed, answered, again) in [
        (
            ios_fetch,
            "guard fetched != nil || status == 404 else { return }",
            "self.rulesAnswered = Date()",
            "timeIntervalSince(asked) < 30 { return }",
        ),
        (
            android_fetch,
            "if (fetched == null && status != 404) return@runOnUiThread",
            "rulesAnswered = SystemClock.elapsedRealtime()",
            "now - it < 30_000",
        ),
    ] {
        let asking = fetch.rfind("rulesAsking = false").unwrap();
        let failed = fetch.find(failed).unwrap();
        assert!(asking < failed && failed < fetch.find(answered).unwrap(), "{fetch}");
        assert!(fetch.contains(again), "{fetch}");
    }
    assert!(ios_fetch.contains("rules = savedRules(server) ?? builtInRules"), "{ios_fetch}");
    assert!(android_fetch.contains("rules = savedRules(server) ?: builtInRules"), "{android_fetch}");
    // An app that starts offline has asked already, and must ask again once the server is back.
    let ios_offline = between(&ios, "    private func followOfflinePage(", "\n    }\n");
    let android_offline = between(&android, "    private fun followOfflinePage(", "\n    }\n");
    assert!(ios_offline.contains("rulesAsked = nil"), "{ios_offline}");
    assert!(android_offline.contains("rulesAsked = null"), "{android_offline}");

    // Saved rules are for one server, version, and build.
    assert!(ios.contains(r#"return "\(server.absoluteString) \(version) \(build)""#));
    assert!(android.contains(r#"return "$server ${app.versionName} ${PackageInfoCompat.getLongVersionCode(app)}""#));

    // An app that comes back after an hour asks again, also after a 404.
    let refresh = between(&ios, "    private func refreshRules() {", "\n    }\n");
    assert!(refresh.contains("guard let answered = rulesAnswered, Date().timeIntervalSince(answered)"), "{refresh}");
    let refresh = between(&android, "    private fun refreshRules() {", "\n    }\n");
    assert!(refresh.contains("val answered = rulesAnswered ?: return"), "{refresh}");
    let resumed = between(&ios, "    @objc private func resumed() {", "\n    }\n");
    assert!(resumed.contains("refreshRules()"), "{resumed}");
    let resumed = between(&android, "    override fun onResume(activity: AppCompatActivity) {", "\n    }\n");
    assert!(resumed.find("refreshRules()").unwrap() < resumed.find("?: return").unwrap(), "{resumed}");
}

/// A first rule such as `/a`, or a pattern the phone can't read, stopped the Android app.
#[test]
fn the_phones_survive_rules_they_cannot_use() {
    let toml = format!("{MINIMAL}\n[[rules]]\npatterns = [\"^/a\"]\nheader = false\n");
    let config = Config::parse(&toml, "lairport.toml").unwrap();
    let (ios, android) = (config.ios_plugin(), config.android_plugin());
    assert!(ios.contains(r#"first.patterns.contains(".*")"#));
    assert!(android.contains(r#"first.patterns.any { it.pattern == ".*" }"#));

    assert!(!android.contains("firstNotNullOf {"));
    assert!(android.contains(r#"mapNotNull { pattern(patterns.getString(it)) }"#));
    assert!(android.contains(r#"Rule(listOfNotNull<Regex>(pattern("^/a")), null, false, null, null),"#));
    assert!(ios.contains("patterns: lairportPatterns(patterns)"));
    assert!(ios.contains(r#"patterns: lairportPatterns(["^/a"])"#));
}

#[test]
fn a_native_rule_warns_about_a_phone_without_screens() {
    let native = "\n[[rules]]\npatterns = [\"^/notes$\"]\npresentation = \"native\"\n";
    let mut config = Config::parse(&format!("{MINIMAL}{native}"), "lairport.toml").unwrap();
    let warning = |phone: &str| {
        format!(
            "The {phone} app has no native screens, so pages with `presentation = \"native\"` open there as web pages. Run `lairport install native-screens` to add them."
        )
    };
    assert_eq!(config.native_screen_warnings(), [warning("iOS"), warning("Android")]);
    config.native_screens.ios = true;
    assert_eq!(config.native_screen_warnings(), [warning("Android")]);
    config.native_screens.android = true;
    assert!(config.native_screen_warnings().is_empty());

    assert!(Config::parse(MINIMAL, "lairport.toml").unwrap().native_screen_warnings().is_empty());
    // This version of the app skips the rule, so it needs no screens yet.
    let later = format!("{MINIMAL}{native}minimum_version = \"99.0.0\"\n");
    assert!(Config::parse(&later, "lairport.toml").unwrap().native_screen_warnings().is_empty());
}

#[test]
fn native_files_carry_the_config() {
    let config = Config::parse(FULL, "lairport.toml").unwrap();

    let tauri = config.tauri_config();
    assert_eq!(tauri["identifier"], "com.acme.app");
    assert_eq!(tauri["build"]["frontendDist"], "https://acme.com");
    assert_eq!(tauri["app"]["windows"][0]["url"], "/dashboard");
    assert_eq!(tauri["bundle"]["iOS"]["developmentTeam"], "ABCDE12345");
    assert_eq!(tauri["bundle"]["iOS"]["bundleVersion"], "7");
    assert_eq!(tauri["bundle"]["android"]["versionCode"], 7);
    assert_eq!(
        tauri["plugins"]["deep-link"]["mobile"],
        json!([
            { "scheme": ["acme"], "appLink": false },
            { "scheme": ["https"], "host": "acme.com", "appLink": true },
        ])
    );

    // Only the app's own origin may call native code, including the app's own commands, not the
    // OAuth host in allowed_hosts.
    let capability = config.capabilities("mobile", &[config.origin_pattern()], PHONES).remove(0);
    assert_eq!(capability["remote"]["urls"], json!(["https://acme.com/*"]));
    // Tauri counts the server, the window's start URL, as local, so `local` must stay on.
    assert!(capability.get("local").is_none(), "{capability}");
    assert_eq!(
        capability["permissions"],
        json!([
            "core:event:allow-listen",
            "core:event:allow-unlisten",
            "core:path:allow-resolve-directory",
            "core:resources:allow-close",
            "biometric:default",
            "deep-link:default",
            "dialog:default",
            "haptics:allow-impact-feedback",
            "haptics:allow-notification-feedback",
            "haptics:allow-selection-feedback",
            "haptics:allow-vibrate",
            "opener:allow-open-url",
            "opener:allow-default-urls",
            "os:default",
            "lairport:default",
            "lairport-files:default",
            "allow-app-commands"
        ])
    );

    let plist = config.info_plist();
    assert!(plist.contains("<key>NSCameraUsageDescription</key>\n    <string>Scan receipts"));
    assert!(plist.contains("Face ID &amp; Touch ID."));
    assert!(!plist.contains("NSMicrophoneUsageDescription"));

    let plugins = config.plugins_rs();
    assert!(plugins.contains("builder.plugin(tauri_plugin_biometric::init())"));
    assert!(!plugins.contains("tauri_plugin_store"));
    // Pages from server.url and allowed_hosts stay in the app; other links open with the system.
    assert!(plugins.contains("builder.plugin(lairport())"));
    assert!(plugins.contains(r#"const HOSTS: &[&str] = &["acme.com", "auth.acme.com"];"#), "{plugins}");
    // The native side of the share sheet and device-credential check lives in the app's package.
    assert!(plugins.contains(r#"register_android_plugin("com.acme.app", "LairportPlugin")"#), "{plugins}");
    assert_eq!(config.android_plugin_path(), "gen/android/app/src/main/java/com/acme/app/LairportPlugin.kt");
    assert!(config.android_plugin().contains("package com.acme.app\n"));
    // Android ends the app when its renderer stops, unless a client answers for it. Tauri's client
    // must still serve the app's pages and report each visit, which the tabs and rules follow.
    let android = config.android_plugin();
    assert!(android.contains(
        "override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail) =\n            renderProcessGone(view, detail.didCrash())"
    ));
    for call in [
        "tauri.shouldInterceptRequest(view, request)",
        "tauri.doUpdateVisitedHistory(view, url, isReload)",
        "tauri.onPageFinished(view, url)",
    ] {
        assert!(android.contains(call), "{call}");
    }
    // [deep_links] opens each link on its page, which is how OAuth returns to the app.
    assert!(plugins.contains("builder.plugin(deep_links())"));
    // Only the app's own schemes and app link hosts are pages of the app, so a shared file:// URL
    // is ignored (catalog LNK-06), and a link to an app link host opens here (LNK-04).
    assert!(plugins.contains(r#"const SCHEMES: &[&str] = &["acme"];"#), "{plugins}");
    assert!(plugins.contains(r#"const LINK_HOSTS: &[&str] = &["acme.com"];"#), "{plugins}");
    // The app's own `lairport://` scheme serves only the offline page, or an empty answer to its
    // check, whatever path a page asks for, so no path, such as
    // `lairport://localhost/../../databases`, reaches the app's files.
    assert!(plugins.contains(".register_asynchronous_uri_scheme_protocol(\"lairport\","), "{plugins}");
    assert!(plugins.contains("include_bytes!(\"../offline.html\").to_vec()"), "{plugins}");
    // It returns only to a page of the app, and loads nothing from elsewhere.
    assert!(plugins.contains("stays_in_app(config, to)"), "{plugins}");
    // Behind a proxy, the direct check stops deciding once the WebView has reached the server.
    assert!(plugins.contains("WEBVIEW_REACHES_SERVER.store(true"), "{plugins}");
    assert!(plugins.contains("\"Content-Security-Policy\""), "{plugins}");
    // Links that leave the app reach the system only as web, mail, and phone links.
    assert!(plugins.contains(r#"if !matches!(url.scheme(), "http" | "https" | "mailto" | "tel") {"#), "{plugins}");
    let minimal = Config::parse(MINIMAL, "lairport.toml").unwrap().plugins_rs();
    assert!(minimal.contains("builder.plugin(lairport())"));
    assert!(!minimal.contains("deep_link"), "the deep-link crate is only a dependency with [deep_links]");
    assert!(minimal.contains("fn page_for"), "the link hook has a page_for to call either way");
    assert!(minimal.contains("const PREVIEW: bool = false;"));
    // An app that opens other apps' servers keeps every server's pages inside it.
    let preview = Config::parse(&format!("{MINIMAL}preview = true\n"), "lairport.toml").unwrap();
    assert!(preview.plugins_rs().contains("const PREVIEW: bool = true;"));
    // Like every other app, it lets only its own server call native code from the start.
    let urls =
        |config: &Config| config.capabilities("mobile", &config.native_origins(), PHONES)[0]["remote"]["urls"].clone();
    assert_eq!(urls(&preview), json!([preview.origin_pattern()]));
    assert_eq!(urls(&Config::parse(MINIMAL, "lairport.toml").unwrap()), json!([preview.origin_pattern()]));
    let android = preview.android_plugin();
    assert!(android.contains("private val picksServer = true"));
    assert!(preview.ios_plugin().contains("private let picksServer = true"));
    assert!(Config::parse(MINIMAL, "lairport.toml").unwrap().ios_plugin().contains("private let picksServer = false"));
    // Back on the connect page leaves the app, rather than returning to the server it came from.
    assert!(android.contains("onConnectPage(webView) -> leave()"), "{android}");
    // Android 17 blocks the local network, where `lairport dev` runs, until the user allows it.
    let local = r#"<uses-permission android:name="android.permission.ACCESS_LOCAL_NETWORK" />"#;
    assert!(preview.android_permissions().iter().any(|element| element == local));
    assert!(
        !Config::parse(MINIMAL, "lairport.toml").unwrap().android_permissions().iter().any(|element| element == local)
    );
    // Preview opens on the connect page, which offers its own server, the demo, first.
    let page = preview.connect_page().unwrap();
    assert!(page.contains(&format!("{{\"servers\":[\"{}\"]", preview.server.url)), "{page}");
    // and opens, the first time, on Lairport's introduction with the demo, which a development build never shows.
    assert!(page.contains(r#""preview":true"#), "{page}");
}

#[test]
fn a_build_that_picks_its_server_opens_on_the_connect_page() {
    let plain = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert!(!plain.generated_files(&[]).iter().any(|file| file.path == "connect/index.html"));
    assert!(!plain.info_plist().contains("NSAppTransportSecurity"));
    assert!(!plain.patch_android_gradle("").contains("usesCleartextTraffic"));

    let mut config = plain.clone();
    config.server.start_path = "/dashboard".into();
    config.server.connect = Some(vec!["https://mine.acme.dev".into(), "http://evil</script>".into()]);
    let tauri = config.tauri_config();
    assert_eq!(tauri["build"]["frontendDist"], "connect");
    assert_eq!(tauri["app"]["windows"][0]["url"], "index.html");
    let page = config.generated_files(&[]).into_iter().find(|file| file.path == "connect/index.html").unwrap().contents;
    assert!(page.contains(r#""servers":["https://mine.acme.dev","http://evil<\/script>"]"#), "{page}");
    assert!(page.contains(r#""startPath":"/dashboard""#), "{page}");
    // The page takes an http address on any host. iOS would ignore this key next to
    // `NSAllowsLocalNetworking`, and alone it covers `lairport dev` on the local network too.
    let security = json!({ "NSAllowsArbitraryLoads": true });
    assert_eq!(config.info_plist_entries()["NSAppTransportSecurity"], security);
    let dev: serde_json::Value = plist::from_bytes(config.dev_info_plist().as_bytes()).unwrap();
    assert_eq!(dev["NSAppTransportSecurity"], security);
    // iOS asks before the first request to the local network, and shows why.
    assert!(config.info_plist().contains("<key>NSLocalNetworkUsageDescription</key>"));
    assert!(!plain.info_plist().contains("NSLocalNetworkUsageDescription"));
    let gradle = config.patch_android_gradle("");
    assert!(
        gradle.contains(r#"getByName("release") { manifestPlaceholders["usesCleartextTraffic"] = "true" }"#),
        "{gradle}"
    );
}

/// A link leads from an opened server to any website, so only the connect page gives native access.
#[test]
fn only_a_server_the_user_opens_gets_native_access() {
    let plain = Config::parse(MINIMAL, "lairport.toml").unwrap();
    let mut development = plain.clone();
    development.server.connect = Some(vec!["https://mine.acme.dev".into()]);
    let every = every_plugin().replacen("[server]\n", "[server]\npreview = true\n", 1);
    let preview = Config::parse(&every, "lairport.toml").unwrap();
    assert!(preview.picks_server());

    let files = plain.generated_files(&[]);
    assert!(!files.iter().any(|file| file.path == "capabilities/connect.json"));
    assert!(!plain.plugins_rs().contains("open_server"));
    assert_eq!(plain.tauri_config()["app"]["security"]["capabilities"], json!(["mobile", "desktop"]));

    for config in [&development, &preview] {
        let files = config.generated_files(&[]);
        let contents = |path: &str| &files.iter().find(|file| file.path == path).unwrap().contents;
        for file in &files {
            assert!(!file.contents.contains("://*:*/*"), "{} opens native code to any server", file.path);
        }
        let connect: serde_json::Value = serde_json::from_str(contents("capabilities/connect.json")).unwrap();
        assert_eq!(connect["permissions"], json!(["lairport:allow-open-server", "lairport:allow-server-opened"]));
        assert!(connect.get("remote").is_none(), "{connect}");

        let config = config.tauri_config();
        let mut listed: Vec<&str> = config["app"]["security"]["capabilities"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|name| name.as_str())
            .collect();
        assert_eq!(listed.pop(), Some("connect"));
        let plugins = contents("src/plugins.rs");
        // `open_server` gives out what the server's pages have on each system, but not itself.
        let given = between(plugins, "const CAPABILITIES: &[&str] = &[\n", "    ];");
        let expected: String =
            listed.iter().map(|name| format!("        include_str!(\"../capabilities/{name}.json\"),\n")).collect();
        assert_eq!(given, expected);
        assert!(plugins.contains("tauri::generate_handler![servers::open_server]"));
        assert!(plugins.contains("fn opened_with(url: &Url)") && !plugins.contains("cfg(test)"));
        for left in ["SERVER_RULES", "CAPABILITY_FILES", "IS_NATIVE", "OPEN_SERVER", "use url::Url"] {
            assert!(!plugins.contains(left), "{left}");
        }
    }

    // Pages have every command of the app's own plugin but the connect page's.
    let build = &files.iter().find(|file| file.path == "build.rs").unwrap().contents;
    assert!(build.contains(r#"FOR_CONNECT_PAGE: &[&str] = &["open_server", "server_opened"];"#), "{build}");
    assert!(build.contains("commands.filter(|name| !FOR_CONNECT_PAGE.contains(name))"), "{build}");
    assert!(build.contains("lairport.commands(COMMANDS).default_permission(for_pages)"), "{build}");
}

/// The user's tap, a link, and the last page after a restart all go through the connect page.
#[test]
fn every_way_to_a_server_asks_for_its_native_access_first() {
    let config = Config::parse(&format!("{}preview = true\n", MINIMAL), "lairport.toml").unwrap();
    let page = config.connect_page().unwrap();
    let open = between(&page, "    async function open(url) {", "\n    }\n");
    assert!(open.find("if (!await allow(url)) return;").unwrap() < open.find("location.href = url.href").unwrap());
    let reopen = between(&page, "window.__lairportReopen = async (href) => {", "\n    };\n");
    assert!(reopen.contains("if (await allow(url)) location.href = url.href;"), "{reopen}");
    assert_eq!(page.matches("location.href = ").count(), 2);

    let ios = config.ios_plugin();
    let reopen = between(&ios, "        } else if onConnectPage(first) {", "\n    }\n");
    assert!(reopen.contains("window.__lairportReopen(") && !reopen.contains("webview.load("), "{reopen}");
    let android = config.android_plugin();
    let reopen = between(&android, "else if (picksServer && first.host == \"tauri.localhost\") {", "\n    }\n");
    assert!(reopen.contains("window.__lairportReopen(") && !reopen.contains("loadUrl("), "{reopen}");
}

/// A QR code from `lairport dev` names the server after the `#`, where preview.lairport.app doesn't
/// see it, and one from an older version in the query.
#[test]
fn a_preview_link_names_its_server_after_the_hash_or_in_the_query() {
    let toml = format!("{MINIMAL}preview = true\n\n[deep_links]\nhosts = [\"preview.lairport.app\"]\n");
    let config = Config::parse(&toml, "lairport.toml").unwrap();
    let plugins = config.plugins_rs();
    let page_for = between(&plugins, "    if PREVIEW {", "\n    }\n");
    assert!(page_for.contains("fragment.set_query(link.fragment());"), "{page_for}");
    assert!(page_for.contains("fragment.query_pairs().chain(link.query_pairs())"), "{page_for}");
    let page = config.connect_page().unwrap();
    assert!(page.contains("new URLSearchParams(url.hash.slice(1)).get('url') || url.searchParams.get('url')"));
}

/// Android takes the focus of a WebView that moves to another parent.
#[test]
fn the_page_keeps_its_focus_when_a_sheet_moves_it() {
    let source = Config::parse(MINIMAL, "lairport.toml").unwrap().android_plugin();
    for (moves, end) in [
        ("            parent.addView(column, index, params)\n", "this.frame = frame"),
        ("        parent.addView(sheet, ", "paintSheet()"),
        ("        card.removeView(refresh)\n", "column.importantForAccessibility"),
    ] {
        assert!(between(&source, moves, end).contains("requestFocus()"), "{moves}");
    }
}

/// The connect page asks before it opens a page on a server, so a link that starts the app goes there.
#[test]
fn a_deep_link_opens_its_page_on_the_server_the_user_picked() {
    let toml = format!("{MINIMAL}preview = true\n\n[deep_links]\nschemes = [\"acme\"]\n");
    let config = Config::parse(&toml, "lairport.toml").unwrap();
    let plugins = config.plugins_rs();
    assert!(plugins.contains("*LAST.lock().unwrap_or_else(PoisonError::into_inner) = Some(url.clone());"));
    let page_for = between(&plugins, "\nfn page_for(", "\n}\n");
    assert!(page_for.contains("servers::last().or_else(|| start_page(config))"), "{page_for}");
    assert!(page_for.contains("append_pair(\"page\", page.as_str())"), "{page_for}");

    let own = Config::parse(&format!("{MINIMAL}\n[deep_links]\nschemes = [\"acme\"]\n"), "lairport.toml").unwrap();
    let plugins = own.plugins_rs();
    let page_for = between(&plugins, "\nfn page_for(", "\n}\n");
    assert!(page_for.contains("let mut page = start_page(config)?;"), "{page_for}");
    assert!(!page_for.contains("servers::") && !page_for.contains("_SERVER"), "{page_for}");
}

#[test]
fn the_ios_tab_bar_comes_from_tabs_and_rules() {
    let config = Config::parse(FULL, "lairport.toml").unwrap();
    let plugin = config.ios_plugin();
    assert!(plugin.contains(r#"        LairportTab(title: "Home", path: "/dashboard", symbol: "house"),"#), "{plugin}");
    assert!(
        plugin.contains(r#"        LairportTab(title: "Settings", path: "/settings", symbol: "gear"),"#),
        "sf_symbol wins"
    );
    assert!(
        plugin.contains(
            r#"        LairportRule(patterns: lairportPatterns(["/new$", "/edit$"]), pullToRefresh: nil, header: nil, largeTitle: nil, presentation: "modal", saveOffline: nil),"#
        ),
        "{plugin}"
    );
    // The marker tells the server the app draws its own tab bar, so layouts can drop theirs.
    assert!(plugin.contains(r"\(system) Lairport/1.2.0 (ios; tabs; lairport/"), "{plugin}");
    assert!(!plugin.contains("TABS") && !plugin.contains("RULES") && !plugin.contains("MARKER"));
}

#[test]
fn the_android_tab_bar_comes_from_tabs_and_rules() {
    let config = Config::parse(FULL, "lairport.toml").unwrap();
    let plugin = config.android_plugin();
    assert!(plugin.contains(r#"        Tab("Home", "/dashboard", R.drawable.lairport_tab_home),"#), "{plugin}");
    assert!(plugin.contains(r#"        Tab("Settings", "/settings", R.drawable.lairport_tab_settings),"#));
    // `$` starts a template in Kotlin strings, so patterns keep it escaped.
    assert!(
        plugin.contains(
            r#"        Rule(listOfNotNull<Regex>(pattern("/new\$"), pattern("/edit\$")), null, null, "modal", null),"#
        ),
        "{plugin}"
    );
    assert!(!plugin.contains("TABS") && !plugin.contains("RULES") && !plugin.contains("BACKGROUND"));
    assert!(plugin.contains(r##"if (night) "#0B0B0F" else "#FFFFFF""##), "{plugin}");
    let light_only = Config::parse(&FULL.replace("dark_background = \"#0B0B0F\"\n", ""), "lairport.toml").unwrap();
    assert!(
        light_only.android_plugin().contains(r##"if (night) "#121212" else "#FFFFFF""##),
        "without dark_background, dark mode and setTheme('dark') still darken the bars"
    );

    let icons = config.android_tab_icons();
    let paths: Vec<&str> = icons.iter().map(|icon| icon.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "gen/android/app/src/main/res/drawable/lairport_tab_home.xml",
            "gen/android/app/src/main/res/drawable/lairport_tab_settings.xml"
        ]
    );
    assert!(icons[0].contents.contains("android:pathData=\"M240-200h120v-240"), "{}", icons[0].contents);

    // An app without tabs keeps one full-height WebView, and pull to refresh everywhere.
    let minimal = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert!(minimal.android_plugin().contains("private val tabs = listOf<Tab>(\n    )"));
    assert!(minimal.android_tab_icons().is_empty());
}

#[test]
fn the_native_header_comes_from_header_menu_and_rules() {
    let toml = format!(
        "{MINIMAL}\n[header]\n\n[[menu]]\ntitle = \"Help\"\npath = \"/help\"\nicon = \"bell\"\n\n\
         [[rules]]\npatterns = [\"^/login$\"]\nheader = false\n\n\
         [[rules]]\npatterns = [\"^/dashboard$\"]\nlarge_title = true\n"
    );
    let config = Config::parse(&toml, "lairport.toml").unwrap();

    let paths = config.path_configuration();
    assert_eq!(paths["settings"]["header"], true);
    assert_eq!(
        paths["settings"]["menu"],
        json!([{ "title": "Help", "path": "/help", "icon": { "ios": "bell", "android": "notifications" } }])
    );
    assert_eq!(paths["rules"][1]["properties"]["header"], false);
    // A key a rule leaves out comes from the rules before it, so it isn't written as a default.
    assert_eq!(paths["rules"][2]["properties"], json!({ "large_title": true }));

    let android = config.android_plugin();
    // Back goes through the page's own history: Chromium's goBack and goBackOrForward skip the
    // entries a tab's visit adds, so Back stuck on a tab's page (meir's phone, Dec 2026).
    assert!(!android.contains("webView.goBack") && !android.contains("canGoBack"), "{android}");
    assert!(android.contains("private val hasHeader = true"), "{android}");
    // A swipe that closes a page's own sheet, a modal <dialog>, reloaded the page beneath (Moto, Dec 2026).
    assert!(android.contains("dialogOnPage || webView.canScrollVertically(-1)"), "{android}");
    // The WebView doesn't know of a list that scrolls inside the page, so a pull in one reloaded the page (Moto, Dec 2026).
    assert!(android.contains("|| pageKeepsPull || waitsAboutPull() }"), "{android}");
    // The activity keeps running when dark mode changes, so the colors follow it there.
    assert!(
        android.contains("backdrop?.setImageDrawable(null)\n        webView?.post {\n            paint(newConfig)\n")
    );
    assert!(android.contains(r#"        Tab("Help", "/help", R.drawable.lairport_tab_notifications),"#), "{android}");
    assert!(
        android.contains(r#"Rule(listOfNotNull<Regex>(pattern("^/login\$")), null, false, null, null),"#),
        "{android}"
    );
    // The server's rules replace these once they arrive, so a deploy changes navigation without a new build.
    assert!(
        android.contains("private val builtInRules = listOf<Rule>(")
            && android.contains("/.well-known/lairport/path-configuration.json")
    );
    assert!(
        config.android_tab_icons().iter().any(|icon| icon.path.ends_with("lairport_tab_notifications.xml")),
        "menu icons ship as drawables"
    );
    let ios = config.ios_plugin();
    assert!(ios.contains("private let hasHeader = true"), "{ios}");
    assert!(ios.contains(r#"        LairportTab(title: "Help", path: "/help", symbol: "bell"),"#), "{ios}");
    assert!(ios.contains(
        r#"LairportRule(patterns: lairportPatterns(["^/dashboard$"]), pullToRefresh: nil, header: nil, largeTitle: true, presentation: nil, saveOffline: nil),"#
    ));
    assert!(!ios.contains("LIGHT_BG") && !ios.contains("        MENU"), "{ios}");
    // Without dark_background, dark mode takes the system's colors, so the status bar stays readable.
    assert!(ios.contains("dark ? UIColor.systemBackground : lairportColor(\"#FFFFFF\")"), "{ios}");
    assert!(ios.contains("dark ? UIColor.label : lairportColor(\"#18181B\")"), "{ios}");
    let themed = Config::parse(
        &toml.replace("[header]", "[splash]\ndark_background = \"#0A0A0A\"\n\n[header]"),
        "lairport.toml",
    )
    .unwrap();
    assert!(themed.ios_plugin().contains("dark ? lairportColor(\"#0A0A0A\") : lairportColor(\"#FFFFFF\")"));
    assert!(themed.ios_plugin().contains("dark ? lairportColor(\"#FAFAFA\") : lairportColor(\"#18181B\")"));
    // Android only tells Tauri a page's title, so pages send it to the header themselves.
    assert!(config.plugins_rs().contains("if ('PLATFORM' === 'android') {\n        let sent = null;"));
    assert!(config.user_agent_marker("android").contains("(android; header; actions; lairport/"));

    // Without [header], there is no header, but titles are still sent: a page that opens in a
    // sheet shows its title in the sheet's bar, which kept the page before's (Moto, Dec 2026).
    let minimal = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert!(minimal.android_plugin().contains("private val hasHeader = false"));
    assert!(minimal.ios_plugin().contains("private let hasHeader = false"));
    assert!(minimal.plugins_rs().contains("plugin:lairport|title"));
    assert!(minimal.user_agent_marker("android").contains("(android; none; lairport/"));

    // The menu opens from the header, so it needs one.
    let error = Config::parse(&toml.replace("[header]\n", ""), "lairport.toml").unwrap_err();
    assert!(format!("{error:?}").contains("add `[header]` to lairport.toml"), "{error:?}");
}

#[test]
fn well_known_files_verify_app_links() {
    let config = Config::parse(FULL, "lairport.toml").unwrap();
    let links = config.asset_links().unwrap();
    assert_eq!(links[0]["target"]["package_name"], "com.acme.app");
    assert_eq!(links[0]["target"]["sha256_cert_fingerprints"][0].as_str().unwrap().len(), 95);
    assert_eq!(
        config.apple_app_site_association().unwrap()["applinks"]["details"][0]["appIDs"],
        json!(["ABCDE12345.com.acme.app"])
    );

    // Passkeys and saved passwords go with the links, unless the app leaves them out.
    let relations = |config: &Config| config.asset_links().unwrap()[0]["relation"].clone();
    let handle_urls = "delegate_permission/common.handle_all_urls";
    assert_eq!(relations(&config), json!([handle_urls, "delegate_permission/common.get_login_creds"]));
    let links_only = FULL.replace("[deep_links]\n", "[deep_links]\ncredentials = false\n");
    assert_eq!(relations(&Config::parse(&links_only, "lairport.toml").unwrap()), json!([handle_urls]));

    // Without app link hosts there is nothing for Android or iOS to verify.
    let minimal = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert_eq!(minimal.asset_links(), None);
    assert_eq!(minimal.apple_app_site_association(), None);

    let error =
        Config::parse(&format!("{MINIMAL}\n[deep_links]\nandroid_fingerprints = [\"14:6D\"]\n"), "lairport.toml")
            .unwrap_err();
    assert!(format!("{error:?}").contains("`14:6D` is not a SHA-256 fingerprint"), "{error:?}");
}

#[test]
fn the_schema_documents_every_table() {
    let schema = lairport_config::json_schema();
    let tables: Vec<&String> = schema["properties"].as_object().unwrap().keys().collect();

    assert_eq!(
        tables,
        [
            "app",
            "server",
            "dev",
            "ios",
            "android",
            "desktop",
            "icon",
            "splash",
            "deep_links",
            "permissions",
            "plugins",
            "network",
            "shell",
            "cli",
            "updater",
            "tabs",
            "header",
            "menu",
            "rules",
            "release",
            "cloud",
            "profiles"
        ]
    );
    assert_eq!(schema["required"], json!(["app", "server"]));
}

/// Every table in the schema, by its place, such as `#/$defs/App`.
fn schema_tables<'a>(node: &'a serde_json::Value, at: String, tables: &mut Vec<(String, &'a serde_json::Value)>) {
    if node["properties"].is_object() {
        tables.push((at.clone(), node));
    }
    for (key, child) in node.as_object().into_iter().flatten() {
        schema_tables(child, format!("{at}/{key}"), tables);
    }
}

#[test]
fn the_schema_refuses_unknown_keys_and_bad_values() {
    let schema = lairport_config::json_schema();
    let mut tables = Vec::new();
    schema_tables(&schema, "#".into(), &mut tables);
    let names: Vec<&str> = tables.iter().map(|(at, _)| at.as_str()).collect();
    for name in ["#", "#/$defs/App", "#/$defs/Header", "#/$defs/Profile", "#/$defs/CloudEnvironment"] {
        assert!(names.contains(&name), "{name}: {names:?}");
    }
    for (at, table) in tables {
        assert_eq!(table["additionalProperties"], false, "{at}");
    }

    // Tables whose keys the developer names stay open.
    let defs = &schema["$defs"];
    assert_eq!(defs["Ios"]["properties"]["info_plist"]["additionalProperties"], true);
    assert_eq!(defs["Android"]["properties"]["meta_data"]["additionalProperties"]["type"], "string");

    // Bad values.
    for (table, key) in [
        ("App", "id"),
        ("App", "version"),
        ("App", "license"),
        ("Ios", "team_id"),
        ("Ios", "minimum_version"),
        ("Splash", "background"),
        ("Splash", "dark_background"),
        ("CloudSettings", "repo"),
        ("CliArg", "name"),
        ("CliArg", "short"),
    ] {
        assert!(defs[table]["properties"][key]["pattern"].is_string(), "{table}.{key}");
    }
    for (table, key) in [
        ("Server", "allowed_hosts"),
        ("DeepLinks", "hosts"),
        ("DeepLinks", "schemes"),
        ("Network", "hosts"),
        ("Android", "required_features"),
    ] {
        assert!(defs[table]["properties"][key]["items"]["pattern"].is_string(), "{table}.{key}");
    }
    assert_eq!(defs["Android"]["properties"]["min_sdk"]["minimum"], 24);
    assert_eq!(defs["Android"]["properties"]["compile_sdk"]["minimum"], 36);

    // A profile takes the file's keys, and needs none of them.
    assert_eq!(schema["properties"]["profiles"]["additionalProperties"], json!({ "$ref": "#/$defs/Profile" }));
    let profile = &defs["Profile"];
    let keys = profile["properties"].as_object().unwrap();
    assert!(keys.contains_key("server") && !keys.contains_key("profiles") && !keys.contains_key("cloud"));
    assert!(!profile.to_string().contains("\"required\""));
    assert_eq!(profile["properties"]["app"]["properties"]["id"]["type"], "string");
    assert_eq!(defs["App"]["required"], json!(["name", "id"]));
}

#[test]
fn the_android_manifest_gets_one_permission_block_that_follows_lairport_toml() {
    let template = include_str!("AndroidManifest.xml");
    let config = Config::parse(FULL, "lairport.toml").unwrap();

    let patched = config.patch_android_manifest(template);
    let block_start = patched.find("<!-- lairport: permissions").expect("block inserted");
    assert!(block_start < patched.find("<application").unwrap(), "permissions go before <application");
    assert!(patched.contains("    <uses-permission android:name=\"android.permission.CAMERA\" />\n"));
    // `<input capture>` needs the camera app to be visible to the WebView (found on a Moto G Play).
    assert!(patched.contains(
        r#"<queries><intent><action android:name="android.media.action.IMAGE_CAPTURE" /></intent></queries>"#
    ));
    assert!(patched.contains("android.permission.USE_BIOMETRIC"));
    assert!(patched.contains("android.permission.POST_NOTIFICATIONS"));
    assert!(!patched.contains("RECORD_AUDIO"));
    assert_eq!(patched.matches("android.permission.INTERNET").count(), 1, "Tauri's own permissions stay");
    assert_eq!(config.patch_android_manifest(&patched), patched, "patching again changes nothing");
    // An <application> tag on one line gets the attributes inside it, once.
    let one_line = "<manifest>\n    <application android:label=\"Acme\">\n    </application>\n</manifest>\n";
    let patched_line = config.patch_android_manifest(one_line);
    assert!(
        patched_line
            .contains(r#"<application android:label="Acme" android:fullBackupContent="@xml/lairport_backup_rules""#),
        "{patched_line}"
    );
    assert!(
        patched_line.contains(r#"android:supportsRtl="true" android:enableOnBackInvokedCallback="true">"#),
        "{patched_line}"
    );
    assert_eq!(config.patch_android_manifest(&patched_line), patched_line);
    // Font and display size changes keep the activity, and the page in it (catalog EDGE-06).
    assert!(patched.contains(r#"android:configChanges="orientation|keyboardHidden|keyboard|screenSize|locale|smallestScreenSize|screenLayout|uiMode|fontScale|density|fontWeightAdjustment""#));

    // The WebView's cookies stay out of cloud backups and device transfers (catalog SEC-11).
    assert!(patched.contains(
        "    <application\n        android:fullBackupContent=\"@xml/lairport_backup_rules\"\n        android:dataExtractionRules=\"@xml/lairport_data_extraction_rules\"\n        android:supportsRtl=\"true\"\n        android:enableOnBackInvokedCallback=\"true\"\n        android:icon="
    ));
    for rules in config.android_backup_rules() {
        assert!(rules.contents.contains(r#"<exclude domain="root" path="app_webview" />"#), "{}", rules.path);
    }
    assert!(config.android_backup_rules()[1].contents.contains("<device-transfer>"));

    // Removing every permission from lairport.toml removes the block; the activity keeps its changes.
    let none = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert_eq!(
        none.patch_android_manifest(&patched),
        template
            .replace("screenLayout|uiMode\"", "screenLayout|uiMode|fontScale|density|fontWeightAdjustment\"")
            .replace(
                "    <application\n",
                "    <application\n        android:fullBackupContent=\"@xml/lairport_backup_rules\"\n        android:dataExtractionRules=\"@xml/lairport_data_extraction_rules\"\n        android:supportsRtl=\"true\"\n        android:enableOnBackInvokedCallback=\"true\"\n"
            )
    );
}

/// Google Play restricts these permissions, so the reason that iOS shows must not add them.
#[test]
fn only_photo_library_asks_android_for_the_users_photos() {
    const READS: [&str; 2] = [
        r#"<uses-permission android:name="android.permission.READ_MEDIA_IMAGES" />"#,
        r#"<uses-permission android:name="android.permission.READ_EXTERNAL_STORAGE" android:maxSdkVersion="32" />"#,
    ];
    let photos = format!("{MINIMAL}\n[permissions]\nphotos = \"Attach photos to expenses.\"\n");
    let config = Config::parse(&photos, "lairport.toml").unwrap();
    assert!(config.info_plist().contains("<key>NSPhotoLibraryUsageDescription</key>"));
    assert_eq!(config.android_permissions(), [""; 0]);

    let config = Config::parse(&format!("{MINIMAL}\n[android]\nphoto_library = true\n"), "lairport.toml").unwrap();
    assert_eq!(config.android_permissions(), READS);
    assert!(!config.info_plist().contains("NSPhotoLibraryUsageDescription"));
}

#[test]
fn versions_are_semver() {
    let numbers = "use three numbers, such as `1.2.0`";
    for (version, help) in [
        ("01.2.0", "use `1.2.0`"),
        ("2026.01.05", "use `2026.1.5`"),
        ("1.00.0", "use `1.0.0`"),
        ("1.2", numbers),
        ("1.2.0-beta", numbers),
        ("1.2.0+7", numbers),
        ("01.2.0-beta", numbers),
        ("99999999999999999999.0.0", numbers),
        ("099999999999999999999.0.0", numbers),
        ("+1.2.0", numbers),
        ("١.٢.٠", numbers),
    ] {
        let app = MINIMAL.replacen("[app]\n", &format!("[app]\nversion = \"{version}\"\n"), 1);
        let minimum = MINIMAL.replacen("[app]\n", &format!("[app]\nminimum_version = \"{version}\"\n"), 1);
        let rule = format!("{MINIMAL}\n[[rules]]\npatterns = [\"^/notes$\"]\nminimum_version = \"{version}\"\n");
        for (key, source) in
            [("app.version", app), ("app.minimum_version", minimum), ("rules[0].minimum_version", rule)]
        {
            let error = errors(&source);
            let (path, _, message, found) = summary(&error).remove(0);
            assert_eq!(path, key);
            assert_eq!(message, format!("`{version}` is not a version"));
            assert_eq!(found.as_deref(), Some(help), "{key} = {version}");
        }
    }

    for version in ["2026.1.5", "0.0.0", "10.20.30"] {
        let app = MINIMAL.replacen("[app]\n", &format!("[app]\nversion = \"{version}\"\n"), 1);
        Config::parse(&app, "lairport.toml").unwrap();
    }

    // Editors use the schema's pattern, and agree.
    let schema = lairport_config::json_schema();
    let pattern =
        regex::Regex::new(schema["$defs"]["App"]["properties"]["version"]["pattern"].as_str().unwrap()).unwrap();
    assert!(["2026.1.5", "0.0.0", "10.20.30"].iter().all(|version| pattern.is_match(version)));
    assert!(!["2026.01.05", "1.2", "1.2.0-beta", "١.٢.٠"].iter().any(|version| pattern.is_match(version)));
}

#[test]
fn orientation_reaches_the_manifest_and_the_iphone_info_plist() {
    let template = include_str!("AndroidManifest.xml");
    let with = |orientation: &str| {
        Config::parse(
            &MINIMAL.replacen(
                "id = \"com.acme.app\"",
                &format!("id = \"com.acme.app\"\norientation = \"{orientation}\""),
                1,
            ),
            "lairport.toml",
        )
        .unwrap()
    };

    let portrait = with("portrait");
    let patched = portrait.patch_android_manifest(template);
    assert!(
        patched.contains(r#"|fontScale|density|fontWeightAdjustment" android:screenOrientation="portrait""#),
        "{patched}"
    );
    assert_eq!(portrait.patch_android_manifest(&patched), patched, "patching again changes nothing");
    // Changing it replaces the attribute, and `any` removes it.
    let landscape = with("landscape").patch_android_manifest(&patched);
    assert_eq!(landscape.matches("android:screenOrientation=").count(), 1);
    assert!(landscape.contains(r#"android:screenOrientation="sensorLandscape""#));
    let any = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert_eq!(any.patch_android_manifest(&patched), any.patch_android_manifest(template));
    assert!(!any.patch_android_manifest(template).contains("screenOrientation"));

    // The iPhone's ways only: an iPad keeps its own key, with every way.
    assert!(portrait.info_plist().contains(
        "<key>UISupportedInterfaceOrientations</key>\n    <array>\n        <string>UIInterfaceOrientationPortrait</string>\n    </array>\n"
    ));
    assert!(with("landscape").info_plist().contains(
        "<string>UIInterfaceOrientationLandscapeLeft</string>\n        <string>UIInterfaceOrientationLandscapeRight</string>"
    ));
    assert!(!portrait.info_plist().contains("~ipad"));
    // An app that already sets the key in [ios.info_plist] keeps its own.
    let own = Config::parse(
        &format!(
            "{}\n[ios.info_plist]\nUISupportedInterfaceOrientations = [\"UIInterfaceOrientationPortraitUpsideDown\"]\n",
            MINIMAL.replacen("id = \"com.acme.app\"", "id = \"com.acme.app\"\norientation = \"portrait\"", 1)
        ),
        "lairport.toml",
    )
    .unwrap();
    assert_eq!(own.info_plist().matches("UISupportedInterfaceOrientations").count(), 1);
    assert!(own.info_plist().contains("UIInterfaceOrientationPortraitUpsideDown"));
}

#[test]
fn any_orientation_lists_every_way() {
    // Tauri merges the file over the last build's, so leaving the key out would keep `portrait`.
    let any = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert_eq!(
        any.info_plist_entries()["UISupportedInterfaceOrientations"],
        json!([
            "UIInterfaceOrientationPortrait",
            "UIInterfaceOrientationLandscapeLeft",
            "UIInterfaceOrientationLandscapeRight"
        ])
    );
}

#[test]
fn deep_link_schemes_join_the_apps_own_url_types() {
    let config = Config::parse(
        &format!(
            "{MINIMAL}\n[deep_links]\nschemes = [\"acme\", \"acme-beta\"]\n\n[ios.info_plist]\nCFBundleURLTypes = [{{ CFBundleURLSchemes = [\"fb123\"] }}]\n"
        ),
        "lairport.toml",
    )
    .unwrap();
    // The deep-link plugin's build script writes the first entry the same way.
    let types = json!([
        { "CFBundleURLSchemes": ["acme", "acme-beta"], "CFBundleURLName": "$(PRODUCT_BUNDLE_IDENTIFIER).acme" },
        { "CFBundleURLSchemes": ["fb123"] },
    ]);
    assert_eq!(config.info_plist_entries()["CFBundleURLTypes"], types);

    let printed: serde_json::Value = plist::from_bytes(config.info_plist().as_bytes()).unwrap();
    assert_eq!(printed, json!(config.info_plist_entries()));

    let plain = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert!(!plain.info_plist_entries().contains_key("CFBundleURLTypes"));
}

#[test]
fn ios_entitlements_join_push_link_hosts_and_the_apps_own() {
    let plain = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert!(plain.ios_entitlements().is_empty());

    let config = Config::parse(
        &format!(
            "{MINIMAL}{}",
            indoc! {r#"
                [permissions]
                notifications = true

                [plugins]
                push-notifications = true

                [deep_links]
                hosts = ["acme.com", "*.acme.dev"]

                [ios.entitlements]
                "com.apple.security.application-groups" = ["group.com.acme.app"]
                "com.apple.developer.associated-domains" = ["webcredentials:acme.com"]
            "#}
        ),
        "lairport.toml",
    )
    .unwrap();
    assert_eq!(
        json!(config.ios_entitlements()),
        json!({
            "aps-environment": "development",
            "com.apple.developer.associated-domains":
                ["applinks:acme.com", "applinks:*.acme.dev", "webcredentials:acme.com"],
            "com.apple.security.application-groups": ["group.com.acme.app"],
        })
    );
}

#[test]
fn the_dev_plist_allows_local_networking_and_keeps_the_apps_keys() {
    let dev = |toml: &str| -> serde_json::Value {
        let config = Config::parse(&format!("{MINIMAL}{toml}"), "lairport.toml").unwrap();
        plist::from_bytes(config.dev_info_plist().as_bytes()).unwrap()
    };
    assert_eq!(
        dev(""),
        json!({
            "NSAppTransportSecurity": { "NSAllowsLocalNetworking": true },
            "NSLocalNetworkUsageDescription": "Loads your app from lairport dev on your computer.",
        })
    );
    assert_eq!(
        dev(indoc! {r#"
            [ios.info_plist]
            NSLocalNetworkUsageDescription = "Finds your printer."
            NSAppTransportSecurity = { NSExceptionDomains = { "cdn.acme.com" = { NSExceptionAllowsInsecureHTTPLoads = true } } }
        "#}),
        json!({
            "NSAppTransportSecurity": {
                "NSExceptionDomains": { "cdn.acme.com": { "NSExceptionAllowsInsecureHTTPLoads": true } },
                "NSAllowsLocalNetworking": true,
            },
            "NSLocalNetworkUsageDescription": "Finds your printer.",
        })
    );
    // iOS would ignore `NSAllowsArbitraryLoads` next to the local networking key.
    let open = dev("[ios.info_plist]\nNSAppTransportSecurity = { NSAllowsArbitraryLoads = true }\n");
    assert_eq!(open["NSAppTransportSecurity"], json!({ "NSAllowsArbitraryLoads": true }));
    let media = dev(
        "[ios.info_plist]\nNSAppTransportSecurity = { NSAllowsArbitraryLoads = true, NSAllowsArbitraryLoadsForMedia = true }\n",
    );
    assert_eq!(media["NSAppTransportSecurity"]["NSAllowsLocalNetworking"], true);
}

#[test]
fn ios_ipad_false_builds_for_iphone_only() {
    // The end of the `project.yml` that Tauri CLI 2.13 generates, with the parts that look alike.
    let project = indoc! {r#"
        name: app
        settingGroups:
          app:
            base:
              PRODUCT_NAME: Acme
        targetTemplates:
          app:
            settings:
              groups: [app]
        targets:
          app_iOS:
            type: application
            settings:
              base:
                ENABLE_BITCODE: false
                ARCHS: [arm64]
              groups: [app]
            dependencies:
              - sdk: UIKit.framework
    "#};
    let ipad = Config::parse(MINIMAL, "lairport.toml").unwrap();
    let iphone = Config::parse(&format!("{MINIMAL}\n[ios]\nipad = false\n"), "lairport.toml").unwrap();
    let with = |family: &str| {
        project.replace(
            "        ENABLE_BITCODE",
            &format!("        TARGETED_DEVICE_FAMILY: \"{family}\"\n        ENABLE_BITCODE"),
        )
    };

    assert_eq!(ipad.patch_ios_project(project), with("1,2"));
    assert_eq!(iphone.patch_ios_project(project), with("1"));
    assert_eq!(iphone.patch_ios_project(&with("1")), with("1"), "patching again changes nothing");
    assert_eq!(iphone.patch_ios_project(&with("1,2")), with("1"));
    assert_eq!(ipad.patch_ios_project("name: app\n"), "name: app\n");
}

#[test]
fn the_files_plugin_keeps_to_the_apps_own_folders() {
    let files = Config::parse(MINIMAL, "lairport.toml").unwrap().generated_files(&[]);
    let contents = |path: &str| &files.iter().find(|file| file.path == path).unwrap().contents;
    let commands = ["move_file", "copy_file", "list", "delete_file"];
    let allowed = between(contents("build.rs"), ".commands(&[", "])");
    let allowed: Vec<&str> = allowed.split('"').skip(1).step_by(2).collect();
    assert_eq!(allowed, commands);
    let plugins = contents("src/plugins.rs");
    let handled = between(plugins, "permission for each.\n", "]");
    assert_eq!(handled.split(',').map(str::trim).collect::<Vec<_>>(), commands);
    // On the desktop, the documents folder is the user's own.
    assert_eq!(plugins.matches("document_dir()").count(), 1);
    assert!(plugins.contains("if cfg!(mobile) {\n            own.insert(0, path.document_dir()"));
    assert!(!plugins.contains("cfg(test)") && !plugins.contains("APP_FILES"), "{plugins}");
}

#[test]
fn the_generated_build_script_has_no_unwrap() {
    let config = Config::parse(MINIMAL, "lairport.toml").unwrap();
    let files = config.generated_files(&[]);
    let script = &files.iter().find(|file| file.path == "build.rs").unwrap().contents;
    assert!(!script.contains(".unwrap()"), "{script}");
    assert!(
        script.contains("cannot copy ios/{file}; {hint}") && script.contains("run `lairport sync` to write it again")
    );
    for file in ["LairportPlugin", "LairportScreens"] {
        assert!(script.contains(&format!("copy_swift(\"{file}.swift\");")));
    }
}

#[test]
fn names_with_file_name_characters_still_build_and_show_in_full() {
    // Tauri refuses `/ \ : * ? " < > |` in productName, which also names files (catalog GEN-01).
    let config =
        Config::parse(&MINIMAL.replacen("name = \"Acme\"", r#"name = 'Say "Hi": Bikes'"#, 1), "lairport.toml").unwrap();
    assert_eq!(config.tauri_config()["productName"], "Say Hi Bikes");
    assert_eq!(config.binary_name(), "say-hi-bikes");
    assert!(
        config.info_plist().contains("<key>CFBundleDisplayName</key>\n    <string>Say &quot;Hi&quot;: Bikes</string>")
    );
    assert!(
        config
            .patch_android_strings("<string name=\"app_name\">x</string>\n")
            .contains(r#""Say \&quot;Hi\&quot;: Bikes""#)
    );
    let only_symbols =
        Config::parse(&MINIMAL.replacen("name = \"Acme\"", r#"name = "???""#, 1), "lairport.toml").unwrap();
    assert_eq!(only_symbols.product_name(), "app");
    assert_eq!(only_symbols.binary_name(), "app");
}

#[test]
fn the_android_app_name_follows_lairport_toml_after_a_rename() {
    // What `cargo tauri android init` wrote for the app's first name (catalog GEN-01).
    let template = "<resources>\n    <string name=\"app_name\">\"Laravel Rust Skeleton\"</string>\n    <string name=\"main_activity_title\">\"Laravel Rust Skeleton\"</string>\n</resources>\n";
    let named = |name: &str| {
        Config::parse(&MINIMAL.replacen("name = \"Acme\"", &format!("name = {name:?}"), 1), "lairport.toml").unwrap()
    };
    let patched = named("Bob's Bikes & Co").patch_android_strings(template);
    assert_eq!(
        patched,
        "<resources>\n    <string name=\"app_name\">\"Bob's Bikes &amp; Co\"</string>\n    <string name=\"main_activity_title\">\"Bob's Bikes &amp; Co\"</string>\n</resources>\n"
    );
    assert_eq!(named("Bob's Bikes & Co").patch_android_strings(&patched), patched, "patching again changes nothing");
    // aapt treats `\` and `"` as escapes even inside quotes.
    assert!(
        named(r#"Say "hi" \o/"#).patch_android_strings(template).contains(r#">"Say \&quot;hi\&quot; \\o/"</string>"#)
    );
}

#[test]
fn the_desktop_app_leaves_out_phone_only_plugins() {
    let config = Config::parse(FULL, "lairport.toml").unwrap();

    let capability = config.capabilities("desktop", &[config.origin_pattern()], DESKTOPS).remove(0);
    assert_eq!(capability["platforms"], json!(["linux", "macOS", "windows"]));
    assert_eq!(capability["remote"]["urls"], json!(["https://acme.com/*"]));
    assert_eq!(
        capability["permissions"],
        json!([
            "core:event:allow-listen",
            "core:event:allow-unlisten",
            "core:path:allow-resolve-directory",
            "core:resources:allow-close",
            "core:webview:allow-internal-toggle-devtools",
            "core:webview:allow-print",
            "core:webview:allow-set-webview-zoom",
            "deep-link:default",
            "dialog:default",
            "opener:allow-open-url",
            "opener:allow-default-urls",
            "os:default",
            "lairport:default",
            "lairport-files:default",
            "allow-app-commands"
        ])
    );
    assert_eq!(config.capabilities("mobile", &[], PHONES)[0]["platforms"], json!(["iOS", "android"]));

    let tauri = config.tauri_config();
    assert_eq!(tauri["mainBinaryName"], "acme", "not every app's Cargo package name, `mobile`");
    assert_eq!(tauri["app"]["security"]["capabilities"], json!(["mobile", "desktop", "macos"]));
    assert_eq!(tauri["plugins"]["deep-link"]["desktop"], json!({ "schemes": ["acme"] }));
    assert_eq!(tauri["bundle"]["macOS"]["bundleVersion"], "7");
    let icons = tauri["bundle"]["icon"].as_array().unwrap();
    assert_eq!(icons[0], "icons/icon.png", "the source stays first, as the Linux window icon");
    assert!(icons.contains(&json!("icons/icon.ico")) && icons.contains(&json!("icons/icon.icns")));
    // Linux packages file a PNG under its size, and a `@2x` one under twice its size.
    assert!(icons.contains(&json!("icons/256x256.png")) && icons.contains(&json!("icons/512x512.png")));
    assert!(!icons.iter().any(|icon| icon.as_str().unwrap().contains("@2x")), "{icons:?}");
    // Linux menus and package managers, and macOS's Finder, describe and file the app.
    assert_eq!(tauri["bundle"]["category"], "finance");
    assert_eq!(tauri["bundle"]["shortDescription"], "Expenses for teams that travel.");
    assert_eq!(tauri["bundle"]["license"], "MIT");
    assert_eq!(tauri["bundle"]["homepage"], "https://acme.com");

    // Phone-only plugins build only for phones; the rest, link routing, and deep links run everywhere.
    let plugins = config.plugins_rs();
    assert!(plugins.contains("    #[cfg(mobile)]\n    let builder = builder.plugin(tauri_plugin_haptics::init());"));
    assert!(plugins.contains("\n    let builder = builder.plugin(tauri_plugin_opener::init());"));
    assert!(!plugins.contains("#[cfg(mobile)]\n    let builder = builder.plugin(tauri_plugin_opener"), "{plugins}");
    assert!(!plugins.contains("#[cfg(mobile)]\n    let builder = builder.plugin(lairport())"), "{plugins}");
    assert!(plugins.contains("#[cfg(desktop)]\n    let builder = builder.plugin(tauri_plugin_single_instance::init("));
    assert!(plugins.contains(".replace(\"PLATFORM\", std::env::consts::OS)"), "pages learn the desktop's name");

    // macOS asks with the same reasons as iOS.
    let plist = config.macos_info_plist();
    assert!(plist.contains("<key>NSCameraUsageDescription</key>\n    <string>Scan receipts"), "{plist}");
    assert!(!plist.contains("NSFaceIDUsageDescription"));

    // The ad-hoc signature's hardened runtime allows only the devices the app has permissions for.
    assert_eq!(tauri["bundle"]["macOS"]["signingIdentity"], "-");
    assert_eq!(tauri["bundle"]["macOS"]["entitlements"], "Entitlements.plist");
    let entitlements = config.macos_entitlements();
    assert!(entitlements.contains("<key>com.apple.security.device.camera</key>\n    <true/>"), "{entitlements}");
    assert!(!entitlements.contains("audio-input"), "{entitlements}");
    assert!(config.generated_files(&[]).iter().any(|file| file.path == "Entitlements.plist"));
}

/// What the generated capability files grant on `os`, beyond what every app's pages get.
fn plugin_permissions_on(config: &Config, os: &str) -> Vec<String> {
    let listed = config.tauri_config()["app"]["security"]["capabilities"].clone();
    config
        .generated_files(&[])
        .iter()
        .filter_map(|file| file.path.strip_prefix("capabilities/")?.strip_suffix(".json").map(|name| (name, file)))
        .flat_map(|(name, file)| {
            let capability: serde_json::Value = serde_json::from_str(&file.contents).unwrap();
            assert_eq!(capability["identifier"], name);
            assert_eq!(capability["remote"]["urls"], json!(["https://acme.com/*"]), "{name}");
            assert!(listed.as_array().unwrap().contains(&json!(name)), "tauri.conf.json leaves out {name}");
            let here = capability["platforms"].as_array().unwrap().contains(&json!(os));
            if here { capability["permissions"].as_array().unwrap().clone() } else { Vec::new() }
        })
        .map(|permission| permission.as_str().unwrap().to_owned())
        .filter(|name| !of_the_shell(name))
        .collect()
}

/// Whether every app has the permission, whatever its plugins.
fn of_the_shell(permission: &str) -> bool {
    permission.starts_with("core:")
        || ["lairport:default", "lairport-files:default", "allow-app-commands"].contains(&permission)
}

#[test]
fn each_system_gets_the_permissions_of_its_own_plugins() {
    let app = format!(
        "{MINIMAL}\n[permissions]\nbiometrics = \"Unlock.\"\nnotifications = true\n\n\
         [plugins]\nbiometric = true\nnotification = true\npush-notifications = true\nreview = true\n"
    );
    let config = Config::parse(&app, "lairport.toml").unwrap();
    let phone = [
        "biometric:default",
        "dialog:default",
        "notifications:default",
        "opener:allow-open-url",
        "opener:allow-default-urls",
        "os:default",
        "lairport-review:default",
    ];
    let desktop =
        ["dialog:default", "notification:default", "opener:allow-open-url", "opener:allow-default-urls", "os:default"];
    assert_eq!(plugin_permissions_on(&config, "iOS"), phone);
    assert_eq!(plugin_permissions_on(&config, "android"), phone);
    assert_eq!(plugin_permissions_on(&config, "macOS"), [&desktop[..], &["biometric:default"]].concat());
    assert_eq!(plugin_permissions_on(&config, "windows"), desktop);
    assert_eq!(plugin_permissions_on(&config, "linux"), desktop);
}

#[test]
fn a_plugin_that_one_desktop_has_gets_a_capability_file_of_its_own() {
    let file = |config: &Config, path: &str| {
        config.generated_files(&[]).into_iter().find(|file| file.path == path).map(|file| file.contents)
    };
    let with = Config::parse(FULL, "lairport.toml").unwrap();
    assert!(!file(&with, "capabilities/desktop.json").unwrap().contains("biometric"));
    let macos: serde_json::Value = serde_json::from_str(&file(&with, "capabilities/macos.json").unwrap()).unwrap();
    assert_eq!(macos["platforms"], json!(["macOS"]));
    assert_eq!(macos["permissions"], json!(["biometric:default"]));
    let registered = "    #[cfg(any(mobile, target_os = \"macos\"))]\n    \
                      let builder = builder.plugin(tauri_plugin_biometric::init());\n";
    assert!(with.plugins_rs().contains(registered), "{}", with.plugins_rs());
    assert!(with.installed_plugins("macos").contains(&"biometric"));
    assert!(!with.installed_plugins("linux").contains(&"biometric"));

    let without = Config::parse(MINIMAL, "lairport.toml").unwrap();
    for os in EVERYWHERE {
        assert_eq!(file(&without, &format!("capabilities/{}.json", os.name())), None);
    }
    assert_eq!(without.tauri_config()["app"]["security"]["capabilities"], json!(["mobile", "desktop"]));
}

/// The three sources of a custom plugin, one for a single phone, and one that only adds a permission.
const CUSTOM: &str = indoc! {r#"
    [plugins.custom.hello]
    path = "plugins/hello"
    permissions = ["hello:default", { identifier = "hello:allow-open", allow = [{ path = "$APPDATA/*" }] }]

    [plugins.custom.siwa]
    version = "=1.0.0"
    platforms = ["ios"]
    permissions = ["siwa:default"]

    [plugins.custom.tray]
    crate = "acme-tray"
    git = "https://github.com/acme/tray"
    rev = "4f2a91c"
    features = ["menu"]
    init = "acme_tray::Builder::new( ).build()"
    platforms = ["ios", "android", "macos", "windows", "linux"]
    config = { icon = "tray.png", badge = { max = 9 } }

    [plugins.custom.window-title]
    permissions = ["core:window:allow-set-title"]
    platforms = ["macos", "windows", "linux"]
"#};

#[test]
fn custom_plugins_are_registered_granted_and_configured() {
    let config = Config::parse(&format!("{MINIMAL}\n{CUSTOM}"), "lairport.toml").unwrap();

    let on = |os| config.custom_plugins_on(os).into_iter().map(|(name, _)| name).collect::<Vec<_>>();
    assert_eq!(on(Os::Ios), ["hello", "siwa", "tray"]);
    assert_eq!(on(Os::Android), ["hello", "tray"]);
    assert_eq!(on(Os::Linux), ["tray", "window-title"]);
    let packages: Vec<Option<String>> =
        config.plugins.custom.iter().map(|(name, plugin)| plugin.package(name)).collect();
    let packages: Vec<Option<&str>> = packages.iter().map(Option::as_deref).collect();
    assert_eq!(packages, [Some("tauri-plugin-hello"), Some("tauri-plugin-siwa"), Some("acme-tray"), None]);

    // After Lairport's own, and each only where it runs.
    let plugins = config.plugins_rs();
    let registered = concat!(
        "    #[cfg(mobile)]\n    #[rustfmt::skip]\n",
        "    let builder = builder.plugin(tauri_plugin_hello::init());\n",
        "    #[cfg(target_os = \"ios\")]\n    #[rustfmt::skip]\n",
        "    let builder = builder.plugin(tauri_plugin_siwa::init());\n",
        "    #[rustfmt::skip]\n    let builder = builder.plugin(acme_tray::Builder::new( ).build());\n",
        "    let builder = builder.plugin(lairport());\n",
    );
    assert!(plugins.contains(registered), "{plugins}");
    assert_eq!(
        between(&plugins, "const PLUGINS: &[&str] = &[\n", "];"),
        concat!(
            "    \"dialog\",\n    \"opener\",\n    \"os\",\n    #[cfg(mobile)]\n    \"hello\",\n",
            "    #[cfg(target_os = \"ios\")]\n    \"siwa\",\n    \"tray\",\n",
            "    #[cfg(desktop)]\n    \"window-title\",\n",
        )
    );
    assert_eq!(config.installed_plugins("ios"), ["dialog", "opener", "os", "hello", "siwa", "tray"]);
    assert_eq!(config.installed_plugins("linux"), ["dialog", "opener", "os", "tray", "window-title"]);

    let granted = |os| config.capabilities("dev", &[], &[os])[0]["permissions"].as_array().unwrap().clone();
    let scoped = json!({ "identifier": "hello:allow-open", "allow": [{ "path": "$APPDATA/*" }] });
    for os in PHONES {
        assert!(granted(*os).contains(&json!("hello:default")) && granted(*os).contains(&scoped));
        assert!(!granted(*os).contains(&json!("core:window:allow-set-title")));
    }
    assert!(granted(Os::Ios).contains(&json!("siwa:default")));
    assert!(!granted(Os::Android).contains(&json!("siwa:default")));
    assert!(granted(Os::Linux).contains(&json!("core:window:allow-set-title")));
    assert!(!granted(Os::Linux).contains(&json!("hello:default")));

    let files = config.generated_files(&[]);
    let ios = files.iter().find(|file| file.path == "capabilities/ios.json").unwrap();
    let ios: serde_json::Value = serde_json::from_str(&ios.contents).unwrap();
    assert_eq!(ios["permissions"], json!(["siwa:default"]));

    // A plugin that takes no settings stops the app when it gets some, even an empty table.
    let tauri = config.tauri_config();
    assert_eq!(tauri["app"]["security"]["capabilities"], json!(["mobile", "ios", "desktop"]));
    assert_eq!(tauri["plugins"], json!({ "tray": { "icon": "tray.png", "badge": { "max": 9 } } }));
}

#[test]
fn custom_plugin_settings_sit_beside_deep_links() {
    let source = format!("{MINIMAL}\n[deep_links]\nschemes = [\"acme\"]\n\n{CUSTOM}");
    let plugins = Config::parse(&source, "lairport.toml").unwrap().tauri_config()["plugins"].clone();
    assert_eq!(plugins["deep-link"]["desktop"]["schemes"], json!(["acme"]));
    assert_eq!(plugins["tray"]["icon"], "tray.png");
}

/// An entry can't be named `camera`, but the community plugin of that name reads its settings there.
#[test]
fn a_community_plugin_works_beside_lairports_own() {
    for crate_name in ["tauri-plugin-camera", "tauri_plugin_camera"] {
        let source = format!(
            "{MINIMAL}\n[plugins]\ncamera = true\n\n[plugins.custom.my-camera]\ncrate = \"{crate_name}\"\n\
             version = \"=0.1.4\"\npermissions = [\"camera:default\"]\nconfig = {{ quality = 80 }}\n"
        );
        let config = Config::parse(&source, "lairport.toml").unwrap();
        assert_eq!(config.tauri_config()["plugins"], json!({ "camera": { "quality": 80 } }));
        let plugins = config.plugins_rs();
        assert!(plugins.contains("tauri_plugin_camera::init()") && plugins.contains("lairport_camera::init()"));
    }
}

#[test]
fn custom_plugin_mistakes_say_how_to_fix_them() {
    let problem = |name: &str, keys: &str| {
        let error = errors(&format!("{MINIMAL}\n[plugins.custom.{name}]\n{keys}"));
        let mut problems = summary(&error);
        assert_eq!(problems.len(), 1, "{keys}: {problems:?}");
        let (path, line, message, help) = problems.remove(0);
        assert!(line.is_some_and(|line| line >= 8), "{keys}: {line:?}");
        (error.issues()[0].code(), path, message, help.unwrap())
    };
    let invalid = "lairport_toml::invalid_value";
    let cases = [
        ("path = \"plugins/hello\"\nversion = \"1\"", "", "`plugins.custom.hello` has more than one source"),
        (
            "git = \"https://github.com/acme/hello\"",
            ".git",
            "`plugins.custom.hello` follows a git branch, so builds can change by themselves",
        ),
        ("git = \"g\"\nrev = \"a\"\ntag = \"v1\"", ".tag", "`plugins.custom.hello` has both a commit and a tag"),
        ("path = \"p\"\ntag = \"v1\"", ".tag", "`plugins.custom.hello.tag` needs `git`"),
        ("crate = \"acme\"", "", "`plugins.custom.hello` doesn't say where its crate comes from"),
        ("features = [\"a\"]", "", "`plugins.custom.hello` doesn't say where its crate comes from"),
        ("platforms = [\"ios\"]", "", "`plugins.custom.hello` does nothing"),
        ("version = \"1\"\ncrate = \"a b\"", ".crate", "`a b` is not a crate name"),
        ("version = \"1\"\ninit = \" \"", ".init", "`plugins.custom.hello.init` is empty"),
        ("version = \"\"", ".version", "`plugins.custom.hello.version` is empty"),
        ("path = \" \"", ".path", "`plugins.custom.hello.path` is empty"),
        ("git = \"\"", ".git", "`plugins.custom.hello.git` is empty"),
        ("git = \"g\"\nrev = \"\"", ".rev", "`plugins.custom.hello.rev` is empty"),
        ("git = \"g\"\ntag = \"\"", ".tag", "`plugins.custom.hello.tag` is empty"),
        ("version = \"1\"\nplatforms = []", ".platforms", "`plugins.custom.hello` runs on no system"),
        ("permissions = [\"a:b\", \"hello\"]", ".permissions[1]", "`hello` is not a permission"),
        ("permissions = [\"a:b:c\"]", ".permissions[0]", "`a:b:c` is not a permission"),
        (
            "permissions = [{ identifier = \"tauri-plugin-hello:default\" }]",
            ".permissions[0]",
            "`tauri-plugin-hello:default` is not a permission",
        ),
    ];
    for (keys, at, message) in cases {
        let (code, path, found, _) = problem("hello", keys);
        assert_eq!((code, path, found.as_str()), (invalid, format!("plugins.custom.hello{at}"), message));
    }
    assert_eq!(problem("hello", "permissions = [\"x\"]").3, "write it as `<plugin>:<name>`, such as `hello:default`");
    assert_eq!(
        problem("hello", "git = \"g\"\nrev = \"\"").3,
        "write it, such as `rev = \"4f2a91c\"`, or remove the line"
    );
    assert_eq!(problem("Hello", "version = \"1\"").2, "`Hello` is not a plugin name");

    // Lairport's own plugins, by name or by crate.
    for (name, keys, what, help) in [
        ("haptics", "version = \"2\"", "haptics", "set `haptics = true` under [plugins]"),
        (
            "buzz",
            "version = \"2\"\ncrate = \"tauri_plugin_haptics\"",
            "tauri_plugin_haptics",
            "set `haptics = true` under [plugins]",
        ),
        // Lairport's own has another name in Tauri, so the app can have both.
        (
            "camera",
            "version = \"2\"",
            "camera",
            "set `camera = true` under [plugins] for Lairport's plugin, or rename this entry, such as to \
             `[plugins.custom.my-camera]`, with `crate = \"tauri-plugin-camera\"`",
        ),
        (
            "camera",
            "init = \"mine::init()\"",
            "camera",
            "set `camera = true` under [plugins] for Lairport's plugin, or rename this entry, such as to \
             `[plugins.custom.my-camera]`",
        ),
        (
            "mine",
            "version = \"2\"\ncrate = \"lairport-camera\"",
            "lairport-camera",
            "set `camera = true` under [plugins]",
        ),
        ("upload", "version = \"2\"", "tauri-plugin-upload", "set `transfer = true` under [plugins]"),
        ("os", "version = \"2\"", "os", "remove this entry; every app has the plugin"),
        (
            "opener",
            "permissions = [\"opener:allow-reveal-item-in-dir\"]",
            "opener",
            "to only add permissions, give the entry another name, such as `[plugins.custom.opener-extras]`",
        ),
        (
            "single-instance",
            "version = \"2\"",
            "tauri-plugin-single-instance",
            "remove this entry; every desktop app has the plugin",
        ),
        (
            "window-state",
            "version = \"2\"\nplatforms = [\"macos\", \"windows\", \"linux\"]",
            "tauri-plugin-window-state",
            "remove this entry; every desktop app has the plugin",
        ),
        (
            "places",
            "version = \"2\"\ncrate = \"tauri-plugin-window-state\"",
            "tauri-plugin-window-state",
            "remove this entry; every desktop app has the plugin",
        ),
        // The name that a built-in plugin has in Tauri, though the crate is another.
        (
            "notifications",
            "version = \"1\"\ncrate = \"tauri-plugin-my-notifications\"",
            "notifications",
            "set `push-notifications = true` under [plugins]",
        ),
        (
            "single-instance",
            "init = \"one::init()\"",
            "single-instance",
            "remove this entry; every desktop app has the plugin",
        ),
        (
            "lairport-files",
            "path = \"plugins/files\"",
            "lairport-files",
            "names that start with `lairport` are Lairport's own; choose another",
        ),
    ] {
        let message = format!("`{what}` is built in, so it can't be a custom plugin");
        assert_eq!(
            problem(name, keys),
            ("lairport_toml::plugin_built_in", format!("plugins.custom.{name}"), message, help.to_owned())
        );
    }
    // More permissions of a built-in plugin are the developer's choice.
    let more = "[plugins.custom.opener-extras]\npermissions = [\"opener:allow-reveal-item-in-dir\"]\n\
                [plugins.custom.notifications]\npermissions = [\"notifications:allow-notify\"]\n";
    assert!(Config::parse(&format!("{MINIMAL}\n{more}"), "lairport.toml").is_ok());

    // Types and keys, checked against the schema.
    let (_, path, message, help) = problem("hello", "permissions = [3]");
    assert_eq!(
        (path.as_str(), message.as_str()),
        ("plugins.custom.hello.permissions[0]", "`plugins.custom.hello.permissions[0]` must be text or a table")
    );
    assert_eq!(help, "write text in quotes, such as `\"hello:default\"`");
    // One problem, not a second one about a plugin with no source.
    assert_eq!(problem("hello", "crate = \"acme\"\nversion = 1").1, "plugins.custom.hello.version");
    let (code, path, ..) = problem("hello", "permissions = [{ identifier = \"a:b\", alow = [] }]");
    assert_eq!((code, path.as_str()), ("lairport_toml::unknown_key", "plugins.custom.hello.permissions[0].alow"));
    let (_, path, _, help) = problem("hello", "version = \"1\"\nplatforms = [\"mac\"]");
    assert_eq!((path.as_str(), help.as_str()), ("plugins.custom.hello.platforms[0]", "did you mean `macos`?"));
}

#[test]
fn a_profile_can_change_a_custom_plugin_and_the_server_steps_over_a_bad_one() {
    let source = format!("{MINIMAL}\n{CUSTOM}\n[profiles.staging.plugins.custom.siwa]\nversion = \"=1.1.0\"\n");
    let staging = Config::parse_profile(&source, "lairport.toml", Some("staging")).unwrap();
    let siwa = &staging.plugins.custom["siwa"];
    assert_eq!((siwa.version.as_deref(), siwa.platforms.as_slice()), (Some("=1.1.0"), &[Os::Ios][..]));

    let bad = source.replace("rev = \"4f2a91c\"\n", "");
    let (config, issues) = Config::parse_lenient(&bad, "lairport.toml", None).unwrap();
    assert!(!issues.is_empty());
    assert!(config.plugins.custom.contains_key("hello"));
}

/// The only problem in the minimal file with `tables` added: its path, line, message, and help.
/// `tables` starts on line 8.
fn only_problem(tables: &str) -> (String, usize, String, String) {
    let mut problems = summary(&errors(&format!("{MINIMAL}\n{tables}\n")));
    assert_eq!(problems.len(), 1, "{tables}: {problems:?}");
    let (path, line, message, help) = problems.remove(0);
    (path, line.unwrap(), message, help.unwrap())
}

#[test]
fn network_hosts_name_the_servers_pages_reach() {
    let source = format!(
        "{MINIMAL}\n[network]\nhosts = [\"api.acme.com\", \"*.acme.dev\", \"api.acme.com:8443\", \"10.0.0.2\"]\n"
    );
    let config = Config::parse(&source, "lairport.toml").unwrap();
    assert_eq!(config.network.hosts, ["api.acme.com", "*.acme.dev", "api.acme.com:8443", "10.0.0.2"]);
    assert!(Config::parse(MINIMAL, "lairport.toml").unwrap().network.hosts.is_empty());

    let host = |host: &str| only_problem(&format!("[network]\nhosts = [\n\"api.acme.com\",\n\"{host}\",\n]"));
    assert_eq!(
        host("*"),
        (
            "network.hosts[1]".into(),
            11,
            "`*` in `network.hosts` lets pages reach every server".into(),
            "name each host, such as `api.acme.com`".into()
        )
    );
    for (bad, help) in [
        ("https://api.acme.dev/v1", "list the host only, as `api.acme.dev`"),
        ("wss://api.acme.dev:8443", "list the host only, as `api.acme.dev:8443`"),
        (
            "api.acme.com:99999",
            "use a hostname such as `api.acme.com`, `*.acme.dev` for every subdomain, or `api.acme.com:8443` for a port",
        ),
    ] {
        assert_eq!(host(bad), ("network.hosts[1]".into(), 11, format!("`{bad}` is not a hostname"), help.into()));
    }
}

#[test]
fn shell_commands_take_fixed_text_and_patterns() {
    let source = format!(
        "{MINIMAL}\n{}",
        indoc! {r#"
            [shell.commands.convert]
            program = "ffmpeg"
            args = ["-i", { pattern = "[\\w-]+\\.mov" }]

            [shell.commands.greet]
            program = "bash"
            args = ["-c", "echo hello"]
        "#}
    );
    let commands = Config::parse(&source, "lairport.toml").unwrap().shell.commands;
    let convert = &commands["convert"];
    assert_eq!(convert.program, "ffmpeg");
    assert_eq!(convert.args, [ShellArg::Fixed("-i".into()), ShellArg::Pattern { pattern: r"[\w-]+\.mov".into() }]);
    assert!(Config::parse(MINIMAL, "lairport.toml").unwrap().shell.commands.is_empty());

    let command = |program: &str, args: &str| {
        only_problem(&format!("[shell.commands.run]\nprogram = '{program}'\nargs = [\n\"-c\",\n{args},\n]"))
    };
    let any = r#"{ pattern = "[a-z]+" }"#;
    for program in
        ["bash", "/bin/sh", "python3.12", "pythonw.exe", "nodejs", r"C:\Windows\System32\CMD.EXE", "osascript"]
    {
        assert_eq!(
            command(program, any),
            (
                "shell.commands.run.program".into(),
                9,
                format!("`{program}` with a pattern runs any command a page sends"),
                "set `program` to the tool itself, or give fixed `args`".into()
            )
        );
    }
    let (path, line, message, _) = command(" ", any);
    assert_eq!((path.as_str(), line), ("shell.commands.run.program", 9));
    assert_eq!(message, "`shell.commands.run` needs a program");

    // The second is valid only in the group Lairport adds, and the third only without it.
    for pattern in ["[a-z", "a)|(b", "(?x)a #"] {
        let (path, line, message, help) = command("ffmpeg", &format!("{{ pattern = \"{pattern}\" }}"));
        assert_eq!((path.as_str(), line), ("shell.commands.run.args[1].pattern", 12));
        assert_eq!(message, format!("`{pattern}` is not a valid regular expression"));
        assert_eq!(help, "patterns use Rust regex syntax: https://docs.rs/regex/#syntax");
    }

    // Types and keys, checked against the schema.
    let (path, _, message, _) = command("ffmpeg", "3");
    assert_eq!(path, "shell.commands.run.args[1]");
    assert_eq!(message, "`shell.commands.run.args[1]` must be text or a table");
    let (path, ..) = command("ffmpeg", r#"{ pattern = "a", raw = true }"#);
    assert_eq!(path, "shell.commands.run.args[1].raw");
    assert_eq!(only_problem("[shell.commands.run]").2, "`shell.commands.run.program` is missing");
}

#[test]
fn cli_args_describe_the_desktop_apps_options() {
    let source = format!(
        "{MINIMAL}\n{}",
        indoc! {r#"
            [[cli.args]]
            name = "open"
            short = "o"
            takes_value = true
            description = "The page to open."

            [[cli.args]]
            name = "hidden"
        "#}
    );
    let args = Config::parse(&source, "lairport.toml").unwrap().cli.args;
    assert_eq!((args[0].name.as_str(), args[0].short.as_deref(), args[0].takes_value), ("open", Some("o"), true));
    assert_eq!(args[0].description.as_deref(), Some("The page to open."));
    assert_eq!((args[1].short.as_deref(), args[1].takes_value, args[1].description.as_deref()), (None, false, None));

    let second =
        |keys: &str| only_problem(&format!("[[cli.args]]\nname = \"open\"\nshort = \"o\"\n[[cli.args]]\n{keys}"));
    for (keys, key, line, message) in [
        ("name = \"--page\"", "name", 12, "`--page` is not an option name"),
        ("name = \"open\"", "name", 12, "`--open` is already an option"),
        ("name = \"help\"", "name", 12, "`--help` is already an option"),
        ("name = \"page\"\nshort = \"-p\"", "short", 13, "`-p` is not one letter or digit"),
        ("name = \"page\"\nshort = \"o\"", "short", 13, "`-o` is already an option"),
        ("name = \"page\"\nshort = \"V\"", "short", 13, "`-V` is already an option"),
    ] {
        let (path, found, text, _) = second(keys);
        assert_eq!((path, found, text.as_str()), (format!("cli.args[1].{key}"), line, message));
    }
}

#[test]
fn the_updater_has_a_key_and_an_https_address() {
    let updater = |keys: &str| format!("[updater]\npublic_key = \"dW50cnVzdGVk\"\n{keys}");
    let parse =
        |keys: &str| Config::parse(&format!("{MINIMAL}\n{}\n", updater(keys)), "lairport.toml").unwrap().updater;
    let url = "https://acme.com/updates/{{target}}-{{arch}}.json";
    let config = parse(&format!("url = \"{url}\""));
    assert_eq!((config.public_key.as_deref(), config.url.as_deref()), (Some("dW50cnVzdGVk"), Some(url)));
    assert_eq!(parse("").url, None);
    // A debug build can try an update from this computer.
    assert!(parse("url = \"http://localhost:8000/latest.json\"").url.is_some());

    assert_eq!(
        only_problem(&updater("url = \"http://acme.com/latest.json\"")),
        (
            "updater.url".into(),
            10,
            "`updater.url` must use https".into(),
            "a release build refuses to update over plain http; set `updater.url` to an https address, or remove it to use `server.url`".into()
        )
    );
    let (path, line, message, _) = only_problem(&updater("url = \"/updates\""));
    assert_eq!((path.as_str(), line), ("updater.url", 10));
    assert!(message.starts_with("`/updates` is not a URL"), "{message}");
}

#[test]
fn the_nfc_reason_reaches_the_iphone() {
    let with = |tables: &str| format!("{MINIMAL}\n{tables}\n");
    let source = with("[permissions]\nnfc = \"Read the tag on your equipment.\"");
    let config = Config::parse(&source, "lairport.toml").unwrap();
    assert_eq!(config.info_plist_entries()["NFCReaderUsageDescription"], "Read the tag on your equipment.");
    assert!(!config.macos_info_plist().contains("NFC"));
    let plain = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert!(!plain.info_plist_entries().contains_key("NFCReaderUsageDescription"));

    let (path, line, message, _) = only_problem("[permissions]\nnfc = \" \"");
    assert_eq!((path.as_str(), line, message.as_str()), ("permissions.nfc", 9, "`permissions.nfc` needs a reason"));
    let (path, line, _, help) = only_problem("[ios.info_plist]\nNFCReaderUsageDescription = \"Read tags.\"");
    assert_eq!((path.as_str(), line), ("ios.info_plist.NFCReaderUsageDescription", 9));
    assert_eq!(help, "remove it here and set `permissions.nfc` instead");
}

#[test]
fn a_profile_changes_the_new_tables_and_the_server_steps_over_a_bad_one() {
    let source = format!(
        "{MINIMAL}\n{}",
        indoc! {r#"
            [network]
            hosts = ["api.acme.com", "*"]

            [shell.commands.convert]
            program = "bash"
            args = [{ pattern = ".*" }]

            [profiles.staging.network]
            hosts = ["api.staging.acme.com"]

            [profiles.staging.shell.commands.convert]
            program = "ffmpeg"
        "#}
    );
    let (config, issues) = Config::parse_lenient(&source, "lairport.toml", None).unwrap();
    assert_eq!(
        places(&issues),
        [("network.hosts[1]".into(), Some(9)), ("shell.commands.convert.program".into(), Some(12))]
    );
    assert_eq!(config.network.hosts, ["api.acme.com"]);
    assert!(config.shell.commands.is_empty());

    let good = source.replace(", \"*\"", "").replace("program = \"bash\"", "program = \"magick\"");
    let staging = Config::parse_profile(&good, "lairport.toml", Some("staging")).unwrap();
    assert_eq!(staging.network.hosts, ["api.staging.acme.com"]);
    assert_eq!(
        (staging.shell.commands["convert"].program.as_str(), staging.shell.commands["convert"].args.len()),
        ("ffmpeg", 1)
    );
}

/// `lairport dev` builds for one system, so one capability has all of its plugins.
#[test]
fn capabilities_split_only_where_the_systems_differ() {
    let config = Config::parse(FULL, "lairport.toml").unwrap();
    let names = |systems: &[Os]| -> Vec<String> {
        let capabilities = config.capabilities("dev", &[], systems);
        capabilities.iter().map(|capability| capability["identifier"].as_str().unwrap().to_owned()).collect()
    };
    assert_eq!(names(PHONES), ["dev"]);
    assert_eq!(names(DESKTOPS), ["dev", "dev-macos"]);
    let mac = config.capabilities("dev", &[], &[Os::Macos]);
    assert_eq!(mac.len(), 1);
    assert!(mac[0]["permissions"].as_array().unwrap().contains(&json!("biometric:default")));
}

/// Every command `@lairport/core` calls is one some app grants, so narrowing a permission can't
/// break a method of `native`.
#[test]
fn core_permissions_match_the_adapter() {
    // The published crate comes without the npm package.
    let Ok(adapter) = std::fs::read_to_string("../../packages/mobile/src/index.ts") else { return };

    let config = Config::parse(MINIMAL, "lairport.toml").unwrap();
    let mut granted: Vec<String> =
        [config.capabilities("mobile", &[], PHONES), config.capabilities("desktop", &[], DESKTOPS)]
            .iter()
            .flatten()
            .flat_map(|capability| capability["permissions"].as_array().unwrap().clone())
            .map(|permission| permission.as_str().unwrap().to_owned())
            .collect();
    granted.extend(lairport_config::PLUGINS.iter().flat_map(|plugin| plugin.permissions).map(|&name| name.to_owned()));

    // A name the page builds, such as `plugin:media|${command}`, leaves the command empty.
    let call = regex::Regex::new(r"plugin:([a-z-]+)\|([a-z_]*)").unwrap();
    let calls: std::collections::BTreeSet<(&str, &str)> =
        call.captures_iter(&adapter).map(|call| call.extract::<2>().1.into()).collect();
    assert!(calls.contains(&("event", "listen")), "{calls:?}");

    let own: Vec<&str> = PLUGINS
        .iter()
        .filter(|plugin| plugin.maintainer == Maintainer::Lairport)
        .map(|plugin| plugin.key)
        .filter(|key| *key != "transfer")
        .collect();
    let renamed = between(&adapter, "const RENAMED = new Set([\n", "]);");
    let renamed: Vec<&str> = renamed.lines().map(|line| line.trim().trim_matches(['\'', ','])).collect();
    assert!(own.iter().all(|key| renamed.contains(key)), "{renamed:?}");

    for (plugin, command) in calls {
        let command = command.replace('_', "-");
        let core = format!("core:{plugin}:allow-{command}");
        // The page calls these by their new name first, and by this one in an older app.
        let name = if renamed.contains(&plugin) { format!("lairport-{plugin}") } else { plugin.to_owned() };
        let own = [format!("{name}:default"), format!("{name}:allow-{command}")];
        assert!(
            granted.iter().any(|name| *name == core || own.contains(name)),
            "no capability grants `plugin:{plugin}|{command}`"
        );
    }
}

#[test]
fn an_app_without_a_guarded_plugin_has_no_wrapper() {
    let plugins = Config::parse(MINIMAL, "lairport.toml").unwrap().plugins_rs();
    for unused in ["Guarded", "GUARDS", "mod guards", "fn transfer", "fn upload", "fn full_path", "fn store"] {
        assert!(!plugins.contains(unused), "{unused}");
    }
}

/// Tauri's upload and store plugins open any path a page names, so neither is ever registered bare.
#[test]
fn transfer_and_store_are_registered_behind_their_guards() {
    let app = format!("{MINIMAL}\n[plugins]\nstore = true\ntransfer = true\n");
    let plugins = Config::parse(&app, "lairport.toml").unwrap().plugins_rs();
    for (init, guard) in
        [("tauri_plugin_store::Builder::default().build()", "store"), ("tauri_plugin_upload::init()", "transfer")]
    {
        let guarded = format!(
            "    let plugin = {init};\n    let builder = builder.plugin(guarded(plugin, app_files::{guard}));\n"
        );
        assert!(plugins.contains(&guarded), "{plugins}");
        assert_eq!(plugins.matches(init).count(), 1);
        assert!(plugins.contains(&format!("    pub fn {guard}<R: Runtime>(")));
    }
    for placeholder in ["APP_FILES", "GUARDS", "_RULES"] {
        assert!(!plugins.contains(placeholder), "{placeholder}");
    }

    // On Android the main thread finds a folder, and it can be waiting for the call that a guard checks.
    let files = &plugins[plugins.find("\nmod app_files {").unwrap()..];
    let files = &files[..files.find("\n}\n").unwrap()];
    assert_eq!(files.matches("app.path()").count() + files.matches("webview.path()").count(), 1);
    assert!(files.contains(
        "fn find_folders<R: Runtime>(app: &AppHandle<R>) -> Answer<Folders> {\n        let path = app.path();"
    ));
}

/// Sites with an older `@lairport/core` call Tauri's upload plugin, so an app has both crates.
#[test]
fn transfer_brings_lairports_own_crate_with_the_apps_rules() {
    let config = Config::parse(&format!("{MINIMAL}\n[plugins]\ntransfer = true\n"), "lairport.toml").unwrap();
    let crates: Vec<&str> = config
        .enabled_plugins()
        .iter()
        .filter(|plugin| plugin.key == "transfer")
        .map(|plugin| plugin.crate_name)
        .collect();
    assert_eq!(crates, ["tauri-plugin-upload", "lairport-transfer"]);
    for os in ["iOS", "android", "macOS", "windows", "linux"] {
        let granted = plugin_permissions_on(&config, os);
        for permission in ["upload:default", "lairport-transfer:default"] {
            assert!(granted.iter().any(|name| name == permission), "{os}: {granted:?}");
        }
    }
    let plugins = config.plugins_rs();
    let registered = "\n    let builder = builder.plugin(lairport_transfer::with_rules(app_files::rules()));\n";
    assert!(plugins.contains(registered), "{plugins}");
    assert!(plugins.contains("    pub fn rules<R: Runtime>() -> lairport_transfer::Rules<R> {\n"));

    // Pages see the key once.
    assert_eq!(plugins.matches("    \"transfer\",\n").count(), 1);
    for os in ["ios", "linux"] {
        assert_eq!(config.installed_plugins(os).iter().filter(|key| **key == "transfer").count(), 1);
    }
    assert!(!Config::parse(MINIMAL, "lairport.toml").unwrap().plugins_rs().contains("lairport_transfer"));
}

#[test]
fn downloads_recordings_and_unfinished_photos_stay_out_of_backups() {
    let source = format!(
        "{MINIMAL}\n[permissions]\nmicrophone = \"Notes.\"\n\n[plugins]\ncamera = true\nmicrophone = true\ntransfer = true\n"
    );
    let with = Config::parse(&source, "lairport.toml").unwrap();
    let without = Config::parse(MINIMAL, "lairport.toml").unwrap();
    for (with, without) in with.android_backup_rules().iter().zip(without.android_backup_rules()) {
        for (domain, path) in
            [("external", "Documents/"), ("root", "lairport-files/recordings/"), ("sharedpref", "lairport_camera.xml")]
        {
            let exclude = format!(r#"<exclude domain="{domain}" path="{path}" />"#);
            assert!(with.contents.contains(&exclude), "{}", with.contents);
            assert!(!without.contents.contains(&exclude), "{}", without.contents);
        }
    }
}

/// A page can name any file, address or database it likes, so each plugin has to limit what it
/// opens. A new plugin fails here until it has a guard, or someone has read its commands.
#[test]
fn every_plugin_that_takes_a_path_is_guarded() {
    // Their permission has the scope, the plugin checks what the page names, or the user picks it.
    let limited =
        ["browser", "camera", "dialog", "media", "microphone", "oauth", "offline", "opener", "share", "sqlite"];
    let takes_none = [
        "autostart",
        "barcode-scanner",
        "biometric",
        "biometric-login",
        "cli",
        "clipboard-manager",
        "deep-link",
        "device",
        "geolocation",
        "haptics",
        "keyboard",
        "log",
        "nfc",
        "notification",
        "push-notifications",
        "os",
        "persisted-scope",
        "positioner",
        "privacy-screen",
        "process",
        "review",
        "secure-storage",
    ];
    for plugin in lairport_config::PLUGINS {
        // `lairport-transfer` asks the rules it's given about each file.
        let has_rules = plugin.init.contains("::with_rules(app_files::");
        let read = has_rules || limited.contains(&plugin.key) || takes_none.contains(&plugin.key);
        assert!(read != plugin.guard.is_some(), "{} needs a guard, or a line in one list", plugin.key);
    }
}

#[test]
fn prerelease_and_community_plugins_are_pinned() {
    for plugin in PLUGINS {
        let community = matches!(plugin.maintainer, Maintainer::Community(_));
        let pinned = plugin.version.starts_with('=');
        assert_eq!(pinned, community || plugin.version.contains('-'), "{} asks for {}", plugin.key, plugin.version);
    }
    let push = PLUGINS.iter().find(|plugin| plugin.key == "push-notifications").unwrap();
    assert_eq!((push.version, push.maintainer), ("=0.4.6", Maintainer::Community("Choochmeque")));
}

/// An app builds with the crates of this repository only when the pins are their versions.
#[test]
fn every_free_plugin_pin_matches_its_crate() {
    // The published crate comes without the plugins.
    let Ok(folders) = std::fs::read_dir("../../plugins") else { return };
    let mut crates: Vec<(String, String, String)> = folders
        .filter_map(|folder| std::fs::read_to_string(folder.unwrap().path().join("Cargo.toml")).ok())
        .map(|manifest| manifest.parse::<toml::Table>().unwrap())
        .filter_map(|manifest| {
            let package = manifest.get("package")?;
            let text = |key: &str| package[key].as_str().unwrap().to_owned();
            Some((text("name"), format!("={}", text("version")), text("license")))
        })
        .collect();
    let mut pins: Vec<(String, String, String)> = PLUGINS
        .iter()
        .filter(|plugin| plugin.maintainer == Maintainer::Lairport && plugin.registry.is_none())
        .map(|plugin| (plugin.crate_name.to_owned(), plugin.version.to_owned(), plugin.license.to_owned()))
        .collect();
    crates.sort();
    pins.sort();
    assert_eq!(pins, crates);
}

/// The names in the permissions and in `tauri.conf.json` are the ones Tauri takes from `links`.
#[test]
fn every_paid_plugin_matches_its_crate() {
    // Neither the published crate nor the public repository has the paid plugins.
    if !std::path::Path::new("../../premium").exists() {
        return;
    }
    for plugin in PLUGINS.iter().filter(|plugin| plugin.registry.is_some()) {
        let manifest = std::fs::read_to_string(format!("../../premium/{}/Cargo.toml", plugin.key)).unwrap();
        let package = &manifest.parse::<toml::Table>().unwrap()["package"];
        assert_eq!(package["name"].as_str(), Some(plugin.crate_name));
        assert_eq!((package["license-file"].as_str(), plugin.license), (Some("../LICENSE"), "Proprietary"));
        assert!(package["version"].as_str().unwrap().starts_with(&format!("{}.", plugin.version)), "{}", plugin.key);
        let name = package["links"].as_str().unwrap().trim_start_matches("tauri-plugin-");
        assert_eq!(plugin.permissions, [format!("{name}:default")]);
    }
}

#[test]
fn only_the_tauri_teams_plugins_count_as_theirs_and_have_a_tested_floor() {
    let tauri: Vec<(&str, &str)> = PLUGINS
        .iter()
        .filter(|plugin| plugin.maintainer == Maintainer::Tauri)
        .map(|plugin| (plugin.crate_name, plugin.version))
        .collect();
    assert_eq!(
        tauri,
        [
            ("tauri-plugin-autostart", "2.7"),
            ("tauri-plugin-barcode-scanner", "2.5.3"),
            ("tauri-plugin-biometric", "2.5"),
            ("tauri-plugin-cli", "2.5"),
            ("tauri-plugin-clipboard-manager", "2.5"),
            ("tauri-plugin-deep-link", "2.6.3"),
            ("tauri-plugin-dialog", "2.9"),
            ("tauri-plugin-fs", "2.8"),
            ("tauri-plugin-geolocation", "2.5"),
            ("tauri-plugin-global-shortcut", "2.4.1"),
            ("tauri-plugin-haptics", "2.4.2"),
            ("tauri-plugin-http", "2.10"),
            ("tauri-plugin-log", "2.10"),
            ("tauri-plugin-nfc", "2.4.2"),
            ("tauri-plugin-notification", "2.8.1"),
            ("tauri-plugin-opener", "2.7.3"),
            ("tauri-plugin-os", "2.4"),
            ("tauri-plugin-persisted-scope", "2.5"),
            ("tauri-plugin-positioner", "2.4"),
            ("tauri-plugin-process", "2.4"),
            ("tauri-plugin-shell", "2.6"),
            ("tauri-plugin-sql", "2.7"),
            ("tauri-plugin-store", "2.5.1"),
            ("tauri-plugin-stronghold", "2.4"),
            ("tauri-plugin-upload", "2.5"),
            ("tauri-plugin-updater", "2.14"),
            ("tauri-plugin-websocket", "2.5.1"),
        ]
    );
    for plugin in PLUGINS.iter().filter(|plugin| plugin.maintainer == Maintainer::Lairport) {
        assert!(plugin.crate_name.starts_with("lairport-"), "{}", plugin.crate_name);
    }
}

#[test]
fn the_plugin_reference_lists_every_key() {
    let page = plugins_reference();
    assert!(page.lines().next().unwrap().starts_with("<!-- Generated from "), "{page}");
    let rows: Vec<Vec<&str>> = page
        .lines()
        .filter_map(|line| line.strip_prefix("| `")?.strip_suffix(" |"))
        .map(|row| row.split(" | ").collect())
        .collect();

    let schema = lairport_config::json_schema();
    let mut keys: Vec<&str> =
        schema["$defs"]["Plugins"]["properties"].as_object().unwrap().keys().map(String::as_str).collect();
    // It holds tables, and is no plugin.
    keys.retain(|key| *key != "custom");
    let mut listed: Vec<&str> = rows.iter().map(|row| row[0].trim_end_matches('`')).collect();
    keys.sort();
    listed.sort();
    assert_eq!(listed, keys);

    for row in &rows {
        let [key, provides, maintainer, stage, ..] = row[..] else { panic!("{row:?}") };
        assert_eq!(row.len(), 6, "{row:?}");
        assert!(provides.ends_with('.'), "{key} has no description");
        assert!(!provides.contains("Alpha"), "{key} names its stage twice");
        assert!(maintainer == "Tauri" || !row.concat().to_lowercase().contains("official"), "{row:?}");
        assert!(["Stable", "Beta", "Alpha"].contains(&stage), "{row:?}");
    }
    let row = |key: &str| rows.iter().find(|row| row[0] == format!("{key}`")).unwrap()[2..].join(" | ");
    assert_eq!(row("biometric"), "Tauri | Beta | MIT OR Apache-2.0 | iOS, Android, macOS");
    assert_eq!(row("push-notifications"), "Choochmeque (community) | Alpha | MIT | iOS, Android");
    assert_eq!(row("sqlite"), "Lairport | Beta | Proprietary | iOS, Android");
    assert_eq!(row("transfer"), "Tauri and Lairport | Alpha | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux");

    // One row stands for every crate of a key, so they have to agree.
    for crates in PLUGINS.chunk_by(|one, next| one.key == next.key) {
        for plugin in crates {
            assert_eq!(
                (plugin.stage, plugin.license, plugin.platforms),
                (crates[0].stage, crates[0].license, crates[0].platforms),
                "{}",
                plugin.crate_name
            );
        }
    }
}

#[test]
fn push_takes_the_phones_from_the_notification_plugin() {
    let notification = PLUGINS.iter().find(|plugin| plugin.key == "notification").unwrap();
    let with = |plugins: &str| {
        let source = format!("{MINIMAL}\n[permissions]\nnotifications = true\n\n[plugins]\n{plugins}");
        Config::parse(&source, "lairport.toml").unwrap()
    };
    let local = with("notification = true\n");
    assert_eq!(local.platforms_of(notification), EVERYWHERE);

    let both = with("notification = true\npush-notifications = true\n");
    assert_eq!(both.platforms_of(notification), DESKTOPS);

    for plugin in PLUGINS {
        assert_eq!(local.platforms_of(plugin), plugin.platforms, "{}", plugin.key);
    }
}

#[test]
fn plugins_without_a_useful_default_permission_set_grant_each_command() {
    // Upstream, `haptics:default` and `geolocation:default` don't exist, and those of
    // `clipboard-manager` and `global-shortcut` are empty, so granting them allows nothing.
    for plugin in lairport_config::PLUGINS {
        // It only listens to `fs`, and has no commands.
        let silent = plugin.key == "persisted-scope";
        assert_eq!(plugin.permissions.is_empty(), silent, "{} grants nothing", plugin.key);
        for (scoped, _) in plugin.scopes {
            assert!(plugin.permissions.contains(scoped), "{} limits {scoped}, which it doesn't grant", plugin.key);
        }
        for empty in ["haptics:default", "geolocation:default", "clipboard-manager:default", "global-shortcut:default"]
        {
            assert!(!plugin.permissions.contains(&empty), "{} grants {empty}, which allows nothing", plugin.key);
        }
    }
}

#[test]
fn secure_storage_is_granted_and_its_secrets_stay_out_of_backups() {
    let config = Config::parse(&format!("{MINIMAL}\n[plugins]\nsecure-storage = true\n"), "lairport.toml").unwrap();
    let plugin = config.enabled_plugins().into_iter().find(|plugin| plugin.key == "secure-storage").unwrap();
    assert_eq!(plugin.registry, Some("lairport"));

    let capability = config.capabilities("mobile", &[config.origin_pattern()], PHONES).remove(0);
    assert!(capability["permissions"].as_array().unwrap().contains(&json!("lairport-secure-storage:default")));
    assert!(
        config
            .plugins_rs()
            .contains("#[cfg(mobile)]\n    let builder = builder.plugin(lairport_secure_storage::init());")
    );
    // The secrets only decrypt on this phone, so a restored copy would be useless.
    for rules in config.android_backup_rules() {
        assert!(rules.contents.contains(r#"<exclude domain="root" path="app_webview" />"#), "{}", rules.path);
        assert!(
            rules.contents.contains(r#"<exclude domain="sharedpref" path="lairport_secure_storage.xml" />"#),
            "{}",
            rules.contents
        );
    }

    let without = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert!(!without.android_backup_rules()[0].contents.contains("sharedpref"));
}

#[test]
fn the_camera_comes_from_crates_io_and_the_gallery_needs_no_permission() {
    // Picking from the photo library goes through the system picker, so no [permissions] key.
    let config = Config::parse(&format!("{MINIMAL}\n[plugins]\ncamera = true\n"), "lairport.toml").unwrap();
    let plugin = config.enabled_plugins().into_iter().find(|plugin| plugin.key == "camera").unwrap();
    assert_eq!((plugin.crate_name, plugin.registry, plugin.version), ("lairport-camera", None, "=0.2.0-alpha.1"));
    assert!(!config.info_plist().contains("NSPhotoLibraryAddUsageDescription"));
    assert_eq!(plugin.platforms, PHONES);

    let capability = config.capabilities("mobile", &[config.origin_pattern()], PHONES).remove(0);
    assert!(capability["permissions"].as_array().unwrap().contains(&json!("lairport-camera:default")));
    assert!(config.plugins_rs().contains("#[cfg(mobile)]\n    let builder = builder.plugin(lairport_camera::init());"));
    assert!(!config.android_permissions().iter().any(|permission| permission.contains("CAMERA")));

    // Saving to the library asks iOS for add-only access, and only Android 9 and earlier for storage.
    let saving = Config::parse(
        &format!("{MINIMAL}\n[plugins]\ncamera = true\n\n[permissions]\nsave_photos = \"Keep receipts in Photos.\"\n"),
        "lairport.toml",
    )
    .unwrap();
    let plist = saving.info_plist();
    assert!(
        plist.contains("<key>NSPhotoLibraryAddUsageDescription</key>\n    <string>Keep receipts in Photos.</string>")
    );
    assert!(!plist.contains("NSPhotoLibraryUsageDescription"), "reading the library is a separate reason");
    assert_eq!(
        saving.android_permissions(),
        [r#"<uses-permission android:name="android.permission.WRITE_EXTERNAL_STORAGE" android:maxSdkVersion="28" />"#]
    );
}

#[test]
fn the_share_sheet_comes_from_crates_io_and_needs_no_permission() {
    let config = Config::parse(&format!("{MINIMAL}\n[plugins]\nshare = true\n"), "lairport.toml").unwrap();
    let plugin = config.enabled_plugins().into_iter().find(|plugin| plugin.key == "share").unwrap();
    assert_eq!((plugin.crate_name, plugin.registry, plugin.version), ("lairport-share", None, "=0.2.0-alpha.1"));
    assert_eq!(plugin.platforms, PHONES);

    let capability = config.capabilities("mobile", &[config.origin_pattern()], PHONES).remove(0);
    assert!(capability["permissions"].as_array().unwrap().contains(&json!("lairport-share:default")));
    assert!(config.plugins_rs().contains("#[cfg(mobile)]\n    let builder = builder.plugin(lairport_share::init());"));
}

#[test]
fn the_in_app_browser_comes_from_crates_io_and_needs_no_permission() {
    let config = Config::parse(&format!("{MINIMAL}\n[plugins]\nbrowser = true\n"), "lairport.toml").unwrap();
    let plugin = config.enabled_plugins().into_iter().find(|plugin| plugin.key == "browser").unwrap();
    assert_eq!((plugin.crate_name, plugin.registry, plugin.version), ("lairport-browser", None, "=0.2.0-alpha.1"));
    assert_eq!(plugin.platforms, PHONES);

    let capability = config.capabilities("mobile", &[config.origin_pattern()], PHONES).remove(0);
    assert!(capability["permissions"].as_array().unwrap().contains(&json!("lairport-browser:default")));
    assert!(
        config.plugins_rs().contains("#[cfg(mobile)]\n    let builder = builder.plugin(lairport_browser::init());")
    );
}

#[test]
fn the_keyboard_comes_from_crates_io_and_needs_no_permission() {
    let config = Config::parse(&format!("{MINIMAL}\n[plugins]\nkeyboard = true\n"), "lairport.toml").unwrap();
    let plugin = config.enabled_plugins().into_iter().find(|plugin| plugin.key == "keyboard").unwrap();
    assert_eq!((plugin.crate_name, plugin.registry, plugin.version), ("lairport-keyboard", None, "=0.2.0-alpha.1"));
    assert_eq!(plugin.platforms, PHONES);

    let capability = config.capabilities("mobile", &[config.origin_pattern()], PHONES).remove(0);
    assert!(capability["permissions"].as_array().unwrap().contains(&json!("lairport-keyboard:default")));
    assert!(
        config.plugins_rs().contains("#[cfg(mobile)]\n    let builder = builder.plugin(lairport_keyboard::init());")
    );
}

#[test]
fn the_device_plugin_comes_from_crates_io_for_phones_only() {
    let config = Config::parse(&format!("{MINIMAL}\n[plugins]\ndevice = true\n"), "lairport.toml").unwrap();
    let plugin = config.enabled_plugins().into_iter().find(|plugin| plugin.key == "device").unwrap();
    assert_eq!((plugin.crate_name, plugin.registry, plugin.requires), ("lairport-device", None, None));

    let capability = config.capabilities("mobile", &[config.origin_pattern()], PHONES).remove(0);
    assert!(capability["permissions"].as_array().unwrap().contains(&json!("lairport-device:default")));
    assert!(config.plugins_rs().contains("#[cfg(mobile)]\n    let builder = builder.plugin(lairport_device::init());"));
}

#[test]
fn the_review_plugin_comes_from_crates_io_for_phones_only() {
    let config = Config::parse(&format!("{MINIMAL}\n[plugins]\nreview = true\n"), "lairport.toml").unwrap();
    let plugin = config.enabled_plugins().into_iter().find(|plugin| plugin.key == "review").unwrap();
    assert_eq!((plugin.crate_name, plugin.registry, plugin.requires), ("lairport-review", None, None));

    let capability = config.capabilities("mobile", &[config.origin_pattern()], PHONES).remove(0);
    assert!(capability["permissions"].as_array().unwrap().contains(&json!("lairport-review:default")));
    assert!(config.plugins_rs().contains("#[cfg(mobile)]\n    let builder = builder.plugin(lairport_review::init());"));
}

#[test]
fn the_media_player_comes_from_crates_io_and_plays_in_the_background_on_ios() {
    let config = Config::parse(&format!("{MINIMAL}\n[plugins]\nmedia = true\n"), "lairport.toml").unwrap();
    let plugin = config.enabled_plugins().into_iter().find(|plugin| plugin.key == "media").unwrap();
    assert_eq!((plugin.crate_name, plugin.registry, plugin.requires), ("lairport-media", None, None));

    let capability = config.capabilities("mobile", &[config.origin_pattern()], PHONES).remove(0);
    assert!(capability["permissions"].as_array().unwrap().contains(&json!("lairport-media:default")));
    assert!(config.plugins_rs().contains("#[cfg(mobile)]\n    let builder = builder.plugin(lairport_media::init());"));
    assert!(
        config
            .info_plist()
            .contains("    <key>UIBackgroundModes</key>\n    <array>\n        <string>audio</string>\n    </array>\n")
    );

    let plain = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert!(!plain.info_plist().contains("UIBackgroundModes"));

    // The app's own modes keep theirs, with `audio` added once.
    let own = Config::parse(
        &format!("{MINIMAL}\n[plugins]\nmedia = true\n\n[ios.info_plist]\nUIBackgroundModes = [\"fetch\", \"audio\", \"processing\"]\n"),
        "lairport.toml",
    )
    .unwrap();
    let plist = own.info_plist();
    assert_eq!(plist.matches("<key>UIBackgroundModes</key>").count(), 1);
    assert_eq!(plist.matches("<string>audio</string>").count(), 1);
    assert!(plist.contains("<string>fetch</string>") && plist.contains("<string>processing</string>"));

    let fetch = Config::parse(
        &format!("{MINIMAL}\n[plugins]\nmedia = true\n\n[ios.info_plist]\nUIBackgroundModes = [\"fetch\"]\n"),
        "lairport.toml",
    )
    .unwrap();
    assert!(fetch.info_plist().contains(
        "    <key>UIBackgroundModes</key>\n    <array>\n        <string>fetch</string>\n        <string>audio</string>\n    </array>\n"
    ));
}

#[test]
fn the_microphone_comes_from_crates_io_and_needs_its_reason() {
    let without = Config::parse(&format!("{MINIMAL}\n[plugins]\nmicrophone = true\n"), "lairport.toml");
    assert!(format!("{:?}", without.unwrap_err()).contains("the `microphone` plugin needs `permissions.microphone`"));

    let config = Config::parse(
        &format!("{MINIMAL}\n[plugins]\nmicrophone = true\n\n[permissions]\nmicrophone = \"Record voice notes.\"\n"),
        "lairport.toml",
    )
    .unwrap();
    let plugin = config.enabled_plugins().into_iter().find(|plugin| plugin.key == "microphone").unwrap();
    assert_eq!(
        (plugin.crate_name, plugin.registry, plugin.requires),
        ("lairport-microphone", None, Some("microphone"))
    );

    let capability = config.capabilities("mobile", &[config.origin_pattern()], PHONES).remove(0);
    assert!(capability["permissions"].as_array().unwrap().contains(&json!("lairport-microphone:default")));
    assert!(
        config.plugins_rs().contains("#[cfg(mobile)]\n    let builder = builder.plugin(lairport_microphone::init());")
    );
}

#[test]
fn biometric_login_needs_the_biometrics_reason() {
    let without = Config::parse(&format!("{MINIMAL}\n[plugins]\nbiometric-login = true\n"), "lairport.toml");
    let error = format!("{:?}", without.unwrap_err());
    assert!(error.contains("biometrics"), "{error}");

    let config = Config::parse(
        &format!(
            "{MINIMAL}\n[permissions]\nbiometrics = \"Log in with Face ID.\"\n\n[plugins]\nbiometric-login = true\n"
        ),
        "lairport.toml",
    )
    .unwrap();
    let capability = config.capabilities("mobile", &[config.origin_pattern()], PHONES).remove(0);
    assert!(capability["permissions"].as_array().unwrap().contains(&json!("lairport-biometric-login:default")));
    assert!(config.plugins_rs().contains("builder.plugin(lairport_biometric_login::init())"));
    assert!(config.android_backup_rules()[0].contents.contains(r#"path="lairport_biometric_login.xml""#));
}

#[test]
fn sqlite_is_granted_and_its_database_stays_in_backups() {
    let config = Config::parse(&format!("{MINIMAL}\n[plugins]\nsqlite = true\n"), "lairport.toml").unwrap();
    let capability = config.capabilities("mobile", &[config.origin_pattern()], PHONES).remove(0);
    assert!(capability["permissions"].as_array().unwrap().contains(&json!("lairport-sqlite:default")));
    assert!(config.plugins_rs().contains("builder.plugin(lairport_sqlite::init())"));
    assert!(!config.android_backup_rules()[0].contents.contains("databases"));
}

#[test]
fn offline_is_granted_and_its_outbox_stays_out_of_backups() {
    let config = Config::parse(&format!("{MINIMAL}\n[plugins]\noffline = true\n"), "lairport.toml").unwrap();
    let capability = config.capabilities("mobile", &[config.origin_pattern()], PHONES).remove(0);
    assert!(capability["permissions"].as_array().unwrap().contains(&json!("lairport-offline:default")));
    assert!(config.plugins_rs().contains("builder.plugin(lairport_offline::init())"));
    for rules in config.android_backup_rules() {
        assert!(rules.contents.contains(r#"<exclude domain="root" path="lairport-outbox" />"#), "{}", rules.contents);
    }
    // iOS has no such file, so the shell marks the folder before the plugin first writes to it.
    let swift = config.ios_plugin();
    assert!(swift.contains(r#"private let backupExcludes: [String] = ["com.acme.app/lairport-outbox"]"#), "{swift}");
    let load = between(&swift, "    override func load(webview: WKWebView) {\n", "\n    }\n");
    assert!(load.contains("excludeFromBackups()"), "{load}");
    let minimal = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert!(minimal.ios_plugin().contains("private let backupExcludes: [String] = []"));
}

const OAUTH: &str = indoc! {r#"
    [ios]
    team_id = "ABCDE12345"

    [deep_links]
    schemes = ["acme"]
    hosts = ["acme.com"]

    [plugins]
    oauth = true
"#};

#[test]
fn an_open_sign_in_stays_out_of_backups() {
    let config = Config::parse(&format!("{MINIMAL}{OAUTH}"), "lairport.toml").unwrap();
    for rules in config.android_backup_rules() {
        let exclude = r#"<exclude domain="sharedpref" path="lairport_oauth.xml" />"#;
        assert!(rules.contents.contains(exclude), "{}", rules.contents);
    }
}

#[test]
fn oauth_takes_its_https_redirect_from_the_app_link_hosts() {
    let toml = format!("{MINIMAL}{OAUTH}");
    let config = Config::parse(&toml, "lairport.toml").unwrap();
    let without = Config::parse(&toml.replace("oauth = true\n", ""), "lairport.toml").unwrap();

    // The plugin reads the redirect, so it opens no page. The arm comes before the one for app links.
    let redirect = r#"("https", Some(host)) if app_link(host) && link.path() == "/lairport/oauth" => return None,"#;
    let plugins = config.plugins_rs();
    let (_, after) = plugins.split_once(redirect).unwrap_or_else(|| panic!("no redirect arm in:\n{plugins}"));
    assert!(after.contains(r#"("https", Some(host)) if app_link(host) => link.path().to_owned(),"#));
    assert!(!without.plugins_rs().contains("/lairport/oauth"));

    // iOS hands an https redirect only to an app that shares the site's `webcredentials`.
    let association = config.apple_app_site_association().unwrap();
    assert_eq!(association["webcredentials"], json!({ "apps": ["ABCDE12345.com.acme.app"] }));
    assert_eq!(without.apple_app_site_association().unwrap().get("webcredentials"), None);
    let domains = |config: &Config| config.ios_entitlements()["com.apple.developer.associated-domains"].clone();
    assert_eq!(domains(&config), json!(["applinks:acme.com", "webcredentials:acme.com"]));
    assert_eq!(domains(&without), json!(["applinks:acme.com"]));

    // An app that already lists the domain keeps one entry for it.
    let own = "[ios.entitlements]\n\"com.apple.developer.associated-domains\" = [\"webcredentials:acme.com\"]\n";
    let own = Config::parse(&format!("{toml}\n{own}"), "lairport.toml").unwrap();
    assert_eq!(domains(&own), json!(["applinks:acme.com", "webcredentials:acme.com"]));
}

/// Tauri keeps only the last of two plugins with one name, and says nothing about the other.
#[test]
fn every_plugin_name_is_unique() {
    let mut names: Vec<(String, &str)> = Vec::new();
    let plugins_rs = Config::parse(&every_plugin(), "lairport.toml").unwrap().plugins_rs();
    for rest in plugins_rs.split("tauri::plugin::Builder::new(\"").skip(1) {
        names.push((rest.split('"').next().unwrap().to_owned(), "src/plugins.rs"));
    }
    assert!(names.len() >= 4, "{names:?}");
    for plugin in PLUGINS {
        // A plugin's permissions start with its name. Lairport's own plugins are named after their crate.
        let granted = plugin.permissions.iter().filter_map(|permission| permission.split(':').next());
        let mut own: Vec<&str> = granted.collect();
        own.push(plugin.crate_name.trim_start_matches("tauri-plugin-"));
        own.sort_unstable();
        own.dedup();
        names.extend(own.into_iter().map(|name| (name.to_owned(), plugin.key)));
    }
    names.sort();
    for pair in names.windows(2) {
        assert_ne!(pair[0].0, pair[1].0, "{} and {} share a plugin name", pair[0].1, pair[1].1);
    }
}

#[test]
fn android_release_signing_is_appended_to_the_gradle_build_once() {
    let config = Config::parse(MINIMAL, "lairport.toml").unwrap();
    let template = "import java.util.Properties\n\nplugins {\n    id(\"com.android.application\")\n}\n\nandroid {\n    namespace = \"com.acme.app\"\n}\n";

    let patched = config.patch_android_gradle(template);
    assert!(patched.starts_with(template), "Tauri's build file is kept as is");
    assert!(
        patched.contains(r#"File(System.getProperty("user.home"), ".lairport/keystores/com.acme.app.properties")"#)
    );
    // In build.gradle.kts `java` is the project's Java extension, so `java.util.Properties()`
    // does not compile (found on a real Gradle build).
    let block = &patched[template.len()..];
    assert!(!block.contains("java."), "{block}");
    assert_eq!(patched.matches("import java.util.Properties").count(), 1);
    // Without ML Kit's keep rules, R8 breaks the barcode scanner in release builds (found on a
    // Moto: a crash in InputImage.fromMediaImage on the first frame).
    assert!(block.contains(r#"proguardFiles("proguard-lairport.pro")"#), "{block}");
    assert!(block.contains(r#"ndk { debugSymbolLevel = "SYMBOL_TABLE" }"#), "{block}");
    let rules = config.android_proguard_rules();
    assert_eq!(rules.path, "gen/android/app/proguard-lairport.pro");
    assert!(rules.contents.contains("-keep class com.google.mlkit.** { *; }"));

    // A template without the import gets it at the top, where Kotlin requires imports.
    let bare = config.patch_android_gradle("android {\n}\n");
    assert!(bare.starts_with("import java.util.Properties\nandroid {"), "{bare}");
    assert_eq!(config.patch_android_gradle(&bare), bare);
    assert!(patched.contains(r#"System.getenv("ANDROID_KEYSTORE")?.let { setProperty("storeFile", it) }"#));
    assert!(patched.contains(r#"getByName("release") { signingConfig = signingConfigs.getByName("release") }"#));
    assert_eq!(config.patch_android_gradle(&patched), patched, "patching again changes nothing");

    // A changed app ID replaces the block rather than adding a second one.
    let renamed = Config::parse(&MINIMAL.replace("com.acme.app", "com.acme.mobile"), "lairport.toml").unwrap();
    let repatched = renamed.patch_android_gradle(&patched);
    assert_eq!(repatched.matches("lairportSigning = ").count(), 1);
    assert!(repatched.contains("com.acme.mobile.properties") && !repatched.contains("com.acme.app.properties"));
}

#[test]
fn the_android_activity_keeps_pages_clear_of_the_system_bars() {
    // Tauri's MainActivity.kt template, which turns on edge-to-edge.
    let template = "package com.acme.app\n\nimport android.os.Bundle\nimport androidx.activity.enableEdgeToEdge\n\nclass MainActivity : TauriActivity() {\n  override fun onCreate(savedInstanceState: Bundle?) {\n    enableEdgeToEdge()\n    super.onCreate(savedInstanceState)\n  }\n}\n";
    let config = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert_eq!(config.android_activity_path(), "gen/android/app/src/main/java/com/acme/app/MainActivity.kt");

    let patched = config.patch_android_activity(template);
    let after_super = patched.split("super.onCreate(savedInstanceState)\n").nth(1).unwrap();
    assert!(after_super.starts_with("    // lairport: keep pages clear"), "{patched}");
    assert!(patched.contains(
        "    androidx.core.view.ViewCompat.setOnApplyWindowInsetsListener(findViewById(android.R.id.content))"
    ));
    assert!(patched.contains("WindowInsetsCompat.Type.ime()"), "the keyboard must not cover inputs");
    assert!(patched.ends_with("    // end lairport\n  }\n}\n"), "{patched}");
    // The link that opened the app comes again after Android closed it, and only a new one may count.
    assert!(patched.contains("    if (savedInstanceState != null || fromRecents) {\n      setIntent(android.content.Intent(android.content.Intent.ACTION_MAIN))\n    }\n    addOnNewIntentListener { setIntent(it) }\n"), "{patched}");
    assert!(patched.contains("(intent.flags and android.content.Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0"));
    assert_eq!(config.patch_android_activity(&patched), patched, "patching again changes nothing");
    // The WebView marks every request, from the first page on, as coming from the app.
    assert!(
        patched.contains("class MainActivity : TauriActivity() {\n  // lairport: mark requests from the app."),
        "{patched}"
    );
    // A recreated activity's WebView gets the header, tabs, and native screens back from the plugin.
    assert!(patched.contains("  override fun onWebViewCreate(webView: android.webkit.WebView) {\n    super.onWebViewCreate(webView)\n    // A recreated activity's WebView gets the header, tabs, and native screens again.\n    reattachLairport(this, webView)\n    webView.settings.userAgentString += \" Lairport/1.0.0 (android; none; lairport/"), "{patched}");
    assert!(config.android_plugin().contains("fun reattachLairport(activity: Activity, webView: WebView)"));
    assert!(patched.contains("WEB_AUTHENTICATION_SUPPORT_FOR_APP"), "{patched}");
    assert!(
        patched.contains("  override fun onPause() {\n    super.onPause()\n    android.webkit.CookieManager.getInstance().flush()\n  }\n"),
        "{patched}"
    );

    let unknown = "class MainActivity : TauriActivity()\n";
    assert_eq!(config.patch_android_activity(unknown), unknown, "an unrecognized activity is left alone");

    // `sync` can say which places it didn't find.
    let path = config.android_activity_path();
    let (on_create, class) = ("super.onCreate(savedInstanceState)", "class MainActivity : TauriActivity() {");
    assert_eq!(config.missing_anchors(&path, unknown), [on_create, class]);
    assert_eq!(config.missing_anchors(&path, &template.replace(on_create, "super.onCreate(state)")), [on_create]);
    assert!(config.missing_anchors(&path, template).is_empty());
    assert!(config.missing_anchors(&path, &patched).is_empty());
}

#[test]
fn missing_anchors_name_what_a_patch_did_not_find() {
    use lairport_config::{ANDROID_GRADLE, ANDROID_MANIFEST, ANDROID_ROOT_GRADLE, ANDROID_STRINGS};
    let mut config = Config::parse(MINIMAL, "lairport.toml").unwrap();

    let manifest = include_str!("AndroidManifest.xml");
    assert!(config.missing_anchors(ANDROID_MANIFEST, manifest).is_empty());
    assert_eq!(
        config.missing_anchors(ANDROID_MANIFEST, "<manifest>\n</manifest>\n"),
        ["<application", "android:configChanges=\""]
    );
    // What the app adds itself doesn't stand in for Tauri's own.
    config.android_overlay.application = "        <activity android:configChanges=\"uiMode\" />".into();
    let changed = config.patch_android_manifest(&manifest.replace("android:configChanges", "android:changes"));
    assert!(changed.contains("android:configChanges"));
    assert_eq!(config.missing_anchors(ANDROID_MANIFEST, &changed), ["android:configChanges=\""]);

    let strings = "<string name=\"app_name\">Acme</string>\n";
    assert_eq!(config.missing_anchors(ANDROID_STRINGS, strings), ["<string name=\"main_activity_title\">"]);
    assert!(config.missing_anchors(ANDROID_GRADLE, "").is_empty(), "its block goes at the end of any file");

    // Firebase and Compose count only in an app that uses them.
    assert!(config.missing_anchors(ANDROID_ROOT_GRADLE, "").is_empty());
    config.plugins.push_notifications = true;
    assert_eq!(config.missing_anchors(ANDROID_ROOT_GRADLE, ""), ["classpath(\"com.android.tools.build:gradle"]);
    config.native_screens.android = true;
    assert_eq!(
        config.missing_anchors(ANDROID_ROOT_GRADLE, ""),
        ["classpath(\"com.android.tools.build:gradle", "classpath(\"org.jetbrains.kotlin:kotlin-gradle-plugin:"]
    );
    let root = "classpath(\"com.android.tools.build:gradle:9.5.2\")\nclasspath(\"org.jetbrains.kotlin:kotlin-gradle-plugin:2.2.10\")\n";
    assert!(config.missing_anchors(ANDROID_ROOT_GRADLE, root).is_empty());
}

#[test]
fn a_block_without_its_end_is_found() {
    let mut config = Config::parse(FULL, "lairport.toml").unwrap();
    config.android_overlay.application = "        <service android:name=\".Sync\" />".into();
    let activity = "class MainActivity : TauriActivity() {\n  override fun onCreate(savedInstanceState: Bundle?) {\n    super.onCreate(savedInstanceState)\n  }\n}\n";
    for (template, patched, end) in [
        (
            include_str!("AndroidManifest.xml"),
            config.patch_android_manifest(include_str!("AndroidManifest.xml")),
            "<!-- end lairport -->",
        ),
        ("android {\n}\n", config.patch_android_gradle("android {\n}\n"), "// end lairport"),
        (activity, config.patch_android_activity(activity), "// end lairport"),
    ] {
        assert!(!unclosed_block(template));
        assert!(!unclosed_block(&patched), "{patched}");
        assert!(!unclosed_block(&patched.replace('\n', "\r\n")));
        // Each block needs its own: the next one's end would take the lines between them along.
        for (at, _) in patched.match_indices(end) {
            let broken = format!("{}{}", &patched[..at], &patched[at + end.len()..]);
            assert!(unclosed_block(&broken), "{broken}");
        }
    }
}

#[test]
fn comments_of_the_apps_own_never_open_or_close_a_block() {
    let none = Config::parse(MINIMAL, "lairport.toml").unwrap();
    let mut config = none.clone();
    let start = "<!-- lairport: permissions from lairport.toml. Edit lairport.toml, not this block. -->";
    config.android_overlay = AndroidOverlay {
        manifest: format!("{start}\n<uses-permission android:name=\"a.B\" />\n<!-- end lairport -->\n<!-- mine -->"),
        application: "<!-- end lairport -->\n<service android:name=\".Sync\" />".into(),
        gradle: "// lairport: mine\nfoo()\n// end lairport\nbar()\n".into(),
    };
    let (manifest, gradle) = (include_str!("AndroidManifest.xml"), "// lairport: keep\nandroid {\n}\n");
    let patched = config.patch_android_manifest(manifest);
    assert!(!unclosed_block(&patched), "{patched}");
    assert_eq!(config.patch_android_manifest(&patched), patched, "patching again changes nothing");
    assert_eq!(none.patch_android_manifest(&patched), none.patch_android_manifest(manifest));

    let built = config.patch_android_gradle(gradle);
    assert!(built.contains("// lairport: keep\nandroid {") && built.contains("// lairport: mine\nfoo()\nbar()\n"));
    assert!(!unclosed_block(&built), "{built}");
    assert_eq!(config.patch_android_gradle(&built), built, "patching again changes nothing");
    assert_eq!(none.patch_android_gradle(&built), none.patch_android_gradle(gradle));

    let activity = "// lairport: mine\nclass MainActivity : TauriActivity() {\n  override fun onCreate(savedInstanceState: Bundle?) {\n    super.onCreate(savedInstanceState)\n  }\n}\n";
    let patched = none.patch_android_activity(activity);
    assert!(patched.starts_with("// lairport: mine\nclass MainActivity"), "{patched}");
    assert!(patched.contains("userAgentString") && !unclosed_block(&patched), "{patched}");
    assert_eq!(none.patch_android_activity(&patched), patched, "patching again changes nothing");
}

#[test]
fn the_apps_own_android_entries_come_and_go_with_its_files() {
    let manifest = include_str!("AndroidManifest.xml");
    let gradle = "import java.util.Properties\nandroid {\n}\n";
    let none = Config::parse(MINIMAL, "lairport.toml").unwrap();
    let mut config = none.clone();
    config.android_overlay = AndroidOverlay {
        manifest: "\n    <uses-permission android:name=\"android.permission.BLUETOOTH_CONNECT\" />\n".into(),
        application:
            "        <service\n            android:name=\".Sync\"\n            android:exported=\"false\" />\n".into(),
        gradle: "dependencies {\n    implementation(\"com.acme:sdk:1.0.0\")\n}\n".into(),
    };

    let patched = config.patch_android_manifest(manifest);
    let at = |text: &str| patched.find(text).unwrap_or_else(|| panic!("{text}:\n{patched}"));
    assert!(at("BLUETOOTH_CONNECT") < at("<application"));
    assert!(at("<application") < at("<service") && at("<service") < at("<activity"));
    assert!(patched.contains("        <service\n            android:name=\".Sync\"\n"), "{patched}");
    assert_eq!(config.patch_android_manifest(&patched), patched, "patching again changes nothing");
    assert_eq!(none.patch_android_manifest(&patched), none.patch_android_manifest(manifest));

    let built = config.patch_android_gradle(gradle);
    assert!(built.ends_with("    implementation(\"com.acme:sdk:1.0.0\")\n}\n// end lairport\n"), "{built}");
    assert_eq!(config.patch_android_gradle(&built), built, "patching again changes nothing");
    assert_eq!(none.patch_android_gradle(&built), none.patch_android_gradle(gradle));
}

#[test]
fn android_features_are_optional_unless_the_app_requires_them() {
    let feature = |name: &str, required: bool| {
        format!(
            r#"<uses-feature xmlns:tools="http://schemas.android.com/tools" android:name="{name}" android:required="{required}" tools:replace="android:required" tools:ignore_warning="true" />"#
        )
    };
    let with = |android: &str| {
        let source = format!(
            "{MINIMAL}{android}\n[permissions]\ncamera = \"Scan.\"\nmicrophone = \"Talk.\"\nlocation = \"Find.\"\n"
        );
        Config::parse(&source, "lairport.toml").unwrap()
    };
    let features = |config: &Config| {
        let elements = config.android_permissions().into_iter();
        elements.filter(|element| element.starts_with("<uses-feature")).collect::<Vec<_>>()
    };
    let names = [
        "android.hardware.camera",
        "android.hardware.camera.autofocus",
        "android.hardware.camera.any",
        "android.hardware.microphone",
        "android.hardware.location",
        "android.hardware.location.gps",
        "android.hardware.location.network",
    ];
    assert_eq!(features(&with("")), names.map(|name| feature(name, false)));
    assert!(features(&Config::parse(MINIMAL, "lairport.toml").unwrap()).is_empty());

    // A required one may have no permission.
    let required = with("[android]\nrequired_features = [\"android.hardware.camera\", \"android.hardware.nfc\"]\n");
    let mut expected: Vec<String> =
        names.iter().map(|name| feature(name, *name == "android.hardware.camera")).collect();
    expected.push(feature("android.hardware.nfc", true));
    assert_eq!(features(&required), expected);
    let patched = required.patch_android_manifest(include_str!("AndroidManifest.xml"));
    assert_eq!(required.patch_android_manifest(&patched), patched, "patching again changes nothing");

    // Gradle refuses a feature that the manifest names twice, so the app's own entry stands alone,
    let mut own = with("");
    own.android_overlay.manifest = "    <uses-feature android:name=\"android.hardware.camera\" />".into();
    assert_eq!(own.patch_android_manifest(&patched).matches("\"android.hardware.camera\"").count(), 1);
    own.android_overlay.manifest = "    <!-- <uses-feature android:name=\"android.hardware.camera\" /> -->".into();
    assert!(own.patch_android_manifest(&patched).contains(&feature("android.hardware.camera", false)));
    // and Tauri's entry for TVs changes in place.
    let tv = with("[android]\nrequired_features = [\"android.software.leanback\"]\n");
    let on_tv = tv.patch_android_manifest(&patched);
    assert_eq!(on_tv.matches("android.software.leanback").count(), 1, "{on_tv}");
    assert!(on_tv.contains(r#"<uses-feature android:name="android.software.leanback" android:required="true" />"#));
    assert_eq!(required.patch_android_manifest(&on_tv), patched);
    // So does an entry of the app's own for them, which requires one unless it says otherwise.
    for (attribute, value) in
        [("", true), (" android:required=\"true\"", true), ("\n        android:required=\"false\"", false)]
    {
        let mut own = tv.clone();
        own.android_overlay.manifest = format!(
            "    <uses-feature android:name=\"android.software.leanback\"{attribute} />\n    <uses-feature android:name=\"com.acme.dock\" />\n"
        );
        let on_tv = own.patch_android_manifest(&patched);
        assert_eq!(on_tv.matches("android.software.leanback").count(), 1, "{on_tv}");
        let entry = format!(r#"<uses-feature android:name="android.software.leanback" android:required="{value}" />"#);
        assert!(on_tv.contains(&entry), "{on_tv}");
        assert!(on_tv.contains("com.acme.dock"), "{on_tv}");
        assert_eq!(own.patch_android_manifest(&on_tv), on_tv, "patching again changes nothing");
        assert_eq!(required.patch_android_manifest(&on_tv), patched, "Tauri's entry comes back");
    }

    let error = errors(&format!("{MINIMAL}[android]\nrequired_features = [\"camera\"]\n"));
    assert_eq!(summary(&error)[0].2, "`camera` is not the name of an Android feature");
}

#[test]
fn contacts_warn_when_nothing_in_the_app_reads_them() {
    let source = format!("{MINIMAL}[permissions]\ncontacts = \"Share with people you know.\"\n");
    let config = Config::parse(&source, "lairport.toml").unwrap();
    let warnings = config.warnings(&[]);
    let [warning] = warnings.as_slice() else { panic!("{warnings:?}") };
    assert_eq!((warning.code(), warning.path()), ("lairport_toml::unused_contacts", "permissions.contacts".into()));

    assert!(config.warnings(&["find_friend".to_owned()]).is_empty(), "a command may read them");
    let custom = format!("{source}\n[plugins.custom.contacts]\nversion = \"1\"\n");
    assert!(Config::parse(&custom, "lairport.toml").unwrap().warnings(&[]).is_empty(), "so may a custom plugin");
}

#[test]
fn the_offline_page_takes_the_splash_colors_and_the_app_name() {
    let config = Config::parse(FULL, "lairport.toml").unwrap();
    let page = config.offline_page();
    // A white background gets dark text, and dark mode's near-black background light text.
    assert!(page.contains("--background: #FFFFFF; --text: #18181B;"), "{page}");
    assert!(page.contains("--background: #0B0B0F; --text: #FAFAFA;"), "{page}");
    assert!(page.contains("<title>Acme</title>"), "{page}");
    let texts = between(&page, "window.lairportStrings = ", ";\n</script>");
    let texts: serde_json::Value = serde_json::from_str(texts).expect(texts);
    let expected = [
        ("offline", "You're offline", "Acme will continue when you're connected again."),
        ("busy", "Acme is not answering", "It may be updating. This page will continue by itself."),
        ("secure", "No secure connection", "Check the date and time on this device, and the network you're on."),
        ("failed", "This page can't open", "Something is wrong on the server. Try again, or come back later."),
    ];
    for (reason, title, message) in expected {
        assert_eq!(texts[reason], serde_json::json!({ "title": title, "message": message }));
    }
    assert_eq!(texts["try_again"], "Try again");

    let named = Config::parse(&FULL.replace("name = \"Acme\"", "name = \"Tom & <Jerry>\""), "lairport.toml").unwrap();
    let page = named.offline_page();
    assert!(page.contains("<title>Tom &amp; &lt;Jerry&gt;</title>"), "{page}");
    // In a script, `<` in a name would let `</script>` end it.
    assert!(page.contains(r"Tom & \u003cJerry> will continue"), "{page}");

    // The app's own page gets the same texts, before its own scripts.
    let own = named.own_offline_page("<head><script>own()</script></head>");
    let strings = own.find(r#"window.lairportStrings = {"offline":{"title":"You're offline""#).expect(&own);
    assert!(strings < own.find("own()").unwrap() && own.contains(r"Tom & \u003cJerry> is not answering"), "{own}");

    let plugins = config.plugins_rs();
    assert!(plugins.contains("let builder = builder.plugin(offline());"), "{plugins}");
    assert!(plugins.contains(r#"include_bytes!("../offline.html")"#));
}

/// What the script does runs in `tests/page`. This is how it reaches the app.
#[test]
fn the_page_script_is_in_the_app() {
    let plugins = Config::parse(MINIMAL, "lairport.toml").unwrap().plugins_rs();
    let script = include_str!("../src/offline.js").replace("TRANSLATIONS", "{}");
    assert!(plugins.contains(&format!("const OFFLINE_SCRIPT: &str = r#\"\n{script}\"#;\n")), "{plugins}");
    assert!(!script.contains("\"#"), "it would end the string in plugins.rs");
    assert_eq!(script.matches("OFFLINE_PAGE").count(), 1);
}

#[test]
fn ios_info_plist_and_android_meta_data_reach_settings_lairport_toml_has_no_key_for() {
    let source = format!(
        "{MINIMAL}{}",
        indoc! {r#"
            [ios.info_plist]
            LSApplicationQueriesSchemes = ["comgooglemaps", "waze"]
            UIRequiresFullScreen = true
            ITSAppUsesNonExemptEncryption = false
            GADApplicationIdentifier = "ca-app-pub-1&2"
            UIApplicationSceneManifest = { UIApplicationSupportsMultipleScenes = false, Version = 2 }

            [android.meta_data]
            "com.google.android.geo.API_KEY" = "AIza<key>"
            "com.example.config" = "@xml/example_config"
        "#}
    );
    let config = Config::parse(&source, "lairport.toml").unwrap();

    let plist = config.info_plist();
    assert!(plist.contains(&indent(indoc! {"
            <key>LSApplicationQueriesSchemes</key>
            <array>
                <string>comgooglemaps</string>
                <string>waze</string>
            </array>
    "})));
    assert!(plist.contains("<key>UIRequiresFullScreen</key>\n    <true/>\n"));
    assert!(plist.contains("<key>ITSAppUsesNonExemptEncryption</key>\n    <false/>\n"));
    assert!(plist.contains("<string>ca-app-pub-1&amp;2</string>"));
    assert!(plist.contains(&indent(indoc! {"
            <key>UIApplicationSceneManifest</key>
            <dict>
                <key>UIApplicationSupportsMultipleScenes</key>
                <false/>
                <key>Version</key>
                <integer>2</integer>
            </dict>
    "})));

    let template = include_str!("AndroidManifest.xml");
    let patched = config.patch_android_manifest(template);
    let application = patched.find("<application").unwrap();
    let meta =
        patched.find(r#"<meta-data android:name="com.google.android.geo.API_KEY" android:value="AIza&lt;key&gt;" />"#);
    assert!(meta.is_some_and(|at| at > application), "meta-data goes inside <application>:\n{patched}");
    assert!(
        patched.contains(r#"<meta-data android:name="com.example.config" android:resource="@xml/example_config" />"#)
    );
    assert!(patched.find("<activity").unwrap() > meta.unwrap(), "before the activity");
    assert_eq!(config.patch_android_manifest(&patched), patched, "patching again changes nothing");

    // Removing them from lairport.toml removes them from the manifest.
    let none = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert_eq!(none.patch_android_manifest(&patched), none.patch_android_manifest(template));
}

#[test]
fn info_plist_keys_lairport_toml_already_sets_point_at_their_own_key() {
    let error = errors(&format!(
        "{MINIMAL}{}",
        indoc! {r#"
            [ios.info_plist]
            NSCameraUsageDescription = "Scan receipts"
            CFBundleIdentifier = "com.other"
        "#}
    ));

    assert_eq!(
        summary(&error),
        [
            (
                "ios.info_plist.CFBundleIdentifier".into(),
                Some(9),
                "`CFBundleIdentifier` comes from `app.id`".into(),
                Some("remove it here and set `app.id` instead".into())
            ),
            (
                "ios.info_plist.NSCameraUsageDescription".into(),
                Some(8),
                "`NSCameraUsageDescription` comes from `permissions.camera`".into(),
                Some("remove it here and set `permissions.camera` instead".into())
            ),
        ]
    );
}

/// Indents every line by one plist level.
fn indent(text: &str) -> String {
    text.lines().map(|line| format!("    {line}\n")).collect()
}

#[test]
fn variables_only_work_in_android_meta_data_and_must_be_well_formed() {
    let error = errors(&format!(
        "{MINIMAL}{}",
        indoc! {r#"
            [ios.info_plist]
            GMSApiKey = "${GOOGLE_MAPS_KEY}"

            [android.meta_data]
            "com.example.key" = "${GOOGLE MAPS}"
        "#}
    ));
    assert_eq!(
        summary(&error),
        [
            (
                "ios.info_plist.GMSApiKey".into(),
                Some(8),
                "`GMSApiKey` uses a `${...}` variable, which only `android.meta_data` fills in".into(),
                Some("Info.ios.plist is committed, so write the value itself here".into())
            ),
            (
                "android.meta_data.com.example.key".into(),
                Some(11),
                "`${GOOGLE MAPS}` has a `${` that is not a variable".into(),
                Some("write it as `${NAME}`, with letters, digits, and `_` in the name".into())
            ),
        ]
    );

    let source = format!("{MINIMAL}[android.meta_data]\n\"com.example.key\" = \"${{KEY}}-${{REGION}}-${{KEY}}\"\n");
    let mut config = Config::parse(&source, "lairport.toml").unwrap();
    let missing = config.fill_env(|name| (name == "KEY").then(|| "abc".to_owned()));
    assert_eq!(missing, ["REGION"]);
    assert_eq!(config.android.meta_data["com.example.key"], "abc--abc");
}

#[test]
fn sdk_levels_override_tauris_and_must_not_fall_below_min_sdk() {
    let config =
        Config::parse(&format!("{MINIMAL}[android]\ntarget_sdk = 36\ncompile_sdk = 37\n"), "lairport.toml").unwrap();
    let template = "android {\n    compileSdk = 34\n    defaultConfig {\n        targetSdk = 34\n    }\n}\n";
    let gradle = config.patch_android_gradle(template);
    let block = &gradle[gradle.find("lairport").unwrap()..];
    assert!(
        block.contains("ApplicationExtension> {\n    compileSdk = 37\n    defaultConfig { minSdk = 24 }\n    defaultConfig { targetSdk = 36 }\n}\n"),
        "{gradle}"
    );
    assert_eq!(config.patch_android_gradle(&gradle), gradle, "patching again changes nothing");
    // Without them, Tauri's values stand.
    let tauri = Config::parse(MINIMAL, "lairport.toml").unwrap().patch_android_gradle(template);
    let block = &tauri[tauri.find("lairport").unwrap()..];
    assert!(block.contains("ApplicationExtension> {\n    defaultConfig { minSdk = 24 }\n}\n"), "{tauri}");
    assert!(!block.contains("targetSdk") && !block.contains("compileSdk"), "{tauri}");

    // Tauri writes `minSdk` only when it makes the project, so each change goes in the block.
    let mut changed = gradle;
    for min_sdk in [26, 28] {
        let config = Config::parse(&format!("{MINIMAL}[android]\nmin_sdk = {min_sdk}\n"), "lairport.toml").unwrap();
        changed = config.patch_android_gradle(&changed);
        assert!(changed.contains(&format!("defaultConfig {{ minSdk = {min_sdk} }}")), "{changed}");
        assert_eq!(changed.matches("minSdk = ").count(), 1, "{changed}");
    }

    let error = errors(&format!("{MINIMAL}[android]\nmin_sdk = 28\ntarget_sdk = 26\ncompile_sdk = 25\n"));
    assert_eq!(
        summary(&error).into_iter().map(|(path, _, message, help)| (path, message, help)).collect::<Vec<_>>(),
        [
            (
                "android.target_sdk".into(),
                "`android.target_sdk` is 26, below `android.min_sdk` (28)".into(),
                Some("set it to at least 28, or remove it to use Tauri's".into())
            ),
            (
                "android.compile_sdk".into(),
                "`android.compile_sdk` is 25, below `android.min_sdk` (28)".into(),
                Some("set it to at least 28, or remove it to use Tauri's".into())
            ),
        ]
    );
    let error = errors(&format!("{MINIMAL}[android]\ntarget_sdk = 36\ncompile_sdk = 35\n"));
    assert_eq!(summary(&error)[0].2, "`android.compile_sdk` is 35, below `android.target_sdk` (36)");
    // The runner's build failed in Gradle at 35: androidx.core 1.17 and Tauri need 36.
    let error = errors(&format!("{MINIMAL}[android]\ntarget_sdk = 35\ncompile_sdk = 35\n"));
    assert_eq!(summary(&error)[0].2, "`android.compile_sdk` is 35, but Tauri and AndroidX need 36 or higher");
}

#[test]
fn sync_keeps_what_plugin_build_scripts_add_to_the_manifest() {
    // A plugin's build.rs calls `tauri_plugin::mobile::update_android_manifest`, which writes a
    // marked block before `</application>` (format from tauri-utils 2), such as a receiver with
    // its own meta-data (catalog GEN-09, PLG-06).
    let plugin_block = concat!(
        "        <!-- acme-push. AUTO-GENERATED. DO NOT REMOVE. -->\n",
        "        <receiver android:name=\"com.acme.push.Receiver\" android:exported=\"false\">\n",
        "            <meta-data android:name=\"com.acme.push.channel\" android:value=\"orders\" />\n",
        "        </receiver>\n",
        "        <!-- acme-push. AUTO-GENERATED. DO NOT REMOVE. -->\n",
    );
    let template = include_str!("AndroidManifest.xml").replacen(
        "    </application>",
        &format!("{plugin_block}    </application>"),
        1,
    );
    assert!(template.contains(plugin_block), "the test manifest has an </application> line");

    for source in [
        MINIMAL.to_owned(),
        FULL.to_owned(),
        format!("{MINIMAL}[android.meta_data]\n\"com.example.key\" = \"value\"\n"),
    ] {
        let config = Config::parse(&source, "lairport.toml").unwrap();
        let patched = config.patch_android_manifest(&template);
        assert!(patched.contains(plugin_block), "{patched}");
        assert_eq!(config.patch_android_manifest(&patched), patched, "patching again changes nothing");
    }
}

#[test]
fn push_notifications_set_up_firebase_on_android_and_apns_on_ios() {
    let error = errors(&format!("{MINIMAL}[plugins]\npush-notifications = true\n"));
    assert!(summary(&error)[0].2.contains("notifications"), "{:?}", summary(&error));

    let on = Config::parse(
        &format!("{MINIMAL}[plugins]\npush-notifications = true\n\n[permissions]\nnotifications = true\n"),
        "lairport.toml",
    )
    .unwrap();
    let off = Config::parse(MINIMAL, "lairport.toml").unwrap();

    // Tauri's template, with the Google Services classpath after the Android Gradle plugin's.
    let root = "buildscript {\n    dependencies {\n        classpath(\"com.android.tools.build:gradle:9.5.2\")\n        classpath(\"org.jetbrains.kotlin:kotlin-gradle-plugin:2.2.10\")\n    }\n}\n";
    let patched = on.patch_android_root_gradle(root);
    assert!(
        patched.contains("gradle:9.5.2\")\n        classpath(\"com.google.gms:google-services:4.6.0\")"),
        "{patched}"
    );
    assert_eq!(on.patch_android_root_gradle(&patched), patched, "patching again changes nothing");
    assert_eq!(off.patch_android_root_gradle(&patched), root, "turning push off removes it");

    // The app applies the plugin only once google-services.json is there, so it still builds without one.
    let app = on.patch_android_gradle("android {\n}\n");
    assert!(
        app.contains("if (file(\"google-services.json\").exists()) apply(plugin = \"com.google.gms.google-services\")")
    );
    assert!(!off.patch_android_gradle("android {\n}\n").contains("google-services"));

    // Native screens bring Compose, with the compiler for the project's own Kotlin, and take it
    // away again once the app has none, so a WebView-only app builds as before.
    let mut screens = off.clone();
    screens.native_screens.android = true;
    let with_compose = screens.patch_android_root_gradle(root);
    assert!(
        with_compose.contains(
            "kotlin-gradle-plugin:2.2.10\")\n        classpath(\"org.jetbrains.kotlin:compose-compiler-gradle-plugin:2.2.10\")"
        ),
        "{with_compose}"
    );
    assert!(with_compose.contains("classpath(\"org.jetbrains.kotlin:kotlin-serialization:2.2.10\")"), "{with_compose}");
    assert_eq!(screens.patch_android_root_gradle(&with_compose), with_compose, "patching again changes nothing");
    assert_eq!(off.patch_android_root_gradle(&with_compose), root);
    let app = screens.patch_android_gradle("android {\n}\n");
    assert!(app.contains("apply(plugin = \"org.jetbrains.kotlin.plugin.compose\")"), "{app}");
    assert!(app.contains("apply(plugin = \"org.jetbrains.kotlin.plugin.serialization\")"), "{app}");
    assert!(app.contains("java.directories.add(\"../../../android/screens\")"), "{app}");
    assert!(!off.patch_android_gradle("android {\n}\n").contains("compose"));
    assert!(screens.android_plugin().contains("private var screens: ScreenHost? = LairportScreens(activity)"));
    assert!(off.android_plugin().contains("private var screens: ScreenHost? = null"));
    assert!(!off.android_screens().contains("import"), "a WebView-only app compiles no Compose");
}

#[test]
fn push_shows_background_notifications_with_the_small_icon_on_the_default_channel() {
    let source = format!(
        "{MINIMAL}{}",
        indoc! {r#"
            [plugins]
            push-notifications = true

            [permissions]
            notifications = true

            [android.meta_data]
            "com.google.firebase.messaging.default_notification_channel_id" = "receipts"
        "#}
    );
    let config = Config::parse(&source, "lairport.toml").unwrap();

    let patched = config.patch_android_manifest(include_str!("AndroidManifest.xml"));
    assert!(patched.contains(
        r#"<meta-data android:name="com.google.firebase.messaging.default_notification_icon" android:resource="@drawable/ic_notification" />"#
    ));
    // The app's own channel wins over the push plugin's.
    assert!(patched.contains(
        r#"<meta-data android:name="com.google.firebase.messaging.default_notification_channel_id" android:value="receipts" />"#
    ));
    assert_eq!(config.patch_android_manifest(&patched), patched);
    // The push plugin takes no settings, and any it is given stops the app at launch.
    assert_eq!(config.tauri_config()["plugins"].get("notifications"), None);

    let without_push = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert!(!without_push.patch_android_manifest(include_str!("AndroidManifest.xml")).contains("firebase"));
}

#[test]
fn tauri_config_only_configures_plugins_that_take_settings() {
    // A plugin built without a config type refuses any settings, and the app stops at launch.
    let config = Config::parse(&every_plugin(), "lairport.toml").unwrap();

    let configured: Vec<String> = config.tauri_config()["plugins"]
        .as_object()
        .map(|plugins| plugins.keys().cloned().collect())
        .unwrap_or_default();
    assert_eq!(configured, ["cli", "http", "updater", "deep-link"]);
}

/// An app that opens many servers keeps the data of each apart. Every other app gets no
/// `perServer`, or the data its users already have would no longer be found.
#[test]
fn paid_plugins_keep_data_per_server_only_when_the_app_picks_its_server() {
    let app = |server: &str, plugins: &str| {
        Config::parse(&format!("{MINIMAL}{server}\n[plugins]\n{plugins}"), "lairport.toml").unwrap()
    };
    let all = "secure-storage = true\nsqlite = true\noffline = true\n";
    let settings = |config: &Config| config.tauri_config()["plugins"].clone();
    let per_server = json!({ "perServer": true });
    let each = json!({
        "lairport-secure-storage": per_server,
        "lairport-sqlite": per_server,
        "lairport-offline": per_server,
    });

    let mut development = app("", all);
    assert_eq!(settings(&development), json!(null));
    development.server.connect = Some(Vec::new());
    assert_eq!(settings(&development), each);

    assert_eq!(settings(&app("preview = true\n", all)), each);
    // The settings of a plugin that is off would do nothing.
    assert_eq!(settings(&app("preview = true\n", "sqlite = true\n")), json!({ "lairport-sqlite": per_server }));
    assert_eq!(settings(&app("preview = true\n", "oauth = false\n")), json!(null));
}

/// Apps run `cargo fmt --check` beside `lairport sync --check`, so the Rust that `sync` writes
/// must already be formatted, at rustfmt's default width and at the 120 the starter kits use, with
/// rustfmt's own heuristics and not those of this repository's `rustfmt.toml`.
#[test]
fn generated_rust_is_already_formatted() {
    let guarded = format!("{MINIMAL}\n[plugins]\nstore = true\ntransfer = true\n");
    let custom = format!("{MINIMAL}\n{CUSTOM}");
    let picks_server = format!("{MINIMAL}preview = true\n");
    // Lists that pass either width, which rustfmt breaks into lines.
    let names = |end: &str| (1..9).map(|n| format!("\"service{n}{end}\"")).collect::<Vec<_>>().join(", ");
    let hosts = names(".a-long-company-name.com");
    let long = format!(
        "{MINIMAL}next_url = \"https://{0}.com\"\nallowed_hosts = [{hosts}]\n\n[plugins]\nhttp = true\n\n\
         [network]\nhosts = [{hosts}]\n\n[deep_links]\nhosts = [{hosts}]\nschemes = [{1}]\n",
        "a-long-company-name".repeat(3),
        names("-a-long-company-name"),
    );
    let full = FULL.to_owned() + "\n[header]\n";
    let apps = [full, MINIMAL.to_owned(), guarded, custom, every_plugin(), picks_server, long];
    for app in apps {
        let config = Config::parse(&app, "lairport.toml").unwrap();
        let files = config.generated_files(&["greet".to_owned()]);
        for file in files.iter().filter(|file| file.path.ends_with(".rs")) {
            for width in [100, 120] {
                let (success, moved) =
                    rustfmt(&file.contents, "2024", &format!("max_width={width},use_small_heuristics=Default"));
                // With stdin, `--check` prints the diff but still exits 0.
                assert!(success && moved.is_empty(), "{} at max_width = {width}:\n{moved}", file.path);
            }
            // The app's crate is on the 2021 edition, where rustfmt can't read newer syntax.
            assert!(rustfmt(&file.contents, "2021", "max_width=100").0, "{} needs a newer edition", file.path);
        }
    }
}

/// Whether rustfmt could read `source`, and what it would change.
fn rustfmt(source: &str, edition: &str, config: &str) -> (bool, String) {
    use std::io::Write as _;
    use std::process::{Command, Stdio};
    let mut rustfmt = Command::new("rustfmt")
        .args(["--edition", edition, "--check", "--config", config])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("rustfmt is installed");
    rustfmt.stdin.take().unwrap().write_all(source.as_bytes()).unwrap();
    let output = rustfmt.wait_with_output().unwrap();
    (output.status.success(), String::from_utf8_lossy(&output.stdout).into_owned())
}

#[test]
fn the_desktop_app_names_itself_in_its_user_agent() {
    let config = Config::parse(&(FULL.to_owned() + "\n[header]\n"), "lairport.toml").unwrap();
    let files = config.generated_files(&[]);
    for (os, system) in [("macos", "Macintosh"), ("windows", "Windows NT"), ("linux", "X11; Linux")] {
        let file = files.iter().find(|file| file.path == format!("tauri.{os}.conf.json")).unwrap();
        let window: serde_json::Value = serde_json::from_str(&file.contents).unwrap();
        let window = &window["app"]["windows"][0];
        let agent = window["userAgent"].as_str().unwrap();
        assert!(agent.contains(system), "{agent}");
        // The desktop app draws no header or tabs, even when the phones do.
        assert!(agent.contains(&format!("Lairport/{} ({os}; none; lairport/", config.app.version)), "{agent}");
        // Tauri replaces the window list, so the platform file keeps the whole window.
        assert_eq!(window["url"], config.tauri_config()["app"]["windows"][0]["url"]);
        assert_eq!(window["dragDropEnabled"], false);
    }
    assert!(config.user_agent_marker("ios").contains("(ios; header; tabs; actions; lairport/"));
}

/// iOS stopped its first request and sent it again to add the marker, so each launch asked the server
/// for the start page twice.
#[test]
fn the_ios_app_names_itself_from_its_first_request() {
    for toml in [FULL.to_owned() + "\n[header]\n", MINIMAL.to_owned()] {
        let config = Config::parse(&toml, "lairport.toml").unwrap();
        let files = config.generated_files(&[]);
        let file = files.iter().find(|file| file.path == "tauri.ios.conf.json").unwrap();
        let mut window = serde_json::from_str::<serde_json::Value>(&file.contents).unwrap()["app"]["windows"][0].take();
        let agent = window.as_object_mut().unwrap().remove("userAgent").unwrap();
        let agent = agent.as_str().unwrap();
        assert!(agent.ends_with(&config.user_agent_marker("ios")), "{agent}");
        assert!(!agent.contains("Version/") && !agent.contains("Safari/"), "{agent}");
        // Tauri replaces the window list, so the platform file keeps the whole window.
        assert_eq!(window, config.tauri_config()["app"]["windows"][0]);

        let ios = config.ios_plugin();
        assert!(!ios.contains("stopLoading"), "{ios}");
        let load = between(&ios, "    override func load(webview: WKWebView) {", "\n    }\n");
        assert!(!load.contains("webview.load("), "{load}");
        // `follow` asks for the rules.
        assert!(load.find("webview.customUserAgent = userAgent").unwrap() < load.find("\n        follow()").unwrap());
        // On an iPhone, the later requests differ only in the iOS version.
        let later = between(&ios, "    private var userAgent: String {", "\n    }\n");
        let (system, _) = agent.split_once(" Lairport/").unwrap();
        assert!(later.contains(&system.replace("18_6", r"\(version)")), "{later}");
        assert!(later.contains("Macintosh; Intel Mac OS X 10_15_7"), "{later}");
    }
}

/// iPhones had no swipe back, and an app without `[header]` no Back at all.
#[test]
fn a_swipe_from_the_edge_goes_back_on_ios() {
    // Without `[header]` and `[[tabs]]` too.
    for toml in [MINIMAL.to_owned(), format!("{FULL}\n[header]\n")] {
        let ios = Config::parse(&toml, "lairport.toml").unwrap().ios_plugin();
        assert!(ios.contains("private let swipe = UIScreenEdgePanGestureRecognizer()"), "{ios}");
        // WebKit's own gesture skips the tabs' stacks and the page's handlers.
        assert!(!ios.contains("allowsBackForwardNavigationGestures"), "{ios}");
        let load = between(&ios, "    override func load(webview: WKWebView) {", "\n    }\n");
        assert!(load.contains("swipe.edges = rightToLeft ? .right : .left"), "{load}");
        assert!(load.contains("webview.superview?.addGestureRecognizer(swipe)"), "{load}");
        let begins = between(&ios, "    func gestureRecognizerShouldBegin(", "\n    }\n");
        assert!(begins.contains("sheet == nil && cover == nil && canGoBack()"), "{begins}");
        let rule = between(&ios, "    private func canGoBack() -> Bool {", "\n    }\n");
        assert!(rule.contains("if onConnectPage(pages.currentItem?.url ?? url) { return false }"), "{rule}");
        assert!(rule.contains("(stacks[tab]?.count ?? 0) > 1 || (picksServer && tab == 0)"), "{rule}");
        let follow = between(&ios, "    private func follow() {", "\n    }\n");
        assert!(follow.contains("drawHeader(rule, back: canGoBack(), elsewhere: elsewhere)"), "{follow}");

        let swiped = between(&ios, "    @objc private func swiped() {", "\n    }\n");
        let ended = between(swiped, "case .ended:", "default:");
        assert!(ended.contains("                back()\n"), "{ended}");
        assert!(ended.contains("putPageBack()"), "a short swipe: {ended}");
        // The page's `onBack` handlers are asked, and the page slides back when one takes it.
        let back = between(&ios, "    @objc private func back() {", "\n    }\n");
        let asked = back.find("window.__lairportBack()").unwrap();
        assert!(asked < back.find("self.putPageBack()").unwrap(), "{back}");
        assert!(back.find("self.putPageBack()").unwrap() < back.find("self.goBack()").unwrap(), "{back}");
    }
}

/// Every page changed at once, so a step to a new page and one back looked the same.
#[test]
fn a_new_page_moves_in_unless_the_phone_reduces_motion() {
    let config = Config::parse(&format!("{FULL}\n[header]\n"), "lairport.toml").unwrap();
    let ios = config.ios_plugin();
    // An older `@lairport/core` doesn't send it.
    assert!(between(&ios, "class LairportVisitArgs: Decodable {", "\n}\n").contains("let animate: Bool?"));
    let visiting = between(&ios, "    @objc public func visiting(", "\n    }\n");
    assert!(visiting.contains("animate: args.animate == true && !modal"), "{visiting}");
    let picture = between(&ios, "    private func takePicture() -> UIView? {", "\n    }\n");
    assert!(picture.contains("!UIAccessibility.isReduceMotionEnabled, sheet == nil"), "{picture}");
    let swipe = between(&ios, "    private func startSwipe(", "\n    }\n");
    assert!(swipe.contains("guard !UIAccessibility.isReduceMotionEnabled"), "{swipe}");
    let leave = between(&ios, "    private func leavePage(", "\n    }\n");
    assert!(leave.contains("if pictures.count > 5 { pictures.removeFirst() }"), "{leave}");
    let old = between(&ios, "    private func dropOldPictures() {", "\n    }\n");
    assert!(old.contains("$0.size != size || $0.style != style"), "{old}");
    assert!(ios.contains("#selector(forgetPictures), name: UIApplication.didReceiveMemoryWarningNotification"));
    let forget = between(&ios, "    private func forgetNavigation() {", "\n    }\n");
    assert!(forget.contains("forgetPictures()"), "another user: {forget}");
    // A page that never says it has drawn doesn't leave the picture on screen.
    let soon = between(&ios, "    private func uncoverSoon() {", "\n    }\n");
    assert!(soon.contains("self?.endMotion()") && soon.contains(".now() + 1,"), "{soon}");
    assert!(between(&ios, "    private func coverOldPage(", "\n    }\n").contains("uncoverSoon()"));

    let android = config.android_plugin();
    assert!(between(&android, "class VisitArgs {", "\n}\n").contains("var animate: Boolean = false"));
    let visiting = between(&android, "    fun visiting(", "\n    }\n");
    assert!(visiting.contains("if (args.animate && page != null && sheet == null && !rule(path).modal)"), "{visiting}");
    let moves = between(&android, "    private fun movePageIn(", "\n    }\n");
    assert!(moves.contains("if (!step || !animates()) return"), "{moves}");
    // A page with the same path, such as another filter, moves neither way.
    assert!(moves.contains("val step = Uri.parse(page).path != Uri.parse(turn.page).path && ("), "{moves}");
    let cover = between(&ios, "    private func coverOldPage(", "\n    }\n");
    assert!(cover.contains("let step = turn.page.path != url.path && ("), "{cover}");
    assert!(moves.contains("frame.animate().alpha(1f).translationX(0f)"), "{moves}");
    assert!(!moves.contains("Bitmap"), "drawing the page is slow on cheap phones: {moves}");
    assert!(android.contains("Settings.Global.ANIMATOR_DURATION_SCALE, 1f) > 0f"), "{android}");
    // Back moves the other way, but not to the first tab, which is a tab switch.
    let back = between(&android, "    private fun backInTab(", "\n    }\n");
    let step = back.find("turn = webView.url?.let { Turn(it, page) }").unwrap();
    assert!(step < back.find("if (tab == 0) return false").unwrap(), "{back}");
    assert_eq!(back.matches("Turn(").count(), 1, "{back}");
}

/// iOS knew six errors, so a bad certificate left a blank page, and neither phone told a broken
/// certificate or a server that is down from a phone that is offline.
#[test]
fn a_page_that_fails_to_load_shows_the_offline_page_with_its_reason() {
    let config = Config::parse(MINIMAL, "lairport.toml").unwrap();
    let ios = config.ios_plugin();
    let failures = between(&ios, "final class LairportLoadFailures", "\nclass LairportPlugin");
    let failed = between(failures, "didFailProvisionalNavigation navigation: WKNavigation!, withError", "\n    }\n");
    assert!(failed.contains("error.domain == NSURLErrorDomain, error.code != NSURLErrorCancelled,"), "{failed}");
    assert!(!ios.contains("NSURLErrorNotConnectedToInternet"), "{failed}");
    for code in ["SecureConnectionFailed", "ServerCertificateHasBadDate", "ServerCertificateUntrusted"] {
        assert!(failed.contains(&format!("NSURLError{code}")), "{code} in {failed}");
    }
    let reasons = r#"certificate.contains(error.code) ? "secure" : broken.contains(error.code) ? "failed" : "offline""#;
    assert!(failed.contains(reasons) && failed.contains("NSURLErrorHTTPTooManyRedirects"), "{failed}");
    // Tauri still decides about each answer, and the status waits for the page to finish.
    let answer = between(failures, "decidePolicyFor navigationResponse", "\n    }\n");
    assert!(answer.contains("!answersForm && (502...504).contains(status)"), "{answer}");
    assert!(answer.contains("decidePolicyFor: navigationResponse, decisionHandler: decisionHandler)"), "{answer}");
    let finished = between(failures, "didFinish navigation: WKNavigation!", "\n    }\n");
    assert!(finished.contains("tauri?.webView?(webView, didFinish: navigation)"), "{finished}");
    assert!(finished.contains("script[data-page]") && finished.contains(r#"reason: "busy""#), "{finished}");

    let android = config.android_plugin();
    let survivor = between(&android, "    private inner class Survivor(", "\n    }\n\n    @Command");
    // Images fail here too, so only the page that is loading counts, and nothing proceeds.
    let ssl = between(survivor, "override fun onReceivedSslError(", "\n        }\n");
    let page_only = ssl.find("if (url != loading) return").unwrap();
    assert!(page_only < ssl.find(r#"view.loadUrl(offlineAddress(url, "secure"))"#).unwrap(), "{ssl}");
    assert!(!android.contains("handler.proceed"), "{ssl}");
    // A redirect loop is no fault of the connection. The log names every error, without a query.
    let error = between(survivor, "override fun onReceivedError(", "\n        }\n");
    assert!(error.contains("if (!request.isForMainFrame) return"), "{error}");
    assert!(error.contains(r#"if (brokenPage.any { it in cause }) "failed" else "offline""#), "{error}");
    // Tauri loads such an address again itself, so the offline page would get in between.
    let retry = error.find("if (error.errorCode == ERROR_CONNECT && request.url.toString() != asked) return").unwrap();
    assert!(retry < error.find("leave(view, url").unwrap(), "{error}");
    let ask = between(survivor, "override fun shouldInterceptRequest(", "\n        }\n");
    assert!(ask.contains("asked = request.url.toString()"), "{ask}");
    // It leaves at once: Chromium's own error page shows while Tauri's report is on its way.
    let leave = between(survivor, "private fun leave(", "\n        }\n");
    assert!(leave.contains(r#"Log.e("Lairport", "The page ${Uri.parse(url).path} can't open: $cause")"#), "{leave}");
    assert!(leave.contains("gone = trail + url") && leave.contains("offlineAddress(url, reason)"), "{leave}");
    assert!(!leave.contains("return"), "{leave}");
    assert!(survivor.contains("ERR_TOO_MANY_REDIRECTS"), "{survivor}");
    // Once the page shows, its own requests to the same address fail without taking it away.
    let arrived = between(survivor, "private fun arrived(url: String) {", "\n        }\n");
    assert!(arrived.contains("if (url.substringBefore('#') == loading) loading = null"), "{arrived}");
    let shown = between(survivor, "override fun onPageCommitVisible(", "\n        }\n");
    assert!(shown.contains("arrived(url)"), "{shown}");
    let finished = between(survivor, "override fun onPageFinished(", "\n        }\n");
    assert!(finished.find("arrived(url)").unwrap() < finished.find("return").unwrap(), "{finished}");
    let status = between(survivor, "override fun onReceivedHttpError(", "\n        }\n");
    assert!(status.contains(r#"if (!request.isForMainFrame || request.method != "GET") return"#), "{status}");
    assert!(status.contains("response.statusCode in 502..504") && status.contains("busy = url"), "{status}");
    let finished = between(survivor, "override fun onPageFinished(", "\n        }\n");
    assert!(finished.contains("script[data-page]"), "{finished}");
    assert!(finished.contains(r#"offlineAddress(url, "busy")"#), "{finished}");
}

/// The direct check ran for up to 5 seconds and then left, whatever the page had done by then.
#[test]
fn the_direct_check_leaves_only_a_load_that_showed_no_page() {
    let plugins = Config::parse(MINIMAL, "lairport.toml").unwrap().plugins_rs();
    let check = between(&plugins, "fn check_server<", "\n}\n");
    assert!(check.contains("let load = LOAD.fetch_add(1, Ordering::SeqCst) + 1;"), "{check}");
    let steps = [
        "if reachable(&url) || LOAD.load(Ordering::SeqCst) != load {",
        "if SHOWN.load(Ordering::SeqCst) == load {",
        "webview.navigate(offline_page_for(&url))",
    ];
    let places: Vec<usize> = steps.iter().map(|step| check.find(step).expect(step)).collect();
    assert!(places.is_sorted(), "{check}");
    // A download shows no page either, on Windows too, so the page it started from stays.
    let stays = "let is_another = |page: tauri::Url| on_a_server(&page) && page != url;
        let stays = || webview.url().is_ok_and(is_another);";
    assert!(check.contains(&format!("{stays}\n        if cfg!(mobile) || !stays() {{")), "{check}");
    // On the desktop it starts with the navigation, as macOS and Linux name a load `Started` only
    // once the server has answered.
    let offline = between(&plugins, "fn offline<", "\n}\n");
    let navigation = between(offline, ".on_navigation(", "        })\n");
    assert!(navigation.contains("if cfg!(desktop) {\n                check_server(webview, url);"), "{navigation}");
    assert!(offline.contains("PageLoadEvent::Started if cfg!(mobile) => check_server("), "{offline}");
}

/// An old WebView names the main page as the sender of an iframe's calls, so an iframe of any host
/// could call native code.
#[test]
fn an_old_android_webview_gets_no_bridge() {
    let android = Config::parse(MINIMAL, "lairport.toml").unwrap().android_plugin();
    let guard = between(&android, "    private fun dropUnsafeBridge(", "\n    }\n");
    let steps = [
        "if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) return",
        r#"webView.removeJavascriptInterface("ipc")"#,
    ];
    assert!(steps.map(|step| guard.find(step).expect(step)).is_sorted(), "{guard}");
    // The first WebView has the bridge by now, and a recreated activity's gets it just after. Both
    // calls come before the first page.
    let load = between(&android, "    override fun load(webView: WebView) {", "\n    }\n");
    let (now, posted) = load.split_once("webView.post {").unwrap();
    assert!(now.contains("dropUnsafeBridge(webView)"), "{now}");
    assert!(posted.trim_start().starts_with("dropUnsafeBridge(webView)"), "{posted}");

    let ask = between(&android, "    private fun askForWebViewUpdate() {", "\n    }\n");
    assert!(ask.contains("if (askedForWebView || WebViewFeature.isFeatureSupported("), "{ask}");
    assert!(ask.contains("askedForWebView = true"), "{ask}");
    assert!(ask.contains("to use this app's features."), "{ask}");
    assert!(ask.contains("market://details?id="), "{ask}");
}

/// Android asks the app about links, but not about a form that posts, so a payment page opened
/// inside the app.
#[test]
fn a_form_that_posts_to_another_host_opens_the_browser() {
    let plugins = Config::parse(MINIMAL, "lairport.toml").unwrap().plugins_rs();
    let lairport = between(&plugins, "fn lairport<", "\n}\n");
    let hook = between(
        lairport,
        "    #[cfg(target_os = \"android\")]\n    let builder = builder.on_page_load(",
        "\n    });\n",
    );
    assert!(hook.contains("PageLoadEvent::Started"), "{hook}");
    assert!(hook.contains("!stays_in_app(webview.config(), url)"), "{hook}");
    assert!(hook.contains("leave_page(webview, url)"), "{hook}");
    assert_eq!(lairport.matches(".on_page_load(").count(), 1, "{lairport}");

    let (before, leave) = plugins.split_once("fn leave_page<").unwrap();
    assert!(before.ends_with("#[cfg(target_os = \"android\")]\n"));
    let leave = leave.split_once("\n}\n").unwrap().0;
    // A page that posts by itself would come straight back, so a second time in a row does nothing.
    let steps = ["static LAST", "return;", "history.back()", "window.stop();", "open_with_system(webview, url)"];
    assert!(steps.map(|step| leave.find(step).expect(step)).is_sorted(), "{leave}");
    // The offline page must not take the form's place because the other host can't be reached.
    let check = between(&plugins, "fn check_server<", "\n}\n");
    assert!(check.contains("!stays_in_app(webview.config(), url)"), "{check}");
}

/// A tab tapped on the offline page opened an address on the offline page's own host, and that
/// address became the tab's last page.
#[test]
fn the_offline_page_keeps_its_server() {
    let config = Config::parse(&format!("{FULL}\n[header]\n"), "lairport.toml").unwrap();
    let ios = config.ios_plugin();
    let follow = between(&ios, "    private func follow() {", "\n    }\n");
    let returns = follow.find(r#"if url.scheme == "lairport" { return followOfflinePage(webview) }"#).unwrap();
    assert!(returns < follow.find("stacks[current] = stacked(").unwrap(), "{follow}");
    let offline = between(&ios, "    private func followOfflinePage(", "\n    }\n");
    // The bars change only while no page of the server has shown, and the stacks never.
    let bars = offline.find("guard appOrigin == nil, let to = offlinePage() else { return }").unwrap();
    for step in ["refresh.endRefreshing()", "tabTapped = false", "leaveSheet(webview)", "showScreen()"] {
        assert!(offline.find(step).unwrap() < bars, "{step} in {offline}");
    }
    assert!(offline.find("currentTab = tab(for: page)").unwrap() > bars, "{offline}");
    assert!(!offline.contains("stacks[") && !offline.contains("tabLanding"), "{offline}");
    let open = between(&ios, "    private func open(", "\n    }\n");
    assert!(open.contains("let server = appOrigin ?? pickedServer ?? offlinePage(),"), "{open}");
    assert!(open.contains("URL(string: path, relativeTo: server)"), "{open}");
    // The offline page is in no tab's stack, so Back there goes by history instead.
    let back = between(&ios, "    private func goBack() {", "\n    }\n");
    assert!(back.contains(r#"if webview.url?.scheme == "lairport" { return historyBack() }"#), "{back}");

    let android = config.android_plugin();
    let follow = between(&android, "    private fun follow(", "\n    }\n");
    let returns = follow.find(r#"host == "lairport.localhost") return followOfflinePage(webView, page)"#).unwrap();
    assert!(returns < follow.find("stacks[current] = stacked(").unwrap(), "{follow}");
    let offline = between(&android, "    private fun followOfflinePage(", "\n    }\n");
    let bars = offline.find("if (appOrigin != null) return").unwrap();
    for step in ["refresh?.isRefreshing = false", "tabTapped = false", "closeSheet()", "showScreen(webView, url)"] {
        assert!(offline.find(step).unwrap() < bars, "{step} in {offline}");
    }
    assert!(offline.find("currentTab = tabFor(path)").unwrap() > bars, "{offline}");
    assert!(!offline.contains("stacks[") && !offline.contains("tabLanding"), "{offline}");
    let address = between(&android, "    private fun address(", "\n\n");
    assert!(address.contains("appOrigin ?: pickedAddresses.firstOrNull() ?: offlinePage(webView)"), "{address}");
    let open = between(&android, "    private fun open(", "\n    }\n");
    assert!(open.contains("address(webView, tab.path)"), "{open}");
    // The offline page has no rules of its own to fetch.
    let rules = between(&android, "    private fun fetchRules(", "\n    }\n");
    assert!(rules.contains("val current = origin(url) ?: return"), "{rules}");
    let origin = between(&android, "    private fun origin(", "\n    }\n");
    assert!(origin.contains(r#"page.host == "tauri.localhost" || page.host == "lairport.localhost") return null"#));

    // Asked for with no page to return to, it opens the app's first page instead.
    let plugins = config.plugins_rs();
    assert!(plugins.contains("let body = if to.is_empty() {"), "{plugins}");
    assert!(plugins.contains("<script>location.replace({start})</script>"), "{plugins}");
}

/// Back went through each filter value that the page had replaced in the history.
#[test]
fn a_replaced_page_leaves_its_tabs_stack() {
    let config = Config::parse(FULL, "lairport.toml").unwrap();
    let ios = config.ios_plugin();
    let replaced = between(&ios, "    private func replacedPage(", "\n    }\n");
    assert!(replaced.contains("last.index == history.backList.count, last.url != url"), "{replaced}");
    assert!(replaced.contains("history.backItem?.url != last.url"), "a full history keeps its length: {replaced}");
    let follow = between(&ios, "    private func follow() {", "\n    }\n");
    // The page of a sheet counts as the last page too, so its place is noted before the sheet opens.
    let noted = follow.find("if !arriving { lastPage = (history.backList.count, url) }").unwrap();
    assert!(follow.find("replacedPage(url, in: history)").unwrap() < noted, "{follow}");
    assert!(noted < follow.find("present(webview, page: page)").unwrap(), "{follow}");
    let dropped = follow.find("stacks[tab]?.removeLast()").unwrap();
    assert!(dropped < follow.find("currentTab = current\n").unwrap(), "the tab it was under: {follow}");
    // `currentTab` is the new page's while a full load is on its way, before the page is replaced.
    assert!(follow.contains("let tab = lastTab, stacks[tab]?.last == replaced"), "{follow}");
    assert!(follow.contains("if !arriving { lastTab = current }"), "{follow}");
    assert!(follow.contains("if let current = current, !arriving {"), "{follow}");
    // A full load goes on the stack once it is in the history.
    assert!(between(&ios, "started: { [weak self] in", "\n        })").contains("self?.follow()"));

    let android = config.android_plugin();
    let replaced = between(&android, "    private fun replacedPage(", "\n    }\n");
    assert!(replaced.contains("index == history.currentIndex && last != url && before != last"), "{replaced}");
    let follow = between(&android, "    private fun follow(", "\n    }\n");
    let noted = follow.find("if (!arriving) lastPage = history.currentIndex to page").unwrap();
    assert!(follow.find("replacedPage(page, history)").unwrap() < noted, "{follow}");
    assert!(noted < follow.find("present(webView, path)").unwrap(), "{follow}");
    let dropped = follow.find("stacks[left] = stacks[left].orEmpty().dropLast(1)").unwrap();
    assert!(dropped < follow.find("currentTab = current\n").unwrap(), "{follow}");
    assert!(follow.contains("val left = lastTab") && follow.contains("if (!arriving) lastTab = current"), "{follow}");
    // The WebView of a new activity has a history of its own.
    assert!(between(&android, "    fun reattach(", "\n    }\n").contains("lastPage = null"));
}

/// Close stepped back one page, so a sheet that had shown two stayed open, or opened again on iOS.
#[test]
fn closing_a_sheet_returns_to_the_page_under_it() {
    let config = Config::parse(FULL, "lairport.toml").unwrap();
    let ios = config.ios_plugin();
    assert!(between(&ios, "    private func closed() {", "\n    }\n").contains("closeToPage(webview)"));
    let close = between(&ios, "    private func closeToPage(", "\n    }\n");
    assert!(close.contains(r#"$0.scheme != "lairport" && !(rule(of: $0)?.modal ?? false)"#), "{close}");
    assert!(close.contains(r"history.go(\(under - pages.count))"), "{close}");

    let android = config.android_plugin();
    let present = between(&android, "    private fun present(", "\n    }\n");
    assert!(present.contains("setNavigationOnClickListener { closeToPage() }"), "{present}");
    assert!(present.contains("setOnClickListener { closeToPage() }"), "{present}");
    let close = between(&android, "    private fun closeToPage(", "\n    }\n");
    assert!(close.contains(r#"host != "lairport.localhost" && !ruleOf(url).modal"#), "{close}");
    assert!(close.contains("history.go(${under - history.currentIndex})"), "{close}");
    // The phone's Back still goes one page back.
    assert!(android.contains("override fun handleOnBackPressed() = goBack()"));
    assert!(between(&android, "    private fun goBack() {", "\n    }\n").contains("${UNTOUCHED}history.go($steps)"));
}

/// Tabs opened the last user's pages after a logout, in apps without native screens too.
#[test]
fn a_new_user_starts_with_each_tabs_own_page() {
    let config = Config::parse(FULL, "lairport.toml").unwrap();
    let ios = config.ios_plugin();
    assert!(ios.contains("let userChanged: Bool?"), "older pages don't send it");
    let page = between(&ios, "public func page(_ invoke: Invoke) throws {", "\n    }\n");
    let forgets = page.find("if args.userChanged == true {").unwrap();
    assert!(forgets < page.find("guard screens != nil else { return }").unwrap(), "{page}");
    let forget = between(&ios, "    private func forgetNavigation() {", "\n    }\n");
    for step in ["stacks.removeAll()", "routeValues.removeAll()", "tabLanding = nil", "nextBackdrop = nil"] {
        assert!(forget.find(step).unwrap() < forget.find("follow()").unwrap(), "{step} in {forget}");
    }
    assert!(between(&ios, "func resetNavigation(", "\n    }\n").contains("forgetNavigation()"));

    let android = config.android_plugin();
    assert!(android.contains("var userChanged: Boolean = false"), "older pages don't send it");
    let page = between(&android, "    fun page(invoke: Invoke) {", "\n    }\n");
    let forgets = page.find("if (args.userChanged) activity.runOnUiThread { forgetNavigation() }").unwrap();
    assert!(forgets < page.find("if (screens == null) return").unwrap(), "{page}");
    let forget = between(&android, "    private fun forgetNavigation() {", "\n    }\n");
    for step in ["stacks.clear()", "routeValues.clear()", "tabLanding = null", "nextBackdrop = null"] {
        assert!(forget.find(step).unwrap() < forget.find("follow(it)").unwrap(), "{step} in {forget}");
    }
    assert!(between(&android, "fun resetNavigation(", "\n    }\n").contains("forgetNavigation()"));
}

/// A page that crashed as it loaded was opened again after each crash, forever.
#[test]
fn a_page_that_keeps_crashing_gives_way_to_the_first_page() {
    let android = Config::parse(FULL, "lairport.toml").unwrap().android_plugin();
    let gone = between(&android, "    private fun renderProcessGone(", "\n    }\n");
    // The log names the page without its query, which can hold private data.
    assert!(gone.contains("The page ${Uri.parse(page).path} stopped working. didCrash() is $crashed."), "{gone}");
    // Only a crash counts, so a page that Android stopped for memory opens again each time.
    assert!(gone.contains("val crashes = if (crashed) countCrash() else 0"), "{gone}");
    let second = between(gone, "crashes > 1 -> {", "}\n");
    assert!(second.contains("forgetPage()") && second.contains("putBoolean(RESTORE_CRASHED, true).commit()"), "{gone}");
    let stop = gone.find("if (crashes > 2) {\n            activity.finishAndRemoveTask()").unwrap();
    assert!(stop < gone.find("} else if (onScreen) {").unwrap(), "{gone}");
    assert!(gone.find("activity.startActivity(it)").unwrap() < gone.find("killProcess(").unwrap(), "{gone}");
    // The app ends right after, so nothing here may wait to be written.
    let count = between(&android, "    private fun countCrash(): Int {", "\n    }\n");
    assert!(count.contains("in 0 until 60_000") && count.contains(".commit()"), "{count}");
    assert!(!gone.contains(".apply()") && !count.contains(".apply()"), "{gone}{count}");

    let restore = between(&android, "    private fun restore(", "\n    }\n");
    let says = restore.find("That page stopped working, so the app opened its first page.").unwrap();
    assert!(says < restore.find("val saved = restorePage ?: return").unwrap(), "{restore}");
}

/// An app that the system closed while the user took a photo opened on its first page.
#[test]
fn the_last_page_opens_again_after_the_system_closes_the_app() {
    let config = Config::parse(FULL, "lairport.toml").unwrap();
    let ios = config.ios_plugin();
    assert!(between(&ios, "    @objc private func paused() {", "\n    }\n").contains("rememberPage()"));
    assert!(between(&ios, "    @objc private func resumed() {", "\n    }\n").contains("forgetPage()"));
    let remember = between(&ios, "    private func rememberPage() {", "\n    }\n");
    for step in [
        "canReopen(page)",
        "origin(page) == appOrigin",
        "sheet == nil",
        "tabs.isEmpty || currentTab != nil",
        r#"set(Date(), forKey: "lairport.pageLeft")"#,
    ] {
        assert!(remember.contains(step), "{step} in {remember}");
    }
    let take = between(&ios, "    private func takeRememberedPage() {", "\n    }\n");
    assert!(take.contains("if (0..<30 * 60).contains(Date().timeIntervalSince(left)) { pageToReopen = page }"));
    let allowed = between(&ios, "    private func canReopen(", "\n    }\n");
    // The connect and offline pages have no origin.
    assert!(allowed.contains(r#"origin(page) != nil, !page.path.hasPrefix("/.well-known/lairport/")"#), "{allowed}");
    assert!(allowed.contains(r#"["token", "code", "state", "signature"].contains(name."#), "{allowed}");
    // iOS 15 and 16 can't parse a query such as `filter[team]=3`, which must not hide its token.
    assert!(!allowed.contains("URLComponents") && allowed.contains("page.absoluteString"), "{allowed}");
    assert!(take.contains(r#"forKey: "lairport.page").flatMap { resolve($0) }"#), "{take}");
    let reopen = between(&ios, "    private func reopenPage() {", "\n    }\n");
    assert!(reopen.contains("if sameServer(origin(first), origin(page)) {"), "{reopen}");
    // A page that opens meanwhile, such as a tapped notification's, wins.
    assert!(between(&ios, "left: { [weak self] in", "\n        })").contains("self?.pageToReopen = nil"));
    assert!(between(&ios, "public func visiting(", "\n    }\n").contains("self.pageToReopen = nil"));
    // So does the next user, also one who signs out while the app is away or closed.
    assert!(between(&ios, "    private func forgetNavigation() {", "\n    }\n").contains("forgetPage()"));
    let page = between(&ios, "public func page(_ invoke: Invoke) throws {", "\n    }\n");
    let forgets = page.find("if left { self.forgetPage() }").unwrap();
    assert!(forgets < page.find("guard screens != nil else { return }").unwrap(), "{page}");

    let android = config.android_plugin();
    assert!(
        between(&android, "    override fun onStop(activity: AppCompatActivity) {", "\n    }\n")
            .contains("rememberPage()")
    );
    assert!(between(&android, "    override fun onRestart(", "\n    }\n").contains("forgetPage()"));
    let remember = between(&android, "    private fun rememberPage() {", "\n    }\n");
    for step in
        ["canReopen(page)", "origin(page) == appOrigin", "sheet == null", "(tabs.isEmpty() || currentTab != null)"]
    {
        assert!(remember.contains(step), "{step} in {remember}");
    }
    let save = between(&android, "    private fun savePage(", "\n    }\n");
    assert!(save.contains("putLong(RESTORE_LEFT, System.currentTimeMillis())") && save.contains(".commit()"), "{save}");
    let take = between(&android, "    private fun takeRememberedPage() {", "\n    }\n");
    assert!(take.contains("if (age in 0 until 30 * 60_000 && !opensAPage(activity.intent)) restorePage = page"));
    let allowed = between(&android, "    private fun canReopen(", "\n    }\n");
    assert!(allowed.contains(r#"origin(url) != null && page.path?.startsWith("/.well-known/lairport/") != true"#));
    assert!(allowed.contains(r#"it in setOf("token", "code", "state", "signature")"#), "{allowed}");
    // A deep link, and a tap on the app's own or a Firebase notification.
    let opens = between(&android, "    private fun opensAPage(", "\n\n");
    for sign in ["intent.data != null", r#"hasExtra("NotificationId")"#, r#"hasExtra("google.message_id")"#] {
        assert!(opens.contains(sign), "{sign} in {opens}");
    }
    assert!(between(&android, "    override fun onNewIntent(", "\n    }\n").contains("restorePage = null"));
    assert!(between(&android, "    fun visiting(", "\n    }\n").contains("restorePage = null"));
    // So does a tap on a tab, the menu or Back before the page's scripts have run.
    for function in ["visit(", "open(", "changeServer("] {
        let body = between(&android, &format!("    private fun {function}webView: WebView"), "\n    }\n");
        assert!(body.contains("restorePage = null"), "{body}");
    }
    // On Android 7 too, which has neither `WebView.getWebViewClient` nor `RenderProcessGoneDetail`.
    // Tauri reads the types of the plugin's own methods as it loads, so none may name that class.
    assert!(android.contains("webView.webViewClient = Survivor(WebViewCompat.getWebViewClient(webView))"), "{android}");
    assert!(!android.contains("Survivor(webView.webViewClient)"), "{android}");
    let mut own = android.lines().filter(|line| line.starts_with("    ") && !line.starts_with("     "));
    assert!(!own.any(|line| line.contains("RenderProcessGoneDetail)")), "{android}");
    assert!(between(&android, "    private fun forgetNavigation() {", "\n    }\n").contains("forgetPage()"));
    let page = between(&android, "    fun page(invoke: Invoke) {", "\n    }\n");
    let forgets = page.find("if (left) forgetPage()").unwrap();
    assert!(forgets < page.find("if (screens == null) return").unwrap(), "{page}");
}

/// A tab at `/` took every page of an allowed host, and tabs opened there on that host.
#[test]
fn another_hosts_page_is_under_no_tab() {
    let config = Config::parse(&format!("{FULL}\n[header]\n"), "lairport.toml").unwrap();
    let ios = config.ios_plugin();
    assert!(
        ios.contains("if appOrigin == nil || sameServer(origin(url), appOrigin) { appOrigin = origin(url) }"),
        "{ios}"
    );
    assert!(ios.contains("let elsewhere = origin(url) != appOrigin"), "{ios}");
    assert!(ios.contains("let current = elsewhere ? nil : tab(for: page)"), "{ios}");
    assert!(ios.contains("barItems(buttons, menu: onOtherHost ? [] : menuItems)"), "{ios}");
    assert!(ios.contains("let shown = elsewhere || (rule?.header ?? true)"), "{ios}");
    let android = config.android_plugin();
    assert!(
        android.contains("if (appOrigin == null || sameServer(origin(page), appOrigin)) appOrigin = origin(page)"),
        "{android}"
    );
    assert!(android.contains("val elsewhere = origin(page) != appOrigin"), "{android}");
    assert!(android.contains("val current = if (elsewhere) null else tabFor(path)"), "{android}");
    assert!(android.contains("fillBar(it, buttons, !onOtherHost)"), "{android}");
    assert!(android.contains("if (elsewhere || rule.header) View.VISIBLE"), "{android}");
    // The connect page starts over, as the next server may be another.
    let connect = between(&ios, "        if onConnectPage(", "            return\n");
    assert!(connect.contains("appOrigin = nil"), "{connect}");
    let connect = between(&android, "        if (onConnectPage(webView)) {", "            return\n");
    assert!(connect.contains("appOrigin = null"), "{connect}");
}

/// A picked server that sent guests to a login host lost its tabs and menu to that host.
#[test]
fn the_picked_server_stays_the_apps_own() {
    let config = Config::parse(&format!("{MINIMAL}preview = true\n"), "lairport.toml").unwrap();
    let page = config.connect_page().unwrap();
    let allow = between(&page, "    async function allow(url) {", "\n    }\n");
    let opened = allow.find("const addresses = await tauri?.invoke('plugin:lairport|open_server'").unwrap();
    assert!(opened < allow.find("invoke('plugin:lairport|server_opened', { addresses })").unwrap(), "{allow}");
    assert!(config.plugins_rs().contains("-> Result<Vec<String>, String> {"));

    let ios = config.ios_plugin();
    assert!(between(&ios, "func serverOpened(", "\n    }\n").contains("self.pickedAddresses = args.addresses"));
    let follow = between(&ios, "    private func follow() {", "\n    }\n");
    let picked = follow.find("if appOrigin == nil { appOrigin = pickedServer }").unwrap();
    assert!(picked < follow.find("appOrigin = origin(url)").unwrap(), "{follow}");
    let same = between(&ios, "    private func sameServer(", "\n    }\n");
    assert!(same.contains("[serverAddresses, pickedAddresses].contains"), "{same}");
    let rules = between(&ios, "    private func fetchRules(", "\n    }\n");
    let own = rules.find("if let own = appOrigin ?? pickedServer, !sameServer(current, own) { return }").unwrap();
    assert!(own < rules.find("rulesServer = server").unwrap(), "{rules}");

    let android = config.android_plugin();
    assert!(between(&android, "fun serverOpened(", "\n    }\n").contains("pickedAddresses = args.addresses"));
    let follow = between(&android, "    private fun follow(", "\n    }\n");
    let picked = follow.find("if (appOrigin == null) appOrigin = pickedAddresses.firstOrNull()").unwrap();
    assert!(picked < follow.find("appOrigin = origin(page)").unwrap(), "{follow}");
    let same = between(&android, "    private fun sameServer(", "\n\n");
    assert!(same.contains("listOf(serverAddresses, pickedAddresses).any { a in it && b in it }"), "{same}");
    let rules = between(&android, "    private fun fetchRules(", "\n    }\n");
    let own = rules.find("if (own != null && !sameServer(current, own)) return").unwrap();
    assert!(own < rules.find("rulesServer = server").unwrap(), "{rules}");
}

/// A rule for the app's `/login` opened a login provider's `/login` in a sheet.
#[test]
fn rules_leave_another_hosts_pages_alone() {
    let config = Config::parse(FULL, "lairport.toml").unwrap();
    let ios = config.ios_plugin();
    assert!(
        between(&ios, "    private func rule(of ", "\n    }\n").contains("onServer(url) ? rule(for: url.path) : nil")
    );
    let follow = between(&ios, "    private func follow() {", "\n    }\n");
    let own = follow.find("appOrigin = origin(url)").unwrap();
    assert!(own < follow.find("let rule = rule(of: url)").unwrap(), "{follow}");
    let android = config.android_plugin();
    let rule = between(&android, "    private fun ruleOf(", "\n\n");
    assert!(rule.contains("if (onServer(url)) rule("), "{rule}");
    assert!(rule.contains(r#"else PageRule(true, true, "push", false)"#), "{rule}");
    let follow = between(&android, "    private fun follow(", "\n    }\n");
    let own = follow.find("appOrigin = origin(page)").unwrap();
    assert!(own < follow.find("val rule = ruleOf(page)").unwrap(), "{follow}");
}

/// The text of `file` between `start` and the next `end`.
fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let (_, rest) = text.split_once(start).unwrap_or_else(|| panic!("no {start:?} in:\n{text}"));
    rest.split_once(end).unwrap_or_else(|| panic!("no {end:?} after {start:?}")).0
}

#[test]
fn the_app_reports_its_lairport_version_to_the_server() {
    let version = env!("CARGO_PKG_VERSION");
    let toml = FULL.to_owned() + "\n[header]\n";
    let mut config = Config::parse(&toml, "lairport.toml").unwrap();
    config.app.version = "1.2.0".into();
    assert_eq!(
        config.user_agent_marker("android"),
        format!("Lairport/1.2.0 (android; header; tabs; actions; lairport/{version})")
    );
    assert_eq!(config.user_agent_marker("linux"), format!("Lairport/1.2.0 (linux; none; lairport/{version})"));

    // Lairport Preview has a version of its own, which says nothing about the developer's app.
    config.server.preview = true;
    assert!(config.user_agent_marker("android").contains("; actions; preview; lairport/"));
    assert!(config.user_agent_marker("linux").contains("(linux; none; preview; lairport/"));
    config.server.preview = false;

    // `lairport sync` can name the version recorded in the app instead. It is no key.
    config.made_by = "9.8.7".into();
    assert!(config.user_agent_marker("ios").ends_with("; lairport/9.8.7)"));
    assert!(config.plugins_rs().contains(r#"const MADE_BY: &str = "9.8.7";"#));
    assert_eq!(summary(&errors(&format!("made_by = \"9.8.7\"\n{MINIMAL}")))[0].0, "made_by");
    assert!(!lairport_config::json_schema().to_string().contains("made_by"));
}

#[test]
fn installed_plugins_are_the_ones_on_that_platform() {
    let toml = format!(
        "{MINIMAL}\n[permissions]\nnotifications = true\n\n[plugins]\nhaptics = true\nnotification = true\npush-notifications = true\n"
    );
    let config = Config::parse(&toml, "lairport.toml").unwrap();
    for phone in ["ios", "android"] {
        assert_eq!(config.installed_plugins(phone), ["dialog", "haptics", "push-notifications", "opener", "os"]);
    }
    for desktop in ["macos", "windows", "linux"] {
        assert_eq!(config.installed_plugins(desktop), ["dialog", "notification", "opener", "os"]);
    }
    assert!(config.installed_plugins("web").is_empty());

    // `src/plugins.rs` lists the same ones, each behind the condition that installs it.
    assert_eq!(
        between(&config.plugins_rs(), "const PLUGINS: &[&str] = &[\n", "];"),
        concat!(
            "    \"dialog\",\n    #[cfg(mobile)]\n    \"haptics\",\n    #[cfg(desktop)]\n    \"notification\",\n",
            "    #[cfg(mobile)]\n    \"push-notifications\",\n    \"opener\",\n    \"os\",\n",
        )
    );
}

#[test]
fn pages_learn_what_the_installed_app_has() {
    let config = Config::parse(MINIMAL, "lairport.toml").unwrap();
    let commands = ["greet", "#[cfg(desktop)] open_window", "#[cfg(mobile)] open_window"].map(str::to_owned);
    let files = config.generated_files(&commands);
    let contents = |path: &str| &files.iter().find(|file| file.path == path).unwrap().contents;
    let plugins = contents("src/plugins.rs");

    let details = between(plugins, "window.__LAIRPORT__ = Object.freeze({", "});");
    for field in [
        "platform: 'PLATFORM',",
        "version: 'VERSION',",
        "lairport: 'MADE_BY',",
        "plugins: native ? PLUGINS : [],",
        "commands: native ? COMMANDS : [],",
        "debug: DEBUG,",
    ] {
        assert!(details.contains(field), "{field} is not in {details}");
    }
    assert!(plugins.contains(r#"const VERSION: &str = "1.0.0";"#));
    assert!(plugins.contains(&format!("const MADE_BY: &str = {:?};", env!("CARGO_PKG_VERSION"))));

    // Another host's page, such as one in `allowed_hosts`, may not call native code, so it gets no
    // lists. A debug build and an app that picks its server don't know their address in advance.
    assert!(plugins.contains("const native = EVERYWHERE || ORIGINS.includes(location.origin);"));
    assert!(plugins.contains("const EVERYWHERE: bool = PREVIEW || cfg!(debug_assertions);"));
    let origins = |url: &str, more: &str| {
        let toml = MINIMAL.replace("https://acme.com", url) + more;
        let source = Config::parse(&toml, "lairport.toml").unwrap().plugins_rs();
        between(&source, "const ORIGINS: &[&str] = &[", "];").to_owned()
    };
    // Written as `location.origin` is.
    assert_eq!(origins("https://Acme.com:443/", "allowed_hosts = [\"auth.acme.com\"]\n"), r#""https://acme.com""#);
    assert_eq!(origins("https://acme.com:8443", "preview = true\n"), r#""https://acme.com:8443""#);

    // A command for one system is listed there only, and allowed once.
    assert_eq!(
        between(plugins, "const COMMANDS: &[&str] = &[\n", "];"),
        "    \"greet\",\n    #[cfg(desktop)]\n    \"open_window\",\n    #[cfg(mobile)]\n    \"open_window\",\n"
    );
    assert!(contents("permissions/app-commands.toml").contains(r#"commands.allow = ["greet", "open_window"]"#));
}

#[test]
fn a_blocked_command_gets_no_permission() {
    let commands = ["greet", "#[cfg(desktop)] reset_cache", "#[cfg(mobile)] reset_cache"].map(str::to_owned);
    let written = |blocked: &str| {
        let toml = format!("{MINIMAL}blocked_commands = {blocked}\n");
        let files = Config::parse(&toml, "lairport.toml").unwrap().generated_files(&commands);
        let contents = |path: &str| files.iter().find(|file| file.path == path).unwrap().contents.clone();
        let listed = between(&contents("src/plugins.rs"), "const COMMANDS: &[&str] = &[\n", "];").to_owned();
        (contents("permissions/app-commands.toml"), listed)
    };

    let (permission, listed) = written(r#"["reset_cache"]"#);
    assert!(permission.contains(r#"commands.allow = ["greet"]"#), "{permission}");
    assert_eq!(listed, "    \"greet\",\n");

    // Without the file, Tauri would let pages of `server.url` call every command.
    let (permission, listed) = written(r#"["greet", "reset_cache"]"#);
    assert!(permission.contains("commands.allow = []"), "{permission}");
    assert_eq!(listed, "");
}

/// Pages reach apps already in the stores, so a command that shipped keeps its name. Add the new
/// ones here with each release.
#[test]
fn released_commands_stay() {
    let files = Config::parse(MINIMAL, "lairport.toml").unwrap().generated_files(&[]);
    let build = &files.iter().find(|file| file.path == "build.rs").unwrap().contents;
    let own = between(build, "const COMMANDS: &[&str] = &[", "];");
    let in_0_13_1 = [
        "share",
        "device_secure",
        "title",
        "page_dialog",
        "set_theme",
        "visiting",
        "toast",
        "action_sheet",
        "lock_orientation",
        "register_listener",
        "local_network",
        "connect_bars",
    ];
    for command in in_0_13_1 {
        assert!(own.contains(&format!("{command:?}")), "`{command}` is in released apps");
    }
    let files = between(build, ".commands(&[", "])");
    for command in ["move_file", "copy_file", "list"] {
        assert!(files.contains(&format!("{command:?}")), "`{command}` is in released apps");
    }
}

#[test]
fn the_apps_own_plugin_has_each_command_on_both_phones() {
    let config = Config::parse(MINIMAL, "lairport.toml").unwrap();
    let files = config.generated_files(&[]);
    let build = &files.iter().find(|file| file.path == "build.rs").unwrap().contents;
    let own = between(build, "const COMMANDS: &[&str] = &[", "];");
    let (swift, kotlin) = (config.ios_plugin(), config.android_plugin());
    for (command, method) in [
        ("message_dialog", "messageDialog"),
        ("scanner_cancel_button", "scannerCancelButton"),
        ("haptic", "haptic"),
        ("keep_awake", "keepAwake"),
        ("reset_navigation", "resetNavigation"),
        ("header_actions", "headerActions"),
        ("visit_progress", "visitProgress"),
        ("visit_failed", "visitFailed"),
        ("form_queued", "formQueued"),
        ("forget_pages", "forgetPages"),
    ] {
        assert!(own.contains(&format!("{command:?}")), "{command}");
        assert!(swift.contains(&format!("@objc public func {method}(_ invoke: Invoke) throws {{")), "{command}");
        assert!(kotlin.contains(&format!("@Command\n    fun {method}(invoke: Invoke)")), "{command}");
    }

    assert!(swift.contains(r#"evaluateJavaScript("window.__lairportScannerCancel?.()")"#));
    // The start of the message is what `@lairport/core` reads as a command the app lacks.
    assert!(kotlin.contains(r#"invoke.reject("Command haptic not found"#));
}

/// `native.dialog.confirm` names no button in its call but `Cancel`, which the app then translates. The
/// dialog plugin's own `OK` and `Cancel` on Android are always English.
#[test]
fn the_buttons_of_a_dialog_are_in_the_users_language() {
    let config = Config::parse(MINIMAL, "lairport.toml").unwrap();
    let (swift, kotlin) = (config.ios_plugin(), config.android_plugin());
    let dialog = between(&swift, "public func messageDialog(", "\n    }\n");
    assert!(dialog.contains("UIAlertAction(title: lairportText(cancelLabel), style: .cancel)"), "{dialog}");
    assert!(dialog.contains(r#"args.okLabel ?? lairportText("OK")"#), "{dialog}");
    let dialog = between(&kotlin, "    fun messageDialog(", "\n    }\n");
    assert!(dialog.contains("setNegativeButton(lairportText(it), null)"), "{dialog}");
    assert!(dialog.contains(r#"args.okLabel ?: lairportText("OK")"#), "{dialog}");
    // Back, a tap beside it, and Cancel all close it without OK.
    assert!(
        dialog.contains(r#"setOnDismissListener { invoke.resolve(JSObject().apply { put("ok", ok) }) }"#),
        "{dialog}"
    );
}

/// Core takes a visit without options for a tap on a tab, so a page from the menu didn't slide in.
#[test]
fn a_menu_link_opens_as_a_new_page_and_a_tab_does_not() {
    let config = Config::parse(FULL, "lairport.toml").unwrap();
    let (android, ios) = (config.android_plugin(), config.ios_plugin());
    let open = between(&android, "    private fun open(", "\n    }\n");
    assert!(open.contains(r#"visit(webView, target, fromTab, if (fromTab) "undefined" else "{}")"#), "{open}");
    let open = between(&ios, "    private func open(", "\n    }\n");
    let visit = r#"visit(target.absoluteString, fromTab: fromTab, options: fromTab ? "undefined" : "{}")"#;
    assert!(open.contains(visit), "{open}");
    // The return to a tab's last page stays a step between tabs.
    assert!(android.contains("if (last != null) visit(webView, last, false) else open(webView, tabs[item.itemId])"));
    assert!(ios.contains("visit(last.absoluteString, fromTab: false)\n"));
}

/// UIKit drops an alert over a sheet that is closing, and closes one with the sheet under it. No
/// action runs either way, and the page waited forever.
#[test]
fn every_dialog_on_ios_answers() {
    let swift = Config::parse(FULL, "lairport.toml").unwrap().ios_plugin();
    let top = between(&swift, "    private func onTop(", "\n    }\n");
    assert!(top.contains("if presented.isBeingPresented || presented.isBeingDismissed {"), "{top}");
    assert!(between(&swift, "class LairportDialogAnswer {", "\n}\n").contains("deinit { closed?() }"));
    for (method, closed) in [("actionSheet", "[:]"), ("messageDialog", r#"["ok": false]"#)] {
        let dialog = between(&swift, &format!("public func {method}("), "\n    }\n");
        assert!(dialog.contains(&format!("LairportDialogAnswer {{ invoke.resolve({closed}) }}")), "{dialog}");
        assert!(dialog.contains("self.onTop { host in"), "{dialog}");
        assert!(!dialog.contains("{ _ in invoke."), "{dialog}");
    }
    assert!(between(&swift, "    private func present(", "\n    }\n").contains("onTop {"));

    // A controller that shows a dialog dismisses that, and stays.
    assert_eq!(swift.matches("sheet.presentingViewController?.dismiss(").count(), 2);
    assert!(swift.contains("sheet?.presentingViewController?.dismiss("));
    assert!(!swift.contains("sheet.dismiss(") && !swift.contains("sheet?.dismiss("));
}

#[test]
fn haptics_on_ios_run_on_the_main_thread_and_need_the_plugin() {
    let without = Config::parse(MINIMAL, "lairport.toml").unwrap().ios_plugin();
    let with = Config::parse(&format!("{MINIMAL}\n[plugins]\nhaptics = true\n"), "lairport.toml").unwrap().ios_plugin();
    assert!(without.contains("private let hasHaptics = false"));
    assert!(with.contains("private let hasHaptics = true"));
    let haptic = between(&with, "public func haptic(", "\n    }\n");
    let (before, on_main) = haptic.split_once("DispatchQueue.main.async {").unwrap();
    assert!(before.contains(r#"invoke.reject("Command haptic not found."#) && !before.contains("FeedbackGenerator"));
    assert_eq!(on_main.matches("FeedbackGenerator(").count(), 3, "{haptic}");
}

/// The screen may sleep again once a full load replaces the page that kept it awake.
#[test]
fn a_new_page_lets_the_screen_sleep() {
    let config = Config::parse(MINIMAL, "lairport.toml").unwrap();
    let swift = config.ios_plugin();
    let commit = between(&swift, "didCommit navigation: WKNavigation!) {", "\n    }\n");
    assert!(commit.contains("tauri?.webView?(webView, didCommit: navigation)") && commit.contains("started()"));
    assert!(between(&swift, "started: { [weak self] in", "})").contains("isIdleTimerDisabled = false"));
    let kotlin = config.android_plugin();
    let visit = between(&kotlin, "override fun onWebViewHistoryChanged(webView: WebView) {", "\n    }\n");
    assert!(visit.contains("sleepOnNewPage(webView)"), "{visit}");
}

#[test]
fn iframes_on_ios_load_in_place() {
    let swift = Config::parse(MINIMAL, "lairport.toml").unwrap().ios_plugin();
    let decide = between(&swift, "decidePolicyFor navigationAction: WKNavigationAction", "\n    }\n");
    assert!(decide.contains("!frame.isMainFrame, !navigationAction.shouldPerformDownload"), "{decide}");
    assert!(decide.contains(r#"["http", "https", "about", "data", "blob"].contains(scheme)"#), "{decide}");
    assert!(decide.contains("tauri?.webView?(webView, decidePolicyFor: navigationAction"), "{decide}");
}

#[test]
fn a_profile_changes_only_the_keys_it_names() {
    let source = indoc! {r##"
        [app]
        name = "Acme"
        id = "com.acme.app"
        version = "1.2.0"

        [server]
        url = "https://acme.com"

        [splash]
        background = "#ffffff"

        [profiles.staging]
        app.id = "com.acme.app.staging"
        app.name = "Acme Staging"
        server.url = "https://staging.acme.com"
        splash = { background = "#000000" }

        [profiles.demo]
        server.start_path = "/demo"
    "##};

    let base = Config::parse(source, "lairport.toml").unwrap();
    assert_eq!(base.server.url, "https://acme.com");
    assert_eq!(base.profiles.len(), 2);

    let staging = Config::parse_profile(source, "lairport.toml", Some("staging")).unwrap();
    assert_eq!(staging.app.id, "com.acme.app.staging");
    assert_eq!(staging.app.name, "Acme Staging");
    assert_eq!(staging.server.url, "https://staging.acme.com");
    assert_eq!(staging.splash.background, "#000000");
    // Keys the profile leaves alone keep the file's values.
    assert_eq!(staging.app.version, "1.2.0");
    assert_eq!(staging.server.start_path, base.server.start_path);
    assert!(staging.profiles.is_empty());

    let demo = Config::parse_profile(source, "lairport.toml", Some("demo")).unwrap();
    assert_eq!(demo.server.url, "https://acme.com");
    assert_eq!(demo.server.start_path, "/demo");
}

#[test]
fn profiles_are_checked_like_the_file_and_errors_point_at_the_profile() {
    // Unknown keys in any profile, whichever one is used, and names that aren't lowercase words.
    let error = errors(&format!(
        "{MINIMAL}\n[profiles.staging]\nserver.urll = \"https://staging.acme.com\"\n\n[profiles.Beta]\napp.name = \"B\"\n"
    ));
    let issues = summary(&error);
    assert_eq!(issues[0].0, "profiles.staging.server.urll");
    assert_eq!(issues[0].1, Some(9));
    assert_eq!(issues[0].3.as_deref(), Some("did you mean `url`?"));
    assert_eq!(issues[1].0, "profiles.Beta");
    assert_eq!(issues[1].2, "`Beta` is not a valid profile name");

    // A value the profile sets is reported on the profile's line.
    let source = format!("{MINIMAL}\n[profiles.staging]\napp.id = \"com.acme-corp.app\"\n");
    assert!(Config::parse(&source, "lairport.toml").is_ok());
    let error = Config::parse_profile(&source, "lairport.toml", Some("staging")).unwrap_err();
    let issues = summary(&error);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].0, "profiles.staging.app.id");
    assert_eq!(issues[0].1, Some(9));
    assert!(issues[0].2.starts_with("profile `staging`: "), "{}", issues[0].2);

    let error = Config::parse_profile(&source, "lairport.toml", Some("stagign")).unwrap_err();
    assert_eq!(error.issues()[0].help_text(), Some("did you mean `staging`?"));
    let error = Config::parse_profile(MINIMAL, "lairport.toml", Some("staging")).unwrap_err();
    assert_eq!(error.issues()[0].help_text(), Some("add `[profiles.staging]` with the keys it changes"));
}

/// `(path, line)` of each issue.
fn places(issues: &[Issue]) -> Vec<(String, Option<usize>)> {
    issues.iter().map(|issue| (issue.path(), issue.line())).collect()
}

#[test]
fn every_profile_is_checked_at_once() {
    let source = format!(
        "{MINIMAL}\n[profiles.demo]\napp.build = 0\n\n[profiles.staging]\napp.id = \"not an id\"\n\
         server.url = \"http://staging.acme.com\"\n"
    );
    // A build of production does not stop on another profile.
    assert!(Config::parse(&source, "lairport.toml").is_ok());

    let error = Config::parse_all(&source, "lairport.toml").unwrap_err();
    assert_eq!(
        places(error.issues()),
        [
            ("profiles.demo.app.build".into(), Some(9)),
            ("profiles.staging.app.id".into(), Some(12)),
            ("profiles.staging.server.url".into(), Some(13)),
        ]
    );
    assert_eq!(error.issues()[0].message(), "profile `demo`: `app.build` must be between 1 and 2100000000");
}

#[test]
fn parse_all_reports_every_profile() {
    // A wrong type in one profile doesn't hide a bad value in another.
    let profiles = "[profiles.demo]\napp.build = \"7\"\ncloud.repo = 1\n\n[profiles.staging]\nserver.url = \"acme\"\n";
    let error = Config::parse_all(&format!("{MINIMAL}\n{profiles}"), "lairport.toml").unwrap_err();
    assert_eq!(
        places(error.issues()),
        [
            ("profiles.demo.app.build".into(), Some(9)),
            ("profiles.demo.cloud".into(), Some(10)),
            ("profiles.staging.server.url".into(), Some(13)),
        ]
    );

    // A problem of the file shows once, and the values of its profiles wait.
    let source = format!("{}\n[profiles.demo]\napp.build = 0\n", MINIMAL.replace("com.acme.app", "acme"));
    let error = Config::parse_all(&source, "lairport.toml").unwrap_err();
    assert_eq!(places(error.issues()), [("app.id".into(), Some(3))]);

    // A profile can break a rule of a key it leaves alone, and the message names the profile.
    let source = format!("{MINIMAL}\n[dev]\nvite_port = 3000\n\n[profiles.staging]\ndev.port = 3000\n");
    let error = Config::parse_all(&source, "lairport.toml").unwrap_err();
    assert_eq!(places(error.issues()), [("dev.vite_port".into(), Some(9))]);
    assert_eq!(error.issues()[0].message(), "profile `staging`: `dev.port` and `dev.vite_port` must differ");

    // Without a problem, it is the file's own config. The automation may name any of the profiles.
    let source = format!(
        "{MINIMAL}\n[cloud]\nrepo = \"acme/notes\"\n\n[[cloud.automations]]\nname = \"QA\"\nbranch = \"main\"\n\
         profile = \"qa\"\n\n[profiles.qa]\napp.name = \"QA\"\n"
    );
    let config = Config::parse_all(&source, "lairport.toml").unwrap();
    assert_eq!((config.app.name.as_str(), config.profiles.len()), ("Acme", 1));
    assert_eq!(Config::parse_profile(&source, "lairport.toml", Some("qa")).unwrap().app.name, "QA");
}

#[test]
fn a_lenient_parse_drops_unknown_keys_plugins_and_icons() {
    let source = indoc! {r#"
        [app]
        name = "Acme"
        id = "com.acme.app"
        future = true

        [server]
        url = "https://acme.com"

        [ios]
        minimum_version = "9.0"

        [plugins]
        teleport = true
        haptics = "yes"
        biometric = true

        [release]
        android_targets = ["aarch64", "riscv64"]

        [[tabs]]
        title = "Home"
        path = "/"
        icon = "home"

        [[tabs]]
        title = "New"
        path = "/new"
        icon = "hologram"

        [[tabs]]
        title = "Lists"
        path = "lists"
        icon = "home"

        [[tabs]]
        title = "Settings"
        path = "/settings"
        icon = "settings"
        badge = 3

        [[rules]]
        patterns = ["/edit$"]
        future = "x"
    "#};
    let (config, issues) = Config::parse_lenient(source, "lairport.toml", None).unwrap();

    let mut places = places(&issues);
    places.sort_by_key(|(_, line)| *line);
    assert_eq!(
        places,
        [
            ("app.future".into(), Some(4)),
            ("ios.minimum_version".into(), Some(10)),
            ("plugins.teleport".into(), Some(13)),
            ("plugins.haptics".into(), Some(14)),
            ("plugins.biometric".into(), Some(15)),
            ("release.android_targets[1]".into(), Some(18)),
            ("tabs[1].icon".into(), Some(28)),
            // Its own number and line, though the tab before it is gone.
            ("tabs[2].path".into(), Some(32)),
            ("tabs[3].badge".into(), Some(39)),
            ("rules[0].future".into(), Some(43)),
        ]
    );
    assert!(!config.plugins.haptics && !config.plugins.biometric);
    assert_eq!(config.ios.minimum_version, "15.0");
    assert_eq!(config.release.android_targets, [AndroidTarget::Aarch64]);
    let titles: Vec<&str> = config.tabs.iter().map(|tab| tab.title.as_str()).collect();
    assert_eq!(titles, ["Home", "Settings"]);
    assert_eq!(config.rules.len(), 1);

    // A valid file reads as it does everywhere else.
    let (config, issues) = Config::parse_lenient(FULL, "lairport.toml", None).unwrap();
    assert!(issues.is_empty(), "{issues:#?}");
    assert_eq!(config.tauri_config(), Config::parse(FULL, "lairport.toml").unwrap().tauri_config());
}

#[test]
fn a_lenient_parse_still_refuses_a_bad_server_url() {
    let refused = |source: &str, profile: Option<&str>| {
        let error = Config::parse_lenient(source, "lairport.toml", profile).unwrap_err();
        error.issues().last().unwrap().path()
    };
    assert_eq!(refused(&MINIMAL.replace("https://acme.com", "http://acme.com"), None), "server.url");
    assert_eq!(refused(&MINIMAL.replace("\"https://acme.com\"", "1"), None), "server.url");
    assert_eq!(refused(&MINIMAL.replace("name", "nmae"), None), "app.nmae");
    for (table, path) in [
        ("[deep_links]\nhosts = [\"https://acme.com\"]", "deep_links.hosts[0]"),
        ("[deep_links]\nhosts = [1]", "deep_links.hosts[0]"),
        ("[[rules]]\npatterns = [\"(\"]", "rules[0].patterns[0]"),
        ("[[rules]]\npatterns = [\"/a\"]\npresentation = \"hologram\"", "rules[0].presentation"),
        ("[[rules]]\npresentation = \"modal\"", "rules[0].patterns"),
        ("[ios]\nteam_id = \"acme\"", "ios.team_id"),
        ("[ios", ""),
    ] {
        assert_eq!(refused(&format!("{MINIMAL}\n{table}\n"), None), path, "{table}");
    }

    // The profile in use is held to the same rule, and the others are not.
    let source = format!(
        "{MINIMAL}\n[plugins]\nteleport = true\n\n[profiles.staging]\nserver.url = \"acme\"\n\n\
         [profiles.demo]\nserver.url = 1\n"
    );
    assert_eq!(refused(&source, Some("staging")), "profiles.staging.server.url");
    assert_eq!(refused(&source, Some("demo")), "profiles.demo.server.url");
    assert_eq!(refused(&source, Some("qa")), "profiles");
    let (config, issues) = Config::parse_lenient(&source, "lairport.toml", None).unwrap();
    assert_eq!(config.server.url, "https://acme.com");
    assert_eq!(places(&issues), [("plugins.teleport".into(), Some(9)), ("profiles.demo.server.url".into(), Some(15))]);
}

#[test]
fn a_lenient_parse_leaves_out_what_a_profile_breaks() {
    // The profile's bad key goes, and the file's own value stays.
    let source = format!(
        "{MINIMAL}\n[splash]\nbackground = \"#112233\"\n\n[profiles.staging]\napp.name = \"Staging\"\n\
         splash.background = \"blue\"\ncloud.repo = 1\n"
    );
    let (config, issues) = Config::parse_lenient(&source, "lairport.toml", Some("staging")).unwrap();
    assert_eq!((config.app.name.as_str(), config.splash.background.as_str()), ("Staging", "#112233"));
    assert!(config.profiles.is_empty());
    assert_eq!(
        places(&issues),
        [("profiles.staging.cloud".into(), Some(14)), ("profiles.staging.splash.background".into(), Some(13))]
    );

    // The broken key can be a default that the file doesn't have, so the table around it goes.
    for (source, profile) in [
        (format!("{MINIMAL}\n[dev]\nport = 5173\n"), None),
        (format!("{MINIMAL}\n[profiles.staging]\ndev.port = 5173\n"), Some("staging")),
    ] {
        let (config, issues) = Config::parse_lenient(&source, "lairport.toml", profile).unwrap();
        assert_eq!((config.dev.port, issues.len()), (None, 1), "{source}");
    }

    // A required key of a table takes the table with it, and a missing one does too.
    for cloud in ["repo = \"acme\"", "branch = \"main\""] {
        let (config, issues) =
            Config::parse_lenient(&format!("{MINIMAL}\n[cloud]\n{cloud}\n"), "lairport.toml", None).unwrap();
        assert!(config.cloud.is_none());
        assert_eq!(places(&issues)[0].0, "cloud.repo");
    }
}

#[test]
fn a_lenient_parse_leaves_out_a_table_the_profile_does_not_finish() {
    let staging = |file: &str, profile: &str| {
        let source = format!("{MINIMAL}\n{file}\n[profiles.staging]\napp.name = \"Staging\"\n{profile}\n");
        let (config, issues) = Config::parse_lenient(&source, "lairport.toml", Some("staging")).unwrap();
        assert_eq!(config.app.name, "Staging", "{source}");
        let paths: Vec<String> = issues.iter().map(Issue::path).collect();
        let last = issues.last().map(|issue| (issue.message().to_owned(), issue.line()));
        (config, paths, last)
    };

    let shell = "[profiles.staging.shell.commands.convert]\nargs = [\"a\"]";
    let (config, paths, last) = staging("", shell);
    assert!(config.shell.commands.is_empty());
    assert_eq!(paths, ["profiles.staging.shell.commands.convert.program"]);
    let message = "profile `staging`: `shell.commands.convert.program` is missing".to_owned();
    assert_eq!(last, Some((message, Some(11))));

    // The file can finish the table, and its other commands stay.
    let file = "[shell.commands.convert]\nprogram = \"ffmpeg\"\n";
    let (config, paths, _) = staging(file, shell);
    assert_eq!((config.shell.commands["convert"].args.len(), paths.len()), (1, 0));
    let (config, paths, _) = staging(file, "shell.commands.other.args = [\"a\"]");
    assert_eq!(config.shell.commands.keys().collect::<Vec<_>>(), ["convert"]);
    assert_eq!(paths, ["profiles.staging.shell.commands.other.program"]);

    // One issue for a key that was there and can't be used.
    for (program, path) in [("program = 3", "program"), ("progam = \"ffmpeg\"", "progam")] {
        let (_, paths, _) = staging("", &format!("[profiles.staging.shell.commands.convert]\n{program}"));
        assert_eq!(paths, [format!("profiles.staging.shell.commands.convert.{path}")]);
    }
}

#[test]
fn a_lenient_parse_names_each_mistake_in_a_profiles_list_once() {
    let source = format!(
        "{MINIMAL}{}",
        indoc! {r#"
            [[tabs]]
            title = "Home"
            path = "/"
            icon = "home"

            [[tabs]]
            title = "Settings"
            path = "/settings"
            icon = "settings"

            [profiles.staging]
            tabs = [
                { title = "A", path = "/a", icon = "home" },
                { title = "B", path = "nope", icon = "home" },
                { title = "C", path = "/c", icon = "home" },
            ]
        "#}
    );
    let (config, issues) = Config::parse_lenient(&source, "lairport.toml", Some("staging")).unwrap();
    let paths: Vec<String> = issues.iter().map(Issue::path).collect();
    assert_eq!(paths, ["profiles.staging.tabs[1].path"]);
    let titles: Vec<&str> = config.tabs.iter().map(|tab| tab.title.as_str()).collect();
    assert_eq!(titles, ["A", "C"]);
}

#[test]
fn cloud_settings_name_profiles_and_environments_the_file_defines() {
    let valid = format!(
        "{MINIMAL}{}",
        indoc! {r#"
            [cloud]
            repo = "acme/notes"

            [[cloud.automations]]
            name = "Staging builds"
            branch = "release/*"
            profile = "staging"

            [[cloud.automations]]
            name = "Desktop"
            branch = "main"
            platform = "desktop"
            format = "linux,windows"
            profile = "development"

            [cloud.environments.staging]
            variables = ["SENTRY_DSN"]
            secrets = ["STRIPE_SECRET"]

            [profiles.staging]
            server.url = "https://staging.acme.com"
        "#}
    );
    let config = Config::parse(&valid, "lairport.toml").unwrap();
    let cloud = config.cloud.unwrap();
    assert_eq!(cloud.branch, None);
    assert_eq!(cloud.automations[1].platform, lairport_config::AutomationPlatform::Desktop);
    assert_eq!(cloud.environments["staging"].secrets, ["STRIPE_SECRET"]);

    let error = errors(&format!(
        "{MINIMAL}{}",
        indoc! {r#"
            [cloud]
            repo = "https://github.com/acme/notes"

            [[cloud.automations]]
            name = "Builds"
            branch = "main"
            format = "linux"
            profile = "qa"
            environment = "staging"

            [[cloud.automations]]
            name = "Builds"
            branch = "main"

            [[cloud.automations]]
            name = "Team build"
            branch = "main"
            format = "aab"
            profile = "development"

            [cloud.environments.qa]
            variables = ["API_URL", "CARGO_HOME"]
            secrets = ["API_URL"]
        "#}
    ));
    let issues: Vec<(String, String, Option<String>)> =
        summary(&error).into_iter().map(|(path, _, message, help)| (path, message, help)).collect();
    let expected = [
        ("cloud.repo", "try `acme/notes`"),
        ("cloud.automations[0].format", "use `apk` or `aab`"),
        ("cloud.automations[0].profile", "add `[profiles.qa]` with the keys it changes"),
        ("cloud.automations[0].environment", "add `[cloud.environments.staging]` with the names of its variables"),
        ("cloud.automations[1].name", "give each automation its own name"),
        (
            "cloud.automations[2].format",
            "use `format = \"apk\"`, or build the bundle with a profile that has its own server",
        ),
        ("cloud.environments.qa.variables[1]", "choose another name"),
        ("cloud.environments.qa.secrets[0]", "list each name once, as a variable or as a secret"),
    ];
    assert_eq!(issues.len(), expected.len(), "{issues:#?}");
    for ((path, _, help), (want_path, want_help)) in issues.iter().zip(expected) {
        assert_eq!((path.as_str(), help.as_deref()), (want_path, Some(want_help)));
    }

    // A profile changes the app, never where Lairport Cloud builds it from.
    let error = errors(&format!("{MINIMAL}\n[profiles.staging]\ncloud.repo = \"acme/other\"\n"));
    assert_eq!(summary(&error)[0].0, "profiles.staging.cloud");
}

#[test]
fn the_android_files_use_nothing_that_tauri_or_gradle_deprecates() {
    let mut config = with_screens("com.acme.app");
    config.server.preview = true;
    let gradle = config.patch_android_gradle("");
    assert!(!gradle.contains("android {") && !gradle.contains("srcDir("), "{gradle}");
    let plugin = config.android_plugin();
    for event in ["onPause", "onResume", "onStop", "onRestart", "onDestroy"] {
        assert!(!plugin.contains(&format!("override fun {event}()")), "{event} has no activity");
    }
}

#[test]
fn gradle_properties_quiet_the_warnings_about_tauris_template() {
    let config = Config::parse(MINIMAL, "lairport.toml").unwrap();
    let template = "org.gradle.jvmargs=-Xmx2048m\nandroid.useAndroidX=true\nandroid.javaCompile.suppressSourceTargetDeprecationWarning=false\n\n";
    let patched = config.patch_gradle_properties(template);
    assert_eq!(
        patched,
        "org.gradle.jvmargs=-Xmx2048m\nandroid.useAndroidX=true\n\
         android.sync.suppressAgpWarnings=DEPRECATED_DSL,JAVA_COMPILE_DEPRECATED_SOURCE_TARGET,UNSUPPORTED_PROJECT_OPTION_USE\n\
         android.javaCompile.suppressSourceTargetDeprecationWarning=true\n"
    );
    assert_eq!(config.patch_gradle_properties(&patched), patched, "patching again changes nothing");
}

/// The privacy manifest as a plist, with the reasons of each API category.
fn privacy_manifest(source: &str) -> (plist::Dictionary, Vec<(String, Vec<String>)>) {
    let manifest = Config::parse(source, "lairport.toml").unwrap().ios_privacy_manifest();
    let manifest = plist::Value::from_reader_xml(manifest.as_bytes()).unwrap().into_dictionary().unwrap();
    let apis = manifest["NSPrivacyAccessedAPITypes"].as_array().unwrap();
    let apis = apis
        .iter()
        .map(|api| {
            let api = api.as_dictionary().unwrap();
            let reasons = api["NSPrivacyAccessedAPITypeReasons"].as_array().unwrap();
            let category = api["NSPrivacyAccessedAPIType"].as_string().unwrap();
            (
                category.strip_prefix("NSPrivacyAccessedAPICategory").unwrap().to_owned(),
                reasons.iter().map(|reason| reason.as_string().unwrap().to_owned()).collect(),
            )
        })
        .collect();
    (manifest, apis)
}

fn reasons(list: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
    list.iter().map(|(name, reasons)| (name.to_string(), reasons.iter().map(|r| r.to_string()).collect())).collect()
}

#[test]
fn the_ios_privacy_manifest_declares_every_required_reason() {
    let config = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert!(config.ios.ipad);
    let file = config.generated_files(&[]).into_iter().find(|file| file.path == "PrivacyInfo.xcprivacy").unwrap();
    assert_eq!(file.contents, config.ios_privacy_manifest());

    let (manifest, apis) = privacy_manifest(MINIMAL);
    let mut keys: Vec<&str> = manifest.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        ["NSPrivacyAccessedAPITypes", "NSPrivacyCollectedDataTypes", "NSPrivacyTracking", "NSPrivacyTrackingDomains"]
    );
    assert_eq!(manifest["NSPrivacyTracking"].as_boolean(), Some(false));
    assert!(manifest["NSPrivacyTrackingDomains"].as_array().unwrap().is_empty());
    assert!(manifest["NSPrivacyCollectedDataTypes"].as_array().unwrap().is_empty());
    let base: &[(&str, &[&str])] =
        &[("FileTimestamp", &["C617.1", "3B52.1"]), ("SystemBootTime", &["35F9.1"]), ("UserDefaults", &["CA92.1"])];
    assert_eq!(apis, reasons(base));

    // The app's own entries join the list, and a repeated reason stays single.
    let (manifest, apis) = privacy_manifest(&format!(
        "{MINIMAL}{}",
        indoc! {r#"
            [plugins]
            secure-storage = true

            [ios.privacy]
            tracking = true
            tracking_domains = ["ads.acme.com"]

            [ios.privacy.accessed_apis]
            UserDefaults = ["CA92.1", "1C8F.1"]
            ActiveKeyboards = ["54BD.1"]

            [[ios.privacy.collected_data]]
            type = "EmailAddress"
            linked = true
            purposes = ["AppFunctionality"]
        "#}
    ));
    let joined: &[(&str, &[&str])] = &[
        ("ActiveKeyboards", &["54BD.1"]),
        ("FileTimestamp", &["C617.1", "3B52.1"]),
        ("SystemBootTime", &["35F9.1"]),
        ("UserDefaults", &["CA92.1", "1C8F.1"]),
    ];
    assert_eq!(apis, reasons(joined));
    assert_eq!(manifest["NSPrivacyTracking"].as_boolean(), Some(true));
    assert_eq!(manifest["NSPrivacyTrackingDomains"].as_array().unwrap()[0].as_string(), Some("ads.acme.com"));
    let email = manifest["NSPrivacyCollectedDataTypes"].as_array().unwrap()[0].as_dictionary().unwrap();
    assert_eq!(email["NSPrivacyCollectedDataType"].as_string(), Some("NSPrivacyCollectedDataTypeEmailAddress"));
    assert_eq!(email["NSPrivacyCollectedDataTypeLinked"].as_boolean(), Some(true));
    assert_eq!(email["NSPrivacyCollectedDataTypeTracking"].as_boolean(), Some(false));
    assert_eq!(
        email["NSPrivacyCollectedDataTypePurposes"].as_array().unwrap()[0].as_string(),
        Some("NSPrivacyCollectedDataTypePurposeAppFunctionality")
    );
}

#[test]
fn each_sqlite_plugin_adds_disk_space_once() {
    for plugins in ["sqlite = true", "offline = true", "sql = true", "sqlite = true\noffline = true\nsql = true"] {
        let (_, apis) = privacy_manifest(&format!("{MINIMAL}[plugins]\n{plugins}\n"));
        let disk: Vec<_> = apis.iter().filter(|(category, _)| category == "DiskSpace").collect();
        assert_eq!(disk, [&("DiskSpace".to_owned(), vec!["E174.1".to_owned()])], "{plugins}");
    }
}

#[test]
fn ios_privacy_and_entitlements_are_checked() {
    let valid = Config::parse(
        &format!(
            "{MINIMAL}{}",
            indoc! {r#"
                [ios]
                ipad = false

                [ios.entitlements]
                "aps-environment" = "production"
                "com.apple.security.application-groups" = ["group.com.acme.app"]
                "com.apple.developer.associated-domains" = ["webcredentials:acme.com"]
            "#}
        ),
        "lairport.toml",
    )
    .unwrap();
    assert!(!valid.ios.ipad);
    assert_eq!(valid.ios.entitlements.len(), 3, "`aps-environment` is the app's own without the push plugin");

    let cases = [
        (
            "[ios.privacy.accessed_apis]\nDiskUsage = [\"E174.1\"]",
            "ios.privacy.accessed_apis.DiskUsage",
            "`DiskUsage` is not a required-reason API category",
            "did you mean `DiskSpace`?",
        ),
        (
            "[ios.privacy.accessed_apis]\nNSPrivacyAccessedAPICategoryDiskSpace = [\"E174.1\"]",
            "ios.privacy.accessed_apis.NSPrivacyAccessedAPICategoryDiskSpace",
            "`NSPrivacyAccessedAPICategoryDiskSpace` is not a required-reason API category",
            "did you mean `DiskSpace`?",
        ),
        (
            "[ios.privacy.accessed_apis]\nDiskSpace = [\"E999.1\"]",
            "ios.privacy.accessed_apis.DiskSpace[0]",
            "`E999.1` is not a reason for `DiskSpace`",
            "use one of `85F4.1`, `E174.1`, `7D9E.1`, `B728.1`",
        ),
        (
            "[ios.privacy.accessed_apis]\nActiveKeyboards = []",
            "ios.privacy.accessed_apis.ActiveKeyboards",
            "`ActiveKeyboards` needs at least one reason",
            "use one of `3EC4.1`, `54BD.1`",
        ),
        (
            "[[ios.privacy.collected_data]]\ntype = \"Email\"\npurposes = [\"Analytics\"]",
            "ios.privacy.collected_data[0].type",
            "`Email` is not a data type Apple knows",
            "did you mean `EmailAddress`?",
        ),
        (
            "[[ios.privacy.collected_data]]\npurposes = [\"Functionality\"]\ntype = \"Name\"",
            "ios.privacy.collected_data[0].purposes[0]",
            "`Functionality` is not a purpose Apple knows",
            "did you mean `AppFunctionality`?",
        ),
        (
            "[[ios.privacy.collected_data]]\npurposes = []\ntype = \"Name\"",
            "ios.privacy.collected_data[0].purposes",
            "`Name` needs at least one purpose",
            "use one of `ThirdPartyAdvertising`, `DeveloperAdvertising`, `Analytics`, `ProductPersonalization`, \
             `AppFunctionality`, `Other`",
        ),
        (
            "[ios.privacy]\ntracking_domains = [\"ads.acme.com\"]",
            "ios.privacy.tracking_domains",
            "`ios.privacy.tracking_domains` needs `ios.privacy.tracking = true`",
            "add `tracking = true` under [ios.privacy], or remove the domains",
        ),
        (
            "[ios.privacy]\ntracking = true",
            "ios.privacy.tracking",
            "`ios.privacy.tracking` needs at least one domain in `ios.privacy.tracking_domains`",
            "add the domains your app tracks with, such as `tracking_domains = [\"ads.acme.com\"]`",
        ),
        (
            "[ios.entitlements]\naps-environment = \"production\"\n\
             [permissions]\nnotifications = true\n[plugins]\npush-notifications = true",
            "ios.entitlements.aps-environment",
            "`aps-environment` comes from `plugins.push-notifications`",
            "remove it here; Lairport and Xcode fill it in",
        ),
        (
            "[ios.entitlements]\n\"com.apple.developer.associated-domains\" = [\"applinks:acme.com\"]",
            "ios.entitlements.com.apple.developer.associated-domains[0]",
            "`applinks:acme.com` comes from `deep_links.hosts`",
            "remove it here and add `acme.com` to `deep_links.hosts`; `webcredentials:` entries may stay",
        ),
        (
            "[ios.entitlements]\napplication-identifier = \"ABCDE12345.com.acme.app\"",
            "ios.entitlements.application-identifier",
            "`application-identifier` comes from signing",
            "remove it here; Lairport and Xcode fill it in",
        ),
        (
            "[ios.entitlements]\n\"com.apple.developer.team-identifier\" = \"ABCDE12345\"",
            "ios.entitlements.com.apple.developer.team-identifier",
            "`com.apple.developer.team-identifier` comes from signing",
            "remove it here; Lairport and Xcode fill it in",
        ),
        (
            "[ios.entitlements]\n\"com.apple.security.application-groups\" = [\"${GROUP}\"]",
            "ios.entitlements.com.apple.security.application-groups",
            "`com.apple.security.application-groups` uses a `${...}` variable, which only `android.meta_data` fills in",
            "write the value itself here",
        ),
        (
            "[ios.privacy]\ntracking_domains = [\"https://ads.acme.com/x\"]\ntracking = true",
            "ios.privacy.tracking_domains[0]",
            "`https://ads.acme.com/x` is not a domain",
            "list the domain only, as `ads.acme.com`",
        ),
        (
            "[ios.privacy]\ntracking_domains = [\"\"]\ntracking = true",
            "ios.privacy.tracking_domains[0]",
            "`` is not a domain",
            "use a domain such as `ads.acme.com`, without a scheme, port, path, or `*`",
        ),
        (
            "[ios.privacy]\ntracking_domains = [\"*.acme.com\"]\ntracking = true",
            "ios.privacy.tracking_domains[0]",
            "`*.acme.com` is not a domain",
            "use a domain such as `ads.acme.com`, without a scheme, port, path, or `*`",
        ),
        (
            "[[ios.privacy.collected_data]]\ntracking = true\npurposes = [\"Analytics\"]\ntype = \"DeviceID\"",
            "ios.privacy.collected_data[0].tracking",
            "`DeviceID` tracks people, which needs `ios.privacy.tracking = true`",
            "add `tracking = true` under [ios.privacy], or remove it here",
        ),
        (
            "[ios.entitlements]\n\"com.apple.developer.associated-domains\" = \"webcredentials:acme.com\"",
            "ios.entitlements.com.apple.developer.associated-domains",
            "`com.apple.developer.associated-domains` must be a list",
            "write it as `\"com.apple.developer.associated-domains\" = [\"webcredentials:acme.com\"]`",
        ),
        (
            "[ios.entitlements]\n\"com.apple.developer.nfc.readersession.formats\" = \"TAG\"",
            "ios.entitlements.com.apple.developer.nfc.readersession.formats",
            "`com.apple.developer.nfc.readersession.formats` must be a list",
            "write it as `\"com.apple.developer.nfc.readersession.formats\" = [\"TAG\"]`",
        ),
        (
            "[ios.info_plist]\nUIBackgroundModes = \"fetch\"",
            "ios.info_plist.UIBackgroundModes",
            "`UIBackgroundModes` must be a list",
            "write it as `UIBackgroundModes = [\"fetch\"]`",
        ),
        (
            "[ios.info_plist]\nCFBundleURLTypes = { CFBundleURLSchemes = [\"fb123\"] }",
            "ios.info_plist.CFBundleURLTypes",
            "`CFBundleURLTypes` must be a list",
            "write it as `CFBundleURLTypes = [{ CFBundleURLSchemes = [\"acme\"] }]`",
        ),
    ];
    for (source, path, message, help) in cases {
        let error = errors(&format!("{MINIMAL}{source}\n"));
        let found = summary(&error);
        assert_eq!(found.len(), 1, "{source}: {found:#?}");
        assert_eq!((&*found[0].0, &*found[0].2, found[0].3.as_deref()), (path, message, Some(help)));
        assert_eq!(found[0].1, Some(8), "{path} points at its own line");
    }

    // A string is refused as `deep_links.hosts` too, not only inside a list.
    let error = errors(&format!(
        "{MINIMAL}[ios.entitlements]\n\"com.apple.developer.associated-domains\" = \"applinks:acme.com\"\n"
    ));
    let messages: Vec<String> = summary(&error).into_iter().map(|issue| issue.2).collect();
    assert_eq!(
        messages,
        [
            "`com.apple.developer.associated-domains` must be a list",
            "`applinks:acme.com` comes from `deep_links.hosts`",
        ]
    );
}

/// An app with every key of `[plugins]` on, and what each needs.
fn every_plugin() -> String {
    let mut keys: Vec<&str> = PLUGINS.iter().map(|plugin| plugin.key).collect();
    keys.dedup();
    let plugins: String = keys.iter().map(|key| format!("{key} = true\n")).collect();
    let reasons: String =
        ["camera", "microphone", "photos", "save_photos", "location", "contacts", "biometrics", "nfc"]
            .map(|key| format!("{key} = \"Acme uses it.\"\n"))
            .concat();
    let tables = indoc! {r#"
        [deep_links]
        hosts = ["acme.com"]
        schemes = ["acme"]

        [network]
        hosts = ["API.acme.com", "*.acme.dev:8443"]

        [shell.commands.convert]
        program = "ffmpeg"
        args = ["-i", { pattern = "[a-z]+\\.mov|-" }]

        [shell.commands.version]
        program = "ffmpeg"

        [[cli.args]]
        name = "open"
        short = "o"
        takes_value = true
        description = "The page to open."

        [[cli.args]]
        name = "verbose"

        [updater]
        public_key = "dW50cnVzdGVk"
    "#};
    format!("{MINIMAL}\n[plugins]\n{plugins}\n[permissions]\n{reasons}notifications = true\n\n{tables}")
}

/// Tauri's own plugins, as https://tauri.app/plugin lists them.
#[test]
fn every_official_plugin_is_covered() {
    const OFFICIAL: [&str; 30] = [
        "autostart",
        "barcode-scanner",
        "biometric",
        "cli",
        "clipboard-manager",
        "deep-link",
        "dialog",
        "fs",
        "geolocation",
        "global-shortcut",
        "haptics",
        "http",
        "localhost",
        "log",
        "nfc",
        "notification",
        "opener",
        "os",
        "persisted-scope",
        "positioner",
        "process",
        "shell",
        "single-instance",
        "sql",
        "store",
        "stronghold",
        "updater",
        "upload",
        "websocket",
        "window-state",
    ];
    const SKIPPED: [(&str, &str); 1] =
        [("localhost", "it serves the pages bundled in an app, and a Lairport app bundles none")];

    let plugins_rs = Config::parse(MINIMAL, "lairport.toml").unwrap().plugins_rs();
    for name in OFFICIAL {
        let crate_name = format!("tauri-plugin-{name}");
        let has_key = PLUGINS.iter().any(|plugin| plugin.crate_name == crate_name);
        let always = ALWAYS_ON_DESKTOP.contains(&crate_name.as_str());
        let skipped = SKIPPED.iter().any(|(skipped, _)| *skipped == name);
        assert_eq!([has_key, always, skipped].iter().filter(|&&is| is).count(), 1, "{name}");
        if !has_key {
            assert_eq!(plugins_rs.contains(&format!("{}::", crate_name.replace('-', "_"))), always, "{name}");
        }
    }
}

/// The permissions that `every_plugin` gets on each system, with what each allows.
#[test]
fn every_plugin_on_each_system() {
    let config = Config::parse(&every_plugin(), "lairport.toml").unwrap();
    let files = config.generated_files(&[]);
    let granted = |os: &str| -> Vec<serde_json::Value> {
        files
            .iter()
            .filter(|file| file.path.starts_with("capabilities/"))
            .map(|file| serde_json::from_str::<serde_json::Value>(&file.contents).unwrap())
            .filter(|capability| capability["platforms"].as_array().unwrap().contains(&json!(os)))
            .flat_map(|capability| capability["permissions"].as_array().unwrap().clone())
            .filter(|permission| !of_the_shell(permission.as_str().unwrap_or_default()))
            .collect()
    };
    let http = json!({ "identifier": "http:default", "allow": [
        { "url": "https://acme.com:*" },
        { "url": "https://api.acme.com" },
        { "url": "https://*.acme.dev:8443" },
    ] });
    let files_in = |folders: &[&str]| -> Vec<serde_json::Value> {
        let allow: Vec<_> = folders.iter().map(|path| json!({ "path": path })).collect();
        ["read-file", "read-text-file", "write-file", "write-text-file", "exists", "mkdir"]
            .map(|command| json!({ "identifier": format!("fs:allow-{command}"), "allow": allow }))
            .into_iter()
            .chain([json!("fs:deny-default")])
            .collect()
    };
    let names = |names: &[&str]| -> Vec<serde_json::Value> { names.iter().map(|name| json!(name)).collect() };
    let sql = ["sql:default", "sql:allow-execute"];
    let stronghold = [
        "stronghold:allow-initialize",
        "stronghold:allow-load-client",
        "stronghold:allow-create-client",
        "stronghold:allow-get-store-record",
        "stronghold:allow-save-store-record",
        "stronghold:allow-remove-store-record",
        "stronghold:allow-save",
    ];

    let phone = [
        names(&[
            "barcode-scanner:default",
            "biometric:default",
            "lairport-biometric-login:default",
            "lairport-browser:default",
            "lairport-camera:default",
            "clipboard-manager:allow-read-text",
            "clipboard-manager:allow-write-text",
            "deep-link:default",
            "lairport-device:default",
            "dialog:default",
        ]),
        files_in(&["$APPDATA/lairport-files/**", "$DOCUMENT/**"]),
        names(&[
            "geolocation:allow-check-permissions",
            "geolocation:allow-request-permissions",
            "geolocation:allow-get-current-position",
            "geolocation:allow-watch-position",
            "geolocation:allow-clear-watch",
            "haptics:allow-impact-feedback",
            "haptics:allow-notification-feedback",
            "haptics:allow-selection-feedback",
            "haptics:allow-vibrate",
        ]),
        vec![http.clone()],
        names(&[
            "lairport-keyboard:default",
            "log:default",
            "lairport-media:default",
            "lairport-microphone:default",
            "nfc:default",
            "nfc:allow-write",
            "notifications:default",
            "lairport-oauth:default",
            "lairport-offline:default",
            "opener:allow-open-url",
            "opener:allow-default-urls",
            "os:default",
            "lairport-privacy-screen:default",
            "lairport-review:default",
            "lairport-secure-storage:default",
            "lairport-share:default",
        ]),
        names(&sql),
        names(&["lairport-sqlite:default", "store:default"]),
        names(&stronghold),
        names(&["upload:default", "lairport-transfer:default", "websocket:default"]),
    ]
    .concat();
    let desktop = [
        names(&[
            "autostart:default",
            "cli:default",
            "clipboard-manager:allow-read-text",
            "clipboard-manager:allow-write-text",
            "deep-link:default",
            "dialog:default",
        ]),
        files_in(&["$APPDATA/lairport-files/**"]),
        names(&[
            "global-shortcut:allow-register",
            "global-shortcut:allow-unregister",
            "global-shortcut:allow-is-registered",
        ]),
        vec![http],
        names(&[
            "log:default",
            "notification:default",
            "opener:allow-open-url",
            "opener:allow-default-urls",
            "os:default",
            "positioner:allow-move-window",
            "process:default",
        ]),
        vec![json!({ "identifier": "shell:allow-execute", "allow": [
            // A group, because the plugin adds only `^` and `$`.
            { "name": "convert", "cmd": "ffmpeg", "args": ["-i", { "validator": "(?:[a-z]+\\.mov|-)" }] },
            { "name": "version", "cmd": "ffmpeg", "args": [] },
        ] })],
        names(&sql),
        names(&["store:default"]),
        names(&stronghold),
        names(&[
            "upload:default",
            "lairport-transfer:default",
            "updater:allow-check",
            "updater:allow-download-and-install",
            "websocket:default",
        ]),
    ]
    .concat();
    assert_eq!(granted("iOS"), phone);
    assert_eq!(granted("android"), phone);
    assert_eq!(granted("linux"), desktop);
    assert_eq!(granted("windows"), desktop);
    assert_eq!(granted("macOS"), [desktop, names(&["biometric:default"])].concat());

    let plugins = config.plugins_rs();
    let at = |code: &str| plugins.find(code).unwrap_or_else(|| panic!("{code} is not in {plugins}"));
    assert!(at("tauri_plugin_fs::init()") < at("builder.plugin(tauri_plugin_persisted_scope::init())"));
    at("    let plugin = tauri_plugin_stronghold::Builder::new(vaults::key).build();\n");
    at("        vaults::prepare(_app)?;\n        Ok(())\n");
    at("    let builder = builder.plugin(tauri_plugin_log::Builder::new().filter(logged).build());\n");
    at("fn logged(line: &tauri_plugin_log::log::Metadata) -> bool {\n");
    let plain = Config::parse(MINIMAL, "lairport.toml").unwrap().plugins_rs();
    for unused in ["vaults", "VAULTS", "fn logged"] {
        assert!(!plain.contains(unused), "{unused}");
    }
}

/// While you develop, the page comes over http from this computer.
#[test]
fn http_reaches_the_server_the_page_comes_from() {
    let config = Config::parse(&format!("{MINIMAL}\n[plugins]\nhttp = true\n"), "lairport.toml").unwrap();
    let allowed = |url: &str| {
        let capability = config.capabilities("dev", &[url.to_owned()], &[Os::Android]).remove(0);
        let permissions = capability["permissions"].as_array().unwrap().clone();
        permissions.into_iter().find(|permission| permission["identifier"] == "http:default").unwrap()["allow"].clone()
    };
    assert_eq!(
        allowed("http://192.168.1.20:8000/*"),
        json!([{ "url": "http://192.168.1.20:*" }, { "url": "https://192.168.1.20:*" }])
    );
    assert_eq!(allowed("https://acme.com/*"), json!([{ "url": "https://acme.com:*" }]));
}

#[test]
fn cli_and_updater_get_their_settings() {
    let config = Config::parse(&every_plugin(), "lairport.toml").unwrap();
    let plugins = &config.tauri_config()["plugins"];
    assert_eq!(plugins["http"], json!({ "scopeRedirects": true }));
    assert_eq!(
        plugins["cli"],
        json!({ "args": [
            { "name": "open", "takesValue": true, "short": "o", "description": "The page to open." },
            { "name": "verbose", "takesValue": false },
            { "name": "deep-link", "index": 1, "takesValue": true, "description": "The link that opens the app." },
        ] })
    );
    let url = "https://acme.com/updates/{{target}}-{{arch}}.json";
    assert_eq!(config.updater_url(), url);
    assert_eq!(
        plugins["updater"],
        json!({ "endpoints": [url], "pubkey": "dW50cnVzdGVk", "requireSignedVersion": true })
    );
    // A phone build would ask for the key too, so only the desktop's files have it.
    assert_eq!(config.tauri_config()["bundle"].get("createUpdaterArtifacts"), None);
    for os in ["macos", "windows", "linux"] {
        assert_eq!(config.desktop_tauri_config(os)["bundle"], json!({ "createUpdaterArtifacts": true }), "{os}");
    }

    // The plugin stops the app at launch without a table, so it gets one with no options in it.
    let bare = Config::parse(&format!("{MINIMAL}\n[plugins]\ncli = true\n"), "lairport.toml").unwrap();
    assert_eq!(bare.tauri_config()["plugins"], json!({ "cli": { "args": [] } }));
    assert_eq!(bare.desktop_tauri_config("linux").get("bundle"), None);
    let own = "\n[plugins]\nupdater = true\n[updater]\npublic_key = \"k\"\nurl = \"https://acme.dev/u.json\"\n";
    let own = Config::parse(&format!("{MINIMAL}{own}"), "lairport.toml").unwrap();
    assert_eq!(own.tauri_config()["plugins"]["updater"]["endpoints"], json!(["https://acme.dev/u.json"]));
}

#[test]
fn a_plugin_says_what_else_it_needs() {
    for (tables, path, line, message, help) in [
        (
            "[plugins]\npersisted-scope = true",
            "plugins.persisted-scope",
            9,
            "`persisted-scope` needs `fs`",
            "add `fs = true` under [plugins]",
        ),
        (
            "[plugins]\nupdater = true",
            "plugins.updater",
            9,
            "the `updater` plugin needs `updater.public_key`",
            "run `lairport install updater`",
        ),
        (
            "[updater]\npublic_key = \" \"\n[plugins]\nupdater = true",
            "plugins.updater",
            11,
            "the `updater` plugin needs `updater.public_key`",
            "run `lairport install updater`",
        ),
        (
            "[plugins]\nnfc = true",
            "plugins.nfc",
            9,
            "the `nfc` plugin needs `permissions.nfc`",
            "add `nfc = \"Why the app uses this.\"` under [permissions]",
        ),
        (
            "[[cli.args]]\nname = \"deep-link\"",
            "cli.args[0].name",
            9,
            "`--deep-link` is already an option",
            "choose another name; Lairport uses this one for the link that opens the app",
        ),
    ] {
        assert_eq!(only_problem(tables), (path.into(), line, message.into(), help.into()));
    }
    let both = format!("{MINIMAL}\n[plugins]\nfs = true\npersisted-scope = true\n");
    assert!(Config::parse(&both, "lairport.toml").is_ok());
}

/// Tauri holds a lock while a call starts, and `fs` asks the main thread for `$DOCUMENT` then. The
/// main thread takes the same lock for each page that finishes loading.
#[test]
fn a_page_that_opens_a_file_as_it_loads_does_not_freeze_android() {
    let source = |plugins: &str| {
        Config::parse(&format!("{MINIMAL}\n[plugins]\n{plugins}\n"), "lairport.toml").unwrap().plugins_rs()
    };
    let queued = "    #[cfg(target_os = \"android\")]\n    let plugin = queued(plugin);\n";
    let files = source("fs = true");
    assert!(files.contains(&format!("{queued}    let builder = builder.plugin(guarded(plugin, guards::fs));\n")));
    assert!(files.contains("\nmod queued {"), "{files}");
    let none = source("store = true");
    assert!(!none.contains("queued"), "{none}");
}

#[test]
fn nfc_brings_its_entitlement() {
    const FORMATS: &str = "com.apple.developer.nfc.readersession.formats";
    let entitlements = |own: &str| {
        let nfc = "[permissions]\nnfc = \"Read tags.\"\n\n[plugins]\nnfc = true\n";
        Config::parse(&format!("{MINIMAL}\n{nfc}{own}"), "lairport.toml").unwrap().ios_entitlements()
    };
    assert_eq!(json!(entitlements("")), json!({ FORMATS: ["TAG"] }));
    let own = |formats: &str| entitlements(&format!("\n[ios.entitlements]\n\"{FORMATS}\" = {formats}\n"));
    assert_eq!(own(r#"["TAG"]"#)[FORMATS], json!(["TAG"]));
    assert_eq!(own(r#"["PACE"]"#)[FORMATS], json!(["PACE", "TAG"]));
}

/// An app with one screen of its own on each phone.
fn with_screens(id: &str) -> Config {
    let mut config = Config::parse(&MINIMAL.replace("com.acme.app", id), "lairport.toml").unwrap();
    config.native_screens.ios = true;
    config.native_screens.android = true;
    config
}

#[test]
fn the_navigator_is_generated() {
    let config = with_screens("com.acme.app");
    assert_eq!(config.android_navigator_path(), "gen/android/app/src/main/java/screens/NativeNavigator.kt");
    let kotlin = config.android_navigator();
    for item in [
        "package screens\n",
        "import com.acme.app.ScreenActions\n",
        "class NativeNavigator internal constructor(",
        "fun error(field: String): String?",
        "fun visit(url: String, replace: Boolean = false, keepState: Boolean = false)",
        "fun post(url: String, data: Map<String, Any?> = emptyMap(), files: Map<String, NativeFile> = emptyMap(), replace: Boolean = false)",
        "fun clearErrors()",
        "fun reload(only: List<String> = emptyList())",
        "fun hasMore(prop: String): Boolean",
        "fun loadMore(prop: String)",
        "fun back()",
        "fun showWebPage()",
        "fun forgetPages()",
        "fun theme(): String",
        "fun setTheme(theme: String)",
        "class NativeFile(val name: String, val type: String, val bytes: ByteArray)",
        "class NativeScreen ",
        "class ScreenColors(val light: ColorScheme, val dark: ColorScheme)",
        "inline fun <reified Props> screen(noinline content: @Composable (Props, NativeNavigator) -> Unit): NativeScreen",
        "fun FormErrors(navigator: NativeNavigator, shown: List<String>)",
        "ignoreUnknownKeys = true\n    explicitNulls = false",
        // The rest of the message repeats the props, which the log must not hold.
        "val message = if (error is IllegalArgumentException) error.message else null\n            message?.lineSequence()?.first()",
        // A serializer that reads a date throws neither of the errors that kotlinx.serialization does.
        "} catch (error: Exception) {",
    ] {
        assert!(kotlin.contains(item), "{item} is not in {kotlin}");
    }
    let swift = config.ios_screens();
    for item in [
        "@MainActor\nfinal class NativeNavigator: ObservableObject {",
        "func error(_ field: String) -> String?",
        "func visit(_ url: String, replace: Bool = false, keepState: Bool = false)",
        "func post(_ url: String, _ data: [String: Any] = [:], files: [String: NativeFile] = [:], replace: Bool = false)",
        "func clearErrors()",
        "func reload(only: [String] = [])",
        "func hasMore(_ prop: String) -> Bool",
        "func loadMore(_ prop: String)",
        "func showWebPage()",
        "func forgetPages()",
        "struct NativeFile {",
        "func screen<Props: Decodable, Content: View>(_ props: Props.Type, content: @escaping @MainActor (Props, NativeNavigator) -> Content) -> NativeScreen",
        "init(_ navigator: NativeNavigator, shown: [String])",
    ] {
        assert!(swift.contains(item), "{item} is not in {swift}");
    }
    let checked = swift.find("JSONSerialization.isValidJSONObject(data)").unwrap();
    assert!(
        checked < swift.find("JSONSerialization.data(withJSONObject: data, options: .sortedKeys)").unwrap(),
        "a date can't end the app"
    );

    // A page whose props don't fit its screen opens as a web page.
    let host = config.android_screens();
    let refused = host.find("if (!screen.accepts(props))").unwrap();
    assert!(refused < host.find("shown = Shown(").unwrap(), "{host}");
    assert!(host.contains("testTagsAsResourceId = true"), "{host}");

    let off = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert!(off.android_navigator().ends_with("\npackage screens\n"), "{}", off.android_navigator());
}

/// `java.net.URI` threw on `/dashboard?filter=a|b`, which ended the Android app.
#[test]
fn a_native_page_opens_at_any_address() {
    let config = with_screens("com.acme.app");
    let android = config.android_plugin();
    assert!(!android.contains("java.net.URI("), "{android}");
    let show = between(&android, "    private fun showScreen(", "\n    }\n");
    assert!(show.contains("resolve(url, pageUrl) ?: return@evaluateJavascript hideScreen()"), "{show}");
    assert!(show.contains("if (decoded(address) != decoded(url)) return@evaluateJavascript"), "{show}");

    let ios = config.ios_plugin();
    let show = between(&ios, "    private func showScreen() {", "\n    }\n");
    let unreadable = between(show, "guard let pageURL = self.resolve(address, on: url) else {", "            }\n");
    assert!(unreadable.contains("self.hideScreen()"), "{show}");
    assert!(show.contains("guard self.decoded(pageURL) == self.decoded(url) else { return }"), "{show}");
}

/// A login provider's `/login` got the app's native login screen, and the password typed in it.
#[test]
fn native_screens_and_their_forms_stay_on_the_apps_server() {
    let config = with_screens("com.acme.app");
    let android = config.android_plugin();
    let show = between(&android, "    private fun showScreen(", "\n    }\n");
    assert!(show.contains("(appOrigin == null || onServer(it))"), "{show}");
    let checked = show.find("if (!onServer(url) || !rule.native) return hideScreen()").unwrap();
    assert!(checked < show.find("webView.alpha = 0f").unwrap(), "{show}");
    assert!(checked < show.find("window.__lairportPage").unwrap(), "{show}");
    let form = between(&android, "    private fun sendForm(", "\n    }\n");
    let sent = form.find("window.__lairportPost").unwrap();
    assert!(form.find("!onServer(webView.url)) return hideScreen()").unwrap() < sent, "{form}");
    assert!(form.find("if (!onServer(resolve(webView.url, url))) {").unwrap() < sent, "{form}");
    // `java.net.URL` takes `/\\evil.com` for a path, and the page for another host.
    let checks = "location.origin === ${quote(server)} && new URL(${quote(url)}, location.href).origin === location.origin \
        && window.__lairportPost";
    assert!(form.contains(checks), "{form}");

    let ios = config.ios_plugin();
    let show = between(&ios, "    private func showScreen() {", "\n    }\n");
    assert!(show.contains("appOrigin == nil || onServer(to)"), "{show}");
    let checked = show.find("guard onServer(url), let rule = rule(for: url.path), rule.native").unwrap();
    assert!(checked < show.find("window.__lairportPage").unwrap(), "{show}");
    let form = between(&ios, "        post: { [weak self]", "\n        },\n");
    let sent = form.find("window.__lairportPost").unwrap();
    assert!(form.find("self.onServer(page) else { return self.hideScreen() }").unwrap() < sent, "{form}");
    assert!(form.find("guard self.onServer(self.resolve(url, on: page)) else {").unwrap() < sent, "{form}");
    let checks = r"location.origin === \(quoted)[1] && new URL(\(quoted)[0], location.href).origin === location.origin";
    assert!(form.contains(&format!("{checks} && window.__lairportPost")), "{form}");
}

/// What the script does runs in `tests/page`. This is how it reaches the app.
#[test]
fn a_saved_screens_form_waits_on_the_phone_with_the_offline_plugin() {
    let without = Config::parse(MINIMAL, "lairport.toml").unwrap();
    let with = Config::parse(&format!("{MINIMAL}\n[plugins]\noffline = true\n"), "lairport.toml").unwrap();
    let own = "<head></head><body></body>";
    for page in [without.offline_page(), without.own_offline_page(own)] {
        assert!(!page.contains("__lairportQueue"), "{page}");
    }
    for page in [with.offline_page(), with.own_offline_page(own)] {
        assert_eq!(page.matches(include_str!("../src/queue.js")).count(), 1, "{page}");
    }
    // Tauri counts the offline page as local, so the capability of the server's pages is its own too.
    let capability = with.capabilities("mobile", &[with.origin_pattern()], PHONES).remove(0);
    assert!(capability["permissions"].as_array().unwrap().contains(&json!("lairport-offline:default")));
    assert!(capability.get("local").is_none(), "{capability}");

    let android = with.android_plugin();
    let show = between(&android, "    private fun showScreen(", "\n    }\n");
    // A page that doesn't say who is signed in gives no owner, unlike a guest's.
    assert!(show.contains("user === nobody -> user"), "{show}");
    assert!(show.contains(r#"else -> (user as? org.json.JSONObject)?.opt("id")?.takeIf { it !== nobody }"#), "{show}");
    let form = between(&android, "    private fun sendForm(", "\n    }\n");
    assert!(form.contains("if (offlinePage(webView) != null) return queueForm(webView, url, data, files)"), "{form}");
    let queue = between(&android, "    private fun queueForm(", "\n    }\n");
    assert!(queue.contains(r#"if (files != "[]" || savedUser == null) return showQueued(false)"#), "{queue}");
    assert!(queue.contains("window.__lairportQueue($quoted[0], $data, $quoted[1])"), "{queue}");
    assert!(queue.contains(r#"if (taken != "true") showQueued(false)"#), "{queue}");

    let ios = with.ios_plugin();
    let show = between(&ios, "    private func showScreen() {", "\n    }\n");
    assert!(
        show.contains("savedUser = page?[pageOwnerKey] ?? (user is NSNull ? user : id is NSNull ? nil : id)"),
        "{show}"
    );
    let form = between(&ios, "        post: { [weak self]", "\n        },\n");
    assert!(form.contains("if self.offlinePage() != nil { return self.queueForm(url, data, files) }"), "{form}");
    let queue = between(&ios, "    private func queueForm(", "\n    }\n");
    let refuses = r#"guard files == "[]", let user = savedUser else { return showQueued(false) }"#;
    assert!(queue.contains(refuses), "{queue}");
    assert!(queue.contains(r"window.__lairportQueue(\(quoted)[0], \(data), \(quoted)[1])"), "{queue}");
    assert!(queue.contains("if taken as? Bool != true { self?.showQueued(false) }"), "{queue}");
}

/// The form went to `auth.user`, whose queue the app didn't show, though the page named another owner.
#[test]
fn a_saved_page_belongs_to_the_user_that_the_page_named() {
    let config = with_screens("com.acme.app");
    let android = config.android_plugin();
    let page = between(&android, "    fun page(invoke: Invoke) {", "\n    }\n");
    // `opt` gives JSON's null for nobody, and Kotlin's when the page named no owner.
    assert!(page.contains(r#"val owner = invoke.getArgs().opt("owner")"#), "{page}");
    assert!(page.find("namedOwner = owner").unwrap() < page.find("showScreen(").unwrap(), "{page}");
    let keep = between(&android, "    private fun keepPage(", "\n    }\n");
    assert!(keep.contains("val owner = namedOwner\n        pageQueue.execute {"), "{keep}");
    assert!(keep.contains(r#"page.replaceFirst("{", "{\"$PAGE_OWNER\":${jsonOf(it)},")"#), "{keep}");
    let show = between(&android, "    private fun showScreen(", "\n    }\n");
    assert!(show.contains("page.has(PAGE_OWNER) -> page.get(PAGE_OWNER)"), "{show}");

    let ios = config.ios_plugin();
    let args = between(&ios, "class LairportPageArgs: Decodable {", "\n}\n");
    assert!(args.contains("values.contains(.owner)") && args.contains("NSNull()"), "{args}");
    let page = between(&ios, "public func page(_ invoke: Invoke) throws {", "\n    }\n");
    assert!(page.find("self.namedOwner = args.owner").unwrap() < page.find("self.showScreen()").unwrap(), "{page}");
    let keep = between(&ios, "    private func keepPage(", "\n    }\n");
    assert!(keep.contains("if let owner = namedOwner"), "{keep}");
    assert!(
        keep.contains(r#"Data("{\"\(pageOwnerKey)\":".utf8) + name + Data(",".utf8) + page.dropFirst()"#),
        "{keep}"
    );
}

/// Every native page's props stayed on the phone, with no limit.
#[test]
fn only_save_offline_pages_are_kept() {
    let config = with_screens("com.acme.app");
    let android = config.android_plugin();
    let show = between(&android, "    private fun showScreen(", "\n    }\n");
    assert!(show.contains("rule.native && rule.saveOffline }?.let { savedPage(it) }"), "{show}");
    // A page read before a logout isn't saved after it.
    assert!(show.contains("if (rule.saveOffline && timesForgotten == this.timesForgotten) keepPage(url, json)"));
    let forget = between(&android, "    private fun forgetPages() {", "\n    }\n");
    assert!(forget.contains("timesForgotten++") && forget.contains("pageQueue.execute"), "{forget}");
    assert!(between(&android, "    private fun keepPage(", "\n    }\n").contains("pageQueue.execute {"));
    assert!(android.contains("pageQueue.submit<String?> {"), "{android}");
    // Files without `.json` are an older version's.
    assert!(android.contains(r#"file.extension == "json" &&"#) && android.contains("in 0 until 7 * 24 * 60 * 60_000L"));
    assert!(between(&android, "    private fun dropOldPages() {", "\n    }\n").contains(".drop(50)"));
    assert!(between(&android, "    override fun load(webView: WebView) {", "\n    }\n").contains("dropOldPages()"));
    let page = between(&android, "    fun page(invoke: Invoke) {", "\n    }\n");
    // A guest's own pages stay, also after a new start.
    let steps = [
        "val left = args.signedOut && !guest",
        "if (left || args.userChanged) forgetPages()",
        "if (args.signedOut != guest) rememberGuest(args.signedOut)",
    ];
    assert!(steps.map(|step| page.find(step).unwrap()).is_sorted(), "{page}");
    let remember = between(&android, "    private fun rememberGuest(", "\n    }\n");
    assert!(remember.contains("pageQueue.execute { preferences.edit().putBoolean(RESTORE_GUEST"), "{remember}");
    assert!(android.contains("\n        guest = preferences.getBoolean(RESTORE_GUEST, false)"), "{android}");
    assert!(!android.contains("remove(RESTORE_GUEST)"), "{android}");

    let ios = config.ios_plugin();
    let show = between(&ios, "    private func showScreen() {", "\n    }\n");
    assert!(show.contains("rule.native, rule.saveOffline ?? false, let saved = savedPage(to)"), "{show}");
    assert!(
        show.contains("if rule.saveOffline ?? false, forgotten == self.timesForgotten { self.keepPage(url, data) }")
    );
    let forget = between(&ios, "    private func forgetPages() {", "\n    }\n");
    assert!(forget.contains("timesForgotten += 1") && forget.contains("pageQueue.async"), "{forget}");
    let keep = between(&ios, "    private func keepPage(", "\n    }\n");
    assert!(keep.contains("pageQueue.async") && keep.contains(".completeFileProtection"), "{keep}");
    assert!(between(&ios, "    private func savedPage(", "\n    }\n").contains("pageQueue.sync"));
    let age = between(&ios, "    private nonisolated func savedPageAge(", "\n    }\n");
    assert!(age.contains(r#"pathExtension == "json""#) && age.contains("0..<7 * 24 * 60 * 60"), "{age}");
    assert!(between(&ios, "    private nonisolated func dropOldPages() {", "\n    }\n").contains(".prefix(50)"));
    assert!(between(&ios, "    override func load(webview: WKWebView) {", "\n    }\n").contains("dropOldPages()"));
    let page = between(&ios, "public func page(_ invoke: Invoke) throws {", "\n    }\n");
    let steps = [
        "let left = signedOut && !self.guest",
        "if left || args.userChanged == true { self.forgetPages() }",
        "if signedOut != self.guest { self.rememberGuest(signedOut) }",
    ];
    assert!(steps.map(|step| page.find(step).unwrap()).is_sorted(), "{page}");
    let remember = between(&ios, "    private func rememberGuest(", "\n    }\n");
    assert!(remember.contains("pageQueue.async { UserDefaults.standard.set(signedOut"), "{remember}");
    assert!(ios.contains("\n        guest = saved.bool(forKey: \"lairport.pageGuest\")"), "{ios}");
    assert!(ios.contains("for key in [\"lairport.page\", \"lairport.pageLeft\"] {"), "{ios}");
}

/// A second tap came before the page answered, and sent the form twice.
#[test]
fn a_native_form_is_sent_once_at_a_time() {
    let config = with_screens("com.acme.app");
    let (kotlin, swift) = (config.android_navigator(), config.ios_screens());
    let post = between(&kotlin, "    fun post(", "\n    }\n");
    let steps =
        ["if (processing) return", "10 * 1024 * 1024", "actions.fail(413)", "processing = true", "actions.post("];
    assert!(steps.map(|step| post.find(step).unwrap()).is_sorted(), "{post}");
    let post = between(&swift, "    func post(", "\n    }\n");
    let steps =
        ["if processing { return }", "10 * 1024 * 1024", "actions.fail(413)", "processing = true", "actions.post("];
    assert!(steps.map(|step| post.find(step).unwrap()).is_sorted(), "{post}");

    // It ends when the app doesn't send the form, or the page doesn't take it.
    let (android, ios) = (config.android_plugin(), config.ios_plugin());
    let form = between(&android, "    private fun sendForm(", "\n    }\n");
    assert_eq!(form.matches("endVisit()").count(), 2, "{form}");
    assert!(form.contains(r#"if (started != "true") endVisit()"#), "{form}");
    let form = between(&ios, "        post: { [weak self]", "\n        },\n");
    assert_eq!(form.matches("endVisit()").count(), 2, "{form}");
    assert!(form.contains("if started as? Bool != true { self?.endVisit() }"), "{form}");
    for (shell, start) in [(&android, "    private fun showQueued("), (&ios, "    private func showQueued(")] {
        assert!(between(shell, start, "\n    }\n").contains("endVisit()"), "{start}");
    }

    // It ends when the screen hides, and when a full load replaces the page.
    let host = config.android_screens();
    assert!(between(&host, "    override fun hide() {", "\n    }\n").contains("endVisit()"), "{host}");
    let ends = between(&host, "    override fun endVisit() {", "\n    }\n");
    for end in ["processing = false", "progress = null", "loadingMore = false", "refreshing = false"] {
        assert!(ends.contains(end), "{ends}");
    }
    assert!(between(&swift, "    func hide() {", "\n    }\n").contains("endVisit()"), "{swift}");
    let ends = between(&swift, "    func endVisit() {", "\n    }\n");
    for end in ["processing = false", "progress = nil", "loadingMore = false", "model.settle()"] {
        assert!(ends.contains(end), "{ends}");
    }
    let started = between(&android, "override fun onPageStarted(", "\n        }\n");
    assert!(started.contains("if (screenShown) endVisit()"), "{started}");
    let started = between(&ios, "started: { [weak self] in", "\n        })");
    assert!(started.contains("if self?.screenShown == true { self?.endVisit() }"), "{started}");
}

#[test]
fn a_failed_visit_of_a_native_screen_says_why() {
    let config = with_screens("com.acme.app");
    let (android, ios) = (config.android_plugin(), config.ios_plugin());
    for (kotlin, swift, text) in [
        ("0", "case 0", "Couldn't reach the server. Your changes are still here, so try again."),
        ("409", "case 409", "This is still being sent. Wait a moment."),
        ("413", "case 413", "That file is too large to send."),
        ("419", "case 419", "This page had expired. Try again."),
        ("429", "case 429", "Too many attempts. Wait a moment, then try again."),
        ("else", "default", "Something went wrong on the server. Try again."),
    ] {
        assert!(android.contains(&format!("\n        {kotlin} -> lairportText(\"{text}\")\n")), "{text}");
        assert!(ios.contains(&format!("\n        {swift}: return lairportText(\"{text}\")\n")), "{text}");
    }
    assert!(android.contains(r#"showFailure(if (args.reason == "expired") 419 else args.status)"#));
    assert!(ios.contains(r#"showFailure(args.reason == "expired" ? 419 : args.status)"#));
    for (shell, start) in [(&android, "    private fun showFailure("), (&ios, "    private func showFailure(")] {
        let failure = between(shell, start, "\n    }\n");
        assert!(failure.contains("endVisit()") && failure.contains("failure(status)"), "{failure}");
    }
}

#[test]
fn a_slow_native_page_shows_that_it_is_on_its_way() {
    let config = with_screens("com.acme.app");
    let (android, ios) = (config.android_plugin(), config.ios_plugin());
    let wait = between(&android, "    private fun showLoading() {", "\n    }\n");
    assert!(wait.contains("postDelayed(drawLoading, 400)"), "{wait}");
    let wait = between(&ios, "    private func showLoading() {", "\n    }\n");
    assert!(wait.contains("deadline: .now() + 0.4"), "{wait}");
    let show = between(&android, "    private fun showScreen(", "\n    }\n");
    assert!(between(show, "if (!screenShown && url != awaited) {", "        }\n").contains("showLoading()"), "{show}");
    assert!(between(&ios, "    private func awaitScreen(", "\n    }\n").contains("showLoading()"), "{ios}");
    for (shell, start) in [
        (&android, "    private fun coverPage("),
        (&android, "    private fun hideScreen() {"),
        (&ios, "    private func revealPage() {"),
    ] {
        assert!(between(shell, start, "\n    }\n").contains("endLoading()"), "{start}");
    }
}

/// A plain page at a native path stayed blank for three seconds.
#[test]
fn a_native_page_hides_until_its_screen_draws_or_none_can() {
    let config = with_screens("com.acme.app");
    let (android, ios) = (config.android_plugin(), config.ios_plugin());
    let question = "JSON.stringify({ at: location.href, loaded: document.readyState === 'complete', \
        inertia: !!document.querySelector('[data-page]'), hooks: !!window.__lairportPost, page: JSON.stringify(window.__lairportPage ?? null) })";

    let show = between(&android, "    private fun showScreen(", "\n    }\n");
    let steps = ["webView.alpha = 0f", "limitWait(webView)", "awaited = url", question];
    assert!(steps.map(|step| show.find(step).unwrap()).is_sorted(), "{show}");
    let plain =
        between(show, r#"if (answer.getBoolean("loaded") && !answer.getBoolean("hooks")) {"#, "            }\n");
    // A script that Vite loads for the page can run after `complete`, so an Inertia page gets the limit.
    let steps = [
        r#"if (decoded(answer.getString("at")) != decoded(url)) return@evaluateJavascript"#,
        r#"if (!answer.getBoolean("inertia")) return@evaluateJavascript hideScreen()"#,
        "if (screenShown) limitWait(webView)",
    ];
    assert!(steps.map(|step| plain.find(step).unwrap()).is_sorted(), "{plain}");
    assert!(between(&android, "    private fun limitWait(", "\n    }\n").contains("postDelayed(revealPage, 3000)"));
    assert!(between(&android, "    private val revealPage = ", "\n    }\n").contains("hideScreen()"), "{android}");
    // It asks again once the page's scripts have run.
    let finished = between(&android, "override fun onPageFinished(", "\n        }\n");
    assert_eq!(finished.matches("loaded(view, url)").count(), 2, "{finished}");
    let loaded = between(&android, "private fun loaded(", "\n        }\n");
    assert!(loaded.contains("showScreen(view, it)"), "{loaded}");

    let show = between(&ios, "    private func showScreen() {", "\n    }\n");
    let steps = ["if !screenShown && url != awaited { awaitScreen(webview) }", "awaited = url", question];
    assert!(steps.map(|step| show.find(step).unwrap()).is_sorted(), "{show}");
    let plain = between(show, r#"answer["hooks"] as? Bool != true {"#, "\n            }\n");
    let steps = [
        "self.decoded(at) == self.decoded(url)",
        r#"if answer["inertia"] as? Bool == true {"#,
        "if self.screenShown { self.limitWait() }",
        "self.hideScreen()",
    ];
    assert!(steps.map(|step| plain.find(step).unwrap()).is_sorted(), "{plain}");
    let hidden = between(&ios, "    private func awaitScreen(", "\n    }\n");
    assert!(hidden.contains("webview.alpha = 0") && hidden.contains("limitWait()"), "{hidden}");
    let limit = between(&ios, "    private func limitWait() {", "\n    }\n");
    assert!(limit.contains("self?.hideScreen()") && limit.contains(".now() + 3, execute: limit"), "{limit}");
    assert!(between(&ios, "    private func revealPage() {", "\n    }\n").contains("webview?.alpha = 1"));
    for start in ["    private func coverPage(", "    private func hideScreen() {"] {
        assert!(between(&ios, start, "\n    }\n").contains("revealPage()"), "{start}");
    }
    let finished = between(&ios, "webview.observe(\\.isLoading)", "\n        })");
    assert!(finished.contains("self?.follow()"), "{finished}");
}

/// After a form, the page behind is the form, so Back opened the list with a visit, and a page that
/// `native.navigation.refreshOnBack` leaves out lost its rows and its place.
#[test]
fn back_in_a_tab_goes_through_the_history_past_a_form_on_android() {
    let android = Config::parse(MINIMAL, "lairport.toml").unwrap().android_plugin();
    let back = between(&android, "    private fun backInTab(", "\n    }\n");
    let steps =
        "if (steps != null) webView.evaluateJavascript(\"history.go($steps)\", null) else returnTo(webView, page)";
    assert!(back.contains(steps), "{back}");
    // The nearest entry behind this page, never this page or one ahead of it.
    let behind = between(&android, "    private fun stepsBack(", "\n\n");
    assert!(behind.contains("(history.currentIndex - 1 downTo 0).firstOrNull {"), "{behind}");
    assert!(behind.contains("?.let { it - history.currentIndex }"), "{behind}");
}

/// Back from a row showed the list at its top.
#[test]
fn back_shows_a_native_screen_where_the_user_left_it() {
    let config = with_screens("com.acme.app");
    let host = config.android_screens();
    assert!(host.contains("states.SaveableStateProvider(shown.stateKey) {"), "{host}");
    // The holder outlives a screen, and a sheet that opens over it.
    let drawn = between(&host, "    private fun ShownScreen() {", "\n    }\n");
    let holder = drawn.find("rememberSaveableStateHolder()").unwrap();
    assert!(holder < drawn.find("shown ?: return").unwrap(), "{drawn}");
    assert!(drawn.contains("dropped.forEach(states::removeState)"), "{drawn}");
    assert!(host.contains("ViewCompositionStrategy.DisposeOnViewTreeLifecycleDestroyed"), "{host}");
    // Android would give the state to the next host, whose keys start again at 1.
    let alone = "CompositionLocalProvider(LocalSaveableStateRegistry provides null) { ShownScreen() }";
    assert!(host.contains(alone), "{host}");
    let key = between(&host, "    private fun stateKey(", "\n    }\n");
    let steps =
        ["before >= 0 -> visited[before].stateKey", "last.component == component -> last.stateKey", "++lastKey"];
    assert!(steps.map(|step| key.find(step).unwrap()).is_sorted(), "{key}");

    let swift = config.ios_screens();
    assert!(swift.contains("ForEach(model.screens, id: \\.stateKey)"), "{swift}");
    let key = between(&swift, "    private func stateKey(", "\n    }\n");
    let steps = ["key = visited[before].stateKey", "last.component == component", "lastKey += 1", "behind.suffix(5)"];
    assert!(steps.map(|step| key.find(step).unwrap()).is_sorted(), "{key}");
    assert!(between(&swift, "    private func leave() {", "\n    }\n").contains("endEditing(true)"), "{swift}");

    // The shell says how the user came to a page before its screen draws, and once for each page.
    let (android, ios) = (config.android_plugin(), config.ios_plugin());
    let follow = between(&android, "    private fun follow(webView: WebView) {", "\n    }\n");
    assert!(follow.contains("if (!arriving) arrive(page, history)\n        showScreen(webView, page)"), "{follow}");
    let arrive = between(&android, "    private fun arrive(", "\n    }\n");
    let steps = ["if (last?.second == url) return", "url == backTo", "screens?.arrive(back, keepsState)"];
    assert!(steps.map(|step| arrive.find(step).unwrap()).is_sorted(), "{arrive}");
    let follow = between(&ios, "    private func follow() {", "\n    }\n");
    assert!(follow.contains("if !arriving { arrive(url, in: history) }\n        showScreen()"), "{follow}");
    let arrive = between(&ios, "    private func arrive(", "\n    }\n");
    let steps = ["guard last?.url != url", "url == backTo", "screens?.arrive(back: back, keepState: keepsState)"];
    assert!(steps.map(|step| arrive.find(step).unwrap()).is_sorted(), "{arrive}");

    // The next user doesn't see what the last one typed.
    let forget = between(&android, "    private fun forgetNavigation() {", "\n    }\n");
    assert!(forget.contains("screens?.forgetStates()"), "{forget}");
    let forget = between(&ios, "    private func forgetNavigation() {", "\n    }\n");
    assert!(forget.contains("screens?.forgetStates()"), "{forget}");
}

/// A pull on a saved screen opened its page without asking the server first, so each pull that
/// failed left one more page in Back's history. What the page does then runs in `tests/page`.
#[test]
fn a_pull_on_a_saved_screen_asks_the_server_first() {
    let config = with_screens("com.acme.app");
    let (android, ios) = (config.android_plugin(), config.ios_plugin());
    let reload = between(&android, "    private fun reloadPage(", "\n    }\n");
    assert!(
        reload.contains(
            "window.__lairportRetry ? window.__lairportRetry() : location.assign(${org.json.JSONObject.quote(to)})"
        ),
        "{reload}"
    );
    assert!(!reload.contains("loadUrl"), "{reload}");
    let reload = between(&ios, "        reload: { [weak self] only in", "\n        },\n");
    assert!(
        reload.contains(r"window.__lairportRetry ? window.__lairportRetry() : location.assign(\(quoted)[0])"),
        "{reload}"
    );
    assert!(!reload.contains("load(URLRequest"), "{reload}");
}

/// Material's corners are rounder than the web pages' and the app's own bars.
#[test]
fn compose_screens_have_the_corners_of_the_starter_kits() {
    let host = with_screens("com.acme.app").android_screens();
    assert!(host.contains("shapes = screenShapes) {"), "{host}");
    let shapes = between(&host, "private val screenShapes = Shapes(\n", "\n)\n");
    let corners = [("extraSmall", 4), ("small", 8), ("medium", 10), ("large", 12), ("extraLarge", 16)];
    for (size, dp) in corners {
        assert!(shapes.contains(&format!("    {size} = RoundedCornerShape({dp}.dp),")), "{size} in {shapes}");
    }
}

#[test]
fn a_native_screen_replaces_a_page_and_loads_more() {
    let config = with_screens("com.acme.app");
    let (android, ios) = (config.android_plugin(), config.ios_plugin());
    assert!(android.contains("{ replace: $replace, preserveState: $keepState, preserveScroll: $keepState }"));
    assert!(ios.contains(r"{ replace: \(replace), preserveState: \(keepState), preserveScroll: \(keepState) }"));
    assert!(android.contains("            keepsState = keepState\n"), "{android}");
    assert!(ios.contains("            self.keepsState = keepState\n"), "{ios}");
    assert!(android.contains("window.__lairportReload(${org.json.JSONArray(only)})"));
    assert!(ios.contains(r"window.__lairportReload(\(props))"));
    assert!(android.contains("window.__lairportMore(${org.json.JSONObject.quote(prop)})"));
    assert!(ios.contains(r"window.__lairportMore(\(quoted)[0])"));
    for navigator in [config.android_navigator(), config.ios_screens()] {
        assert!(navigator.contains(r#"page["scrollProps"]"#) && navigator.contains(r#""nextPage""#), "{navigator}");
    }
}

/// Back from a new note opened its form again.
#[test]
fn a_native_form_can_give_its_place_in_the_history_to_the_next_page() {
    let config = with_screens("com.acme.app");
    let (android, ios) = (config.android_plugin(), config.ios_plugin());
    assert!(config.android_navigator().contains("JsonArray(uploads).toString(), replace)"));
    assert!(config.ios_screens().contains("String(decoding: sent, as: UTF8.self), replace)"));
    let form = between(&android, "    private fun sendForm(", "\n    }\n");
    assert!(form.contains("window.__lairportPost(${quote(url)}, $data, $files, { replace: $replace })"), "{form}");
    let form = between(&ios, "        post: { [weak self]", "\n        },\n");
    assert!(
        form.contains(r"window.__lairportPost(\(quoted)[0], \(data), \(files), { replace: \(replace) })"),
        "{form}"
    );
}

/// A delete dialog that was closed after a wrong password showed the error when it opened again.
#[test]
fn a_native_screen_clears_the_errors_of_its_form() {
    let config = with_screens("com.acme.app");
    let (kotlin, swift) = (config.android_navigator(), config.ios_screens());
    // The page still has them as it draws again, such as for Back. The next form can get the same ones.
    let clear = between(&kotlin, "    fun clearErrors() {", "\n    }\n");
    assert!(clear.contains("cleared = errors\n        errors = emptyMap()"), "{clear}");
    assert!(
        between(&kotlin, "    internal fun show(", "\n    }\n")
            .contains("errors = if (sent == cleared) emptyMap() else sent")
    );
    assert!(between(&kotlin, "    fun post(", "\n    }\n").contains("cleared = emptyMap()"));

    let clear = between(&swift, "    func clearErrors() {", "\n    }\n");
    assert!(clear.contains("cleared = errors\n        errors = [:]"), "{clear}");
    assert!(
        between(&swift, "    fileprivate func show(", "\n    }\n").contains("errors = sent == cleared ? [:] : sent")
    );
    assert!(between(&swift, "    func post(", "\n    }\n").contains("cleared = [:]"));
}

/// The message showed over the page, under the dialog of the screen that sent the form.
#[test]
fn a_native_screen_can_say_why_its_form_failed() {
    let config = with_screens("com.acme.app");
    let (android, ios) = (config.android_plugin(), config.ios_plugin());
    let (kotlin, swift) = (config.android_navigator(), config.ios_screens());
    for (shell, fail, offline) in [
        (&android, "screens?.fail(message)", "if (!saved) screens?.fail(text)"),
        (&ios, "screens?.fail(message)", "if !saved { screens?.fail(text) }"),
    ] {
        let start = if std::ptr::eq(shell, &android) { "    private fun " } else { "    private func " };
        let failure = between(shell, &format!("{start}showFailure("), "\n    }\n");
        assert!(failure.find("endVisit()").unwrap() < failure.find(fail).unwrap(), "{failure}");
        let queued = between(shell, &format!("{start}showQueued("), "\n    }\n");
        assert!(queued.contains(offline), "{queued}");
    }
    assert!(kotlin.contains("var failure by mutableStateOf<String?>(null)\n        internal set"), "{kotlin}");
    assert!(swift.contains("@Published fileprivate(set) var failure: String?"), "{swift}");
    // It goes with the next form, a page that shows, and a dialog that closes.
    for start in ["    fun post(", "    internal fun show(", "    fun clearErrors() {"] {
        assert!(between(&kotlin, start, "\n    }\n").contains("failure = null"), "{start}");
    }
    for start in ["    func post(", "    fileprivate func show(", "    func clearErrors() {"] {
        assert!(between(&swift, start, "\n    }\n").contains("failure = nil"), "{start}");
    }
}

/// An expired form reloads the page's props and then fails. The screen drew those props after the
/// message had come, which emptied it, so a dialog said nothing.
#[test]
fn a_page_that_was_on_its_way_keeps_the_message_of_a_later_failure() {
    let config = with_screens("com.acme.app");
    let (android, ios) = (config.android_plugin(), config.ios_plugin());
    for (shell, show, asks, empty, again, cover) in [
        (
            &android,
            "    private fun showScreen(",
            "webView.evaluateJavascript(",
            "lateFailure = null",
            "lateFailure?.let { screens.fail(it) }",
            "coverPage(webView, pageUrl)",
        ),
        (
            &ios,
            "    private func showScreen(",
            "webview.evaluateJavaScript(",
            "lateFailure = nil",
            "if let message = self.lateFailure { screens.fail(message) }",
            "self.coverPage(webview, pageURL: address)",
        ),
    ] {
        let show = between(shell, show, "\n    }\n");
        let at = |text: &str| show.find(text).unwrap_or_else(|| panic!("{text} is not in {show}"));
        assert!(at(empty) < at(asks) && at(asks) < at(again) && at(again) < at(cover), "{show}");
        assert!(shell.contains("lateFailure = message\n        screens?.fail(message)"), "{shell}");
    }
}

/// A form with files that was sent again after a lost connection got a new `Idempotency-Key`, because
/// a Swift dictionary gives its entries in another order each time.
#[test]
fn an_ios_form_reads_the_same_each_time_it_is_sent() {
    let swift = with_screens("com.acme.app").ios_screens();
    let post = between(&swift, "    func post(", "\n    }\n");
    assert!(post.contains("files.sorted { $0.key < $1.key }.map { field, file in"), "{post}");
    for json in ["data", "uploads"] {
        assert!(post.contains(&format!("data(withJSONObject: {json}, options: .sortedKeys)")), "{post}");
    }
}

/// A search that waits for the user to stop typing canceled the page of a tab tapped meanwhile.
#[test]
fn a_native_screen_knows_that_another_page_is_on_its_way() {
    let config = with_screens("com.acme.app");
    let (android, ios) = (config.android_plugin(), config.ios_plugin());
    let (kotlin, swift) = (config.android_navigator(), config.ios_screens());
    assert!(kotlin.contains("var visiting by mutableStateOf(false)\n        internal set"), "{kotlin}");
    assert!(swift.contains("@Published fileprivate(set) var visiting = false"), "{swift}");
    // A visit with `keepState`, such as the search itself, doesn't leave the screen.
    let progress = between(&android, "    fun visitProgress(", "\n    }\n");
    assert!(progress.contains(r#"val counts = args.kind != "page" || !keepsState"#), "{progress}");
    assert!(progress.contains("screens?.progress(args.kind, running && counts, args.percent)"), "{progress}");
    let progress = between(&ios, "public func visitProgress(", "\n    }\n");
    assert!(progress.contains(r#"let counts = args.kind != "page" || !self.keepsState"#), "{progress}");
    assert!(progress.contains("progress(kind: args.kind, running: running && counts, percent:"), "{progress}");
    let ends = between(&config.android_screens(), "    override fun endVisit() {", "\n    }\n").to_owned();
    assert!(ends.contains("visiting = false"), "{ends}");
    let ends = between(&swift, "    func endVisit() {", "\n    }\n");
    assert!(ends.contains("navigator?.visiting = false"), "{ends}");
}

/// A form error for a field that this version of the app doesn't draw left the user stuck.
#[test]
fn a_native_page_can_show_as_a_web_page_until_the_user_leaves_it() {
    let config = with_screens("com.acme.app");
    let (android, ios) = (config.android_plugin(), config.ios_plugin());
    assert!(android.contains("webPage = it.url?.let(::decoded)\n                follow(it)"), "{android}");
    let show = between(&android, "    private fun showScreen(", "\n    }\n");
    // A link to a part of the page changes only the fragment, which `decoded` leaves out.
    assert!(show.contains("if (decoded(url) == webPage) return hideScreen()\n        webPage = null"), "{show}");
    assert!(ios.contains("self.webPage = self.webview?.url.map(self.decoded)\n            self.follow()"), "{ios}");
    let show = between(&ios, "    private func showScreen() {", "\n    }\n");
    assert!(show.contains("if decoded(url) == webPage { return hideScreen() }\n        webPage = nil"), "{show}");

    let button = "Continue on the web page";
    let errors = between(&config.android_navigator(), "fun FormErrors(", "\n}\n").to_owned();
    assert!(errors.contains(button) && errors.contains("navigator.showWebPage()"), "{errors}");
    let errors = between(&config.ios_screens(), "struct FormErrors: View {", "\n}\n").to_owned();
    assert!(errors.contains(button) && errors.contains("navigator.showWebPage()"), "{errors}");
}

/// SwiftUI's keyboard, rotation and dialogs need a controller around the screen.
#[test]
fn a_native_screen_belongs_to_its_controller_and_takes_the_focus() {
    let config = with_screens("com.acme.app");
    let swift = config.ios_screens();
    let moved = between(&swift, "    private func move(to parent: UIView", "\n    }\n");
    let steps = [
        "host.willMove(toParent: nil)",
        "view.removeFromSuperview()",
        "host.removeFromParent()",
        "controller?.addChild(host)",
        "parent.insertSubview(view, aboveSubview: webview)",
        "host.didMove(toParent: controller)",
    ];
    assert!(steps.map(|step| moved.find(step).unwrap()).is_sorted(), "{moved}");

    // Only for another screen, so a form that comes back with errors leaves the focus alone.
    let focus = between(&swift, "if place != self.place {", "\n        }\n");
    assert!(focus.contains("UIAccessibility.post(notification: .screenChanged, argument: view)"), "{focus}");
    assert!(between(&swift, "    func hide() {", "\n    }\n").contains("place = nil"), "{swift}");
    let host = config.android_screens();
    assert!(between(&host, "if (place != this.place) {", "\n        }\n").contains("moveTalkBack("), "{host}");
    let focus = between(&host, "    private fun moveTalkBack(", "\n    }\n");
    assert!(focus.contains("ViewCompat.setAccessibilityPaneTitle(view, actions.title())"), "{focus}");
    assert!(between(&host, "    override fun hide() {", "\n    }\n").contains("place = null"), "{host}");
}

#[test]
fn generated_swift_types_leave_plain_names_to_the_apps_screens() {
    let config = with_screens("com.acme.app");
    let public = ["NativeNavigator", "NativeFile", "NativeScreen", "FormErrors"];
    for source in [config.ios_plugin(), config.ios_screens()] {
        for line in source.lines() {
            let declared = ["final class ", "class ", "struct ", "protocol ", "enum ", "typealias "]
                .iter()
                .find_map(|kind| line.strip_prefix(kind));
            let Some(declared) = declared else { continue };
            let name = declared.split(|c: char| !c.is_alphanumeric()).next().unwrap();
            assert!(name.starts_with("Lairport") || public.contains(&name), "{line}");
        }
    }
}

#[test]
fn finds_kotlin_plugin_in_tauris_template() {
    // The start of tauri-cli 2.13's templates/mobile/android/build.gradle.kts.
    let template = indoc! {r#"
        buildscript {
            repositories {
                google()
                mavenCentral()
            }
            dependencies {
                classpath("com.android.tools.build:gradle:9.5.2")
                classpath("org.jetbrains.kotlin:kotlin-gradle-plugin:2.2.10")
            }
        }
    "#};
    assert!(Config::finds_kotlin_plugin(template));
    assert!(Config::finds_kotlin_plugin(&with_screens("com.acme.app").patch_android_root_gradle(template)));
    assert!(!Config::finds_kotlin_plugin(&template.replace("kotlin-gradle-plugin", "another-plugin")));
}

#[test]
fn an_app_id_with_a_java_keyword_is_refused() {
    for (id, problem) in [
        ("com.new.app", "`new` is a Java keyword, which Android rejects in app IDs; try `com.newapp.app`"),
        ("com.native.new", "`native` is a Java keyword, which Android rejects in app IDs; try `com.nativeapp.newapp`"),
        ("com.acme.java", "Tauri rejects app IDs that end in `java`; try `com.acme.javaapp`"),
        ("com.acme.learnkotlin", "Tauri rejects app IDs that end in `kotlin`; try `com.acme.learnkotlinapp`"),
        ("com.ne-w.app", "Android rejects hyphens and Tauri rejects underscores in app IDs; try `com.newapp.app`"),
    ] {
        assert_eq!(app_id_problem(id).as_deref(), Some(problem));
        let error = errors(&MINIMAL.replace("com.acme.app", id));
        assert_eq!(error.issues()[0].help_text(), Some(problem), "{id}");
        let suggestion = problem.rsplit('`').nth(1).unwrap();
        assert_eq!(app_id_problem(suggestion), None, "{suggestion}");
    }
    for id in ["com.acme.app", "in.acme.app", "com.newapp.app", "com.New.app", "com.kotlin.app"] {
        assert_eq!(app_id_problem(id), None, "{id}");
    }
}

#[test]
fn kotlin_keywords_in_the_app_id_are_escaped() {
    let config = with_screens("in.acme.app");
    assert_eq!(config.kotlin_package(), "`in`.acme.app");
    for source in [config.android_plugin(), config.android_screens()] {
        assert!(source.contains("\npackage `in`.acme.app\n"), "{source}");
    }
    assert!(config.android_navigator().contains("import `in`.acme.app.ScreenActions\n"));
    let off = Config::parse(&MINIMAL.replace("com.acme.app", "in.acme.app"), "lairport.toml").unwrap();
    assert!(off.android_screens().ends_with("\npackage `in`.acme.app\n"));

    // Folders and Java class names keep the plain ID.
    assert_eq!(config.android_screens_path(), "gen/android/app/src/main/java/in/acme/app/LairportScreens.kt");
    assert!(config.plugins_rs().contains(r#"register_android_plugin("in.acme.app", "LairportPlugin")"#));
}

/// `<NativeHeader>`: a page puts its own buttons in the header, or in the bar of its sheet.
#[test]
fn a_page_puts_its_own_buttons_in_the_header() {
    let config = Config::parse(&format!("{FULL}\n[header]\n"), "lairport.toml").unwrap();
    let (ios, android) = (config.ios_plugin(), config.android_plugin());

    // A tap goes back to the page by the item's ID.
    assert!(ios.contains(r"window.__lairportHeaderAction && window.__lairportHeaderAction(\(quoted)[0])"), "{ios}");
    assert!(android.contains("window.__lairportHeaderAction && window.__lairportHeaderAction($id)"), "{android}");

    // They show only on their own page, whatever its query, and not under a native screen.
    let shown = between(&ios, "    private func buttonsOnScreen()", "\n    }\n");
    assert!(shown.contains("!screenShown") && shown.contains("page.path == url.path"), "{shown}");
    let shown = between(&android, "    private fun buttonsOnScreen()", "\n    }\n");
    assert!(shown.contains("!screenShown"), "{shown}");
    assert!(shown.contains("Uri.parse(url).path == Uri.parse(buttons.url).path"), "{shown}");

    // A full load takes them away, and each change of what shows draws them again.
    let started = between(&ios, "started: { [weak self] in", "\n        })");
    assert!(started.contains("self?.pageButtons = nil\n            self?.drawButtons()"), "{started}");
    let started = between(&android, "override fun onPageStarted(", "\n        }\n");
    assert!(started.contains("pageButtons = null\n            drawButtons()"), "{started}");
    for (shell, starts) in [
        (&ios, ["    private func drawHeader(", "    private func coverPage(", "    private func hideScreen()"]),
        (&android, ["    private fun drawHeader(", "    private fun coverPage(", "    private fun hideScreen()"]),
    ] {
        for start in starts {
            assert!(between(shell, start, "\n    }\n").contains("drawButtons()"), "{start}");
        }
    }

    // A sheet's bar has them too.
    let draws = between(&ios, "    private func drawButtons()", "\n    }\n");
    assert!(draws.contains("navigationItem.rightBarButtonItems = barItems(buttons, menu: [])"), "{draws}");
    let draws = between(&android, "    private fun drawButtons()", "\n    }\n");
    assert!(draws.contains("if (sheetBar != null) fillBar(sheetBar, buttons, false)"), "{draws}");

    // Two at most, and the others first in the menu.
    let items = between(&ios, "    private func barItems(", "\n    }\n");
    assert!(items.contains("actions.prefix(2)"), "{items}");
    assert!(items.contains("actions.dropFirst(2) + (buttons?.menu ?? [])"), "{items}");
    let items = between(&android, "    private fun fillBar(", "\n    }\n");
    assert!(items.contains("actions.take(2)"), "{items}");
    assert!(items.contains("actions.drop(2) + buttons?.menu.orEmpty()"), "{items}");

    // Every icon in the schema has its symbol and its drawing, whichever ones the tabs use.
    let drawings = config.android_tab_icons();
    let icons = lairport_config::json_schema()["$defs"]["TabIcon"]["enum"].as_array().unwrap().clone();
    assert_eq!(drawings.len(), icons.len());
    let symbols = between(&ios, "private let symbols: [String: String] = [\n", "    ]\n");
    let named = between(&android, "private val icons = mapOf<String, Int>(\n", "    )\n");
    assert_eq!((symbols.lines().count(), named.lines().count()), (icons.len(), icons.len()));
    for icon in icons {
        assert!(symbols.contains(&format!("        {icon}: \"")), "{icon}: {symbols}");
        let (_, drawing) = named.split_once(&format!("        {icon} to R.drawable.")).unwrap();
        let file = format!("/{}.xml", drawing.split_once(',').unwrap().0);
        assert!(drawings.iter().any(|drawing| drawing.path.ends_with(&file)), "{icon}: {file}");
    }

    // Without a header, an app draws none, and has only its tabs' drawings.
    let without = Config::parse(FULL, "lairport.toml").unwrap();
    assert!(!without.user_agent_marker("ios").contains("actions"));
    assert!(without.android_plugin().contains("private val icons = mapOf<String, Int>(\n    )"));
    assert_eq!(without.android_tab_icons().len(), 2);
}

/// iPhone pages kept one text size, whatever the phone's settings said.
#[test]
fn page_text_follows_the_phones_text_size() {
    let config = Config::parse(FULL, "lairport.toml").unwrap();
    let ios = config.ios_plugin();
    let load = between(&ios, "    override func load(webview: WKWebView) {", "\n    }\n");
    let first = load.find("        scaleText()\n").unwrap();
    assert!(first < load.find("name: UIContentSizeCategory.didChangeNotification").unwrap(), "{load}");
    let scale = between(&ios, "    @objc private func scaleText() {", "\n    }\n");
    assert!(scale.contains("UIFontMetrics(forTextStyle: .body).scaledValue(for: 16"), "{scale}");
    assert!(scale.contains("min(max(scaled, 0.8), 2)"), "{scale}");
    assert!(scale.contains(r"setProperty('-webkit-text-size-adjust', '\(percent)%')"), "{scale}");
    assert!(scale.contains(r"setProperty('--lairport-text-scale', '\(Double(percent) / 100)')"), "{scale}");
    assert!(scale.contains("webview.evaluateJavaScript(script)"), "{scale}");
    assert!(scale.contains("injectionTime: .atDocumentStart"), "{scale}");

    // Android's WebView scales the text itself, so the page only learns by how much.
    let android = config.android_plugin();
    let load = between(&android, "    override fun load(webView: WebView) {", "\n    }\n");
    assert!(load.contains("scaleText(activity.resources.configuration)"), "{load}");
    let changed = between(&android, "    override fun onConfigurationChanged(", "\n    }\n");
    assert!(changed.contains("scaleText(newConfig)"), "{changed}");
    let scale = between(&android, "    private fun scaleText(", "\n    }\n");
    assert!(scale.contains("setProperty('--lairport-text-scale', '${configuration.fontScale}')"), "{scale}");
    // The last size's script goes, so it can't undo this one.
    assert!(scale.find("textScale?.remove()").unwrap() < scale.find("addDocumentStartJavaScript(").unwrap(), "{scale}");
    // It belongs to the old WebView, which is gone with its activity.
    assert!(between(&android, "    fun reattach(", "\n    }\n").contains("textScale = null"));
}

/// TalkBack walked from a sheet into the tab bar and the page behind it.
#[test]
fn an_android_sheet_keeps_talkback_inside() {
    let android = Config::parse(FULL, "lairport.toml").unwrap().android_plugin();
    let present = between(&android, "    private fun present(", "\n    }\n");
    let hides = "column.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS";
    assert!(present.contains(hides), "{present}");
    let scrim = between(present, "val scrim = ", "\n        }\n");
    assert!(scrim.contains("importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO\n"), "{scrim}");
    // TalkBack says the title as the sheet appears, so the sheet has it by then.
    assert!(
        present.find("titleSheet(webView.title").unwrap() < present.find("parent.addView(sheet").unwrap(),
        "{present}"
    );
    let slid = between(present, "card.animate().translationY(0f)", "}.start()");
    assert!(
        slid.contains("close?.performAccessibilityAction(AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS"),
        "{slid}"
    );

    let title = between(&android, "    private fun titleSheet(", "\n    }\n");
    assert!(title.contains("sheetBar?.title = title"), "{title}");
    assert!(title.contains("ViewCompat.setAccessibilityPaneTitle(it, title)"), "{title}");
    assert!(
        between(&android, "    fun title(invoke: Invoke) {", "\n    }\n").contains("titleSheet(args.title.orEmpty())")
    );

    // The header, tabs, and page come back, but a page under a native screen stays hidden.
    let close = between(&android, "    private fun closeSheet() {", "\n    }\n");
    assert!(close.contains("column.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_AUTO"), "{close}");
    assert!(!close.contains("webView.importantForAccessibility"), "{close}");
    assert!(close.contains("this.sheet == null && it.alpha > 0f"), "{close}");
}

/// Screen readers and tests on a phone find the app's own controls by these names.
#[test]
fn every_control_the_app_draws_has_a_name() {
    let toml = FULL.replace("[server]", "[header]\n\n[server]");
    let config = Config::parse(&toml, "lairport.toml").unwrap();
    let ios = config.ios_plugin();
    assert!(ios.contains(r#"headerItem.leftBarButtonItem?.accessibilityLabel = lairportText("Back")"#));
    assert!(ios.contains(r#"content.navigationItem.leftBarButtonItem?.accessibilityLabel = lairportText("Close")"#));
    let items = between(&ios, "    private func barItems(", "\n    }\n");
    assert!(items.contains("button.accessibilityLabel = item.label"), "{items}");
    assert!(items.contains(r#"button.accessibilityLabel = lairportText("Menu")"#), "{items}");
    assert!(ios.contains("UITabBarItem(title: lairportText(tab.title),"));

    let android = config.android_plugin();
    assert!(android.contains(r#"header.navigationContentDescription = if (back) lairportText("Back") else null"#));
    assert!(android.contains(r#"navigationContentDescription = lairportText("Close")"#));
    assert!(android.contains("menu.add(Menu.NONE, index, index, tab.title)"));
    assert!(android.contains("menu.add(PAGE_GROUP, Menu.NONE, 0, item.label)"));
    let rows = between(&android, "    fun actionSheet(invoke: Invoke) {", "\n    }\n");
    assert!(rows.contains("ViewCompat.setAccessibilityDelegate(this, buttonRole)"), "{rows}");
    let role = between(&android, "    private val buttonRole = ", "\n    }\n");
    assert!(role.contains("info.className = android.widget.Button::class.java.name"), "{role}");
}

/// `config` with `texts` as `lang/<language>.json`.
fn with_language(mut config: Config, language: &str, texts: &[(&str, &str)]) -> Config {
    let texts = texts.iter().map(|(english, text)| ((*english).to_owned(), (*text).to_owned())).collect();
    config.translations.insert(language.to_owned(), texts);
    config
}

#[test]
fn translations_reach_the_native_text() {
    let toml = format!(
        "{MINIMAL}\n[header]\n\n[[tabs]]\ntitle = \"Home\"\npath = \"/\"\nicon = \"home\"\n\n\
         [[tabs]]\ntitle = \"Notes\"\npath = \"/notes\"\nicon = \"list\"\n\n\
         [[menu]]\ntitle = \"Help\"\npath = \"/help\"\nicon = \"inbox\"\n"
    );
    let english = Config::parse(&toml, "lairport.toml").unwrap();
    assert!(english.ios_plugin().contains("lairportTranslations: [String: [String: String]] = [:]\n"));
    assert!(english.android_plugin().contains("translations: Map<String, Map<String, String>> = mapOf()\n"));
    assert!(!english.info_plist_entries().contains_key("CFBundleLocalizations"));

    let slow = "Still sending. Keep this page open.";
    let config = with_language(
        english,
        "es",
        &[
            ("Home", "Inicio"),
            ("Help", "Ayuda \"$5\""),
            ("Back", "Atrás"),
            ("Close", ""),
            ("You're offline", "Sin conexión </script>"),
            (":app is not answering", ":app no\nresponde"),
            (slow, "#Enviando"),
            ("Only in a page", "Solo en una página"),
        ],
    );
    let config = with_language(config, "ar", &[("Home", "الرئيسية"), ("Try again", "أعد المحاولة")]);
    let config = with_language(config, "pt", &[("Home", "Início"), ("Back", "Voltar")]);
    let config = with_language(config, "pt_BR", &[("Home", "Começo")]);

    let ios = config.ios_plugin();
    let android = config.android_plugin();
    let swift = between(&ios, "lairportTranslations: [String: [String: String]] = [\n", "\n]\n");
    let kotlin = between(&android, "translations: Map<String, Map<String, String>> = mapOf(\n", "\n)\n");
    for (table, to, open, close, dollar) in [(swift, ": ", "[", "]", "$"), (kotlin, " to ", "mapOf(", ")", "\\$")] {
        let language = |tag: &str| between(table, &format!("    \"{tag}\"{to}{open}\n"), &format!("\n    {close},"));
        let has = |tag: &str, key: &str, text: &str| {
            assert!(language(tag).contains(&format!("\"{key}\"{to}\"{text}\",")), "{tag}: {key}\n{table}");
        };
        has("es", "Home", "Inicio");
        has("es", "Help", &format!("Ayuda \\\"{dollar}5\\\""));
        has("es", "Back", "Atrás");
        has("es", ":app is not answering", "Acme no responde");
        has("ar", "Home", "الرئيسية");
        has("ar", "Try again", "أعد المحاولة");
        // `pt-BR` first, and `pt` for what it lacks.
        has("pt-br", "Home", "Começo");
        has("pt-br", "Back", "Voltar");
        // Neither a page's own text nor an empty one.
        assert!(!table.contains("Only in a page") && !language("es").contains("Close"), "{table}");
    }
    // iOS mirrors the app for the language it chose, so the text takes the same one.
    assert!(ios.contains("Bundle.main.preferredLocalizations.first") && !ios.contains("Locale.preferredLanguages"));
    assert!(ios.contains("lairportText(link.title)") && ios.contains("lairportText(tab.title)"));
    assert!(android.contains("lairportText(link.title)") && android.contains("lairportText(tab.title)"));

    let page = config.offline_page();
    let script = between(&page, "window.lairportStrings = ", ";\n</script>");
    let (languages, fallback) = script.split_once("\n    })(").unwrap().1.split_once(") ?? ").unwrap();
    let languages: serde_json::Value = serde_json::from_str(languages).expect(languages);
    let fallback: serde_json::Value = serde_json::from_str(fallback).expect(fallback);
    assert_eq!((&fallback["lang"], &fallback["dir"]), (&json!("en"), &json!("ltr")));
    assert_eq!(languages["es"]["offline"]["title"], "Sin conexión </script>");
    assert_eq!(languages["es"]["busy"]["title"], "Acme no responde");
    assert_eq!(languages["es"]["try_again"], "Try again", "a missing text stays in English");
    assert_eq!((&languages["es"]["lang"], &languages["es"]["dir"]), (&json!("es"), &json!("ltr")));
    assert_eq!(languages["ar"]["try_again"], "أعد المحاولة");
    assert_eq!((&languages["ar"]["lang"], &languages["ar"]["dir"]), (&json!("ar"), &json!("rtl")));
    // It has none of the page's texts, so the page stays in English there.
    assert_eq!(languages.get("pt-br"), None);
    assert!(config.own_offline_page("<head></head>").contains(r"Sin conexión \u003c/script>"));

    // In a raw string of plugins.rs, which `"#` would end.
    assert!(config.plugins_rs().contains(&format!(r#"({{"es":{{"{slow}":"\u0023Enviando"}}}}) ?? {{}};"#)));

    let plist = config.info_plist_entries();
    assert_eq!(plist["CFBundleLocalizations"], json!(["ar", "en", "es", "pt", "pt-BR"]));
}

/// A text left out of the list in `src/texts.rs` would stay in English.
#[test]
fn every_text_of_the_app_can_be_translated() {
    let texts = regex::Regex::new(r#"lairportText\("([^"]+)"\)"#).unwrap();
    let literal = regex::Regex::new(
        r#"(?x)(?:accessibilityLabel\ =|\.title\ =|\btitle:|ContentDescription\ =|cancelLabel\ \?\?|okLabel\ \?\?
        |showBanner\(|showSnackbar\(\w+,|setMessage\(|tiveButton\(|\bButton\(|\bText\(|makeText\(\w+,|1,)\s*"[A-Z][^"]*""#,
    )
    .unwrap();
    let sources = |config: &Config| {
        [
            config.ios_plugin(),
            config.ios_screens(),
            config.android_plugin(),
            config.android_screens(),
            config.android_navigator(),
        ]
    };
    let english = with_screens("com.acme.app");
    let mut shown: Vec<String> = Vec::new();
    for source in sources(&english) {
        assert_eq!(literal.find(&source).map(|found| found.as_str()), None);
        shown.extend(texts.captures_iter(&source).map(|found| found[1].to_owned()));
    }
    assert!(shown.len() > 25, "{shown:?}");
    let page = english.offline_page();
    let strings: serde_json::Value =
        serde_json::from_str(between(&page, "window.lairportStrings = ", ";\n</script>")).unwrap();
    let of_the_page = ["/offline/title", "/offline/message", "/busy/title", "/busy/message", "/secure/title"]
        .into_iter()
        .chain(["/secure/message", "/failed/title", "/failed/message", "/try_again"])
        .map(|text| strings.pointer(text).unwrap().as_str().unwrap().replace("Acme", ":app"));
    shown.extend(of_the_page);
    let script = between(include_str!("../src/offline.js"), "const texts = {\n", "\n    };");
    let of_the_script: Vec<String> =
        script.lines().map(|line| line.split_once(": ").unwrap().1.trim_matches([',', '"', '\'']).to_owned()).collect();
    assert_eq!(of_the_script.len(), 3);

    for text in shown.iter().chain(&of_the_script) {
        let spanish = with_language(english.clone(), "es", &[(text, "Traducido")]);
        assert!(spanish.ios_plugin().contains("Traducido") && spanish.android_plugin().contains("Traducido"), "{text}");
        let in_pages = of_the_script.contains(text);
        assert_eq!(spanish.plugins_rs().contains("Traducido"), in_pages, "{text}");
    }
}

#[test]
fn a_minimum_version_an_app_store_id_and_a_next_url_are_checked() {
    let with = |app: &str, server: &str, ios: &str| {
        let source = MINIMAL.replace("\n[server]", &format!("version = \"1.4.0\"\n{app}\n\n[server]"));
        format!("{source}{server}\n\n[ios]\n{ios}\n")
    };
    let valid = with("minimum_version = \"1.4.0\"", "next_url = \"https://acme.io\"", "app_store_id = \"123456789\"");
    let config = Config::parse(&valid, "lairport.toml").unwrap();
    assert_eq!(config.app.minimum_version.as_deref(), Some("1.4.0"));
    assert_eq!(config.server.next_url.as_deref(), Some("https://acme.io"));
    assert_eq!(config.ios.app_store_id.as_deref(), Some("123456789"));

    // Versions compare as numbers, so 1.10.0 is newer than 1.4.0. Every problem shows at once.
    let error = errors(&with(
        "minimum_version = \"1.10.0\"",
        "next_url = \"https://ACME.com:443/\"",
        "app_store_id = \"id123456789\"",
    ));
    let help = |text: &str| Some(text.to_owned());
    assert_eq!(
        summary(&error),
        [
            (
                "app.minimum_version".into(),
                Some(5),
                "`1.10.0` is newer than `app.version`, so no app could open your pages".into(),
                help("set `minimum_version` to `1.4.0` or lower")
            ),
            (
                "server.next_url".into(),
                Some(9),
                "`next_url` has the same address as `url`".into(),
                help("remove `next_url`, or set it to the new address")
            ),
            (
                "ios.app_store_id".into(),
                Some(12),
                "`id123456789` is not an App Store ID".into(),
                help("use only the digits, such as `123456789`, from App Information in App Store Connect")
            ),
        ]
    );

    let first = |source: &str| {
        let error = errors(source);
        assert_eq!(error.issues().len(), 1, "{source}");
        let (path, _, message, help) = summary(&error).remove(0);
        (path, message, help.unwrap())
    };
    assert_eq!(
        first(&with("minimum_version = \"1.4\"", "", "")),
        (
            "app.minimum_version".into(),
            "`1.4` is not a version".into(),
            "use three numbers, such as `1.2.0`".to_owned()
        )
    );
    for (url, message, fix) in [
        ("acme", "`acme` is not a URL: relative URL without a base", "use the full address, such as `https://acme.io`"),
        ("http://acme.io", "`http://acme.io` must use https", "use an https URL, such as `https://acme.io`"),
        (
            "https://acme.io/app",
            "`server.next_url` must be an origin, without a path",
            "set `next_url = \"https://acme.io\"`",
        ),
        (
            "https://meir:s3cret@acme.io",
            "`server.next_url` cannot hold a user name or password",
            "use the bare origin, such as `https://acme.com`; everything in lairport.toml ships inside the app",
        ),
    ] {
        let found = first(&with("", &format!("next_url = \"{url}\""), ""));
        assert_eq!(found, ("server.next_url".into(), message.into(), fix.to_owned()));
    }
}

/// An app keeps its tabs, native calls and native screens when its site moves to another domain.
#[test]
fn both_addresses_of_a_site_that_moves_are_the_apps_own() {
    let moving = format!("{MINIMAL}allowed_hosts = [\"auth.acme.com\"]\nnext_url = \"https://Acme.io/\"\n");
    let config = Config::parse(&moving, "lairport.toml").unwrap();
    let origins = config.native_origins();
    assert_eq!(origins, ["https://acme.com/*", "https://acme.io/*"]);
    assert_eq!(config.capabilities("mobile", &origins, PHONES)[0]["remote"]["urls"], json!(origins));
    for file in config.generated_files(&[]) {
        if matches!(file.path.as_str(), "capabilities/mobile.json" | "capabilities/desktop.json") {
            assert!(file.contents.contains("https://acme.io/*"), "{}", file.path);
        }
    }

    let plugins = config.plugins_rs();
    assert!(plugins.contains(r#"const HOSTS: &[&str] = &["acme.com", "acme.io", "auth.acme.com"];"#), "{plugins}");
    assert!(plugins.contains(r#"const ORIGINS: &[&str] = &["https://acme.com", "https://acme.io"];"#), "{plugins}");
    let settings = &config.path_configuration()["settings"];
    assert_eq!(settings["allowed_hosts"], json!(["acme.com", "acme.io", "auth.acme.com"]));

    let ios = config.ios_plugin();
    assert!(
        ios.contains(r#"private let serverAddresses: [String] = ["https://acme.com", "https://acme.io"]"#),
        "{ios}"
    );
    let on_server = between(&ios, "    private func onServer(", "\n    }\n");
    assert!(on_server.contains("return sameServer(origin(url), server)"), "{on_server}");
    let android = config.android_plugin();
    assert!(android.contains(r#"private val serverAddresses = listOf("https://acme.com", "https://acme.io")"#));
    assert!(android.contains("url != null && sameServer(origin(url), appOrigin)"), "{android}");

    // The app opens on the old address, and the site sends it to the new one.
    for (code, reopens) in [
        (&ios, "if sameServer(origin(first), origin(page)) {"),
        (&android, "if (sameServer(origin(url), origin(saved))) {"),
    ] {
        assert!(code.contains(reopens), "{reopens}");
    }
    let rules = between(&ios, "    private func fetchRules(", "\n    }\n");
    assert!(rules.contains("let server = sameServer(current, rulesServer) ? rulesServer! : current"), "{rules}");
    let rules = between(&android, "    private fun fetchRules(", "\n    }\n");
    assert!(rules.contains("val server = rulesServer?.takeIf { sameServer(current, it) } ?: current"), "{rules}");

    // A page saved offline from the new address is found by the old one, which the app opens.
    for (code, start, address) in [
        (
            &ios,
            "    private func savedPageFile(",
            "[serverAddresses, pickedAddresses].first { $0.contains(server) }?.first ?? server",
        ),
        (
            &android,
            "    private fun savedPageFile(",
            "listOf(serverAddresses, pickedAddresses).firstOrNull { server in it }?.first() ?: server",
        ),
    ] {
        let file = between(code, start, "\n    }\n");
        assert!(
            file.contains(&format!("let address = {address}")) || file.contains(&format!("val address = {address}"))
        );
        assert!(file.contains("let page = address + ") || file.contains("val page = address + "), "{file}");
        assert!(file.contains("Data(page.utf8)") || file.contains("digest(page.toByteArray())"), "{file}");
    }

    // Without the key, only `server.url` is.
    let config = Config::parse(MINIMAL, "lairport.toml").unwrap();
    assert_eq!(config.native_origins(), ["https://acme.com/*"]);
    assert!(config.ios_plugin().contains(r#"serverAddresses: [String] = ["https://acme.com"]"#));
}

/// A profile can't remove a key, so the file's `next_url` goes with the `url` that it belongs to.
#[test]
fn a_profile_on_another_server_leaves_next_url_out() {
    let source = format!(
        r#"{MINIMAL}next_url = "https://acme.io"

[profiles.qa]
server.url = "https://acme.io"

[profiles.staging]
server.url = "https://staging.acme.com"

[profiles.moving]
server.url = "https://staging.acme.com"
server.next_url = "https://staging.acme.io"

[profiles.beta]
app.name = "Beta"
"#
    );
    Config::parse_all(&source, "lairport.toml").unwrap();
    for (profile, origins) in [
        ("qa", &["https://acme.io/*"][..]),
        ("staging", &["https://staging.acme.com/*"]),
        ("moving", &["https://staging.acme.com/*", "https://staging.acme.io/*"]),
        ("beta", &["https://acme.com/*", "https://acme.io/*"]),
    ] {
        let config = Config::parse_profile(&source, "lairport.toml", Some(profile)).unwrap();
        assert_eq!(config.native_origins(), origins, "{profile}");
    }
}

#[test]
fn an_automation_can_build_for_some_paths_only() {
    let automation = |keys: &str| {
        format!(
            "{MINIMAL}\n[cloud]\nrepo = \"acme/notes\"\n\n[[cloud.automations]]\nname = \"QA\"\nbranch = \"main\"\n{keys}\n"
        )
    };
    let written = |keys: &str| {
        let cloud = Config::parse(&automation(keys), "lairport.toml").unwrap().cloud.unwrap();
        toml::to_string(&cloud.automations[0]).unwrap()
    };
    // `paths = []` clears the dashboard's paths, and a file without the key leaves them alone.
    assert!(!written("").contains("paths"), "{}", written(""));
    assert!(written("paths = []").contains("paths = []\n"), "{}", written("paths = []"));
    let both = written("paths = [\"apps/native/**\", \"lairport.toml\"]\nignore_paths = [\"**/a..b.md\"]");
    assert!(both.contains(r#"paths = ["apps/native/**", "lairport.toml"]"#), "{both}");
    assert!(both.contains(r#"ignore_paths = ["**/a..b.md"]"#), "{both}");

    let error = errors(&automation(
        "paths = [\"lairport.toml\", \"\", \"/apps/native/**\"]\nignore_paths = [\"apps/../docs/**\"]",
    ));
    let help = Some("write it from the repository's root, such as `apps/native/**`".to_owned());
    let problem = |at: &str, line: usize, pattern: &str| {
        let message = format!("`{pattern}` is not a path in the repository");
        (format!("cloud.automations[0].{at}"), Some(line), message, help.clone())
    };
    assert_eq!(
        summary(&error),
        [
            problem("paths[1]", 14, ""),
            problem("paths[2]", 14, "/apps/native/**"),
            problem("ignore_paths[0]", 15, "apps/../docs/**"),
        ]
    );
}

/// Lairport Cloud refuses more, with `checkPaths` in `cloud/api/src/paths.ts`.
#[test]
fn an_automation_takes_as_many_paths_as_lairport_cloud() {
    let automation = |key: &str, patterns: &[String]| {
        format!(
            "{MINIMAL}\n[cloud]\nrepo = \"acme/notes\"\n\n[[cloud.automations]]\nname = \"QA\"\nbranch = \"main\"\n{key} = {patterns:?}\n"
        )
    };
    let help = Some("use a pattern for a whole folder, such as `apps/native/**`".to_owned());
    let schema = lairport_config::json_schema();
    for key in ["paths", "ignore_paths"] {
        assert_eq!(schema["$defs"]["Automation"]["properties"][key]["maxItems"], 100, "{key}");
        let refused = |patterns: &[String], message: &str| {
            let error = errors(&automation(key, patterns));
            let at = format!("cloud.automations[0].{key}");
            assert_eq!(summary(&error), [(at, Some(14), message.to_owned(), help.clone())]);
        };
        let mut patterns: Vec<String> = (0..100).map(|number| format!("docs/{number}.md")).collect();
        Config::parse(&automation(key, &patterns), "lairport.toml").unwrap();
        patterns.push("docs/100.md".to_owned());
        refused(&patterns, &format!("`{key}` has 101 patterns, and Lairport Cloud takes up to 100"));

        // As JavaScript counts them there: an emoji is two.
        let long = [format!("docs/{}", "a".repeat(4_995)), format!("{}aa", "\u{1F600}".repeat(2_499))];
        Config::parse(&automation(key, &long), "lairport.toml").unwrap();
        let longer = [long[0].clone(), format!("{}a", long[1])];
        refused(
            &longer,
            &format!("the patterns of `{key}` have 10001 characters together, and Lairport Cloud takes up to 10000"),
        );
    }
}

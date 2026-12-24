//! The key that signs the desktop app's updates, and the files that tell installed apps about the
//! newest version. The app gets the public key from `lairport.toml`; the private one stays outside
//! the repository.

use std::path::{Path, PathBuf};

use base64::Engine;
use lairport_config::Config;
use miette::{Result, miette};
use serde_json::{Map, Value, json};
use url::Url;

use crate::commands::credentials::{home, restrict};
use crate::project::{Project, cannot_read, cannot_write, write_atomic};
use crate::{source, tauri, ui};

/// The variable Tauri reads the private key from: the key itself, or the path of its file.
pub const KEY_ENV: &str = "TAURI_SIGNING_PRIVATE_KEY";
const PASSWORD_ENV: &str = "TAURI_SIGNING_PRIVATE_KEY_PASSWORD";

/// Where the app's private key lives, with the public one beside it in `<app.id>.key.pub`.
fn key_file(app_id: &str) -> Result<PathBuf> {
    Ok(home()?.join(".lairport").join("updater").join(format!("{app_id}.key")))
}

fn public_file(key: &Path) -> PathBuf {
    // Not `with_extension`, which would replace `.key`.
    PathBuf::from(format!("{}.pub", key.display()))
}

/// The private key's path as messages show it: `~/.lairport/updater/<app.id>.key`.
pub fn shown(app_id: &str) -> String {
    format!("~/.lairport/updater/{app_id}.key")
}

/// Whether this machine can sign the app's updates.
pub fn has_private_key(app_id: &str) -> Result<bool> {
    Ok(key_in_environment() || key_file(app_id)?.exists())
}

fn key_in_environment() -> bool {
    std::env::var_os(KEY_ENV).is_some_and(|key| !key.is_empty())
}

/// The public half of the key this machine already has for the app, if any.
pub fn public_key(app_id: &str) -> Result<Option<String>> {
    let key = key_file(app_id)?;
    let public = public_file(&key);
    let shown = shown(app_id);
    let (found, missing) = match (key.exists(), public.exists()) {
        (false, false) => return Ok(None),
        (true, true) => {
            let text = std::fs::read_to_string(&public).map_err(cannot_read(&public))?;
            return Ok(Some(text.trim().to_owned()));
        }
        (true, false) => (shown.clone(), format!("{shown}.pub")),
        (false, true) => (format!("{shown}.pub"), shown),
    };
    Err(miette!(
        code = "install::incomplete_updater_key",
        help = format!(
            "restore {missing} from a backup, or, if nobody has installed the desktop app yet, move {found} away, \
             then run `lairport install updater` again"
        ),
        "{app_id} has {found} but not {missing}"
    ))
}

/// Makes the app's key pair with Tauri's signer, which never replaces a file, and returns the public
/// key.
pub fn make_key(project: &Project, app_id: &str) -> Result<String> {
    tauri::ensure(project)?;
    let key = key_file(app_id)?;
    let dir = key.parent().expect("the key is inside a folder");
    std::fs::create_dir_all(dir).map_err(cannot_write(dir))?;
    restrict(dir, 0o700)?;
    let path = key.display().to_string();
    // With --ci and no password, the signer doesn't ask for one.
    let mut signer = tauri::process(project, "tauri", &["signer", "generate", "--ci", "--write-keys", &path]);
    signer.quiet = true;
    signer.run(project)?;
    restrict(&key, 0o600)?;
    public_key(app_id)?.ok_or_else(|| {
        miette!(
            code = "install::no_updater_key",
            help = "run `lairport doctor desktop` to check the Tauri CLI, then run `lairport install updater` again",
            "Tauri's signer ended without writing {}",
            shown(app_id)
        )
    })
}

/// Stops a release build whose updates come over plain http: the plugin refuses the address, and the
/// app stops when it opens.
pub fn check_url(project: &Project, config: &Config) -> Result<()> {
    let url = config.updater_url();
    if !config.plugins.updater || !url.starts_with("http:") {
        return Ok(());
    }
    Err(miette!(
        code = "build::insecure_updater_url",
        help = format!(
            "set `updater.url` or `server.url` in {} to an https address, or pass --debug for a test build",
            project.config_file()
        ),
        "the updater would look for updates at {url}, and a release build of the app only starts with an https address"
    ))
}

/// What Tauri needs in its environment to sign the update files: nothing when `KEY_ENV` is set, or
/// else the key `lairport install updater` made, which has no password.
pub fn signing_env(project: &Project, config: &Config) -> Result<Vec<(String, String)>> {
    if key_in_environment() {
        return Ok(Vec::new());
    }
    // A profile can have an app.id of its own, and the key is made for the file's.
    for id in [config.app.id.clone(), project.config()?.app.id] {
        let key = key_file(&id)?;
        if !key.exists() {
            continue;
        }
        let public = std::fs::read_to_string(public_file(&key)).ok();
        if public.is_some_and(|public| Some(public.trim()) != config.updater.public_key.as_deref().map(str::trim)) {
            return Err(miette!(
                code = "build::wrong_updater_key",
                help = format!(
                    "restore the private key of `updater.public_key`, or, if nobody has installed the desktop app \
                     yet, set `updater.public_key` in {} to the text in {}.pub",
                    project.config_file(),
                    shown(&id)
                ),
                "{} is not the private key of `updater.public_key`, so installed apps would refuse this update",
                shown(&id)
            ));
        }
        let mut env = vec![(KEY_ENV.to_owned(), key.display().to_string())];
        if std::env::var_os(PASSWORD_ENV).is_none() {
            env.push((PASSWORD_ENV.to_owned(), String::new()));
        }
        return Ok(env);
    }
    Err(miette!(
        code = "build::no_updater_key",
        help = format!(
            "set {KEY_ENV}, or copy {} from the machine where you ran `lairport install updater`",
            shown(&config.app.id)
        ),
        "the updater needs its private key to sign this build"
    ))
}

/// Whether Tauri makes and signs update files with these arguments: not without bundles or
/// signatures, nor when a `--config` turns them off, as Lairport Cloud's does. Tauri runs in `dir`,
/// where the path of a config file starts.
pub fn makes_update_files(tauri_args: &[String], dir: &Path) -> bool {
    if tauri_args.iter().any(|arg| arg == "--no-sign" || arg == "--no-bundle") {
        return false;
    }
    let configs = tauri_args.iter().enumerate().filter_map(|(index, arg)| match arg.as_str() {
        "--config" | "-c" => tauri_args.get(index + 1).map(String::as_str),
        arg => arg.strip_prefix("--config="),
    });
    // The last one wins, as in Tauri.
    configs.filter_map(|config| update_files_setting(config, dir)).next_back() != Some(false)
}

/// What a `--config` value says about update files, if anything: JSON, or the path of a JSON, JSON5 or
/// TOML file. Tauri reports one it can't read.
fn update_files_setting(config: &str, dir: &Path) -> Option<bool> {
    let text = match config.starts_with('{') {
        true => config.to_owned(),
        false => std::fs::read_to_string(dir.join(config)).ok()?,
    };
    let parsed = match Path::new(config).extension().is_some_and(|ext| ext == "toml") {
        true => toml::from_str::<Value>(&text).ok()?,
        false => match serde_json::from_str::<Value>(&text) {
            Ok(json) => json,
            Err(_) => return json5_setting(&text),
        },
    };
    // The other values, such as "v1Compatible", turn them on.
    parsed.pointer("/bundle/createUpdaterArtifacts").map(|setting| *setting != Value::Bool(false))
}

/// The same setting in JSON5, found by its name, which no other Tauri setting has.
fn json5_setting(text: &str) -> Option<bool> {
    let code = source::without_comments(text, b"\"'");
    let (_, after) = code.split_once("createUpdaterArtifacts")?;
    let setting = after.trim_start_matches(['"', '\'']).trim_start().strip_prefix(':')?;
    Some(!setting.trim_start().starts_with("false"))
}

/// The files that publish an update.
#[derive(Debug, Default, PartialEq)]
pub struct Update {
    /// `<target>-<arch>.json`, which installed apps ask for. One for each chip the build runs on.
    pub descriptions: Vec<PathBuf>,
    /// The descriptions, then the signed files they point to, each with the address apps ask for it.
    uploads: Vec<(PathBuf, String)>,
}

/// Writes `<target>-<arch>.json` in `dir`, beside the installers, from the `signatures` this build
/// made. `target` is the Rust target passed on to Tauri, if any.
pub fn describe(config: &Config, dir: &Path, signatures: &[PathBuf], target: Option<&str>) -> Result<Update> {
    let system = system(target);
    let mut packages: Vec<(&str, PathBuf, String)> = Vec::new();
    for (ending, installer) in INSTALLERS {
        let ending = format!("{ending}.sig");
        let Some(file) = signatures.iter().find(|path| path.to_string_lossy().ends_with(&ending)) else { continue };
        let signature = std::fs::read_to_string(file).map_err(cannot_read(file))?.trim().to_owned();
        let mut package = file.with_extension("");
        if installer == "app" {
            // Tauri gives the Mac's file the same name for each version and chip, so in one folder the
            // next one would replace it.
            let chip = target.map_or(std::env::consts::ARCH, |target| target.split('-').next().unwrap_or(target));
            let name = format!("{}_{}_{chip}{}", config.app.name, config.app.version, ".app.tar.gz");
            let named = package.with_file_name(name.replace(['/', ':'], "-"));
            std::fs::copy(&package, &named).map_err(cannot_write(&named))?;
            package = named;
        }
        packages.push((installer, package, signature));
    }
    let Some((_, _, signature)) = packages.first() else { return Ok(Update::default()) };
    if !names_its_version(signature) {
        ui::warn(
            "This Tauri CLI doesn't put the version in an update's signature, so installed apps refuse this update. Update @tauri-apps/cli to 2.13 or later, then build again.",
        );
    }
    let mut descriptions = Vec::new();
    let (mut uploads, mut downloads) = (Vec::new(), Vec::new());
    for arch in arches(target) {
        let mut platforms = Map::new();
        for (index, (installer, package, signature)) in packages.iter().enumerate() {
            let name = package.file_name().unwrap_or_default().to_string_lossy();
            let url = address(config, system, arch, &name);
            let entry = json!({ "signature": signature, "url": url });
            // A universal Mac app is one file for both chips.
            let download = (package.clone(), url);
            if !downloads.contains(&download) {
                downloads.push(download);
            }
            // An app asks for its own kind of installer first, and then for the platform's.
            if index == 0 {
                platforms.insert(format!("{system}-{arch}"), entry.clone());
            }
            platforms.insert(format!("{system}-{arch}-{installer}"), entry);
        }
        let description = json!({ "version": config.app.version, "platforms": platforms });
        let path = dir.join(format!("{system}-{arch}.json"));
        write_atomic(&path, format!("{description:#}\n")).map_err(cannot_write(&path))?;
        uploads.push((path.clone(), asked(config, system, arch)));
        descriptions.push(path);
    }
    uploads.append(&mut downloads);
    Ok(Update { descriptions, uploads })
}

/// The files Tauri signs for updates, with its updater's name for each. The first one a build has is
/// the platform's own.
const INSTALLERS: [(&str, &str); 6] = [
    (".AppImage", "appimage"),
    (".deb", "deb"),
    (".rpm", "rpm"),
    (".app.tar.gz", "app"),
    (".exe", "nsis"),
    (".msi", "msi"),
];

/// The updater's name for the system a build is for.
fn system(target: Option<&str>) -> &'static str {
    let target = target.unwrap_or(std::env::consts::OS);
    if target.contains("windows") {
        "windows"
    } else if target.contains("apple") || target == "macos" {
        "darwin"
    } else {
        "linux"
    }
}

/// The updater's names for the chips a build runs on.
fn arches(target: Option<&str>) -> Vec<&str> {
    match target.map_or(std::env::consts::ARCH, |target| target.split('-').next().unwrap_or(target)) {
        "universal" => vec!["aarch64", "x86_64"],
        "x86" | "i586" => vec!["i686"],
        arch if arch.starts_with("arm") || arch.starts_with("thumb") => vec!["armv7"],
        arch if arch.starts_with("riscv64") => vec!["riscv64"],
        arch => vec![arch],
    }
}

/// The address apps ask for updates. A variable that only the installed app knows, such as its
/// version, stays.
fn asked(config: &Config, system: &str, arch: &str) -> String {
    config.updater_url().replace("{{target}}", system).replace("{{arch}}", arch)
}

/// Where apps download the file `name`: in the folder they ask for updates.
fn address(config: &Config, system: &str, arch: &str, name: &str) -> String {
    // An address that differs for each app, such as by its version, names no one folder.
    let mut url = Some(asked(config, system, arch))
        .filter(|url| !url.contains("{{"))
        .and_then(|url| Url::parse(&url).ok())
        .or_else(|| Url::parse(&format!("{}/updates/", config.server.url.trim_end_matches('/'))).ok())
        .expect("lairport.toml's server.url is an address");
    url.set_query(None);
    url.set_fragment(None);
    if let Ok(mut path) = url.path_segments_mut() {
        path.pop().push(name);
    }
    url.into()
}

/// Whether a signature holds the version it was made for, which the app compares with the
/// description's.
fn names_its_version(signature: &str) -> bool {
    base64::engine::general_purpose::STANDARD
        .decode(signature)
        .is_ok_and(|text| String::from_utf8_lossy(&text).contains("\tversion:"))
}

/// Says how to publish the update, and names its files.
pub fn say_how_to_publish(project: &Project, config: &Config, update: &Update) {
    ui::err_line("");
    ui::info(how_to_publish(config, &project.server_path("public/updates")));
    for (file, address) in &update.uploads {
        ui::err_line(format_args!("  {}", ui::cyan(ui::relative(file, &project.root))));
        if config.updater.url.is_some() {
            ui::err_line(format_args!("    {address}"));
        }
    }
    if shares_an_address(config) {
        ui::warn(
            "`updater.url` is the same for more than one system or chip, and each .json file names only one. Join the `platforms` of all your builds in one file at that address. If nobody has installed the desktop app yet, you may add `{{target}}` and `{{arch}}` to `updater.url` instead.",
        );
    }
}

/// The sentence before the files to publish. `public` is the server's folder for updates.
fn how_to_publish(config: &Config, public: &str) -> String {
    match &config.updater.url {
        None => format!("To publish this update, copy these files to {public}/ and deploy your server:"),
        Some(_) if asked(config, "", "").contains("{{") => format!(
            "To publish this update, upload each .json file to the address below it, once for each value of the variable that is left there: only the installed app knows it. Copy the other files to {public}/ on the server at {}, where apps download them:",
            config.server.url
        ),
        Some(_) => "To publish this update, upload each file to the address below it:".to_owned(),
    }
}

/// Whether apps for different systems or chips ask for the same address.
fn shares_an_address(config: &Config) -> bool {
    let url = config.updater_url();
    !url.contains("{{target}}") || !url.contains("{{arch}}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(more: &str) -> Config {
        let text = format!(
            "[app]\nid = \"com.acme.app\"\nname = \"Acme App\"\nversion = \"1.2.0\"\n\n[server]\nurl = \"https://acme.com\"\n\n[plugins]\nupdater = true\n\n[updater]\npublic_key = \"a2V5\"\n{more}"
        );
        Config::parse(&text, "lairport.toml").unwrap()
    }

    fn signed(dir: &Path, name: &str) -> PathBuf {
        std::fs::write(dir.join(name), name).unwrap();
        let signature = dir.join(format!("{name}.sig"));
        std::fs::write(&signature, format!("signature of {name}\n")).unwrap();
        signature
    }

    fn read(path: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn the_update_file_names_one_platform() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let signatures = [signed(dir, "Acme App_1.2.0_amd64.deb"), signed(dir, "Acme App_1.2.0_amd64.AppImage")];
        let update = describe(&config(""), dir, &signatures, Some("x86_64-unknown-linux-gnu")).unwrap();
        assert_eq!(update.descriptions, [dir.join("linux-x86_64.json")]);
        let appimage = json!({
            "signature": "signature of Acme App_1.2.0_amd64.AppImage",
            "url": "https://acme.com/updates/Acme%20App_1.2.0_amd64.AppImage",
        });
        let deb = json!({
            "signature": "signature of Acme App_1.2.0_amd64.deb",
            "url": "https://acme.com/updates/Acme%20App_1.2.0_amd64.deb",
        });
        assert_eq!(
            read(&update.descriptions[0]),
            json!({ "version": "1.2.0", "platforms": {
                "linux-x86_64": appimage, "linux-x86_64-appimage": appimage, "linux-x86_64-deb": deb,
            } })
        );

        // A universal Mac app is for both chips, each with a file of its own.
        let signatures = [signed(dir, "Acme App.app.tar.gz")];
        let update = describe(&config(""), dir, &signatures, Some("universal-apple-darwin")).unwrap();
        assert_eq!(update.descriptions, [dir.join("darwin-aarch64.json"), dir.join("darwin-x86_64.json")]);
        let package = dir.join("Acme App_1.2.0_universal.app.tar.gz");
        assert!(package.exists());
        let at = |name: &str| format!("https://acme.com/updates/{name}");
        assert_eq!(
            update.uploads,
            [
                (dir.join("darwin-aarch64.json"), at("darwin-aarch64.json")),
                (dir.join("darwin-x86_64.json"), at("darwin-x86_64.json")),
                (package, at("Acme%20App_1.2.0_universal.app.tar.gz")),
            ]
        );
        let platforms = read(&update.descriptions[1])["platforms"].clone();
        assert_eq!(platforms.as_object().unwrap().keys().collect::<Vec<_>>(), ["darwin-x86_64", "darwin-x86_64-app"]);

        assert_eq!(describe(&config(""), dir, &[], None).unwrap(), Update::default());
    }

    #[test]
    fn an_update_downloads_from_the_folder_apps_ask() {
        let at = |url: &str| address(&config(&format!("url = \"{url}\"\n")), "windows", "x86_64", "Acme 1.exe");
        assert_eq!(
            at("https://dl.acme.com/{{target}}/{{arch}}/latest.json?a=1"),
            "https://dl.acme.com/windows/x86_64/Acme%201.exe"
        );
        assert_eq!(at("https://acme.com/up/{{current_version}}/latest.json"), "https://acme.com/updates/Acme%201.exe");
    }

    #[test]
    fn each_file_goes_to_the_address_apps_ask() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let signatures = [signed(dir, "Acme.deb")];
        let publish = |url: &str| {
            let config = config(&format!("url = \"{url}\"\n"));
            let update = describe(&config, dir, &signatures, Some("x86_64-unknown-linux-gnu")).unwrap();
            let addresses: Vec<String> = update.uploads.into_iter().map(|(_, address)| address).collect();
            (addresses, how_to_publish(&config, "public/updates"), shares_an_address(&config))
        };
        let (addresses, how, shared) = publish("https://dl.acme.com/{{target}}/{{arch}}/latest.json");
        assert_eq!(
            addresses,
            ["https://dl.acme.com/linux/x86_64/latest.json", "https://dl.acme.com/linux/x86_64/Acme.deb"]
        );
        assert!(how.contains("upload each file to the address below it") && !shared, "{how}");

        // One address for every platform.
        let (addresses, _, shared) = publish("https://dl.acme.com/latest.json");
        assert_eq!(addresses, ["https://dl.acme.com/latest.json", "https://dl.acme.com/Acme.deb"]);
        assert!(shared);

        // Only the installed app knows its version, so the installer goes to the server.
        let (addresses, how, _) = publish("https://dl.acme.com/{{current_version}}/{{target}}-{{arch}}.json");
        assert_eq!(
            addresses,
            ["https://dl.acme.com/{{current_version}}/linux-x86_64.json", "https://acme.com/updates/Acme.deb"]
        );
        assert!(how.contains("Copy the other files to public/updates/ on the server at https://acme.com"), "{how}");
    }

    #[test]
    fn update_files_are_off_when_a_config_file_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let makes = |name: &str, text: &str| {
            std::fs::write(dir.path().join(name), text).unwrap();
            makes_update_files(&["--config".to_owned(), name.to_owned()], dir.path())
        };
        assert!(!makes("ci.conf.json", r#"{"bundle":{"createUpdaterArtifacts":false}}"#));
        assert!(makes("ci.conf.json", r#"{"bundle":{"createUpdaterArtifacts":"v1Compatible"}}"#));
        assert!(!makes("ci.toml", "[bundle]\ncreateUpdaterArtifacts = false\n"));
        assert!(makes("ci.toml", "[bundle]\nactive = true\n"));
        // Tauri reads JSON5 in a .json file too.
        for name in ["ci.json5", "ci.json"] {
            assert!(!makes(name, "{ bundle: { createUpdaterArtifacts: false, }, } // No key here.\n"));
            assert!(!makes(name, "{ 'bundle': { 'createUpdaterArtifacts': false } }"));
            assert!(makes(name, "{ bundle: { /* createUpdaterArtifacts: false */ active: true } }"));
        }
        assert!(makes_update_files(&["--config".to_owned(), "missing.json".to_owned()], dir.path()));
    }

    #[test]
    fn update_files_are_off_when_the_arguments_say_so() {
        let makes = |args: &[&str]| {
            makes_update_files(&args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>(), Path::new("."))
        };
        let off = r#"{"bundle":{"createUpdaterArtifacts":false}}"#;
        assert!(makes(&[]) && makes(&["--bundles", "deb", "--config", r#"{"bundle":{}}"#]));
        assert!(!makes(&["--config", off]) && !makes(&["-c", off]) && !makes(&[&format!("--config={off}")]));
        assert!(!makes(&["--config", off, "--config", r#"{"bundle":{}}"#]));
        assert!(makes(&["--config", off, "--config", r#"{"bundle":{"createUpdaterArtifacts":true}}"#]));
        assert!(!makes(&["--no-sign"]) && !makes(&["--no-bundle"]));
    }

    #[test]
    fn a_signature_names_its_version_or_not() {
        let encode = |text: &str| base64::engine::general_purpose::STANDARD.encode(text);
        assert!(names_its_version(&encode("trusted comment: timestamp:1\tfile:a.deb\tversion:1.2.0\n")));
        assert!(!names_its_version(&encode("trusted comment: timestamp:1\tfile:a.deb\n")));
    }
}

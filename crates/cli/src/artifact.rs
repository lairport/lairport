//! The finished phone builds in `target/lairport/builds`, each with a record of what it is.
//! `build` keeps them there and `submit` picks from them, since a file alone doesn't say which
//! profile or server it was built for.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use miette::{Report, Result, miette};
use plist::{Dictionary, Value};
use serde::{Deserialize, Serialize};

use crate::cloud::sha256;
use crate::project::{Project, cannot_read, local_url, write_atomic};
use crate::ui;

/// Where finished phone builds go, relative to the project root, as `<profile>/<version>-<build>/`.
pub const BUILDS_DIR: &str = "target/lairport/builds";
/// The records of the builds beside it: a list, as one version can have an .aab, .apk, and .ipa.
const RECORDS_FILE: &str = "lairport-build.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildRecord {
    /// The file's name, in the record's own folder.
    pub file: String,
    pub sha256: String,
    /// `android` or `ios`.
    pub platform: String,
    pub app_id: String,
    pub profile: String,
    pub server_url: String,
    pub version: String,
    pub build: u32,
    /// Whether a store may get it: signed, not --debug, not a development build, and a public
    /// server.url.
    pub store: bool,
    /// The commit that was checked out, when the project is a Git checkout.
    pub commit: Option<String>,
    /// Whether the app had changes that weren't in that commit. Records from before 0.14 don't say.
    #[serde(default)]
    pub dirty: bool,
}

impl BuildRecord {
    /// The record beside `file`, when it has one.
    pub fn beside(file: &Path) -> Option<Self> {
        let name = file.file_name()?.to_str()?;
        records(file.parent()?).into_iter().find(|record| record.file == name)
    }
}

/// Copies the finished builds in `outputs` to their folder, with `record` completed for each, and
/// returns the folder. The originals stay where Gradle and Xcode wrote them. A build that is not for
/// the stores never replaces a store build of the same name: it is kept beside it as
/// `<name>-not-for-stores`.
pub fn keep(project: &Project, outputs: &[&PathBuf], record: &BuildRecord) -> Result<PathBuf> {
    let dir = project.path(&format!("{BUILDS_DIR}/{}/{}-{}", record.profile, record.version, record.build));
    let mut kept = records(&dir);
    let copied = outputs.iter().try_for_each(|output| {
        let mut file = output.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if !record.store && kept.iter().any(|other| other.store && other.file == file) {
            let part = |part: Option<&std::ffi::OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
            file = format!("{}-not-for-stores.{}", part(output.file_stem()), part(output.extension()));
        }
        std::fs::create_dir_all(&dir)?;
        // Not fs::copy, which keeps the original's time on some systems: `builds` sorts by it.
        write_atomic(&dir.join(&file), std::fs::read(output)?)?;
        kept.retain(|other| other.file != file);
        kept.push(BuildRecord { sha256: sha256(output)?, file, ..record.clone() });
        Ok(())
    });
    copied.and_then(|()| write_atomic(&dir.join(RECORDS_FILE), serde_json::to_string_pretty(&kept)? + "\n")).map_err(
        |error: std::io::Error| {
            miette!(
                code = "build::cannot_keep",
                help = format!(
                    "check that the disk has room and that you can write to {BUILDS_DIR}, then build again; \
                     `lairport submit` picks from that folder"
                ),
                "cannot copy the finished build to {}: {error}",
                ui::relative(&dir, &project.root)
            )
        },
    )?;
    Ok(dir)
}

/// The kept builds of `profile` with this extension, newest first.
pub fn builds(project: &Project, profile: &str, extension: &str) -> Vec<(PathBuf, BuildRecord)> {
    let dirs = std::fs::read_dir(project.path(BUILDS_DIR).join(profile)).into_iter().flatten().flatten();
    let mut found: Vec<(SystemTime, PathBuf, BuildRecord)> = dirs
        .flat_map(|dir| records(&dir.path()).into_iter().map(move |record| (dir.path().join(&record.file), record)))
        .filter(|(path, _)| path.extension().is_some_and(|ext| ext == extension))
        .filter_map(|(path, record)| Some((path.metadata().ok()?.modified().ok()?, path, record)))
        .collect();
    found.sort_by_key(|(modified, ..)| std::cmp::Reverse(*modified));
    found.into_iter().map(|(_, path, record)| (path, record)).collect()
}

/// Writes a record beside an .aab that Lairport Cloud built. What the cloud chose for it, such as its
/// build number and what a dashboard profile changes, is read from the .aab itself. One that doesn't
/// say gets no record. `git` is the cloud's answer about the commit.
pub fn record_cloud_aab(path: &Path, profile: &str, git: &serde_json::Value, signed: bool) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new(""));
    let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let before = records(dir);
    let mut kept = before.clone();
    kept.retain(|other| other.file != file);
    if let Some(app) = read_aab(path) {
        let store =
            signed && !app.picks_server && !local_url(&app.server_url) && !crate::tunnel::is_quick(&app.server_url);
        kept.push(BuildRecord {
            sha256: sha256(path)?,
            file,
            platform: "android".into(),
            app_id: app.id,
            profile: profile.to_owned(),
            server_url: app.server_url,
            version: app.version,
            build: app.build,
            store,
            commit: git["sha"].as_str().map(str::to_owned),
            dirty: git["dirty"] == true,
        });
    }
    if kept == before {
        return Ok(());
    }
    write_atomic(&dir.join(RECORDS_FILE), serde_json::to_string_pretty(&kept)? + "\n")
}

/// What an .aab says about itself.
#[derive(Debug, PartialEq, Eq)]
struct Aab {
    id: String,
    version: String,
    build: u32,
    server_url: String,
    /// Whether it is a development build, which picks its server on the phone.
    picks_server: bool,
}

/// Reads an .aab's `tauri.conf.json`, which Tauri bundles with every value the build used.
fn read_aab(path: &Path) -> Option<Aab> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
    let config: serde_json::Value = serde_json::from_reader(zip.by_name("base/assets/tauri.conf.json").ok()?).ok()?;
    // Tauri writes the address with a slash at its end.
    let url = |value: &serde_json::Value| {
        value.as_str().filter(|text| text.starts_with("http")).map(|url| url.trim_end_matches('/').to_owned())
    };
    let server = url(&config["build"]["frontendDist"]);
    Some(Aab {
        id: config["identifier"].as_str()?.to_owned(),
        version: config["version"].as_str()?.to_owned(),
        build: config["bundle"]["android"]["versionCode"].as_u64()?.try_into().ok()?,
        picks_server: server.is_none(),
        server_url: server.or_else(|| url(&config["bundle"]["homepage"]))?,
    })
}

fn records(dir: &Path) -> Vec<BuildRecord> {
    std::fs::read_to_string(dir.join(RECORDS_FILE))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// What an .ipa says about itself, which is what App Store Connect reads.
#[derive(Debug, PartialEq, Eq)]
pub struct Ipa {
    pub app_id: String,
    pub version: String,
    pub build: String,
    /// The iOS SDK it was built with, such as `26.1`.
    pub sdk: String,
    /// Whether the app has a `PrivacyInfo.xcprivacy`.
    pub privacy_manifest: bool,
    /// The app's answer to Apple's export compliance question, when it has one.
    pub encryption: Option<bool>,
    /// Whether the app may load plain http from any server.
    pub arbitrary_loads: bool,
    /// The embedded provisioning profile, which an unsigned app lacks.
    pub profile: Option<Profile>,
}

/// The provisioning profile an .ipa was signed with.
#[derive(Debug, PartialEq, Eq)]
pub struct Profile {
    /// Whether it is for the App Store, not for certain iPhones or a company's own.
    pub store: bool,
    /// Whether the app may receive push notifications.
    pub push: bool,
}

/// Reads an .ipa, on any system. Xcode writes its `Info.plist` as a binary property list.
pub fn read_ipa(path: &Path) -> Result<Ipa> {
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    let unreadable = |what: &str| -> Report {
        miette!(
            code = "submit::unreadable_ipa",
            help = "build again with `lairport build ios --release`",
            "cannot read the app's {what} from `{file}`"
        )
    };
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).map_err(cannot_read(path))?)
        .map_err(|_| unreadable("version"))?;
    let app = zip
        .file_names()
        .find_map(|name| {
            let name = name.ok()?;
            let app = name.strip_suffix("Info.plist")?;
            let name = app.strip_prefix("Payload/")?.strip_suffix(".app/")?;
            (!name.contains('/')).then(|| app.to_owned())
        })
        .ok_or_else(|| unreadable("version"))?;
    let mut read = |name: &str| {
        let mut bytes = Vec::new();
        zip.by_name(&format!("{app}{name}")).ok()?.read_to_end(&mut bytes).ok()?;
        Some(bytes)
    };

    let info: Dictionary =
        read("Info.plist").and_then(|bytes| plist::from_bytes(&bytes).ok()).ok_or_else(|| unreadable("version"))?;
    let text = |key: &str, what: &str| {
        info.get(key).and_then(Value::as_string).map(str::to_owned).ok_or_else(|| unreadable(what))
    };
    let transport = info.get("NSAppTransportSecurity").and_then(Value::as_dictionary);
    let profile = read("embedded.mobileprovision")
        .map(|signed| profile(&signed).ok_or_else(|| unreadable("provisioning profile")))
        .transpose()?;
    Ok(Ipa {
        app_id: text("CFBundleIdentifier", "ID")?,
        version: text("CFBundleShortVersionString", "version")?,
        build: text("CFBundleVersion", "build number")?,
        sdk: text("DTPlatformVersion", "iOS SDK")?,
        privacy_manifest: read("PrivacyInfo.xcprivacy").is_some(),
        encryption: info.get("ITSAppUsesNonExemptEncryption").and_then(Value::as_boolean),
        arbitrary_loads: transport.and_then(|keys| keys.get("NSAllowsArbitraryLoads")?.as_boolean()) == Some(true),
        profile,
    })
}

/// Reads a provisioning profile: signed data around a plain XML property list.
fn profile(signed: &[u8]) -> Option<Profile> {
    const END: &[u8] = b"</plist>";
    let find = |part: &[u8]| signed.windows(part.len()).position(|bytes| bytes == part);
    let xml = signed.get(find(b"<?xml")?..find(END)? + END.len())?;
    let keys: Dictionary = plist::from_bytes(xml).ok()?;
    Some(Profile {
        store: !keys.contains_key("ProvisionedDevices") && !keys.contains_key("ProvisionsAllDevices"),
        push: keys.get("Entitlements")?.as_dictionary()?.contains_key("aps-environment"),
    })
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use serde_json::json;

    use super::*;

    /// An .ipa whose app holds these files.
    fn ipa(files: &[(&str, &[u8])]) -> tempfile::NamedTempFile {
        let file = tempfile::Builder::new().prefix("Acme").suffix(".ipa").tempfile().unwrap();
        let mut zip = zip::ZipWriter::new(file.reopen().unwrap());
        for (name, bytes) in files {
            zip.start_file(format!("Payload/Acme.app/{name}"), zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
        file
    }

    /// The app's `Info.plist` as Xcode writes it, with `more` keys.
    fn info(more: serde_json::Value) -> Vec<u8> {
        let mut keys = json!({
            "CFBundleIdentifier": "com.acme.app", "CFBundleShortVersionString": "1.2.0", "CFBundleVersion": "42",
            "DTPlatformVersion": "26.1",
        });
        keys.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let mut binary = Vec::new();
        plist::to_writer_binary(&mut binary, &keys).unwrap();
        assert!(binary.starts_with(b"bplist"));
        binary
    }

    /// A provisioning profile, with bytes of its signature around the property list.
    fn signed(keys: serde_json::Value) -> Vec<u8> {
        let mut bytes = b"\x30\x82\xff<\x00".to_vec();
        plist::to_writer_xml(&mut bytes, &keys).unwrap();
        bytes.extend(b"\xa0\x82</\xfe");
        bytes
    }

    #[test]
    fn read_ipa_reads_a_store_build_with_a_binary_info_plist() {
        let file = ipa(&[
            ("Frameworks/Other.app/Info.plist", b"another app"),
            ("Info.plist", &info(json!({ "ITSAppUsesNonExemptEncryption": false }))),
            ("PrivacyInfo.xcprivacy", b""),
            ("embedded.mobileprovision", &signed(json!({ "Entitlements": { "aps-environment": "production" } }))),
        ]);
        let expected = Ipa {
            app_id: "com.acme.app".into(),
            version: "1.2.0".into(),
            build: "42".into(),
            sdk: "26.1".into(),
            privacy_manifest: true,
            encryption: Some(false),
            arbitrary_loads: false,
            profile: Some(Profile { store: true, push: true }),
        };
        assert_eq!(read_ipa(file.path()).unwrap(), expected);
    }

    #[test]
    fn read_ipa_sees_an_unsigned_app_open_to_any_server() {
        let open = json!({ "NSAppTransportSecurity": { "NSAllowsArbitraryLoads": true }, "DTPlatformVersion": "18.5" });
        let ipa = read_ipa(ipa(&[("Info.plist", &info(open))]).path()).unwrap();
        assert!(ipa.arbitrary_loads && !ipa.privacy_manifest);
        assert_eq!((ipa.sdk.as_str(), ipa.encryption, ipa.profile), ("18.5", None, None));
    }

    #[test]
    fn read_ipa_tells_a_store_profile_from_the_others() {
        for limit in [json!({ "ProvisionedDevices": ["00008110"] }), json!({ "ProvisionsAllDevices": true })] {
            let mut keys = json!({ "Entitlements": {} });
            keys.as_object_mut().unwrap().extend(limit.as_object().unwrap().clone());
            assert_eq!(profile(&signed(keys)), Some(Profile { store: false, push: false }), "{limit}");
        }
        assert_eq!(profile(b"not a profile"), None);
    }

    #[test]
    fn read_ipa_names_what_it_cannot_read() {
        let zip = ipa(&[("Info.plist", b"not a plist")]);
        let empty = ipa(&[]);
        let unknown = ipa(&[("Info.plist", &info(json!({ "CFBundleVersion": 42 })))]);
        let text = tempfile::NamedTempFile::new().unwrap();
        for (file, what) in [(&zip, "version"), (&empty, "version"), (&unknown, "build number"), (&text, "version")] {
            let error = read_ipa(file.path()).unwrap_err();
            assert_eq!(error.code().unwrap().to_string(), "submit::unreadable_ipa");
            assert!(error.to_string().starts_with(&format!("cannot read the app's {what} from `")), "{error}");
        }
    }

    #[test]
    fn read_aab_reads_what_the_build_used() {
        let aab = |config: serde_json::Value| {
            let file = tempfile::NamedTempFile::new().unwrap();
            let mut zip = zip::ZipWriter::new(file.reopen().unwrap());
            zip.start_file("base/assets/tauri.conf.json", zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(config.to_string().as_bytes()).unwrap();
            zip.finish().unwrap();
            read_aab(file.path())
        };
        let mut config = json!({
            "identifier": "com.acme.app", "version": "1.2.0", "build": { "frontendDist": "https://acme.com/" },
            "bundle": { "homepage": "https://acme.com", "android": { "versionCode": 42 } },
        });
        let mut expected = Aab {
            id: "com.acme.app".into(),
            version: "1.2.0".into(),
            build: 42,
            server_url: "https://acme.com".into(),
            picks_server: false,
        };
        assert_eq!(aab(config.clone()).as_ref(), Some(&expected));

        // A development build has its connect page there.
        config["build"]["frontendDist"] = json!("connect");
        expected.picks_server = true;
        assert_eq!(aab(config.clone()), Some(expected));

        config["bundle"]["android"] = json!({});
        assert_eq!(aab(config), None);
    }

    #[test]
    fn a_build_not_for_the_stores_leaves_the_store_build_of_its_name() {
        let root = tempfile::tempdir().unwrap();
        let project = Project { root: root.path().into(), package_name: "acme".into() };
        let output = root.path().join("Acme.ipa");
        let keep = |store: bool, bytes: &str| {
            std::fs::write(&output, bytes).unwrap();
            let record = BuildRecord {
                file: String::new(),
                sha256: String::new(),
                platform: "ios".into(),
                app_id: "com.acme.app".into(),
                profile: "production".into(),
                server_url: "https://acme.com".into(),
                version: "1.0.0".into(),
                build: 7,
                store,
                commit: None,
                dirty: false,
            };
            super::keep(&project, &[&output], &record).unwrap()
        };
        let dir = keep(true, "store build");
        keep(false, "first test build");
        keep(false, "second test build");
        let read = |file: &str| std::fs::read_to_string(dir.join(file)).unwrap();
        assert_eq!(read("Acme.ipa"), "store build");
        assert_eq!(read("Acme-not-for-stores.ipa"), "second test build");
        let kept: Vec<_> = records(&dir).into_iter().map(|record| (record.file, record.store)).collect();
        assert_eq!(kept, [("Acme.ipa".to_owned(), true), ("Acme-not-for-stores.ipa".to_owned(), false)]);

        // A newer store build still replaces the older one.
        keep(true, "newer store build");
        assert_eq!(read("Acme.ipa"), "newer store build");
    }
}

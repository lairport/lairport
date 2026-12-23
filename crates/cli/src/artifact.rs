//! The finished phone builds in `target/lairport/builds`, each with a record of what it is.
//! `build` keeps them there and `submit` picks from them, since a file alone doesn't say which
//! profile or server it was built for.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use miette::{Result, miette};
use serde::{Deserialize, Serialize};

use crate::cloud::sha256;
use crate::project::Project;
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
    /// Whether a store may get it: not --debug, not a development build, and a public server.url.
    pub store: bool,
    /// The commit that was checked out, when the project is a Git checkout.
    pub commit: Option<String>,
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
        std::io::copy(&mut std::fs::File::open(output)?, &mut std::fs::File::create(dir.join(&file))?)?;
        kept.retain(|other| other.file != file);
        kept.push(BuildRecord { sha256: sha256(output)?, file, ..record.clone() });
        Ok(())
    });
    copied.and_then(|()| std::fs::write(dir.join(RECORDS_FILE), serde_json::to_string_pretty(&kept)? + "\n")).map_err(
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

fn records(dir: &Path) -> Vec<BuildRecord> {
    std::fs::read_to_string(dir.join(RECORDS_FILE))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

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

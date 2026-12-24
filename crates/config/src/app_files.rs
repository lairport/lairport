use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::UNIX_EPOCH;

type Answer<T> = Result<T, String>;

/// The files this app saved in Downloads, each with its creation time in nanoseconds. A file that
/// is deleted and made again has another time, so it's no longer the app's.
type Saved = BTreeMap<String, u64>;

/// The names in Downloads that this run of the app gave to a file, each with whether the file was
/// there yet. A download that still runs may have no file, or an empty one, as a failed one has.
#[derive(Default)]
struct Given(BTreeMap<String, bool>);

impl Given {
    fn add(&mut self, path: &Path) {
        self.0.insert(file_name(path), path.exists());
    }

    /// Whether a download may still write to `path`. A file that was there and is gone was deleted.
    fn has(&self, path: &Path) -> bool {
        let was_there = self.0.get(&file_name(path));
        was_there.is_some_and(|was_there| !was_there || path.exists())
    }
}

fn fail(error: impl ToString) -> String {
    error.to_string()
}

/// The files a page may reach.
struct Places {
    /// The app's own folders. A bare name, such as `report.pdf`, is in the first.
    own: Vec<PathBuf>,
    /// The user's Downloads on the desktop, where a page reaches only the files in `saved`.
    downloads: Option<PathBuf>,
    saved: Saved,
}

impl Places {
    /// Creates the app's own folders, because a missing folder can't be resolved.
    fn new(own: Vec<PathBuf>, downloads: Option<PathBuf>, list: Option<Saved>) -> Answer<Self> {
        for folder in &own {
            create_folder(folder)?;
        }
        Ok(Self {
            own,
            downloads,
            saved: list.unwrap_or_default(),
        })
    }

    /// The real path of a file or folder the page may read.
    fn inside(&self, path: &Path) -> Answer<PathBuf> {
        let real = self.real(path)?;
        if self.owns(&real) || self.is_saved(&real) {
            return Ok(real);
        }
        let path = path.display();
        let why = "so the app can't reach it.";
        Err(format!("{path} is outside the app's own folders, {why}"))
    }

    /// The real path of a file the page may write, which can also be a new one in Downloads.
    fn target(&self, path: &Path) -> Answer<PathBuf> {
        let real = self.real(path)?;
        if !self.in_downloads(&real) || self.is_saved(&real) {
            return self.inside(path);
        }
        if real.exists() {
            return Err(taken(&real));
        }
        Ok(real)
    }

    /// `path` with its links resolved. A path to nothing yet is resolved through its folder.
    fn real(&self, path: &Path) -> Answer<PathBuf> {
        let shown = path.display();
        let mut parts = path.components();
        let parts = (parts.next(), parts.next());
        let bare = matches!(parts, (Some(Component::Normal(_)), None));
        if !path.is_absolute() && !bare {
            let hint = "Use a path from native.files, or a bare name such as report.pdf.";
            return Err(format!("{shown} isn't in the app's folders. {hint}"));
        }
        // On Windows, `report.pdf:notes` is a hidden part of `report.pdf`.
        let colon = |part| matches!(part, Component::Normal(name) if has_colon(name));
        if cfg!(windows) && path.components().any(colon) {
            return Err(format!("{shown} has a `:` in a name. Choose another name."));
        }
        let full = self.own[0].join(path);
        if let Ok(real) = fs::canonicalize(&full) {
            return Ok(real);
        }
        // Writing to a link that leads nowhere would make a file wherever it points.
        if fs::symlink_metadata(&full).is_ok() {
            let hint = "Choose another name.";
            return Err(format!("{shown} is a link to a missing file. {hint}"));
        }
        let name = full.file_name().ok_or(format!("{shown} names no file."))?;
        let folder = full.parent().map(fs::canonicalize).and_then(Result::ok);
        let missing = format!("The folder of {shown} doesn't exist.");
        Ok(folder.ok_or(missing)?.join(name))
    }

    fn owns(&self, real: &Path) -> bool {
        let folders = self.own.iter();
        let mut folders = folders.filter_map(|folder| fs::canonicalize(folder).ok());
        folders.any(|folder| real.starts_with(folder))
    }

    fn in_downloads(&self, real: &Path) -> bool {
        let downloads = self.downloads.as_ref();
        let downloads = downloads.and_then(|folder| fs::canonicalize(folder).ok());
        downloads.is_some() && real.parent() == downloads.as_deref()
    }

    fn is_saved(&self, real: &Path) -> bool {
        let time = self.saved.get(&shown(real));
        time.is_some() && self.in_downloads(real) && time == created(real).as_ref()
    }

    /// Adds the file at `path` to `saved` if it's in Downloads, and drops the files that are gone.
    /// Whether `saved` has to be written again.
    fn remember(&mut self, path: &Path) -> bool {
        let Ok(real) = fs::canonicalize(path) else {
            return false;
        };
        let Some(time) = created(&real).filter(|_| self.in_downloads(&real)) else {
            return false;
        };
        self.saved.retain(|path, time| {
            let path = Path::new(path);
            created(path) == Some(*time)
        });
        self.saved.insert(shown(&real), time);
        true
    }

    /// Where a download named `name` goes: the first of the app's own folders on phones, and a free
    /// name in Downloads on the desktop, such as `report (1).pdf`, that isn't in `given`.
    fn destination(&self, name: &str, given: &Given) -> Answer<PathBuf> {
        check_name(name)?;
        let Some(downloads) = &self.downloads else {
            self.inside(Path::new(name))?;
            return Ok(self.own[0].join(name));
        };
        create_folder(downloads)?;
        let mut path = downloads.join(name);
        let mut number = 1;
        while given.has(&path) || self.is_taken(&path) {
            path = downloads.join(numbered(name, number));
            number += 1;
        }
        Ok(path)
    }

    /// Whether there is a file at `path`, other than the empty one that a failed download of this app
    /// left behind.
    fn is_taken(&self, path: &Path) -> bool {
        let empty = fs::metadata(path).is_ok_and(|file| file.len() == 0);
        let left = empty && fs::canonicalize(path).is_ok_and(|real| self.is_saved(&real));
        !left && fs::symlink_metadata(path).is_ok()
    }

    fn move_file(&self, from: &str, to: &str, overwrite: bool) -> Answer<PathBuf> {
        let from = self.file(from)?;
        let real = self.target(Path::new(to))?;
        if same_file(&from, &real) {
            return rename_in_place(from, &self.own[0].join(to));
        }
        write(&real, overwrite, || match put(&from, &real, overwrite) {
            // Between two disks rename can't move, so it copies.
            Err(error) if error.kind() != ErrorKind::AlreadyExists => {
                copy(&from, &real, overwrite)?;
                fs::remove_file(&from)
            }
            result => result,
        })?;
        Ok(real)
    }

    fn copy_file(&self, from: &str, to: &str, overwrite: bool) -> Answer<PathBuf> {
        let from = self.file(from)?;
        let real = self.target(Path::new(to))?;
        if !same_file(&from, &real) {
            write(&real, overwrite, || copy(&from, &real, overwrite))?;
        }
        Ok(real)
    }

    fn delete_file(&self, path: &str) -> Answer<()> {
        fs::remove_file(self.file(path)?).map_err(fail)
    }

    fn file(&self, path: &str) -> Answer<PathBuf> {
        let real = self.inside(Path::new(path))?;
        if real.is_file() {
            return Ok(real);
        }
        Err(format!("There is no file at {}.", real.display()))
    }

    /// What is in `folder`, by name. Without one, the first of the app's own folders and the files
    /// the app saved in Downloads.
    fn list(&self, folder: Option<&str>) -> Answer<Vec<PathBuf>> {
        let (folder, saved) = match folder {
            Some(folder) => (self.inside(Path::new(folder))?, None),
            None => (self.own[0].clone(), Some(&self.saved)),
        };
        let entries = fs::read_dir(&folder).map_err(fail)?;
        let files = entries.flatten().map(|entry| entry.path());
        let mut files: Vec<PathBuf> = files.filter(|path| !is_unfinished(path)).collect();
        let saved = saved.into_iter().flat_map(BTreeMap::keys);
        let saved = saved.map(PathBuf::from);
        files.extend(saved.filter(|path| self.is_saved(path)));
        files.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
        Ok(files)
    }

    /// Deletes what copies left in the app's own folders when an earlier run of the app was killed.
    fn delete_old_parts(&self) {
        let this_run = part_prefix();
        let is_old = |path: &Path| is_part(path) && !file_name(path).starts_with(&this_run);
        let mut folders = self.own.clone();
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                // A link has a type of its own, so this stays in the app's folders.
                match entry.file_type() {
                    Ok(kind) if kind.is_dir() => folders.push(path),
                    Ok(kind) if kind.is_file() && is_old(&path) => {
                        let _ = fs::remove_file(path);
                    }
                    _ => {}
                }
            }
        }
    }
}

fn check_name(name: &str) -> Answer<()> {
    let colon = cfg!(windows) && name.contains(':');
    if matches!(name, "" | "." | "..") || name.contains(['/', '\\']) || colon {
        let hint = "Use a name without a folder, such as report.pdf.";
        return Err(format!("`{name}` isn't a file name. {hint}"));
    }
    Ok(())
}

/// `report (1).pdf` for `report.pdf`.
fn numbered(name: &str, number: u32) -> String {
    let (stem, extension) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    };
    format!("{stem} ({number}){extension}")
}

fn create_folder(folder: &Path) -> Answer<()> {
    let failed = |error| format!("The folder {} can't be created: {error}", folder.display());
    fs::create_dir_all(folder).map_err(failed)
}

/// Why a page can't write to the user's own file in Downloads.
fn taken(real: &Path) -> String {
    let name = file_name(real);
    let what = "already exists in Downloads, and this app didn't save it.";
    format!("{name} {what} Choose another name.")
}

fn has_colon(name: &std::ffi::OsStr) -> bool {
    name.to_string_lossy().contains(':')
}

fn shown(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// How the names of the temporary files of this run of the app start.
fn part_prefix() -> String {
    format!(".lairport-{}-", std::process::id())
}

/// Whether `path` is a temporary file of a copy, which `replace` made, such as `.lairport-7-0.part`.
fn is_part(path: &Path) -> bool {
    let name = file_name(path);
    let ids = name.strip_prefix(".lairport-");
    let ids = ids.and_then(|rest| rest.strip_suffix(".part"));
    ids.is_some_and(|ids| ids.chars().all(|c| c.is_ascii_digit() || c == '-'))
}

/// Whether `path` is a file that a copy or a download still writes, or the record of a download that
/// can go on later.
fn is_unfinished(path: &Path) -> bool {
    let name = file_name(path);
    name.starts_with('.') && (name.ends_with(".part") || name.ends_with(".part.json"))
}

/// When the file at `path` was made. Some disks don't keep it.
fn created(path: &Path) -> Option<u64> {
    let time = fs::symlink_metadata(path).ok()?.created().ok()?;
    Some(time.duration_since(UNIX_EPOCH).ok()?.as_nanos() as u64)
}

/// Whether two real paths are one file: a hard link, or names that differ only in case on a disk
/// that ignores it.
fn same_file(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    let same = {
        use std::os::unix::fs::MetadataExt as _;
        let id = |path| fs::metadata(path).ok().map(|file| (file.dev(), file.ino()));
        id(a).is_some() && id(a) == id(b)
    };
    #[cfg(not(unix))]
    let same = b.exists() && shown(a).to_lowercase() == shown(b).to_lowercase();
    a == b || same
}

/// Gives `from` the name in `to`, another path to the same file, so `Report.pdf` can become
/// `report.pdf`. In another folder, `to` is a link, and the file stays where it is.
fn rename_in_place(from: PathBuf, to: &Path) -> Answer<PathBuf> {
    let folder = to.parent().and_then(|folder| fs::canonicalize(folder).ok());
    match (folder, to.file_name()) {
        (Some(folder), Some(name)) if from.parent() == Some(&folder) => {
            let to = folder.join(name);
            fs::rename(&from, &to).map_err(fail)?;
            Ok(to)
        }
        _ => Ok(from),
    }
}

/// Runs `work`, which writes `to`, unless there is a file that may not be replaced.
fn write(to: &Path, overwrite: bool, work: impl FnOnce() -> io::Result<()>) -> Answer<()> {
    if to.is_dir() {
        return Err(format!("{} is a folder.", to.display()));
    }
    let exists = || {
        let hint = "Pass { overwrite: true } to replace it.";
        format!("{} already exists. {hint}", to.display())
    };
    if !overwrite && to.exists() {
        return Err(exists());
    }
    work().map_err(|error| match error.kind() {
        ErrorKind::AlreadyExists if !overwrite => exists(),
        _ => fail(error),
    })
}

fn copy(from: &Path, to: &Path, overwrite: bool) -> io::Result<()> {
    replace(to, overwrite, |part| fs::copy(from, part).map(drop))
}

/// Has `fill` write a temporary file beside `to`, then renames it, so `to` is never half written.
fn replace<F>(to: &Path, overwrite: bool, fill: F) -> io::Result<()>
where
    F: FnOnce(&Path) -> io::Result<()>,
{
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let part = to.with_file_name(format!("{}{number}.part", part_prefix()));
    let done = fill(&part).and_then(|()| put(&part, to, overwrite));
    if done.is_err() {
        let _ = fs::remove_file(&part);
    }
    done
}

/// Renames `from` to `to`. Without `overwrite` it claims the name first, because rename replaces a
/// file that appeared there during a long copy.
fn put(from: &Path, to: &Path, overwrite: bool) -> io::Result<()> {
    if overwrite {
        return fs::rename(from, to);
    }
    OpenOptions::new().write(true).create_new(true).open(to)?;
    fs::rename(from, to).inspect_err(|_| {
        let _ = fs::remove_file(to);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // The rules of the guards, which an app gets only with the plugin they guard.
    include!("transfer_rules.rs");
    include!("store_rules.rs");
    // The rule for the desktop window's own downloads, which phones don't get.
    include!("download_rules.rs");

    /// The folders of one test, deleted when it ends.
    struct Device(PathBuf);

    impl Device {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!("lairport-app-files-{}-{number}", std::process::id());
            let root = std::env::temp_dir().join(name);
            fs::create_dir_all(root.join("Downloads")).unwrap();
            fs::create_dir_all(root.join("data")).unwrap();
            Self(fs::canonicalize(root).unwrap())
        }

        fn phone(&self) -> Places {
            let own = [
                "documents",
                "data/lairport-files",
                "cache/lairport-files",
                "cache/lairport-microphone",
            ];
            Places::new(own.map(|folder| self.0.join(folder)).to_vec(), None, None).unwrap()
        }

        fn desktop(&self) -> Places {
            let own = ["data/lairport-files", "cache/lairport-files"].map(|folder| self.0.join(folder));
            Places::new(own.to_vec(), Some(self.0.join("Downloads")), None).unwrap()
        }

        fn write(&self, path: &str, contents: &str) -> String {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, contents).unwrap();
            shown(&path)
        }

        fn read(&self, path: &str) -> String {
            fs::read_to_string(self.0.join(path)).unwrap()
        }

        fn names(&self, folder: &str) -> Vec<String> {
            let entries = fs::read_dir(self.0.join(folder)).unwrap();
            let mut names: Vec<_> = entries
                .map(|entry| shown(Path::new(&entry.unwrap().file_name())))
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for Device {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_page_reaches_only_the_apps_own_folders() {
        let device = Device::new();
        let phone = device.phone();
        for path in ["/etc/passwd", "../x", "a/b.pdf", "", ".", ".."] {
            assert!(phone.inside(Path::new(path)).is_err(), "{path}");
            assert!(phone.target(Path::new(path)).is_err(), "{path}");
        }
        let private = [
            "data/app_webview/Default/Cookies",
            "data/shared_prefs/x.xml",
            "data/databases/lairport.sqlite",
            "data/lairport-outbox/outbox.sqlite",
            "data/lairport/saved.json",
            "documents/../data/lairport.json",
        ];
        for path in private {
            let full = device.write(path, "secret");
            for places in [&phone, &device.desktop()] {
                let error = places.inside(Path::new(&full)).unwrap_err();
                assert!(
                    error.ends_with("is outside the app's own folders, so the app can't reach it."),
                    "{error}"
                );
                assert!(places.copy_file(&full, "copy", false).is_err(), "{path}");
                assert!(places.target(Path::new(&full)).is_err(), "{path}");
            }
        }
        for folder in ["data", "cache", "Downloads"] {
            assert!(phone.list(Some(&shown(&device.0.join(folder)))).is_err(), "{folder}");
        }

        assert_eq!(
            phone.target(Path::new("report.pdf")).unwrap(),
            device.0.join("documents/report.pdf")
        );
        for path in [
            "data/lairport-files/a",
            "cache/lairport-files/camera/a.jpg",
            "cache/lairport-microphone/a.m4a",
        ] {
            let full = device.write(path, "a");
            assert_eq!(phone.inside(Path::new(&full)).unwrap(), device.0.join(path));
        }
    }

    #[test]
    fn the_desktop_keeps_bare_names_out_of_the_users_documents() {
        let device = Device::new();
        let desktop = device.desktop();
        let documents = device.write("documents/taxes.pdf", "private");
        assert!(desktop.inside(Path::new(&documents)).is_err());
        assert_eq!(
            desktop.target(Path::new("a.txt")).unwrap(),
            device.0.join("data/lairport-files/a.txt")
        );
    }

    #[cfg(unix)]
    #[test]
    fn links_lead_nowhere_else() {
        use std::os::unix::fs::symlink;
        let device = Device::new();
        let phone = device.phone();
        device.write("data/databases/lairport.sqlite", "secret");
        symlink(device.0.join("data/databases"), device.0.join("documents/folder")).unwrap();
        symlink(
            device.0.join("data/databases/lairport.sqlite"),
            device.0.join("documents/out"),
        )
        .unwrap();
        symlink(device.0.join("data/new"), device.0.join("documents/dangling")).unwrap();
        device.write("documents/a", "a");

        let through = shown(&device.0.join("documents/folder/lairport.sqlite"));
        for path in ["out", "dangling", &through] {
            assert!(phone.inside(Path::new(path)).is_err(), "{path}");
            assert!(phone.copy_file("a", path, true).is_err(), "{path}");
        }
        assert!(
            phone
                .destination("dangling", &Given::default())
                .unwrap_err()
                .contains("is a link to a missing file")
        );
        assert!(!device.0.join("data/new").exists());
        assert_eq!(device.read("data/databases/lairport.sqlite"), "secret");
    }

    #[test]
    fn downloads_open_only_to_files_the_app_saved() {
        let device = Device::new();
        let mut desktop = device.desktop();
        let own = device.write("Downloads/taxes.pdf", "private");
        assert!(
            desktop
                .inside(Path::new(&own))
                .unwrap_err()
                .contains("outside the app's own folders")
        );
        let error = desktop
            .copy_file(&device.write("data/lairport-files/a", "a"), &own, true)
            .unwrap_err();
        assert_eq!(
            error,
            "taxes.pdf already exists in Downloads, and this app didn't save it. Choose another name."
        );
        // A folder in Downloads is the user's too.
        fs::create_dir(device.0.join("Downloads/work")).unwrap();
        assert!(desktop.target(&device.0.join("Downloads/work/new.pdf")).is_err());

        let new = shown(&device.0.join("Downloads/report.pdf"));
        let saved = desktop.copy_file("a", &new, false).unwrap();
        assert!(desktop.inside(&saved).is_err(), "not yet remembered");
        assert!(desktop.remember(&saved));
        assert_eq!(desktop.inside(&saved).unwrap(), saved);
        assert_eq!(
            desktop.list(None).unwrap(),
            [device.0.join("data/lairport-files/a"), saved.clone()]
        );
        assert!(desktop.list(Some(&shown(&device.0.join("Downloads")))).is_err());

        desktop.move_file("a", &new, true).unwrap();
        assert!(desktop.remember(&saved));
        assert_eq!(desktop.saved.len(), 1);
        assert_eq!(device.names("data/lairport-files"), [] as [&str; 0]);
    }

    #[test]
    fn a_saved_file_made_again_belongs_to_the_user() {
        let device = Device::new();
        let mut desktop = device.desktop();
        let file = PathBuf::from(device.write("Downloads/report.pdf", "ours"));
        assert!(desktop.remember(&file));
        assert!(desktop.inside(&file).is_ok());

        fs::remove_file(&file).unwrap();
        // Creation times can be as coarse as the system's timer.
        std::thread::sleep(std::time::Duration::from_millis(50));
        device.write("Downloads/report.pdf", "theirs");
        assert!(desktop.inside(&file).is_err());
        assert_eq!(desktop.list(None).unwrap(), [] as [PathBuf; 0]);

        assert!(desktop.remember(&PathBuf::from(device.write("Downloads/b", "b"))));
        assert_eq!(desktop.saved.len(), 1, "the lost file is dropped");
        assert!(!desktop.remember(&PathBuf::from(device.write("data/lairport-files/c", "c"))));
    }

    #[test]
    fn a_download_takes_a_free_name_on_the_desktop() {
        let device = Device::new();
        let phone = device.phone();
        let mut desktop = device.desktop();
        for name in ["", ".", "..", "/etc/passwd", "../x", "a/b.pdf", "a\\b.pdf"] {
            assert!(
                phone.destination(name, &Given::default()).unwrap_err().contains("isn't a file name"),
                "{name}"
            );
            assert!(
                desktop.destination(name, &Given::default()).unwrap_err().contains("isn't a file name"),
                "{name}"
            );
        }
        device.write("documents/report.pdf", "old");
        assert_eq!(
            phone.destination("report.pdf", &Given::default()).unwrap(),
            device.0.join("documents/report.pdf")
        );

        let free =
            |places: &Places, name: &str| shown(Path::new(places.destination(name, &Given::default()).unwrap().file_name().unwrap()));
        assert_eq!(free(&desktop, "report.pdf"), "report.pdf");
        device.write("Downloads/report.pdf", "a");
        assert_eq!(free(&desktop, "report.pdf"), "report (1).pdf");
        let empty = PathBuf::from(device.write("Downloads/report (1).pdf", ""));
        assert_eq!(
            free(&desktop, "report.pdf"),
            "report (2).pdf",
            "the user's own empty file"
        );
        assert!(desktop.remember(&empty));
        assert_eq!(
            free(&desktop, "report.pdf"),
            "report (1).pdf",
            "a failed download's file"
        );
        device.write("Downloads/.env", "a");
        assert_eq!(free(&desktop, ".env"), ".env (1)");
    }

    #[test]
    fn a_download_of_the_window_is_always_a_new_file() {
        let device = Device::new();
        let mut desktop = device.desktop();
        let at = |name: &str| device.0.join("Downloads").join(name);
        let mut given = Given::default();
        assert_eq!(desktop.new_download("report.pdf", &given).unwrap(), at("report.pdf"));
        assert_eq!(desktop.new_download("a\\b.pdf", &given).unwrap(), at("a_b.pdf"));
        assert!(desktop.new_download("..", &given).is_err());

        // Two downloads at once, of which neither has a file yet.
        given.add(&at("report.pdf"));
        given.add(&at("report (1).pdf"));
        assert_eq!(desktop.new_download("report.pdf", &given).unwrap(), at("report (2).pdf"));
        given.0.remove("report.pdf");
        assert_eq!(desktop.new_download("report.pdf", &given).unwrap(), at("report.pdf"));

        // The WebView can't write over the empty file that a failed download left either.
        let empty = PathBuf::from(device.write("Downloads/report.pdf", ""));
        assert!(desktop.remember(&empty));
        assert_eq!(desktop.destination("report.pdf", &Given::default()).unwrap(), empty);
        assert_eq!(
            desktop.new_download("report.pdf", &Given::default()).unwrap(),
            at("report (1).pdf")
        );
    }

    #[test]
    fn downloads_at_the_same_time_get_different_files() {
        let device = Device::new();
        let mut desktop = device.desktop();
        let mut given = Given::default();
        let next = |desktop: &Places, given: &mut Given| {
            let path = desktop.destination("export.csv", given).unwrap();
            given.add(&path);
            path
        };
        let first = next(&desktop, &mut given);
        let second = next(&desktop, &mut given);
        assert_eq!(second, device.0.join("Downloads/export (1).csv"), "neither has a file yet");

        // The guard makes the file empty and records it, and the server hasn't answered.
        assert!(desktop.download(&shown(&first)).unwrap().is_some());
        assert!(desktop.remember(&first));
        given.add(&first);
        assert_eq!(next(&desktop, &mut given), device.0.join("Downloads/export (2).csv"));

        // The next run of the app gives an empty file again, and this one a deleted file's name.
        assert_eq!(desktop.destination("export.csv", &Given::default()).unwrap(), first);
        fs::remove_file(&first).unwrap();
        assert_eq!(next(&desktop, &mut given), first);
    }

    #[test]
    fn a_copy_onto_itself_keeps_the_file() {
        let device = Device::new();
        let phone = device.phone();
        let full = device.write("documents/a.txt", "hello");
        for overwrite in [false, true] {
            assert_eq!(phone.copy_file("a.txt", &full, overwrite).unwrap(), Path::new(&full));
            assert_eq!(phone.move_file("a.txt", &full, overwrite).unwrap(), Path::new(&full));
            assert_eq!(device.read("documents/a.txt"), "hello");
        }
        fs::hard_link(&full, device.0.join("documents/b.txt")).unwrap();
        phone.copy_file("a.txt", "b.txt", true).unwrap();
        phone.move_file("a.txt", "b.txt", true).unwrap();
        assert_eq!(device.read("documents/b.txt"), "hello");
    }

    #[test]
    fn copies_and_moves_replace_a_file_only_when_asked() {
        let device = Device::new();
        let phone = device.phone();
        device.write("documents/a", "new");
        device.write("documents/b", "old");
        for result in [phone.copy_file("a", "b", false), phone.move_file("a", "b", false)] {
            assert!(
                result
                    .unwrap_err()
                    .ends_with("already exists. Pass { overwrite: true } to replace it.")
            );
        }
        assert_eq!(device.read("documents/b"), "old");
        phone.copy_file("a", "b", true).unwrap();
        assert_eq!(device.read("documents/b"), "new");
        phone.move_file("a", "c", false).unwrap();
        assert_eq!(device.names("documents"), ["b", "c"]);
        let folder = shown(&device.0.join("data/lairport-files"));
        assert!(
            phone
                .copy_file("b", &folder, true)
                .unwrap_err()
                .ends_with("is a folder.")
        );
        assert!(
            phone
                .copy_file(&folder, "d", true)
                .unwrap_err()
                .starts_with("There is no file at")
        );
    }

    #[test]
    fn a_page_deletes_only_the_apps_files() {
        let device = Device::new();
        let phone = device.phone();
        device.write("documents/a.pdf", "a");
        phone.delete_file("a.pdf").unwrap();
        assert!(device.names("documents").is_empty());
        let missing = phone.delete_file("a.pdf").unwrap_err();
        assert!(missing.starts_with("There is no file at"), "{missing}");

        let folder = shown(&device.0.join("documents/photos"));
        device.write("documents/photos/a.jpg", "a");
        assert!(phone.delete_file(&folder).is_err());
        assert_eq!(device.names("documents/photos"), ["a.jpg"]);

        let cookies = device.write("data/app_webview/Default/Cookies", "secret");
        assert!(phone.delete_file(&cookies).is_err());
        assert_eq!(device.read("data/app_webview/Default/Cookies"), "secret");

        // In Downloads, only a file the app saved.
        let mut desktop = device.desktop();
        let report = device.write("Downloads/report.pdf", "a");
        assert!(desktop.delete_file(&report).is_err());
        assert!(desktop.remember(Path::new(&report)));
        desktop.delete_file(&report).unwrap();
        assert!(device.names("Downloads").is_empty());
    }

    #[test]
    fn a_copy_that_fails_leaves_no_trace() {
        let device = Device::new();
        let old = PathBuf::from(device.write("documents/old", "old"));
        let half = |part: &Path| fs::write(part, "ha").and(Err(io::Error::other("The disk is full.")));
        assert_eq!(
            write(&old, true, || replace(&old, true, half)).unwrap_err(),
            "The disk is full."
        );
        assert_eq!(device.read("documents/old"), "old");
        let new = device.0.join("documents/new");
        assert!(write(&new, false, || replace(&new, false, half)).is_err());
        assert_eq!(device.names("documents"), ["old"]);
    }

    #[test]
    fn a_copy_shows_nothing_until_it_is_done() {
        let device = Device::new();
        let phone = device.phone();
        let new = device.0.join("documents/new");
        let result = write(&new, false, || {
            replace(&new, false, |part| {
                fs::write(part, "copy")?;
                // The app can be killed here, so the name has to stay free.
                assert!(!new.exists());
                assert_eq!(phone.list(None).unwrap(), [] as [PathBuf; 0]);
                fs::write(&new, "another file")
            })
        });
        assert!(result.unwrap_err().ends_with("Pass { overwrite: true } to replace it."));
        assert_eq!(device.read("documents/new"), "another file");
        assert_eq!(device.names("documents"), ["new"]);
    }

    #[test]
    fn copies_that_were_cut_short_are_deleted_at_the_next_start() {
        let device = Device::new();
        let phone = device.phone();
        let running = format!("documents/{}0.part", part_prefix());
        for path in ["documents/.lairport-0-0.part", "documents/photos/.lairport-0-1.part", &running] {
            device.write(path, "half");
        }
        for path in ["documents/a.part", "documents/.lairport-notes", "Downloads/.lairport-0-0.part"] {
            device.write(path, "whole");
        }
        phone.delete_old_parts();
        let running = running.trim_start_matches("documents/");
        let mut kept = [".lairport-notes", running, "a.part", "photos"];
        kept.sort_unstable();
        assert_eq!(device.names("documents"), kept);
        assert!(device.names("documents/photos").is_empty());
        assert_eq!(device.names("Downloads"), [".lairport-0-0.part"], "it may be another app's");
    }

    #[test]
    fn a_page_uploads_only_the_apps_files() {
        let device = Device::new();
        let phone = device.phone();
        for path in ["documents/a.pdf", "data/lairport-files/a", "cache/lairport-microphone/a.m4a"] {
            let full = device.write(path, "a");
            assert_eq!(phone.upload(&full).unwrap(), device.0.join(path));
        }
        // It exists as a bare name, but the plugin would look for it elsewhere.
        for path in ["a.pdf", "../x", "documents/a.pdf", ""] {
            assert_eq!(
                phone.upload(path).unwrap_err(),
                format!("{path} isn't a full path. Use a path from native.files.")
            );
        }
        let cookies = device.write("data/app_webview/Default/Cookies", "secret");
        let around = shown(&device.0.join("documents/../data/app_webview/Default/Cookies"));
        for path in ["/etc/passwd", &cookies, &around] {
            assert_eq!(
                phone.upload(path).unwrap_err(),
                format!("{path} is outside the app's own folders, so the app can't reach it.")
            );
            assert!(phone.download(path).is_err(), "{path}");
        }
        for path in ["documents", "documents/missing.pdf"] {
            let error = phone.upload(&shown(&device.0.join(path))).unwrap_err();
            assert!(error.starts_with("There is no file at"), "{error}");
        }

        let mut desktop = device.desktop();
        let download = device.write("Downloads/report.pdf", "a");
        assert!(desktop.upload(&download).unwrap_err().contains("outside the app's own folders"));
        assert!(desktop.remember(Path::new(&download)));
        assert!(desktop.upload(&download).is_ok());
    }

    #[test]
    fn a_page_downloads_only_to_new_files_and_the_apps_own() {
        let device = Device::new();
        let phone = device.phone();
        let documents = shown(&device.0.join("documents/report.pdf"));
        assert_eq!(phone.download(&documents).unwrap(), None);
        assert!(!device.0.join("documents/report.pdf").exists());
        assert!(phone.download("report.pdf").unwrap_err().contains("isn't a full path"));

        let mut desktop = device.desktop();
        let new = device.0.join("Downloads/report.pdf");
        assert_eq!(desktop.download(&shown(&new)).unwrap(), Some(new.clone()));
        assert_eq!(device.read("Downloads/report.pdf"), "");
        // Until it's remembered, it could be the user's.
        assert_eq!(
            desktop.download(&shown(&new)).unwrap_err(),
            "report.pdf already exists in Downloads, and this app didn't save it. Choose another name."
        );
        assert!(desktop.remember(&new));
        device.write("Downloads/report.pdf", "downloaded");
        assert_eq!(desktop.download(&shown(&new)).unwrap(), None);
        assert_eq!(device.read("Downloads/report.pdf"), "downloaded");

        let taxes = device.write("Downloads/taxes.pdf", "private");
        assert!(desktop.download(&taxes).unwrap_err().contains("this app didn't save it"));
        assert_eq!(device.read("Downloads/taxes.pdf"), "private");
        let start = shown(&device.0.join("autostart.desktop"));
        assert!(desktop.download(&start).unwrap_err().contains("outside the app's own folders"));
        assert!(!device.0.join("autostart.desktop").exists());
    }

    #[test]
    fn a_new_transfer_claims_a_free_name() {
        let device = Device::new();
        let given = Given::default();
        for (places, folder) in [(device.phone(), "documents"), (device.desktop(), "Downloads")] {
            for name in ["", "..", "/etc/passwd", "../x", "a/b.pdf", "a\\b.pdf"] {
                for overwrite in [false, true] {
                    let error = places.new_transfer(name, overwrite, &given).unwrap_err();
                    assert!(error.contains("isn't a file name"), "{error}");
                }
            }
            let at = |name: &str| device.0.join(folder).join(name);
            let next = |name: &str| places.new_transfer(name, false, &given).unwrap();
            assert_eq!(next("report.pdf"), at("report.pdf"));
            assert_eq!(fs::read(at("report.pdf")).unwrap(), b"", "it holds the name");
            // Two that start together, and a file of the user.
            assert_eq!(next("report.pdf"), at("report (1).pdf"));
            device.write(&format!("{folder}/report (2).pdf"), "a");
            assert_eq!(next("report.pdf"), at("report (3).pdf"));
            // Another program can still be writing this one.
            device.write(&format!("{folder}/.tour.mp4.part"), "half");
            assert_eq!(next("tour.mp4"), at("tour (1).mp4"));
            assert!(!at("tour.mp4").exists());
        }
    }

    #[test]
    fn a_new_transfer_leaves_the_names_of_the_windows_downloads() {
        let device = Device::new();
        let desktop = device.desktop();
        let mut given = Given::default();
        given.add(&device.0.join("Downloads/report.pdf"));
        assert_eq!(
            desktop.new_transfer("report.pdf", false, &given).unwrap(),
            device.0.join("Downloads/report (1).pdf")
        );
    }

    #[test]
    fn a_transfer_replaces_only_the_apps_files() {
        let device = Device::new();
        let given = Given::default();
        let phone = device.phone();
        device.write("documents/report.pdf", "old");
        for name in ["report.pdf", "new.pdf"] {
            let path = phone.new_transfer(name, true, &given).unwrap();
            assert_eq!(path, device.0.join("documents").join(name));
        }
        assert_eq!(device.read("documents/report.pdf"), "old");
        assert!(!device.0.join("documents/new.pdf").exists(), "the crate makes it");
        fs::create_dir(device.0.join("documents/photos")).unwrap();
        let folder = phone.new_transfer("photos", true, &given).unwrap_err();
        assert!(folder.contains("is a folder or a link"), "{folder}");

        let mut desktop = device.desktop();
        let new = device.0.join("Downloads/new.pdf");
        assert_eq!(desktop.new_transfer("new.pdf", true, &given).unwrap(), new);
        assert!(!new.exists());
        let refused = "report.pdf already exists in Downloads, and this app didn't save it. Choose another name.";
        for contents in ["private", ""] {
            let report = device.write("Downloads/report.pdf", contents);
            assert_eq!(desktop.new_transfer("report.pdf", true, &given).unwrap_err(), refused);
            fs::remove_file(report).unwrap();
        }
        let report = PathBuf::from(device.write("Downloads/report.pdf", "ours"));
        assert!(desktop.remember(&report));
        assert_eq!(desktop.new_transfer("report.pdf", true, &given).unwrap(), report);
        assert_eq!(device.read("Downloads/report.pdf"), "ours");
    }

    #[test]
    fn a_transfer_goes_on_under_the_name_it_kept() {
        let device = Device::new();
        let given = Given::default();
        let mut desktop = device.desktop();
        let tour = device.0.join("Downloads/tour.mp4");
        device.write("Downloads/.tour.mp4.part", "half");
        assert!(desktop.new_transfer("tour.mp4", true, &given).is_err(), "no record says whose it is");

        device.write("Downloads/.tour.mp4.part.json", "{}");
        assert_eq!(desktop.new_transfer("tour.mp4", true, &given).unwrap(), tour, "the user deleted the empty file");
        device.write("Downloads/tour.mp4", "");
        assert_eq!(desktop.new_transfer("tour.mp4", true, &given).unwrap(), tour);
        device.write("Downloads/tour.mp4", "the user's");
        assert!(desktop.new_transfer("tour.mp4", true, &given).is_err());
        // An older copy that the app saved, which the download was to replace.
        assert!(desktop.remember(&tour));
        assert_eq!(desktop.new_transfer("tour.mp4", true, &given).unwrap(), tour);
    }

    #[test]
    fn an_unfinished_transfer_is_not_listed_and_waits_for_the_next_start() {
        let device = Device::new();
        let phone = device.phone();
        for name in [".tour.mp4.part", ".tour.mp4.part.json", ".lairport-notes.pdf.part", "tour.mp4"] {
            device.write(&format!("documents/{name}"), "");
        }
        assert_eq!(phone.list(None).unwrap(), [device.0.join("documents/tour.mp4")]);
        phone.delete_old_parts();
        assert_eq!(device.names("documents").len(), 4);
    }

    #[test]
    fn a_page_names_a_store_by_one_json_file() {
        for path in ["lairport.json", "draft.json"] {
            assert_eq!(store_file(path), Ok(()));
        }
        let refused = [
            "/etc/passwd",
            "/home/me/.config/x.json",
            "../x.json",
            "a/b.json",
            "C:\\x.json",
            "C:x.json",
            "cookies.db",
            "json",
            "..",
            "",
        ];
        for path in refused {
            assert_eq!(
                store_file(path).unwrap_err(),
                "The store can only open a .json file in the app's own data folder.",
                "{path}"
            );
        }
    }
}

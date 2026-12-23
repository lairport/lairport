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
    fn new(own: Vec<PathBuf>, downloads: Option<PathBuf>, saved: Saved) -> Answer<Self> {
        for folder in &own {
            create_folder(folder)?;
        }
        Ok(Self { own, downloads, saved })
    }

    /// The real path of a file or folder the page may read.
    fn inside(&self, path: &Path) -> Answer<PathBuf> {
        let real = self.real(path)?;
        if self.owns(&real) || self.is_saved(&real) {
            return Ok(real);
        }
        let path = path.display();
        Err(format!("{path} is outside the app's own folders, so the app can't reach it."))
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
        let bare = matches!((parts.next(), parts.next()), (Some(Component::Normal(_)), None));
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
            return Err(format!("{shown} is a link to a missing file. Choose another name."));
        }
        let name = full.file_name().ok_or(format!("{shown} names no file."))?;
        let folder = full.parent().and_then(|folder| fs::canonicalize(folder).ok());
        Ok(folder.ok_or(format!("The folder of {shown} doesn't exist."))?.join(name))
    }

    fn owns(&self, real: &Path) -> bool {
        let mut folders = self.own.iter().filter_map(|folder| fs::canonicalize(folder).ok());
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
        self.saved.retain(|path, time| created(Path::new(path)) == Some(*time));
        self.saved.insert(shown(&real), time);
        true
    }

    /// Where a download named `name` goes: the first of the app's own folders on phones, and a free
    /// name in Downloads on the desktop, such as `report (1).pdf`.
    fn destination(&self, name: &str) -> Answer<PathBuf> {
        let colon = cfg!(windows) && name.contains(':');
        if matches!(name, "" | "." | "..") || name.contains(['/', '\\']) || colon {
            let hint = "Use a name without a folder, such as report.pdf.";
            return Err(format!("`{name}` isn't a file name. {hint}"));
        }
        let Some(downloads) = &self.downloads else {
            self.inside(Path::new(name))?;
            return Ok(self.own[0].join(name));
        };
        create_folder(downloads)?;
        let mut path = downloads.join(name);
        let mut number = 1;
        while fs::symlink_metadata(&path).is_ok() && !self.is_left_empty(&path) {
            path = downloads.join(numbered(name, number));
            number += 1;
        }
        Ok(path)
    }

    /// Whether `path` is what a download of this app that failed left behind.
    fn is_left_empty(&self, path: &Path) -> bool {
        let empty = fs::metadata(path).is_ok_and(|file| file.len() == 0);
        empty && fs::canonicalize(path).is_ok_and(|real| self.is_saved(&real))
    }

    fn move_file(&self, from: &str, to: &str, overwrite: bool) -> Answer<PathBuf> {
        let from = self.file(from)?;
        let real = self.target(Path::new(to))?;
        if same_file(&from, &real) {
            return rename_in_place(from, &self.own[0].join(to));
        }
        write(&real, overwrite, || {
            // Between two disks rename can't move, so it copies.
            fs::rename(&from, &real).or_else(|_| {
                copy(&from, &real)?;
                fs::remove_file(&from)
            })
        })?;
        Ok(real)
    }

    fn copy_file(&self, from: &str, to: &str, overwrite: bool) -> Answer<PathBuf> {
        let from = self.file(from)?;
        let real = self.target(Path::new(to))?;
        if !same_file(&from, &real) {
            write(&real, overwrite, || copy(&from, &real))?;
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
        let mut files: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        let saved = saved.into_iter().flat_map(BTreeMap::keys).map(PathBuf::from);
        files.extend(saved.filter(|path| self.is_saved(path)));
        files.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
        Ok(files)
    }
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
    let name = real.file_name().unwrap_or_default().to_string_lossy();
    let what = "already exists in Downloads, and this app didn't save it.";
    format!("{name} {what} Choose another name.")
}

fn has_colon(name: &std::ffi::OsStr) -> bool {
    name.to_string_lossy().contains(':')
}

fn shown(path: &Path) -> String {
    path.to_string_lossy().into_owned()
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

/// Runs `work`, which writes `to`. A new `to` is claimed first, so a file that appears there
/// during a long copy isn't replaced.
fn write(to: &Path, overwrite: bool, work: impl FnOnce() -> io::Result<()>) -> Answer<()> {
    if to.is_dir() {
        return Err(format!("{} is a folder.", to.display()));
    }
    let claim = OpenOptions::new().write(true).create_new(true).open(to);
    let new = match claim {
        Ok(_) => true,
        Err(error) if error.kind() != ErrorKind::AlreadyExists => return Err(fail(error)),
        Err(_) if overwrite => false,
        Err(_) => {
            let hint = "Pass { overwrite: true } to replace it.";
            return Err(format!("{} already exists. {hint}", to.display()));
        }
    };
    work().map_err(|error| {
        if new {
            let _ = fs::remove_file(to);
        }
        fail(error)
    })
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    replace(to, |part| fs::copy(from, part).map(drop))
}

/// Has `fill` write a temporary file beside `to`, then renames it, so `to` is never half written.
fn replace(to: &Path, fill: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let part = to.with_file_name(format!(".lairport-{}-{number}.part", std::process::id()));
    let done = fill(&part).and_then(|()| fs::rename(&part, to));
    if done.is_err() {
        let _ = fs::remove_file(&part);
    }
    done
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
            Places::new(own.map(|folder| self.0.join(folder)).to_vec(), None, Saved::new()).unwrap()
        }

        fn desktop(&self) -> Places {
            let own = ["data/lairport-files", "cache/lairport-files"].map(|folder| self.0.join(folder));
            Places::new(own.to_vec(), Some(self.0.join("Downloads")), Saved::new()).unwrap()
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
                .destination("dangling")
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
                phone.destination(name).unwrap_err().contains("isn't a file name"),
                "{name}"
            );
            assert!(
                desktop.destination(name).unwrap_err().contains("isn't a file name"),
                "{name}"
            );
        }
        device.write("documents/report.pdf", "old");
        assert_eq!(
            phone.destination("report.pdf").unwrap(),
            device.0.join("documents/report.pdf")
        );

        let free =
            |places: &Places, name: &str| shown(Path::new(places.destination(name).unwrap().file_name().unwrap()));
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
        assert_eq!(desktop.new_download("report.pdf", &[]).unwrap(), at("report.pdf"));
        assert_eq!(desktop.new_download("a\\b.pdf", &[]).unwrap(), at("a_b.pdf"));
        assert!(desktop.new_download("..", &[]).is_err());

        // Two downloads at once, of which neither has a file yet.
        let coming = [at("report.pdf"), at("report (1).pdf")];
        assert_eq!(desktop.new_download("report.pdf", &coming).unwrap(), at("report (2).pdf"));

        // The WebView can't write over the empty file that a failed download left either.
        let empty = PathBuf::from(device.write("Downloads/report.pdf", ""));
        assert!(desktop.remember(&empty));
        assert_eq!(desktop.destination("report.pdf").unwrap(), empty);
        assert_eq!(desktop.new_download("report.pdf", &[]).unwrap(), at("report (1).pdf"));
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
            write(&old, true, || replace(&old, half)).unwrap_err(),
            "The disk is full."
        );
        assert_eq!(device.read("documents/old"), "old");
        let new = device.0.join("documents/new");
        assert!(write(&new, false, || replace(&new, half)).is_err());
        assert_eq!(device.names("documents"), ["old"]);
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

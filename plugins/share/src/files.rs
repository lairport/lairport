//! The copies in the app's cache that the share sheet gives the other app.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{folders, refusal};

/// The most a file may hold that the page writes in pieces.
const MOST: u64 = 100 * 1024 * 1024;

/// How long a copy stays for the app it was shared to, which may read it long after the sheet closes.
const KEPT_FOR: Duration = Duration::from_secs(24 * 60 * 60);

/// The folder for files the page is still writing, each in one named after its id.
const WRITING: &str = "writing";

/// A file from the page, which is in one of three places.
#[derive(Default, Deserialize)]
pub struct SharedFile {
    #[serde(default)]
    name: String,
    #[serde(default, rename = "type")]
    mime_type: String,
    /// The file's bytes, in base64.
    data: Option<String>,
    /// What the page called the file when it wrote it in pieces.
    id: Option<String>,
    /// A file on the phone: its full path, or its name in the documents folder.
    path: Option<String>,
}

/// A copy for the native code to share. Android finds the type of one without a type by its name.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeFile {
    path: PathBuf,
    mime_type: String,
}

/// The folders the plugin reads from and writes to.
pub struct Places {
    /// The folder in the app's cache for the copies.
    pub copies: PathBuf,
    /// Where a bare name is looked up. Empty when the phone has none, such as with its storage
    /// not mounted, and then no name is found.
    pub documents: PathBuf,
    /// The app's other folders, whose files a page may share by their full path.
    pub others: Vec<PathBuf>,
}

/// Adds one base64 piece to the file the page writes as `id`.
pub fn write(copies: &Path, id: &str, name: &str, data: &str) -> Result<(), Value> {
    let path = written(copies, id, name)?;
    let bytes = decode(name, data)?;

    if path.metadata().map_or(0, |file| file.len()) + bytes.len() as u64 > MOST {
        let _ = fs::remove_dir_all(folder_of(&path));
        return Err(refusal(
            "notAllowed",
            format!("The file \"{name}\" is over 100 MB. Download it to the phone, then share its path."),
        ));
    }
    fs::create_dir_all(folder_of(&path))
        .and_then(|()| OpenOptions::new().create(true).append(true).open(&path))
        .and_then(|mut file| file.write_all(&bytes))
        .map_err(|error| not_saved(name, error))
}

/// Puts the files of one share in a new folder, and gives that folder and the copies in it. When
/// one file can't be shared, none are, and the folder is deleted.
pub fn gather(places: &Places, files: Vec<SharedFile>) -> Result<(PathBuf, Vec<NativeFile>), Value> {
    let folder = places.copies.join(unique());
    let gathered = files
        .into_iter()
        .enumerate()
        // Each file in its own folder, so two files with the same name both arrive.
        .map(|(number, file)| copy(places, &folder.join(number.to_string()), file))
        .collect::<Result<_, _>>();

    match gathered {
        Ok(files) => Ok((folder, files)),
        Err(error) => {
            let _ = fs::remove_dir_all(&folder);
            Err(error)
        }
    }
}

/// Deletes the copies and the half-written files that are more than a day old.
pub fn sweep(copies: &Path) {
    let now = SystemTime::now();
    for folder in [copies.join(WRITING), copies.to_owned()] {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let changed = entry.metadata().and_then(|entry| entry.modified());
            if entry.file_name() != WRITING && changed.is_ok_and(|changed| is_old(changed, now)) {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
}

fn is_old(changed: SystemTime, now: SystemTime) -> bool {
    now.duration_since(changed).is_ok_and(|age| age > KEPT_FOR)
}

/// A folder name no other share has: the counter starts again with each launch, and the time does not.
fn unique() -> String {
    static LAUNCH: LazyLock<u128> =
        LazyLock::new(|| SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis());
    static NEXT: AtomicU64 = AtomicU64::new(0);

    format!("{}-{}", *LAUNCH, NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Puts one file in `folder`, under the name the receiving app shows.
fn copy(places: &Places, folder: &Path, file: SharedFile) -> Result<NativeFile, Value> {
    let SharedFile { mut name, mime_type, data, id, path } = file;
    let create = |name: &str| {
        let copy = folder.join(file_name(name));
        fs::create_dir_all(folder).map(|()| copy).map_err(|error| not_saved(name, error))
    };

    let copy = match (data, id, path) {
        (Some(data), None, None) => {
            let bytes = decode(&name, &data)?;
            let copy = create(&name)?;
            fs::write(&copy, bytes).map_err(|error| not_saved(&name, error))?;
            copy
        }
        (None, Some(id), None) => {
            let written = written(&places.copies, &id, &name)?;
            if !written.is_file() {
                let message = format!("The file \"{name}\" was never written. Write it before you share it.");
                return Err(refusal("notAllowed", message));
            }
            let copy = create(&name)?;
            fs::rename(&written, &copy).map_err(|error| not_saved(&name, error))?;
            let _ = fs::remove_dir(folder_of(&written));
            copy
        }
        (None, None, Some(path)) => {
            let source = on_phone(places, &path)?;
            if name.is_empty() {
                name = path;
            }
            let copy = create(&with_extension(&name, &source))?;
            fs::copy(source, &copy).map_err(|error| not_saved(&name, error))?;
            copy
        }
        _ => {
            let message = format!("Give the file \"{name}\" one of `data`, `id`, or `path`.");
            return Err(refusal("notAllowed", message));
        }
    };

    Ok(NativeFile { path: copy, mime_type })
}

/// The file at a path from the page, which must be in one of the app's own folders.
fn on_phone(places: &Places, path: &str) -> Result<PathBuf, Value> {
    let full = Path::new(path);
    if !full.is_absolute() && (path.is_empty() || path.contains(['/', '\\'])) {
        let message = format!(
            "\"{path}\" isn't a full path or a file name. Pass a full path, or the name of a file in the documents folder, such as \"report.pdf\"."
        );
        return Err(refusal("notAllowed", message));
    }

    // A full path replaces the folder it is joined to.
    let file = places.documents.join(full);
    if !file.exists() {
        return Err(refusal("notAllowed", format!("There is no file at \"{path}\" to share.")));
    }
    let mut own = places.others.clone();
    own.push(places.documents.clone());
    folders::within(&file, &own).ok_or_else(|| {
        let message = format!(
            "\"{path}\" isn't a file in the app's own folders. Share one from the documents folder or a `lairport-files` folder."
        );
        refusal("notAllowed", message)
    })
}

/// Where the page writes the file it calls `id`.
fn written(copies: &Path, id: &str, name: &str) -> Result<PathBuf, Value> {
    let known = (1..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !known {
        let message = format!("\"{id}\" can't be the id of a file. Use 1 to 64 letters, digits, or dashes.");
        return Err(refusal("notAllowed", message));
    }
    Ok(copies.join(WRITING).join(id).join(file_name(name)))
}

fn folder_of(file: &Path) -> &Path {
    file.parent().expect("a file is in a folder")
}

fn decode(name: &str, data: &str) -> Result<Vec<u8>, Value> {
    base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|error| refusal("notAllowed", format!("The file \"{name}\" isn't valid base64: {error}.")))
}

fn not_saved(name: &str, error: std::io::Error) -> Value {
    refusal("unavailable", format!("The file \"{name}\" could not be copied to share: {error}."))
}

/// `name` as a file name the receiving app can show: its last path component, without
/// characters file systems refuse, and never empty.
fn file_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last.chars().map(|c| if c.is_control() || ":*?\"<>|".contains(c) { '_' } else { c }).collect();
    match clean.trim().trim_start_matches('.') {
        "" => "file".to_owned(),
        trimmed => trimmed.to_owned(),
    }
}

/// `name` with the extension of `source` when it has none, as the phone finds the file's type by it.
/// The end of "Receipt No. 42" or "Tour 1.2" isn't one.
fn with_extension(name: &str, source: &Path) -> String {
    let name = file_name(name);
    let is_one = |end: &str| end.chars().all(char::is_alphanumeric) && end.chars().any(char::is_alphabetic);
    let extension =
        |path: &Path| path.extension().and_then(|end| end.to_str()).filter(|end| is_one(end)).map(str::to_owned);

    match extension(source) {
        Some(end) if extension(Path::new(&name)).is_none() => format!("{}.{end}", name.trim_end_matches('.')),
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The folders of an app on a phone, deleted when the test ends.
    struct Phone {
        root: PathBuf,
        places: Places,
    }

    impl Phone {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!("lairport-share-{}-{}", std::process::id(), unique()));
            let documents = root.join("documents");
            let others = vec![root.join("missing"), root.join("cache/lairport-files")];
            fs::create_dir_all(&documents).unwrap();
            fs::create_dir_all(&others[1]).unwrap();
            Self { places: Places { copies: root.join("cache/lairport-share"), documents, others }, root }
        }

        fn file(&self, path: &str, text: &str) -> String {
            let path = self.root.join(path);
            fs::write(&path, text).unwrap();
            path.to_str().unwrap().to_owned()
        }

        fn write(&self, id: &str, name: &str, data: &str) -> Result<(), Value> {
            write(&self.places.copies, id, name, data)
        }

        /// Shares `files` as the page sends them, giving the folder and each copy's name and text.
        fn share(&self, files: Value) -> Result<(PathBuf, Vec<(String, String)>), Value> {
            let (folder, files) = gather(&self.places, serde_json::from_value(files).unwrap())?;
            let read = |file: NativeFile| {
                let name = file.path.file_name().unwrap().to_str().unwrap().to_owned();
                (name, fs::read_to_string(&file.path).unwrap())
            };
            Ok((folder, files.into_iter().map(read).collect()))
        }

        /// The message of the refusal, which leaves no copy behind.
        fn refused(&self, files: Value) -> String {
            let error = self.share(files).unwrap_err();
            assert_eq!(error["code"], "notAllowed", "{error}");
            let left = fs::read_dir(&self.places.copies).into_iter().flatten().flatten();
            assert_eq!(left.filter(|entry| entry.file_name() != WRITING).count(), 0);
            error["message"].as_str().unwrap().to_owned()
        }
    }

    impl Drop for Phone {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn named(name: &str, text: &str) -> (String, String) {
        (name.to_owned(), text.to_owned())
    }

    #[test]
    fn shares_a_file_by_its_path_or_its_name_and_leaves_it_there() {
        let phone = Phone::new();
        let report = phone.file("documents/report.pdf", "report");
        let photo = phone.file("cache/lairport-files/1-a.jpg", "photo");

        let files = json!([{ "path": "report.pdf" }, { "path": report }, { "path": photo, "name": "Beach.jpg" }]);
        let (_, copies) = phone.share(files).unwrap();

        assert_eq!(copies, [named("report.pdf", "report"), named("report.pdf", "report"), named("Beach.jpg", "photo")]);
        assert!(Path::new(&report).exists() && Path::new(&photo).exists());
    }

    #[test]
    fn keeps_the_extension_of_a_file_given_a_name_without_one() {
        let phone = Phone::new();
        let video = phone.file("cache/lairport-files/1-a.mp4", "video");
        phone.file("documents/LICENSE", "text");
        let named_as = |path: &str, name: &str| {
            let (_, copies) = phone.share(json!([{ "path": path, "name": name }])).unwrap();
            copies[0].0.clone()
        };

        for (name, copy) in [
            ("Tour", "Tour.mp4"),
            ("Tour.", "Tour.mp4"),
            ("Tour No. 42", "Tour No. 42.mp4"),
            ("Tour 1.2", "Tour 1.2.mp4"),
            ("Tour.MP4", "Tour.MP4"),
            ("Tour.mov", "Tour.mov"),
        ] {
            assert_eq!(named_as(&video, name), copy);
        }
        assert_eq!(named_as("LICENSE", "Terms"), "Terms");
    }

    #[test]
    fn shares_nothing_outside_the_app_folders() {
        let phone = Phone::new();
        phone.file("documents/a.pdf", "a");
        let cookies = phone.file("cache/Cookies", "secret");
        let dots = phone.root.join("documents/../cache/Cookies");

        for path in [&*cookies, dots.to_str().unwrap(), phone.places.documents.to_str().unwrap(), "."] {
            let message = phone.refused(json!([{ "path": "a.pdf" }, { "path": path }]));
            assert!(message.contains("isn't a file in the app's own folders"), "{message}");
        }
        for path in ["../cache/Cookies", "folder/a.pdf", ""] {
            assert!(phone.refused(json!([{ "path": path }])).contains("isn't a full path or a file name"), "{path}");
        }
        assert_eq!(phone.refused(json!([{ "path": "b.pdf" }])), "There is no file at \"b.pdf\" to share.");
    }

    #[cfg(unix)]
    #[test]
    fn follows_no_link_out_of_the_app_folders() {
        let phone = Phone::new();
        let cookies = phone.file("cache/Cookies", "secret");
        std::os::unix::fs::symlink(cookies, phone.places.documents.join("a.pdf")).unwrap();
        assert!(phone.refused(json!([{ "path": "a.pdf" }])).contains("the app's own folders"));
    }

    #[test]
    fn shares_a_file_written_in_pieces_once() {
        let phone = Phone::new();
        // "one ", "two" and an empty file.
        phone.write("a-1", "notes.txt", "b25lIA==").unwrap();
        phone.write("a-1", "notes.txt", "dHdv").unwrap();
        phone.write("a-2", "empty.txt", "").unwrap();
        let files =
            json!([{ "id": "a-1", "name": "notes.txt", "type": "text/plain" }, { "id": "a-2", "name": "empty.txt" }]);

        let (_, copies) = phone.share(files.clone()).unwrap();

        assert_eq!(copies, [named("notes.txt", "one two"), named("empty.txt", "")]);
        assert_eq!(fs::read_dir(phone.places.copies.join(WRITING)).unwrap().count(), 0);
        let error = phone.share(files).unwrap_err();
        assert_eq!(error["message"], "The file \"notes.txt\" was never written. Write it before you share it.");
    }

    #[test]
    fn refuses_an_id_that_could_leave_its_folder() {
        let phone = Phone::new();
        for id in ["../x", "", ".", "a/b", "é", &"a".repeat(65)] {
            assert_eq!(phone.write(id, "a.txt", "aGk=").unwrap_err()["code"], "notAllowed", "{id}");
            assert!(phone.refused(json!([{ "id": id, "name": "a.txt" }])).contains("can't be the id"), "{id}");
        }
        assert!(!phone.places.copies.exists());
        phone.write(&"a".repeat(64), "../../a.txt", "aGk=").unwrap();
        assert!(phone.places.copies.join(WRITING).join("a".repeat(64)).join("a.txt").exists());
    }

    #[test]
    fn refuses_a_piece_that_makes_a_file_too_large() {
        let phone = Phone::new();
        phone.write("a", "tour.mp4", "aGk=").unwrap();
        let folder = phone.places.copies.join(WRITING).join("a");
        // A sparse file, two bytes short of the limit.
        OpenOptions::new().write(true).open(folder.join("tour.mp4")).unwrap().set_len(MOST - 2).unwrap();

        phone.write("a", "tour.mp4", "aGk=").unwrap();
        let error = phone.write("a", "tour.mp4", "aGk=").unwrap_err();

        assert!(error["message"].as_str().unwrap().contains("over 100 MB"), "{error}");
        assert!(!folder.exists());
    }

    #[test]
    fn takes_each_file_from_one_place() {
        let phone = Phone::new();
        let (_, copies) = phone.share(json!([{ "name": "a.txt", "type": "", "data": "aGk=" }])).unwrap();
        assert_eq!(copies, [named("a.txt", "hi")]);
        let _ = fs::remove_dir_all(&phone.places.copies);

        for file in [json!({ "name": "a.txt" }), json!({ "name": "a.txt", "data": "", "path": "a.txt" })] {
            assert_eq!(phone.refused(json!([file])), "Give the file \"a.txt\" one of `data`, `id`, or `path`.");
        }
        assert!(phone.refused(json!([{ "name": "a.txt", "data": "?" }])).contains("isn't valid base64"));
    }

    #[test]
    fn gives_each_share_its_own_folder() {
        let phone = Phone::new();
        let file = json!([{ "name": "a.txt", "data": "" }]);
        assert_ne!(phone.share(file.clone()).unwrap().0, phone.share(file).unwrap().0);
    }

    #[test]
    fn sweeps_only_what_is_a_day_old() {
        let phone = Phone::new();
        let (new, _) = phone.share(json!([{ "name": "a.txt", "data": "" }])).unwrap();
        let (old, _) = phone.share(json!([{ "name": "b.txt", "data": "" }])).unwrap();
        phone.write("new", "a.txt", "").unwrap();
        phone.write("old", "b.txt", "").unwrap();
        let writing = phone.places.copies.join(WRITING);
        let long_ago = SystemTime::now() - KEPT_FOR - Duration::from_secs(60);
        for folder in [&old, &writing.join("old"), &writing] {
            fs::File::open(folder).unwrap().set_modified(long_ago).unwrap();
        }

        sweep(&phone.places.copies);

        assert!(new.exists() && writing.join("new").exists());
        assert!(!old.exists() && !writing.join("old").exists());
        sweep(&phone.root.join("missing"));
    }

    #[test]
    fn counts_a_day_from_the_last_change() {
        let now = SystemTime::now();
        assert!(!is_old(now, now));
        assert!(!is_old(now - KEPT_FOR, now));
        assert!(is_old(now - KEPT_FOR - Duration::from_secs(1), now));
        // The phone's clock was set back.
        assert!(!is_old(now + KEPT_FOR, now));
    }

    #[test]
    fn keeps_the_name_the_receiving_app_shows() {
        assert_eq!(file_name("Receipt 42.pdf"), "Receipt 42.pdf");
        assert_eq!(file_name("café ✓.jpg"), "café ✓.jpg");
    }

    #[test]
    fn never_writes_outside_its_folder() {
        assert_eq!(file_name("../../shared_prefs/secrets.xml"), "secrets.xml");
        assert_eq!(file_name("C:\\Users\\ada\\photo.png"), "photo.png");
        assert_eq!(file_name(".."), "file");
        assert_eq!(file_name(".hidden"), "hidden");
        assert_eq!(file_name(""), "file");
    }

    #[test]
    fn replaces_characters_file_systems_refuse() {
        assert_eq!(file_name("a:b?c*.txt"), "a_b_c_.txt");
        assert_eq!(file_name("line\nbreak.txt"), "line_break.txt");
    }
}

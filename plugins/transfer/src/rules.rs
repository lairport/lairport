//! The files a page may reach when the app passes no rules of its own.

use std::fs::{self, OpenOptions};
use std::io::{Error, ErrorKind, Result as IoResult};
use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager, Runtime};

use crate::download::{is_kept, part};
use crate::folders::within;
use crate::Rules;

/// The folder under the app's data and cache folders that pages may reach. The rest of both holds
/// cookies, preferences and databases.
const FOLDER: &str = "lairport-files";

impl<R: Runtime> Rules<R> {
    pub(crate) fn own() -> Self {
        Self {
            upload: |app, path| Places::of(app)?.upload(path),
            download: |app, name, overwrite| Places::of(app)?.download(name, overwrite),
            saved: |_, _| Ok(()),
        }
    }
}

struct Places {
    /// Where downloads go: the documents folder on phones, and Downloads on the desktop.
    downloads: PathBuf,
    /// The folders that belong to the app. A bare name to upload is in the first.
    own: Vec<PathBuf>,
}

impl Places {
    /// Creates the folders too, since a folder that does not exist can't be resolved.
    fn of<R: Runtime>(app: &AppHandle<R>) -> Result<Self, String> {
        let path = app.path();
        let find = || -> tauri::Result<Self> {
            let files = [path.app_data_dir()?.join(FOLDER), path.app_cache_dir()?.join(FOLDER)];
            let downloads = match cfg!(mobile) {
                true => path.document_dir()?,
                // A Linux system without a desktop's folder settings names no Downloads.
                false => path.download_dir().or_else(|_| path.home_dir().map(|home| home.join("Downloads")))?,
            };
            let own = cfg!(mobile).then(|| downloads.clone()).into_iter().chain(files).collect();
            Ok(Self { downloads, own })
        };
        let places = find().map_err(|error| format!("The app's folders could not be found: {error}"))?;

        for folder in places.own.iter().chain([&places.downloads]) {
            fs::create_dir_all(folder)
                .map_err(|error| format!("The folder {} could not be created: {error}", folder.display()))?;
        }

        Ok(places)
    }

    fn upload(&self, path: &str) -> Result<PathBuf, String> {
        let full = Path::new(path);
        let file = if full.is_absolute() {
            let name = full.file_name().and_then(|name| name.to_str()).unwrap_or_default();
            check_name(name).map(|()| full.to_owned())
        } else {
            check_name(path).map(|()| self.own[0].join(path))
        }?;

        within(&file, &self.own).ok_or_else(|| {
            format!("`{path}` isn't a file in the app's own folders. Upload a file from the `{FOLDER}` folder, or one the app downloaded on a phone.")
        })
    }

    fn download(&self, name: &str, overwrite: bool) -> Result<PathBuf, String> {
        check_name(name)?;
        let path = self.downloads.join(name);

        if !overwrite {
            return claim_free_name(&self.downloads, name)
                .map_err(|error| format!("`{name}` could not be saved: {error}"));
        }

        if self.own.contains(&self.downloads) {
            return match path.symlink_metadata() {
                Ok(there) if !there.is_file() => {
                    Err(format!("`{name}` is a folder or a link, so it can't be replaced. Choose another name."))
                }
                _ => Ok(path),
            };
        }

        // The user's own Downloads folder.
        match claim(&path) {
            Ok(()) => Ok(path),
            // An earlier try took the name, and `resume` kept it for this one.
            Err(_) if is_kept(&path) => Ok(path),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => Err(format!(
                "`{name}` already exists in Downloads, and the app can't replace it. Choose another name, or leave out `overwrite`."
            )),
            Err(error) => Err(format!("`{name}` could not be saved: {error}")),
        }
    }
}

fn check_name(name: &str) -> Result<(), String> {
    // On Windows, `report.pdf:notes` is a hidden stream of `report.pdf`.
    let stream = cfg!(windows) && name.contains(':');

    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\']) || stream {
        return Err(format!("`{name}` isn't a file name. Use a name without a folder, such as `report.pdf`."));
    }

    Ok(())
}

/// Creates an empty file named `name`, or `report (1).pdf` when `report.pdf` is taken, so two
/// downloads can't take the same name.
fn claim_free_name(folder: &Path, name: &str) -> IoResult<PathBuf> {
    let (stem, extension) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    };
    let mut path = folder.join(name);
    let mut number = 1;

    loop {
        match claim(&path) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                path = folder.join(format!("{stem} ({number}){extension}"));
                number += 1;
            }
            claimed => return claimed.map(|()| path),
        }
    }
}

/// Creates an empty file at `path`, which must be free, and so must the name the download uses
/// until it is complete.
fn claim(path: &Path) -> IoResult<()> {
    if part(path).symlink_metadata().is_ok() {
        return Err(Error::from(ErrorKind::AlreadyExists));
    }

    OpenOptions::new().write(true).create_new(true).open(path).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Folder;

    /// The folders of an app on a phone, where downloads go to the app's own documents folder.
    fn phone(root: &Path) -> Places {
        let folder = |name: &str| {
            let folder = root.join(name);
            fs::create_dir_all(&folder).unwrap();
            folder
        };
        let documents = folder("documents");
        Places { downloads: documents.clone(), own: vec![documents, folder("data/lairport-files")] }
    }

    fn desktop(root: &Path) -> Places {
        let mut places = phone(root);
        places.own.remove(0);
        places
    }

    #[test]
    fn uploads_a_file_by_name_or_full_path() {
        let root = Folder::new();
        let phone = phone(&root);
        let file = root.join("documents/report.pdf");
        fs::write(&file, "a").unwrap();
        let recording = root.join("data/lairport-files/a.m4a");
        fs::write(&recording, "a").unwrap();

        let file = file.canonicalize().unwrap();
        assert_eq!(phone.upload("report.pdf").unwrap(), file);
        assert_eq!(phone.upload(file.to_str().unwrap()).unwrap(), file);
        assert!(phone.upload(recording.to_str().unwrap()).is_ok());
        assert!(desktop(&root).upload("a.m4a").is_ok());
    }

    #[test]
    fn uploads_nothing_outside_the_app_folders() {
        let root = Folder::new();
        let phone = phone(&root);
        fs::write(root.join("data/Cookies"), "secret").unwrap();
        fs::write(root.join("documents/x"), "a").unwrap();
        let full = |path: &str| root.join(path).to_str().unwrap().to_owned();

        for path in ["/etc/passwd", "../x", "a/b.pdf", "a\\b.pdf", "", ".", "..", "missing.pdf"] {
            assert!(phone.upload(path).is_err(), "{path}");
        }
        for path in ["data/Cookies", "documents/../data/Cookies", "data/lairport-files", "documents/.."] {
            assert!(phone.upload(&full(path)).is_err(), "{path}");
        }
        // A file in the user's Downloads, which the app may not read.
        assert!(desktop(&root).upload(&full("documents/x")).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn follows_no_link_out_of_the_app_folders() {
        use std::os::unix::fs::symlink;

        let root = Folder::new();
        let phone = phone(&root);
        fs::write(root.join("data/Cookies"), "secret").unwrap();
        symlink(root.join("data/Cookies"), root.join("documents/out")).unwrap();
        symlink(root.join("data/new"), root.join("documents/dangling")).unwrap();

        for name in ["out", "dangling"] {
            assert!(phone.upload(name).is_err(), "{name}");
            assert!(phone.download(name, true).unwrap_err().contains("Choose another name"), "{name}");
            assert_eq!(phone.download(name, false).unwrap(), root.join(format!("documents/{name} (1)")));
        }
        assert!(!root.join("data/new").exists());
    }

    #[test]
    fn downloads_take_a_name_and_never_a_path() {
        let root = Folder::new();
        for name in ["/etc/passwd", "../x", "a/b.pdf", "a\\b.pdf", "", ".", ".."] {
            for overwrite in [false, true] {
                assert!(phone(&root).download(name, overwrite).unwrap_err().contains("isn't a file name"), "{name}");
            }
        }
    }

    #[test]
    fn a_taken_name_gets_a_number() {
        let root = Folder::new();
        let phone = phone(&root);
        let names = |name: &str| {
            let path = phone.download(name, false).unwrap();
            path.file_name().unwrap().to_str().unwrap().to_owned()
        };

        assert_eq!([names("report.pdf"), names("report.pdf")], ["report.pdf", "report (1).pdf"]);
        assert_eq!(names("report.pdf"), "report (2).pdf");
        assert_eq!([names("notes"), names("notes")], ["notes", "notes (1)"]);
        assert_eq!([names(".env"), names(".env")], [".env", ".env (1)"]);

        fs::write(root.join("documents/.photo.jpg.part"), "someone else's").unwrap();
        assert_eq!(names("photo.jpg"), "photo (1).jpg");
    }

    #[test]
    fn replaces_a_file_only_in_the_app_folders() {
        let root = Folder::new();
        let phone = phone(&root);
        let file = root.join("documents/report.pdf");
        fs::write(&file, "old").unwrap();

        assert_eq!(phone.download("report.pdf", true).unwrap(), file);
        assert!(desktop(&root).download("report.pdf", true).unwrap_err().contains("already exists in Downloads"));
        assert!(desktop(&root).download("new.pdf", true).is_ok());
        assert_eq!(fs::read(&file).unwrap(), b"old");
    }

    #[test]
    fn a_name_kept_for_a_resumed_download_can_be_used_again() {
        let root = Folder::new();
        let file = desktop(&root).download("new.pdf", true).unwrap();
        fs::write(part(&file), "ne").unwrap();
        assert!(desktop(&root).download("new.pdf", true).is_err());

        fs::write(root.join("documents/.new.pdf.part.json"), "{}").unwrap();
        assert_eq!(desktop(&root).download("new.pdf", true).unwrap(), file);
        fs::write(&file, "the user's own").unwrap();
        assert!(desktop(&root).download("new.pdf", true).is_err());
    }
}

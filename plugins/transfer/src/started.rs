//! The downloads that have started, written down in the app's data folder. An app that is closed
//! during one deletes what it left at the next start, without a search of the user's folders.

use std::fs::{self, File, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager, Runtime};

use crate::download::delete_left;

/// The note of one running download: its target, and whether the empty file there is only a claim
/// on the name. Dropping it deletes the note.
#[derive(Debug)]
pub struct Started {
    note: PathBuf,
    /// Locked until the download ends, also when the app is killed.
    _lock: File,
}

impl Started {
    /// Gives `None` when the note can't be written. The download can still succeed.
    pub fn new(folder: &Path, target: &Path, claimed: bool) -> Option<Self> {
        let json = serde_json::to_vec(&(target, claimed)).ok()?;
        fs::create_dir_all(folder).ok()?;
        let (note, mut file) = (0..1000).find_map(|number| {
            let note = folder.join(format!("{number}.json"));
            File::create_new(&note).ok().map(|file| (note, file))
        })?;

        // Before the write, so another copy of the app never reads a note that isn't locked yet.
        let _ = file.try_lock();
        let written = file.write_all(&json);
        let started = Self { note, _lock: file };
        written.ok().map(|()| started)
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.note);
    }
}

/// Where the notes are.
pub fn folder<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|folder| folder.join("lairport-transfer"))
}

/// Deletes what an app that was closed left of its downloads, except what `resume` can go on with.
pub fn clean_up(folder: &Path) {
    for note in fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()) {
        let Ok(file) = File::options().read(true).write(true).open(&note) else { continue };
        // Another copy of the app is still downloading. Where files have no locks, there is only one.
        if matches!(file.try_lock(), Err(TryLockError::WouldBlock)) {
            continue;
        }
        if let Ok((target, claimed)) = serde_json::from_reader::<_, (PathBuf, bool)>(&file) {
            delete_left(&target, claimed);
        }
        let _ = fs::remove_file(&note);
    }
}

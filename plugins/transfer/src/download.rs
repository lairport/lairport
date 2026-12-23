//! Saves what a server sends to a file.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use reqwest::header::CONTENT_ENCODING;
use reqwest::{Method, RequestBuilder};
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, Runtime};
use tokio::io::{AsyncWriteExt, BufWriter};

use crate::{on_disk, request, send, Progress, Rules, TransferError};

/// The files that downloads are writing now.
static TARGETS: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

/// A finished download. `name` may differ from the one the page asked for.
#[derive(Debug, Serialize)]
pub struct Saved {
    path: String,
    name: String,
    size: u64,
}

/// Downloads `url` to a file named `name`, in the folder the app's rules choose.
#[tauri::command]
pub async fn download<R: Runtime>(
    app: AppHandle<R>,
    url: String,
    name: String,
    headers: Option<HashMap<String, String>>,
    overwrite: Option<bool>,
    on_progress: Channel<Progress>,
) -> Result<Saved, TransferError> {
    let request = request(Method::GET, &url, headers)?;
    let Rules { download, saved, .. } = *app.state::<Rules<R>>();
    // On phones the folder is the app's own. On the desktop it is the user's.
    let overwrite = overwrite.unwrap_or(cfg!(mobile));

    let handle = app.clone();
    let file =
        on_disk(move || Unfinished::new(download(&handle, &name, overwrite).map_err(TransferError::not_allowed)?))
            .await?;

    save(
        request,
        file,
        move |progress| {
            let _ = on_progress.send(progress);
        },
        move |path| saved(&app, path),
    )
    .await
}

async fn save(
    request: RequestBuilder,
    mut file: Unfinished,
    progress: impl Fn(Progress),
    saved: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
) -> Result<Saved, TransferError> {
    let mut response = send(request).await?;
    // With an encoding, the length is that of the encoded body.
    let encoded = response.headers().contains_key(CONTENT_ENCODING);
    let total = response.content_length().filter(|_| !encoded);

    let failed = |error| not_saved(&file.target, error);
    let mut part = BufWriter::new(tokio::fs::File::create_new(&file.part).await.map_err(failed)?);
    let mut loaded = 0;
    while let Some(chunk) = response.chunk().await? {
        part.write_all(&chunk).await.map_err(failed)?;
        loaded += chunk.len() as u64;
        progress(Progress { loaded, total });
    }
    if total.is_some_and(|total| total != loaded) {
        return Err(TransferError::incomplete());
    }
    part.flush().await.map_err(failed)?;
    // Otherwise a phone that loses power after the rename may keep the name without the bytes.
    part.get_ref().sync_all().await.map_err(failed)?;
    drop(part);

    on_disk(move || {
        fs::rename(&file.part, &file.target).map_err(|error| not_saved(&file.target, error))?;
        file.finished = true;
        #[cfg(target_os = "ios")]
        exclude_from_backup(&file.target);

        if let Err(message) = saved(&file.target) {
            let _ = fs::remove_file(&file.target);
            return Err(TransferError::not_allowed(message));
        }

        Ok(Saved { path: file.target.to_string_lossy().into_owned(), name: name(&file.target), size: loaded })
    })
    .await
}

/// Where a download is written until it is complete: `.report.pdf.part` beside `report.pdf`.
pub fn part(target: &Path) -> PathBuf {
    target.with_file_name(format!(".{}.part", name(target)))
}

fn name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn not_saved(target: &Path, error: io::Error) -> TransferError {
    TransferError::new(
        None,
        format!("`{}` could not be saved: {error}. Check the free space and try again.", name(target)),
    )
}

/// A download that isn't complete. Dropping it deletes the part, and the empty file that holds the
/// name, but never an older copy.
#[derive(Debug)]
struct Unfinished {
    target: PathBuf,
    part: PathBuf,
    finished: bool,
}

impl Unfinished {
    fn new(target: PathBuf) -> Result<Self, TransferError> {
        if !TARGETS.lock().unwrap_or_else(PoisonError::into_inner).insert(target.clone()) {
            return Err(TransferError::not_allowed(format!(
                "`{}` is already being downloaded. Wait until it has finished, or use another name.",
                name(&target)
            )));
        }

        let part = part(&target);
        // Left by an app that was closed during a download.
        let _ = fs::remove_file(&part);
        Ok(Self { target, part, finished: false })
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        if !self.finished {
            let _ = fs::remove_file(&self.part);
            if fs::symlink_metadata(&self.target).is_ok_and(|there| there.is_file() && there.len() == 0) {
                let _ = fs::remove_file(&self.target);
            }
        }
        TARGETS.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.target);
    }
}

/// Keeps a download out of iCloud and computer backups, since the app can fetch it again. Apple
/// refuses apps that back up such files. The download is still good when this fails.
#[cfg(target_os = "ios")]
fn exclude_from_backup(path: &Path) {
    use objc2_foundation::{NSNumber, NSURLIsExcludedFromBackupKey, NSURL};

    if let Some(url) = NSURL::from_file_path(path) {
        // SAFETY: the key takes a boolean NSNumber.
        let _ =
            unsafe { url.setResourceValue_forKey_error(Some(&NSNumber::new_bool(true)), NSURLIsExcludedFromBackupKey) };
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tauri::async_runtime::block_on;

    use super::*;
    use crate::tests::{server, Folder};

    const COMPLETE: &str = "HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nnew";

    /// Downloads `answer` to `target`, resolving the result and the progress messages.
    fn fetch(answer: &'static str, target: &Path) -> (Result<Saved, TransferError>, Vec<Progress>) {
        let (url, served) = server(answer);
        let messages = Arc::new(Mutex::new(Vec::new()));
        let seen = messages.clone();
        let saved = block_on(save(
            request(Method::GET, &url, None).unwrap(),
            Unfinished::new(target.to_owned()).unwrap(),
            move |progress| seen.lock().unwrap().push(progress),
            |_| Ok(()),
        ));
        served.join().unwrap();
        let messages = messages.lock().unwrap().clone();
        (saved, messages)
    }

    fn files(folder: &Path) -> Vec<String> {
        fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect()
    }

    #[test]
    fn replaces_the_file_once_the_download_is_complete() {
        let folder = Folder::new();
        let target = folder.join("report.pdf");
        fs::write(&target, "old").unwrap();
        fs::write(part(&target), "left by an earlier run").unwrap();

        let (saved, messages) = fetch(COMPLETE, &target);

        let saved = saved.unwrap();
        assert_eq!((saved.path.as_str(), saved.name.as_str(), saved.size), (target.to_str().unwrap(), "report.pdf", 3));
        assert_eq!(messages.last().map(|last| (last.loaded, last.total)), Some((3, Some(3))));
        assert_eq!(fs::read(&target).unwrap(), b"new");
        assert_eq!(files(&folder), ["report.pdf"]);
    }

    #[test]
    fn an_empty_file_is_a_complete_download() {
        let folder = Folder::new();
        let (saved, _) = fetch("HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n", &folder.join("empty.txt"));

        assert_eq!(saved.unwrap().size, 0);
        assert_eq!(files(&folder), ["empty.txt"]);
    }

    #[test]
    fn a_download_that_ends_early_leaves_the_old_file_whole() {
        let folder = Folder::new();
        let target = folder.join("report.pdf");
        fs::write(&target, "old").unwrap();

        for answer in [
            "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nnew",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nnew\r\n",
        ] {
            assert_eq!(fetch(answer, &target).0.unwrap_err().code, Some("incomplete"));
            assert_eq!(fs::read(&target).unwrap(), b"old");
            assert_eq!(files(&folder), ["report.pdf"]);
        }
    }

    #[test]
    fn a_failed_download_gives_its_name_back() {
        let folder = Folder::new();
        let target = folder.join("report.pdf");
        fs::write(&target, "").unwrap();

        let error = fetch("HTTP/1.1 403 Forbidden\r\nContent-Length: 8\r\n\r\nExpired.", &target).0.unwrap_err();

        assert_eq!((error.code, error.status, error.body.as_deref()), (Some("http"), Some(403), Some("Expired.")));
        assert!(files(&folder).is_empty());
    }

    #[test]
    fn a_server_that_does_not_answer_is_a_network_error() {
        let folder = Folder::new();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        drop(listener);

        let request = request(Method::GET, &url, None).unwrap();
        let file = Unfinished::new(folder.join("report.pdf")).unwrap();
        let error = block_on(save(request, file, |_| (), |_| Ok(()))).unwrap_err();

        assert_eq!(error.code, Some("network"));
        assert!(error.message.contains("refused"), "{}", error.message);
    }

    #[test]
    fn an_encoded_download_has_no_total() {
        let folder = Folder::new();
        let answer = "HTTP/1.1 200 OK\r\nContent-Encoding: br\r\nContent-Length: 3\r\n\r\nnew";
        let (saved, messages) = fetch(answer, &folder.join("report.pdf"));

        assert_eq!(saved.unwrap().size, 3);
        assert_eq!(messages.last().map(|last| (last.loaded, last.total)), Some((3, None)));
    }

    #[test]
    fn a_file_the_app_refuses_after_the_download_is_deleted() {
        let folder = Folder::new();
        let (url, _served) = server(COMPLETE);
        let request = request(Method::GET, &url, None).unwrap();
        let file = Unfinished::new(folder.join("report.pdf")).unwrap();
        let refuse = |path: &Path| {
            assert_eq!(fs::read(path).unwrap(), b"new");
            Err("The file could not be recorded.".to_owned())
        };

        let error = block_on(save(request, file, |_| (), refuse)).unwrap_err();

        assert_eq!(error.message, "The file could not be recorded.");
        assert!(files(&folder).is_empty());
    }

    #[test]
    fn two_downloads_never_write_the_same_file() {
        let folder = Folder::new();
        let target = folder.join("report.pdf");
        let first = Unfinished::new(target.clone()).unwrap();

        assert!(Unfinished::new(target.clone()).unwrap_err().message.contains("already being downloaded"));
        drop(first);
        assert!(Unfinished::new(target).is_ok());
    }
}

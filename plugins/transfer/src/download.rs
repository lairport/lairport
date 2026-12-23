//! Saves what a server sends to a file.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderValue, CONTENT_ENCODING, CONTENT_RANGE, ETAG, IF_RANGE, RANGE};
use reqwest::{Method, RequestBuilder, Response, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, Runtime};
use tokio::io::{AsyncWriteExt, BufWriter};

use crate::progress::{Progress, Reporter};
use crate::running::Running;
use crate::started::{self, Started};
use crate::{on_disk, request, send, Rules, TransferError, IDLE};

/// How long a part waits for the page to go on with it.
pub const KEPT_FOR: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// The longest name in bytes. Most disks take 255, and a part's name and a number need the rest.
const LONGEST: usize = 240;

/// The files that downloads are writing now, and the records of those that may go on later. In
/// lowercase, since `Report.pdf` and `report.pdf` are one file on Android, macOS and Windows.
static TAKEN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// A finished download. `name` may differ from the one the page asked for.
#[derive(Debug, Serialize)]
pub struct Saved {
    path: String,
    name: String,
    size: u64,
}

/// Downloads `url` to a file named `name`, in the folder the app's rules choose. The page can
/// cancel it by `id`. With `resume`, a download that loses its connection goes on at the next call.
#[tauri::command]
// Each argument is one that the page gives by name.
#[allow(clippy::too_many_arguments)]
pub async fn download<R: Runtime>(
    app: AppHandle<R>,
    id: Option<String>,
    url: String,
    name: String,
    headers: Option<HashMap<String, String>>,
    overwrite: Option<bool>,
    resume: Option<bool>,
    on_progress: Channel<Progress>,
) -> Result<Saved, TransferError> {
    let transfer = app.state::<Running>().start(id)?;
    let request = request(Method::GET, &url, headers, Some(IDLE))?;
    let Rules { download, saved, .. } = *app.state::<Rules<R>>();
    // On phones the folder is the app's own. On the desktop it is the user's.
    let overwrite = overwrite.unwrap_or(cfg!(mobile));
    let resume = resume.unwrap_or(false);
    if name.len() > LONGEST {
        return Err(TransferError::not_allowed(format!(
            "The name `{name}` is too long. Use a shorter one, of at most {LONGEST} bytes."
        )));
    }

    let handle = app.clone();
    let (file, size) = transfer
        .run(async {
            let mut file = on_disk(move || {
                let target = download(&handle, &name, overwrite).map_err(TransferError::not_allowed)?;
                let mut file = Unfinished::new(target, Wanted { name, url, overwrite, resume })?;
                file.started =
                    started::folder(&handle).and_then(|folder| Started::new(&folder, &file.target.0, file.claimed));
                Ok(file)
            })
            .await?;
            let progress = |progress| {
                let _ = on_progress.send(progress);
            };
            let size = file.fetch(request, progress).await?;
            Ok((file, size))
        })
        .await?;

    // Too late to cancel: the page gets the file that is there.
    on_disk(move || file.finish(size, |path| saved(&app, path))).await
}

/// Where a download is written until it is complete: `.report.pdf.part` beside `report.pdf`.
pub fn part(target: &Path) -> PathBuf {
    target.with_file_name(format!(".{}.part", name(target)))
}

/// Where `resume` writes down what a part is: `.report.pdf.part.json`.
fn record(target: &Path) -> PathBuf {
    target.with_file_name(format!(".{}.part.json", name(target)))
}

/// Whether `target` is only a name that an earlier try took, for the next to go on with. The user
/// may have deleted the empty file, and can't see the part.
pub fn is_kept(target: &Path) -> bool {
    let is_gone = fs::symlink_metadata(target).is_err_and(|error| error.kind() == io::ErrorKind::NotFound);

    (is_gone || is_empty(target)) && record(target).is_file()
}

/// Deletes what downloads left in `folder` and nothing has touched for `age`.
pub fn delete_old_parts(folder: &Path, age: Duration) {
    let is_old = |entry: &fs::DirEntry| {
        entry.metadata().is_ok_and(|there| {
            there.is_file() && there.modified().is_ok_and(|time| time.elapsed().is_ok_and(|passed| passed >= age))
        })
    };

    for entry in fs::read_dir(folder).into_iter().flatten().flatten().filter(is_old) {
        let path = entry.path();
        let Some(hidden) = name(&path).strip_prefix('.').map(str::to_owned) else { continue };

        if let Some(target) = hidden.strip_suffix(".part") {
            if let Some(target) = Taken::new(folder.join(target)).filter(|_| !target.is_empty()) {
                discard(&target.0, is_claimed(&target.0));
            }
        } else if let Some(target) = hidden.strip_suffix(".part.json") {
            let Some(record) = Taken::new(path) else { continue };
            // The part itself may come later in this loop, and only the record says whose the empty file is.
            match Taken::new(folder.join(target)).filter(|target| is_claimed(&target.0)) {
                Some(target) => discard(&target.0, true),
                None => drop(fs::remove_file(&record.0)),
            }
        }
    }
}

/// Deletes what a closed app left of a download to `target`, unless `resume` can go on with it.
pub fn delete_left(target: &Path, claimed: bool) {
    if !record(target).is_file() {
        discard(target, claimed);
    }
}

/// Whether another download is writing `target` now.
pub fn is_taken(target: &Path) -> bool {
    TAKEN.lock().unwrap_or_else(PoisonError::into_inner).contains(&key(target))
}

fn key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

/// Whether an earlier download that `resume` kept made the empty file at `target`.
fn is_claimed(target: &Path) -> bool {
    Record::read(&record(target)).is_some_and(|record| record.claimed && record.name == name(target))
}

/// Deletes the part of `target` with its record. With `claimed`, also the empty file that holds the
/// name. Without it, an empty file there is an older copy.
fn discard(target: &Path, claimed: bool) {
    let _ = fs::remove_file(part(target));
    let _ = fs::remove_file(record(target));
    if claimed && is_empty(target) {
        let _ = fs::remove_file(target);
    }
}

fn is_empty(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|there| there.is_file() && there.len() == 0)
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

/// What a record keeps of `url`. The address itself can hold a signature or a token, and other
/// programs can read Downloads.
fn fingerprint(url: &str) -> String {
    Sha256::digest(url).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The length of the file in an answer. With an encoding, the header gives that of the encoded body.
fn length(response: &Response) -> Option<u64> {
    response.content_length().filter(|_| !response.headers().contains_key(CONTENT_ENCODING))
}

/// The size of the whole file, when `response` is the part of it from `start`.
fn size_from(response: &Response, start: u64) -> Option<u64> {
    let range = response.headers().get(CONTENT_RANGE)?.to_str().ok()?.strip_prefix("bytes ")?;
    let (sent, size) = range.split_once('/')?;
    let (first, _) = sent.split_once('-')?;

    size.parse().ok().filter(|_| first.parse() == Ok(start))
}

/// A path that no other download may use until this is dropped.
#[derive(Debug)]
struct Taken(PathBuf);

impl Taken {
    fn new(path: PathBuf) -> Option<Self> {
        TAKEN.lock().unwrap_or_else(PoisonError::into_inner).insert(key(&path)).then(|| Self(path))
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        TAKEN.lock().unwrap_or_else(PoisonError::into_inner).remove(&key(&self.0));
    }
}

/// What the page asked for.
struct Wanted {
    name: String,
    url: String,
    overwrite: bool,
    resume: bool,
}

/// What a part is, so that a later call can go on with it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Record {
    /// The `fingerprint` of the address.
    url: String,
    etag: String,
    /// The name the download took, such as `report (1).pdf` when the page asked for `report.pdf`.
    name: String,
    /// Whether the empty file of that name is the download's own, and not an older copy.
    claimed: bool,
}

impl Record {
    fn read(path: &Path) -> Option<Self> {
        let record: Self = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        // Another program can write to Downloads, and must not choose a file elsewhere.
        (name(Path::new(&record.name)) == record.name).then_some(record)
    }
}

/// A download that isn't complete. Dropping it deletes the part, and the empty file that holds the
/// name, unless a later call may go on with them.
#[derive(Debug)]
struct Unfinished {
    target: Taken,
    /// Whether the empty file at `target` only holds the name.
    claimed: bool,
    part: PathBuf,
    /// The `fingerprint` of the address.
    url: String,
    /// The record under the name the page asked for, which is how the next call finds the part.
    /// `None` without `resume`, or when another download of that name has it.
    record: Option<Taken>,
    /// The version that the part is of. `None` when the part can't be gone on with.
    etag: Option<String>,
    keep: bool,
    started: Option<Started>,
}

impl Unfinished {
    /// Starts a download to `target`, or goes on with the part that an earlier one left.
    fn new(target: PathBuf, wanted: Wanted) -> Result<Self, TransferError> {
        let Wanted { name: asked, url, overwrite, resume } = wanted;
        let url = fingerprint(&url);
        // Without `overwrite` the rules made the file. On the desktop other programs use the folder,
        // so a free name is held there too.
        let made = !overwrite || !cfg!(mobile) && fs::File::create_new(&target).is_ok();
        let claimed = made || is_claimed(&target);
        let record_path = record(&target.with_file_name(name(Path::new(&asked))));
        let taken = Taken::new(record_path.clone());

        if let Some(earlier) = taken.as_ref().and_then(|_| Record::read(&record_path)) {
            let kept = target.with_file_name(&earlier.name);
            let elsewhere = kept != target;

            if let Some(kept) = Taken::new(kept) {
                let is_same = earlier.url == url
                    // A download under the kept name itself may have replaced the part.
                    && Record::read(&record(&kept.0)).as_ref() == Some(&earlier)
                    && (!elsewhere
                        || !overwrite
                            && (earlier.claimed && is_empty(&kept.0) || fs::File::create_new(&kept.0).is_ok()));

                if resume && is_same {
                    if elsewhere && is_empty(&target) {
                        let _ = fs::remove_file(&target);
                    }
                    let part = part(&kept.0);
                    return Ok(Self {
                        target: kept,
                        claimed,
                        part,
                        url,
                        record: taken,
                        etag: Some(earlier.etag),
                        keep: false,
                        started: None,
                    });
                }
                if elsewhere {
                    discard(&kept.0, earlier.claimed);
                }
                let _ = fs::remove_file(&record_path);
            }
        }

        let Some(target) = Taken::new(target.clone()) else {
            // The running download may be to the same name in other letter case.
            if made && is_empty(&target) {
                let _ = fs::remove_file(&target);
            }
            return Err(TransferError::not_allowed(format!(
                "`{}` is already being downloaded. Wait until it has finished, or use another name.",
                name(&target)
            )));
        };
        let part = part(&target.0);
        // Left by an app that was closed while it replaced an older copy.
        let _ = fs::remove_file(&part);
        let _ = fs::remove_file(record(&target.0));

        Ok(Self {
            target,
            claimed,
            part,
            url,
            record: taken.filter(|_| resume),
            etag: None,
            keep: false,
            started: None,
        })
    }

    /// Writes what the server sends to the part, and gives the size of the whole file.
    async fn fetch(&mut self, request: RequestBuilder, progress: impl FnMut(Progress)) -> Result<u64, TransferError> {
        let fetched = self.receive(request, progress).await;

        if let Err(error) = &fetched {
            self.keep = self.etag.is_some() && matches!(error.code, Some("incomplete" | "network" | "timeout"));
        }

        fetched
    }

    async fn receive(&mut self, request: RequestBuilder, progress: impl FnMut(Progress)) -> Result<u64, TransferError> {
        let (mut response, start, total) = match self.go_on(&request).await? {
            Some(rest) => rest,
            None => {
                let response = send(request).await?;
                let total = length(&response);
                (response, 0, total)
            }
        };

        let target = self.target.0.clone();
        let failed = |error| not_saved(&target, error);
        let part = if start > 0 {
            tokio::fs::OpenOptions::new().append(true).open(&self.part).await
        } else {
            let _ = tokio::fs::remove_file(&self.part).await;
            tokio::fs::File::create_new(&self.part).await
        };
        let mut part = BufWriter::new(part.map_err(failed)?);
        // An unfinished file can wait here for days.
        #[cfg(target_os = "ios")]
        exclude_from_backup(&self.part);
        self.remember(&response, start).await;

        let mut loaded = start;
        let mut progress = Reporter::new(total, progress);
        let ended = loop {
            match response.chunk().await {
                Ok(Some(chunk)) => {
                    part.write_all(&chunk).await.map_err(failed)?;
                    loaded += chunk.len() as u64;
                    progress.moved(loaded);
                }
                Ok(None) if total.is_some_and(|total| total != loaded) => break Err(TransferError::incomplete()),
                Ok(None) => break Ok(loaded),
                Err(error) => break Err(error.into()),
            }
        };
        // Also after an error, since the next call may go on from here.
        part.flush().await.map_err(failed)?;
        let size = ended?;
        // Otherwise a phone that loses power after the rename may keep the name without the bytes.
        part.get_ref().sync_all().await.map_err(failed)?;
        progress.finished(size);

        Ok(size)
    }

    /// Asks for the rest of the part that an earlier call left: the answer, where it starts, and
    /// the size of the whole file. `None` when the download must start again.
    async fn go_on(&self, request: &RequestBuilder) -> Result<Option<(Response, u64, Option<u64>)>, TransferError> {
        let start = fs::symlink_metadata(&self.part).map_or(0, |there| if there.is_file() { there.len() } else { 0 });
        let etag = self.etag.as_deref().and_then(|etag| HeaderValue::from_str(etag).ok());
        let (Some(etag), Some(request), true) = (etag, request.try_clone(), start > 0) else {
            return Ok(None);
        };
        let range = HeaderValue::from_str(&format!("bytes={start}-")).expect("a number is a valid header");

        match send(request.headers(HeaderMap::from_iter([(RANGE, range), (IF_RANGE, etag.clone())]))).await {
            Ok(response) if response.status() == StatusCode::PARTIAL_CONTENT => {
                let same = response.headers().get(ETAG).is_none_or(|now| *now == etag);
                let total = size_from(&response, start).filter(|_| same);
                Ok(total.map(|total| (response, start, Some(total))))
            }
            // The server has another version, or no ranges, and sends the whole file.
            Ok(response) => {
                let total = length(&response);
                Ok(Some((response, 0, total)))
            }
            Err(error) if error.status == Some(StatusCode::RANGE_NOT_SATISFIABLE.as_u16()) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Writes down which version the part is of. Only a strong ETag promises the same bytes.
    async fn remember(&mut self, response: &Response, start: u64) {
        let Some(asked) = &self.record else { return };

        if start == 0 {
            let etag = response.headers().get(ETAG).filter(|_| response.status() == StatusCode::OK);
            let etag = etag.and_then(|etag| etag.to_str().ok()).filter(|etag| etag.starts_with('"'));
            self.etag = etag.map(str::to_owned);
        }

        let records = [asked.0.clone(), record(&self.target.0)];
        if let Some(etag) = &self.etag {
            let (url, name) = (self.url.clone(), name(&self.target.0));
            let record = Record { url, etag: etag.clone(), name, claimed: self.claimed };
            let json = serde_json::to_vec(&record).unwrap_or_default();
            for path in &records {
                if tokio::fs::write(path, &json).await.is_err() {
                    // The download itself can still succeed.
                    self.etag = None;
                    break;
                }
            }
        }
        if self.etag.is_none() {
            for path in &records {
                let _ = tokio::fs::remove_file(path).await;
            }
        }
    }

    /// Gives the complete file its name.
    fn finish(mut self, size: u64, saved: impl FnOnce(&Path) -> Result<(), String>) -> Result<Saved, TransferError> {
        let target = &self.target.0;
        fs::rename(&self.part, target).map_err(|error| not_saved(target, error))?;
        self.forget();
        self.keep = true;
        let target = &self.target.0;
        #[cfg(target_os = "ios")]
        exclude_from_backup(target);

        if let Err(message) = saved(target) {
            let _ = fs::remove_file(target);
            return Err(TransferError::not_allowed(message));
        }

        Ok(Saved { path: target.to_string_lossy().into_owned(), name: name(target), size })
    }

    fn forget(&self) {
        let _ = fs::remove_file(record(&self.target.0));
        if let Some(asked) = &self.record {
            let _ = fs::remove_file(&asked.0);
        }
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        if !self.keep {
            self.forget();
            discard(&self.target.0, self.claimed);
        }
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
    use tauri::async_runtime::block_on;

    use super::*;
    use crate::tests::{serve, server, stall, Folder};

    const COMPLETE: &str = "HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nnew";

    fn wanted(target: &Path, url: &str, resume: bool) -> Wanted {
        Wanted { name: name(target), url: url.to_owned(), overwrite: true, resume }
    }

    /// Downloads `url` to `target`, resolving the result and the progress messages.
    fn save(target: &Path, wanted: Wanted, idle: Duration) -> (Result<Saved, TransferError>, Vec<Progress>) {
        let mut messages = Vec::new();
        let request = request(Method::GET, &wanted.url, None, Some(idle)).unwrap();
        let mut file = Unfinished::new(target.to_owned(), wanted).unwrap();
        let size = block_on(file.fetch(request, |progress| messages.push(progress)));
        (size.and_then(|size| file.finish(size, |_| Ok(()))), messages)
    }

    fn fetch(answer: &'static str, target: &Path) -> (Result<Saved, TransferError>, Vec<Progress>) {
        let (url, served) = server(answer);
        let saved = save(target, wanted(target, &url, false), IDLE);
        served.join().unwrap();
        saved
    }

    /// The first half of `abcdef`, before the connection closes.
    const HALF: &str = "HTTP/1.1 200 OK\r\nETag: \"1\"\r\nContent-Length: 6\r\n\r\nabc";
    const REST: &str =
        "HTTP/1.1 206 Partial Content\r\nETag: \"1\"\r\nContent-Range: bytes 3-5/6\r\nContent-Length: 3\r\n\r\ndef";

    /// Resumes a download through `answers`, resolving the last result and the head of each request.
    fn resume(target: &Path, answers: Vec<&'static str>, tries: usize) -> (Result<Saved, TransferError>, Vec<String>) {
        let (url, served) = serve(answers, |_| ());
        let mut last = None;
        for _ in 0..tries {
            last = Some(save(target, wanted(target, &url, true), IDLE).0);
        }
        (last.unwrap(), served.join().unwrap().into_iter().map(|(head, _)| head).collect())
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
        const EXPIRED: &str = "HTTP/1.1 403 Forbidden\r\nContent-Length: 8\r\n\r\nExpired.";

        let error = fetch(EXPIRED, &target).0.unwrap_err();
        assert_eq!((error.code, error.status, error.body.as_deref()), (Some("http"), Some(403), Some("Expired.")));
        assert!(files(&folder).is_empty());

        // The empty file that the rules make without `overwrite`.
        fs::write(&target, "").unwrap();
        let (url, _served) = server(EXPIRED);
        assert!(save(&target, Wanted { overwrite: false, ..wanted(&target, &url, false) }, IDLE).0.is_err());
        assert!(files(&folder).is_empty());
    }

    #[test]
    fn an_older_empty_file_is_not_deleted() {
        let folder = Folder::new();
        let target = folder.join("empty.txt");
        fs::write(&target, "").unwrap();

        // With `resume`, the second call finds what the first one kept.
        let answers = vec![HALF, "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n"];
        assert!(resume(&target, answers, 2).0.is_err());
        assert_eq!(files(&folder), ["empty.txt"]);

        let (url, _served) = serve(vec![HALF], |_| ());
        assert!(save(&target, wanted(&target, &url, true), IDLE).0.is_err());
        delete_old_parts(&folder, Duration::ZERO);
        assert_eq!(files(&folder), ["empty.txt"]);
    }

    #[test]
    fn a_server_that_does_not_answer_is_a_network_error() {
        let folder = Folder::new();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        drop(listener);

        let target = folder.join("report.pdf");
        let error = save(&target, wanted(&target, &url, false), IDLE).0.unwrap_err();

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
        let target = folder.join("report.pdf");
        let mut file = Unfinished::new(target.clone(), wanted(&target, &url, false)).unwrap();
        let refuse = |path: &Path| {
            assert_eq!(fs::read(path).unwrap(), b"new");
            Err("The file could not be recorded.".to_owned())
        };

        let size = block_on(file.fetch(request(Method::GET, &url, None, None).unwrap(), |_| ())).unwrap();
        let error = file.finish(size, refuse).unwrap_err();

        assert_eq!(error.message, "The file could not be recorded.");
        assert!(files(&folder).is_empty());
    }

    #[test]
    fn two_downloads_never_write_the_same_file() {
        let folder = Folder::new();
        let target = folder.join("report.pdf");
        let start = || Unfinished::new(target.clone(), wanted(&target, "https://acme.com", false));
        let first = start().unwrap();

        assert!(start().unwrap_err().message.contains("already being downloaded"));
        // One file on a disk that ignores case, and never two parts.
        let other = folder.join("Report.PDF");
        for overwrite in [false, true] {
            let wanted = Wanted { overwrite, ..wanted(&other, "https://acme.com", false) };
            assert!(Unfinished::new(other.clone(), wanted).unwrap_err().message.contains("already being downloaded"));
        }
        assert_eq!(files(&folder), ["report.pdf"]);
        drop(first);
        assert!(start().is_ok());
    }

    #[test]
    fn a_server_that_stops_sending_gives_timeout() {
        let folder = Folder::new();
        let target = folder.join("report.pdf");
        for answer in [HALF, ""] {
            let (url, served) = serve(vec![answer], stall);
            let error = save(&target, wanted(&target, &url, false), Duration::from_millis(200)).0.unwrap_err();

            assert_eq!(error.code, Some("timeout"));
            served.join().unwrap();
            assert!(files(&folder).is_empty());
        }
    }

    #[test]
    fn a_slow_download_has_no_limit_while_bytes_arrive() {
        let folder = Folder::new();
        let target = folder.join("report.pdf");
        let (url, _served) = serve(vec!["HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\n"], |stream| {
            for byte in b"abcdef" {
                std::thread::sleep(Duration::from_millis(150));
                io::Write::write_all(stream, &[*byte]).unwrap();
            }
        });

        assert_eq!(save(&target, wanted(&target, &url, false), Duration::from_millis(600)).0.unwrap().size, 6);
    }

    #[test]
    fn resume_asks_only_for_the_rest() {
        let folder = Folder::new();
        let target = folder.join("report.pdf");
        fs::write(&target, "old").unwrap();

        let (url, served) = serve(vec![HALF, REST], |_| ());
        assert_eq!(save(&target, wanted(&target, &url, true), IDLE).0.unwrap_err().code, Some("incomplete"));
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert_eq!(fs::read(part(&target)).unwrap(), b"abc");
        let (saved, messages) = save(&target, wanted(&target, &url, true), IDLE);

        let requests = served.join().unwrap();
        assert!(!requests[0].0.contains("range"), "{}", requests[0].0);
        assert!(requests[1].0.contains("\r\nrange: bytes=3-\r\n"), "{}", requests[1].0);
        assert!(requests[1].0.contains("\r\nif-range: \"1\"\r\n"), "{}", requests[1].0);
        assert_eq!(saved.unwrap().size, 6);
        assert_eq!(messages.last().map(|last| (last.loaded, last.total)), Some((6, Some(6))));
        assert_eq!(fs::read(&target).unwrap(), b"abcdef");
        assert_eq!(files(&folder), ["report.pdf"]);
    }

    #[test]
    fn resume_goes_on_after_the_user_deletes_the_empty_file() {
        let folder = Folder::new();
        let target = folder.join("report.pdf");
        let (url, _served) = serve(vec![HALF, REST], |_| ());
        assert!(save(&target, wanted(&target, &url, true), IDLE).0.is_err());
        fs::remove_file(&target).unwrap();

        assert!(is_kept(&target));
        assert_eq!(save(&target, wanted(&target, &url, true), IDLE).0.unwrap().size, 6);
        assert_eq!(files(&folder), ["report.pdf"]);
    }

    #[test]
    fn a_record_does_not_hold_the_address() {
        let folder = Folder::new();
        let target = folder.join("report.pdf");
        let (url, _served) = serve(vec![HALF], |_| ());
        let url = format!("{url}?signature=secret");
        assert!(save(&target, wanted(&target, &url, true), IDLE).0.is_err());

        let record = fs::read_to_string(record(&target)).unwrap();
        assert!(!record.contains("secret") && !record.contains("127.0.0.1"), "{record}");
    }

    #[test]
    fn a_file_that_changed_starts_again() {
        for answers in [
            vec![HALF, "HTTP/1.1 200 OK\r\nETag: \"2\"\r\nContent-Length: 3\r\n\r\nnew"],
            // Not the bytes that were asked for, so the whole file is asked for after it.
            vec![
                HALF,
                "HTTP/1.1 206 Partial Content\r\nConnection: close\r\nContent-Range: bytes 0-2/6\r\nContent-Length: 3\r\n\r\nabc",
                COMPLETE,
            ],
            vec![
                HALF,
                "HTTP/1.1 416 Range Not Satisfiable\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
                COMPLETE,
            ],
        ] {
            let folder = Folder::new();
            let target = folder.join("report.pdf");
            let (saved, _) = resume(&target, answers, 2);

            assert_eq!(saved.unwrap().size, 3);
            assert_eq!(fs::read(&target).unwrap(), b"new");
            assert_eq!(files(&folder), ["report.pdf"]);
        }
    }

    #[test]
    fn nothing_is_kept_without_a_strong_etag_or_after_a_refusal() {
        for answers in [
            vec!["HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\nabc"],
            vec!["HTTP/1.1 200 OK\r\nETag: W/\"1\"\r\nContent-Length: 6\r\n\r\nabc"],
            vec![HALF, "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n"],
        ] {
            let folder = Folder::new();
            let tries = answers.len();
            assert!(resume(&folder.join("report.pdf"), answers, tries).0.is_err());
            assert!(files(&folder).is_empty());
        }
    }

    #[test]
    fn resume_keeps_the_name_it_took() {
        let folder = Folder::new();
        fs::write(folder.join("report.pdf"), "the user's own").unwrap();
        // What the rules do without `overwrite`.
        let claim = |name: &str| {
            fs::File::create_new(folder.join(name)).unwrap();
            folder.join(name)
        };
        let wanted =
            |url: &str| Wanted { name: "report.pdf".to_owned(), url: url.to_owned(), overwrite: false, resume: true };

        let (url, _served) = serve(vec![HALF, REST], |_| ());
        assert!(save(&claim("report (1).pdf"), wanted(&url), IDLE).0.is_err());
        assert_eq!(save(&claim("report (2).pdf"), wanted(&url), IDLE).0.unwrap().name, "report (1).pdf");

        let mut left = files(&folder);
        left.sort();
        assert_eq!(left, ["report (1).pdf", "report.pdf"]);
        assert_eq!(fs::read(folder.join("report (1).pdf")).unwrap(), b"abcdef");
        assert_eq!(fs::read(folder.join("report.pdf")).unwrap(), b"the user's own");
    }

    #[test]
    fn a_part_of_another_file_is_never_gone_on_with() {
        let folder = Folder::new();
        let target = folder.join("report.pdf");
        let (url, _served) = serve(vec![HALF], |_| ());
        assert!(save(&target, wanted(&target, &url, true), IDLE).0.is_err());

        let (other, served) = server(COMPLETE);
        assert_eq!(save(&target, wanted(&target, &other, true), IDLE).0.unwrap().size, 3);
        assert!(!served.join().unwrap().0.contains("range"));

        // The kept name was downloaded to under its own name, which replaced the part.
        let record = |url: &str| {
            serde_json::to_vec(&Record {
                url: fingerprint(url),
                etag: "\"1\"".into(),
                name: "b (1).pdf".into(),
                claimed: true,
            })
            .unwrap()
        };
        fs::write(folder.join(".b.pdf.part.json"), record("https://acme.com/1")).unwrap();
        fs::write(folder.join(".b (1).pdf.part.json"), record("https://acme.com/2")).unwrap();
        fs::write(folder.join(".b (1).pdf.part"), "abc").unwrap();
        let wanted =
            Wanted { name: "b.pdf".to_owned(), url: "https://acme.com/1".to_owned(), overwrite: false, resume: true };
        assert_eq!(Unfinished::new(folder.join("b (2).pdf"), wanted).unwrap().etag, None);
    }

    #[test]
    fn old_parts_are_deleted_and_nothing_else() {
        let folder = Folder::new();
        for name in [".a.pdf.part", ".a.pdf.part.json", ".b.pdf.part", ".busy.pdf.part", "c.part", "kept.pdf"] {
            fs::write(folder.join(name), "abc").unwrap();
        }
        let record = Record { url: String::new(), etag: String::new(), name: "a.pdf".to_owned(), claimed: true };
        fs::write(folder.join(".a.pdf.part.json"), serde_json::to_vec(&record).unwrap()).unwrap();
        fs::write(folder.join("a.pdf"), "").unwrap();
        fs::write(folder.join("b.pdf"), "an older copy").unwrap();
        fs::write(folder.join("empty.txt"), "").unwrap();
        let busy = Taken::new(folder.join("busy.pdf"));

        delete_old_parts(&folder, KEPT_FOR);
        assert_eq!(files(&folder).len(), 9);
        delete_old_parts(&folder, Duration::ZERO);
        drop(busy);

        let mut left = files(&folder);
        left.sort();
        assert_eq!(left, [".busy.pdf.part", "b.pdf", "c.part", "empty.txt", "kept.pdf"]);
    }
}

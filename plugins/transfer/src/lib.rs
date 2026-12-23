//! Downloads to a file and uploads from one for Lairport apps, only in the folders the app allows.
//!
//! Pages call it through `native.files` in `@lairport/core`. A page names a file and the app's
//! [`Rules`] say where it is, so a script on the page can't read the app's cookies or replace the
//! user's own files. A download is written beside its target and takes its name only once it is
//! complete, so a transfer that fails leaves an older copy whole.

mod download;
mod folders;
mod progress;
mod rules;
mod running;
mod started;
mod upload;

use std::collections::HashMap;
use std::error::Error;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::Duration;

use reqwest::header::{HeaderMap, CONTENT_LENGTH, TRANSFER_ENCODING};
use reqwest::{Client, Method, RequestBuilder, Response};
use serde::Serialize;
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Manager, Runtime, Url};

/// How long the server may take to accept a connection.
const CONNECT: Duration = Duration::from_secs(30);
/// How long a transfer may go without a byte. A transfer as a whole has no limit.
const IDLE: Duration = Duration::from_secs(60);
/// How long the server may take to answer once it has the whole file, which it may need to process.
const ANSWER: Duration = Duration::from_secs(5 * 60);

/// Which files a page may reach. A refusal is the message the page gets.
pub struct Rules<R: Runtime> {
    /// The file to upload, from a full path or a bare name.
    pub upload: fn(&AppHandle<R>, &str) -> Result<PathBuf, String>,
    /// Where a download goes, from a name. `true` means replace a file of that name: return its
    /// path and create nothing. Otherwise create an empty file under a free name and return its
    /// path, so no other download takes it. That file is deleted when the download fails, unless
    /// `resume` keeps it for the next try.
    pub download: fn(&AppHandle<R>, &str, bool) -> Result<PathBuf, String>,
    /// Called with the final path once a download is complete. A refusal deletes the file.
    pub saved: fn(&AppHandle<R>, &Path) -> Result<(), String>,
}

/// The plugin, for `tauri::Builder::plugin` in any Tauri app. On phones a page may reach the
/// documents folder, and everywhere the `lairport-files` folder in the app's data and cache
/// folders. On the desktop a download is a new file in Downloads.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    with_rules(Rules::own())
}

/// The plugin with your own rules for the files a page may reach. A Lairport app uses this.
pub fn with_rules<R: Runtime>(rules: Rules<R>) -> TauriPlugin<R> {
    Builder::new("lairport-transfer")
        .invoke_handler(tauri::generate_handler![download::download, upload::upload, running::cancel])
        .setup(|app, _| {
            app.manage(rules);
            app.manage(running::Running::default());

            // Before the page can download, so that it gets the same names again.
            if let Some(folder) = started::folder(app) {
                started::clean_up(&folder);
            }

            // On the desktop, downloads go to a folder of the user's, which is not ours to search.
            if cfg!(mobile) {
                let app = app.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    if let Ok(folder) = app.path().document_dir() {
                        download::delete_old_parts(&folder, download::KEPT_FOR);
                    }
                });
            }

            Ok(())
        })
        .build()
}

/// Why a transfer failed, as the page gets it.
#[derive(Debug, Serialize)]
struct TransferError {
    message: String,
    /// `cancelled`, `http`, `incomplete`, `network`, `notAllowed` or `timeout`. A disk that fails during the transfer has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<&'static str>,
    /// The server's status and answer, for `http`.
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    body: Option<String>,
}

impl TransferError {
    fn new(code: impl Into<Option<&'static str>>, message: impl Into<String>) -> Self {
        Self { message: message.into(), code: code.into(), status: None, body: None }
    }

    fn not_allowed(message: impl Into<String>) -> Self {
        Self::new("notAllowed", message)
    }

    fn incomplete() -> Self {
        Self::new("incomplete", "The server sent only part of its answer. Try again.")
    }

    fn timeout() -> Self {
        Self::new("timeout", "The server took too long to answer. Check the network and try again.")
    }
}

impl From<reqwest::Error> for TransferError {
    fn from(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            return Self::timeout();
        }

        // reqwest's own message is only "error sending request". The reason is the last source.
        let mut cause: &(dyn Error + 'static) = &error;
        while let Some(source) = cause.source() {
            if source.downcast_ref::<io::Error>().is_some_and(|error| error.kind() == ErrorKind::UnexpectedEof) {
                return Self::incomplete();
            }
            cause = source;
        }

        Self::new("network", format!("The connection to the server failed: {cause}. Check the network and try again."))
    }
}

/// A request to `url` with the page's headers, which fails after `idle` without a byte from the server.
fn request(
    method: Method,
    url: &str,
    headers: Option<HashMap<String, String>>,
    idle: Option<Duration>,
) -> Result<RequestBuilder, TransferError> {
    let url = Url::parse(url).ok().filter(|url| matches!(url.scheme(), "http" | "https")).ok_or_else(|| {
        TransferError::not_allowed(format!(
            "`{url}` isn't a full web address. Use one such as https://acme.com/report.pdf."
        ))
    })?;
    let mut headers = HeaderMap::try_from(&headers.unwrap_or_default()).map_err(|error| {
        TransferError::not_allowed(format!("A header can't be sent: {error}. Check its name and value."))
    })?;
    // These describe the body, which only this crate knows.
    headers.remove(CONTENT_LENGTH);
    headers.remove(TRANSFER_ENCODING);

    let mut client = Client::builder().connect_timeout(CONNECT);
    if let Some(idle) = idle {
        client = client.read_timeout(idle);
    }

    Ok(client.build()?.request(method, url).headers(headers))
}

/// Sends `request`, and turns an answer that isn't a success into an `http` error.
async fn send(request: RequestBuilder) -> Result<Response, TransferError> {
    let response = request.send().await?;
    let status = response.status();

    if status.is_success() {
        return Ok(response);
    }

    Err(TransferError {
        status: Some(status.as_u16()),
        // The status says what went wrong, even when the body can't be read.
        body: Some(response.text().await.unwrap_or_default()),
        ..TransferError::new("http", format!("The server answered with {status}."))
    })
}

/// Runs work on the disk away from the threads that carry the transfers.
async fn on_disk<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, TransferError> + Send + 'static,
) -> Result<T, TransferError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| TransferError::new(None, format!("The transfer stopped: {error}")))?
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::ops::Deref;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::thread::{spawn, JoinHandle};

    use tauri::async_runtime::block_on;
    use tauri::ipc::Channel;
    use tauri::test::{mock_builder, mock_context, noop_assets, MockRuntime};
    use tauri::App;

    use super::*;

    /// A temporary folder, deleted when the test ends.
    pub struct Folder(PathBuf);

    impl Folder {
        pub fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let folder = std::env::temp_dir().join(format!("lairport-transfer-{}-{number}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }
    }

    impl Deref for Folder {
        type Target = Path;

        fn deref(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// An app whose data folder is `data` in `folder`.
    fn app(folder: &Path) -> App<MockRuntime> {
        let mut context = mock_context(noop_assets());
        // Tauri joins this to the system's folder, and a full path replaces it.
        context.config_mut().identifier = folder.join("data").to_str().unwrap().to_owned();
        mock_builder().build(context).unwrap()
    }

    /// The head of a request, in lowercase, and its body.
    type Request = (String, Vec<u8>);

    /// A server that gives one request `answer`, then closes the connection. Joining it gives the
    /// request.
    pub fn server(answer: &'static str) -> (String, JoinHandle<Request>) {
        let (url, served) = serve(vec![answer], |_| ());
        (url, spawn(move || served.join().unwrap().remove(0)))
    }

    /// A server that gives one request after another its answer, and runs `then` before it closes
    /// each connection.
    pub fn serve(
        answers: Vec<&'static str>,
        then: impl Fn(&mut TcpStream) + Send + 'static,
    ) -> (String, JoinHandle<Vec<Request>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/report.pdf", listener.local_addr().unwrap());

        let served = spawn(move || {
            let answer = |answer: &str| {
                let mut stream = BufReader::new(listener.accept().unwrap().0);
                let mut head = String::new();
                while !head.ends_with("\r\n\r\n") {
                    assert!(stream.read_line(&mut head).unwrap() > 0, "the request ended early");
                }
                let head = head.to_lowercase();
                let length = head.lines().find_map(|line| line.strip_prefix("content-length: "));
                let mut body = vec![0; length.map_or(0, |length| length.parse().unwrap())];
                stream.read_exact(&mut body).unwrap();
                stream.get_mut().write_all(answer.as_bytes()).unwrap();
                then(stream.get_mut());
                (head, body)
            };
            answers.into_iter().map(answer).collect()
        });

        (url, served)
    }

    /// For `serve`: sends nothing more, and waits until the client gives up.
    pub fn stall(stream: &mut TcpStream) {
        let _ = stream.read(&mut [0]);
    }

    #[test]
    fn sends_only_to_full_web_addresses() {
        for url in ["/report.pdf", "file:///etc/passwd", "ftp://acme.com/a", ""] {
            let error = request(Method::GET, url, None, None).unwrap_err();
            assert_eq!(error.code, Some("notAllowed"), "{url}");
            assert!(error.message.contains("https://"), "{url}");
        }
    }

    #[test]
    fn a_header_that_cannot_be_sent_is_refused() {
        let headers = HashMap::from([("X Token".to_owned(), "a".to_owned())]);
        assert_eq!(request(Method::GET, "https://acme.com", Some(headers), None).unwrap_err().code, Some("notAllowed"));
    }

    #[test]
    fn a_refusal_has_a_status_and_a_body_only_for_http() {
        let refused = serde_json::to_value(TransferError::not_allowed("No.")).unwrap();
        assert_eq!(refused, serde_json::json!({ "message": "No.", "code": "notAllowed" }));
    }

    /// The folder of the app below, whose rules can't capture one.
    fn app_folder() -> PathBuf {
        std::env::temp_dir().join(format!("lairport-transfer-app-{}", std::process::id()))
    }

    #[test]
    fn the_commands_follow_the_rules_of_the_app() {
        std::fs::create_dir_all(app_folder()).unwrap();
        let folder = Folder(app_folder());
        std::fs::write(app_folder().join("a.txt"), "hello").unwrap();
        let rules = Rules {
            upload: |_, name| match name {
                "a.txt" => Ok(app_folder().join(name)),
                _ => Err(format!("`{name}` is private.")),
            },
            download: |_, name, overwrite| {
                Ok(app_folder().join(format!("{}-{name}", if overwrite { "replaced" } else { "new" })))
            },
            saved: |_, path| {
                std::fs::copy(path, app_folder().join("saved")).map(drop).map_err(|error| error.to_string())
            },
        };
        let app = app(&folder);
        app.handle().plugin(with_rules(rules)).unwrap();
        let upload = |url: &str, path: &str| {
            let (app, channel) = (app.handle().clone(), Channel::new(|_| Ok(())));
            block_on(upload::upload(app, None, url.to_owned(), path.to_owned(), None, None, channel))
        };
        let download = |url: String, overwrite| {
            let (app, channel) = (app.handle().clone(), Channel::new(|_| Ok(())));
            block_on(download::download(app, None, url, "b.txt".to_owned(), None, overwrite, None, channel)).unwrap()
        };
        const ANSWER: &str = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";

        let (url, served) = server(ANSWER);
        assert_eq!(upload(&url, "a.txt").unwrap(), "ok");
        let (head, body) = served.join().unwrap();
        assert!(head.starts_with("post "), "{head}");
        assert_eq!(body, b"hello");
        let refused = upload(&url, "Cookies").unwrap_err();
        assert_eq!((refused.code, refused.message.as_str()), (Some("notAllowed"), "`Cookies` is private."));

        // This runs on a desktop, where a download replaces nothing unless the page asks.
        for (overwrite, name) in [(None, "new-b.txt"), (Some(true), "replaced-b.txt")] {
            let saved = serde_json::to_value(download(server(ANSWER).0, overwrite)).unwrap();
            let path = app_folder().join(name);
            assert_eq!(saved, serde_json::json!({ "path": path, "name": name, "size": 2 }));
            assert_eq!(std::fs::read(path).unwrap(), b"ok");
            assert_eq!(std::fs::read(app_folder().join("saved")).unwrap(), b"ok");
        }
    }

    /// The folder of the app below.
    fn cancel_folder() -> PathBuf {
        std::env::temp_dir().join(format!("lairport-transfer-cancel-{}", std::process::id()))
    }

    #[test]
    fn a_cancelled_transfer_rejects_and_leaves_nothing() {
        std::fs::create_dir_all(cancel_folder()).unwrap();
        let folder = Folder(cancel_folder());
        let app = app(&folder.join("app"));
        let rules = Rules {
            upload: |_, name| Ok(cancel_folder().join(name)),
            download: |_, name, _| Ok(cancel_folder().join(name)),
            saved: |_, _| Ok(()),
        };
        app.handle().plugin(with_rules(rules)).unwrap();
        // Cancels once the first progress message says that bytes have moved.
        let cancel = || {
            let app = app.handle().clone();
            Channel::new(move |_| {
                running::cancel(app.state(), "a".to_owned());
                Ok(())
            })
        };
        let id = || Some("a".to_owned());
        running::cancel(app.state(), "unknown".to_owned());

        let (url, served) = serve(vec!["HTTP/1.1 200 OK\r\nETag: \"1\"\r\nContent-Length: 9\r\n\r\nnew"], stall);
        let handle = app.handle().clone();
        let download =
            download::download(handle, id(), url, "b.txt".to_owned(), None, Some(false), Some(true), cancel());
        assert_eq!(block_on(download).unwrap_err().code, Some("cancelled"));
        served.join().unwrap();
        // Only the app's data folder.
        assert_eq!(std::fs::read_dir(&*folder).unwrap().count(), 1);
        assert_eq!(std::fs::read_dir(folder.join("app/data/lairport-transfer")).unwrap().count(), 0);

        std::fs::write(folder.join("a.txt"), "hello").unwrap();
        let (url, served) = serve(vec![""], stall);
        let handle = app.handle().clone();
        let upload = upload::upload(handle, id(), url, "a.txt".to_owned(), None, None, cancel());
        assert_eq!(block_on(upload).unwrap_err().code, Some("cancelled"));
        served.join().unwrap();
        assert_eq!(std::fs::read(folder.join("a.txt")).unwrap(), b"hello");
    }

    /// The folder of the app below.
    fn closed_folder() -> PathBuf {
        std::env::temp_dir().join(format!("lairport-transfer-closed-{}", std::process::id()))
    }

    #[test]
    fn an_app_closed_during_a_download_leaves_nothing_after_the_next_start() {
        std::fs::create_dir_all(closed_folder()).unwrap();
        let folder = Folder(closed_folder());
        let notes = folder.join("data/lairport-transfer");
        let rules = || Rules {
            upload: |_, name| Ok(closed_folder().join(name)),
            download: |_, name, _| {
                let path = closed_folder().join(name);
                std::fs::File::create_new(&path).map(|_| path).map_err(|error| error.to_string())
            },
            saved: |_, _| Ok(()),
        };
        let first = app(&folder);
        first.handle().plugin(with_rules(rules())).unwrap();

        // Copies what is on the disk while the download runs, which is what a killed app leaves.
        let copied = folder.join("copied");
        let copy = copied.clone();
        let on_progress = Channel::new(move |_| {
            let (notes, target) = (closed_folder().join("data/lairport-transfer"), closed_folder().join("report.pdf"));
            std::fs::create_dir_all(&copy)?;
            std::fs::copy(notes.join("0.json"), copy.join("0.json"))?;
            // A second copy of the app starts, and must leave the running download alone.
            started::clean_up(&notes);
            assert!(target.exists() && download::part(&target).exists());
            Ok(())
        });
        let (url, served) = serve(vec!["HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nnew"], |_| ());
        let (handle, name) = (first.handle().clone(), "report.pdf".to_owned());
        let result = block_on(download::download(handle, None, url, name, None, Some(false), None, on_progress));
        assert_eq!(result.unwrap_err().code, Some("incomplete"));
        served.join().unwrap();
        assert!(!folder.join("report.pdf").exists());
        assert_eq!(std::fs::read_dir(&notes).unwrap().count(), 0);

        let left = |record: bool| {
            std::fs::copy(copied.join("0.json"), notes.join("0.json")).unwrap();
            std::fs::write(folder.join("report.pdf"), "").unwrap();
            std::fs::write(folder.join(".report.pdf.part"), "new").unwrap();
            if record {
                std::fs::write(folder.join(".report.pdf.part.json"), "{}").unwrap();
            }
            app(&folder).handle().plugin(with_rules(rules())).unwrap();
            assert_eq!(std::fs::read_dir(&notes).unwrap().count(), 0);
            [folder.join("report.pdf").exists(), folder.join(".report.pdf.part").exists()]
        };
        assert_eq!(left(false), [false, false]);
        // `resume` can go on with this one.
        assert_eq!(left(true), [true, true]);
    }

    #[test]
    fn a_name_too_long_for_its_part_is_refused_first() {
        let folder = Folder::new();
        let app = app(&folder);
        let refuse = || Rules {
            upload: |_, _| Err(String::new()),
            download: |_, _, _| Err("The rules ran.".to_owned()),
            saved: |_, _| Ok(()),
        };
        app.handle().plugin(with_rules(refuse())).unwrap();
        let download = |name: String| {
            let (app, url, channel) = (app.handle().clone(), "https://acme.com".to_owned(), Channel::new(|_| Ok(())));
            block_on(download::download(app, None, url, name, None, None, None, channel)).unwrap_err()
        };

        let error = download(format!("{}.pdf", "\u{8acb}".repeat(80)));
        assert_eq!(error.code, Some("notAllowed"));
        assert!(error.message.contains("is too long"), "{}", error.message);
        assert_eq!(download("a".repeat(240)).message, "The rules ran.");
        // The longest name still has room for its number and part.
        std::fs::write(folder.join(format!(".{} (9999).part", "a".repeat(240))), "").unwrap();
    }
}

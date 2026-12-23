//! Downloads to a file and uploads from one for Lairport apps, only in the folders the app allows.
//!
//! Pages call it through `native.files` in `@lairport/core`. A page names a file and the app's
//! [`Rules`] say where it is, so a script on the page can't read the app's cookies or replace the
//! user's own files. A download is written beside its target and takes its name only once it is
//! complete, so a transfer that fails leaves an older copy whole.

mod download;
mod folders;
mod rules;
mod upload;

use std::collections::HashMap;
use std::error::Error;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use reqwest::header::{HeaderMap, CONTENT_LENGTH, TRANSFER_ENCODING};
use reqwest::{Client, Method, RequestBuilder, Response};
use serde::Serialize;
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Manager, Runtime, Url};

/// Which files a page may reach. A refusal is the message the page gets.
pub struct Rules<R: Runtime> {
    /// The file to upload, from a full path or a bare name.
    pub upload: fn(&AppHandle<R>, &str) -> Result<PathBuf, String>,
    /// Where a download goes, from a name. `true` means replace a file of that name. Otherwise
    /// create an empty file under a free name and return its path, so no other download takes it.
    /// An empty file there is deleted when the download fails.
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
        .invoke_handler(tauri::generate_handler![download::download, upload::upload])
        .setup(|app, _| {
            app.manage(rules);
            Ok(())
        })
        .build()
}

/// How far a transfer is, in bytes. `total` is `null` when the server gives no length.
#[derive(Clone, Serialize)]
struct Progress {
    loaded: u64,
    total: Option<u64>,
}

/// Why a transfer failed, as the page gets it.
#[derive(Debug, Serialize)]
struct TransferError {
    message: String,
    /// `http`, `incomplete`, `network` or `notAllowed`. A full disk, say, has none.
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
}

impl From<reqwest::Error> for TransferError {
    fn from(error: reqwest::Error) -> Self {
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

/// A request to `url` with the page's headers.
fn request(
    method: Method,
    url: &str,
    headers: Option<HashMap<String, String>>,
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

    Ok(Client::builder().build()?.request(method, url).headers(headers))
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
    use std::net::TcpListener;
    use std::ops::Deref;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::thread::{spawn, JoinHandle};

    use tauri::async_runtime::block_on;
    use tauri::ipc::Channel;
    use tauri::test::mock_app;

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

    /// A server that gives one request `answer`, then closes the connection. Joining it gives the
    /// request's head, in lowercase, and its body.
    pub fn server(answer: &'static str) -> (String, JoinHandle<(String, Vec<u8>)>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/report.pdf", listener.local_addr().unwrap());

        let served = spawn(move || {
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
            (head, body)
        });

        (url, served)
    }

    #[test]
    fn sends_only_to_full_web_addresses() {
        for url in ["/report.pdf", "file:///etc/passwd", "ftp://acme.com/a", ""] {
            let error = request(Method::GET, url, None).unwrap_err();
            assert_eq!(error.code, Some("notAllowed"), "{url}");
            assert!(error.message.contains("https://"), "{url}");
        }
    }

    #[test]
    fn a_header_that_cannot_be_sent_is_refused() {
        let headers = HashMap::from([("X Token".to_owned(), "a".to_owned())]);
        assert_eq!(request(Method::GET, "https://acme.com", Some(headers)).unwrap_err().code, Some("notAllowed"));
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
        let _folder = Folder(app_folder());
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
        let app = mock_app();
        app.handle().plugin(with_rules(rules)).unwrap();
        let upload = |url: &str, path: &str| {
            let (app, channel) = (app.handle().clone(), Channel::new(|_| Ok(())));
            block_on(upload::upload(app, url.to_owned(), path.to_owned(), None, None, channel))
        };
        let download = |url: String, overwrite| {
            let (app, channel) = (app.handle().clone(), Channel::new(|_| Ok(())));
            block_on(download::download(app, url, "b.txt".to_owned(), None, overwrite, channel)).unwrap()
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
}

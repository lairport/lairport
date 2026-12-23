//! Sends a file to a server as the body of a request.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use futures_util::TryStreamExt;
use reqwest::header::CONTENT_LENGTH;
use reqwest::{Body, Method, RequestBuilder};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, Runtime};
use tokio::io::AsyncReadExt;
use tokio::sync::watch;
use tokio::time::{sleep, timeout};
use tokio_util::io::ReaderStream;

use crate::progress::{Progress, Reporter};
use crate::running::Running;
use crate::{on_disk, request, send, Rules, TransferError, ANSWER, IDLE};

/// Uploads the file at `path`, a full path or a bare name, resolving the server's answer as text.
/// The page can cancel it by `id`.
#[tauri::command]
pub async fn upload<R: Runtime>(
    app: AppHandle<R>,
    id: Option<String>,
    url: String,
    path: String,
    method: Option<String>,
    headers: Option<HashMap<String, String>>,
    on_progress: Channel<Progress>,
) -> Result<String, TransferError> {
    let transfer = app.state::<Running>().start(id)?;
    let request = request(self::method(method.as_deref())?, &url, headers, None)?;
    let find = app.state::<Rules<R>>().upload;

    transfer
        .run(async {
            let file = on_disk(move || find(&app, &path).map_err(TransferError::not_allowed)).await?;
            let progress = move |progress| {
                let _ = on_progress.send(progress);
            };
            send_file(request, &file, progress, IDLE, ANSWER).await
        })
        .await
}

fn method(name: Option<&str>) -> Result<Method, TransferError> {
    match name.unwrap_or("POST").to_uppercase().as_str() {
        "POST" => Ok(Method::POST),
        "PUT" => Ok(Method::PUT),
        "PATCH" => Ok(Method::PATCH),
        other => Err(TransferError::not_allowed(format!("`{other}` can't send a file. Use POST, PUT or PATCH."))),
    }
}

async fn send_file(
    request: RequestBuilder,
    path: &Path,
    progress: impl FnMut(Progress) + Send + 'static,
    idle: Duration,
    answer: Duration,
) -> Result<String, TransferError> {
    let unreadable = |error| TransferError::new(None, format!("`{}` could not be read: {error}.", path.display()));
    let file = tokio::fs::File::open(path).await.map_err(unreadable)?;
    let total = file.metadata().await.map_err(unreadable)?.len();

    // No more than the length the request gives, should the file grow meanwhile.
    let mut loaded = 0;
    let mut progress = Reporter::new(Some(total), progress);
    if total == 0 {
        progress.finished(0);
    }
    let (sent, moved) = watch::channel(total == 0);
    let body = ReaderStream::with_capacity(file.take(total), 64 * 1024).inspect_ok(move |chunk| {
        loaded += chunk.len() as u64;
        if loaded == total {
            progress.finished(loaded);
        } else {
            progress.moved(loaded);
        }
        sent.send_replace(loaded == total);
    });

    let request = request.header(CONTENT_LENGTH, total).body(Body::wrap_stream(body));
    tokio::select! {
        text = async { Ok(send(request).await?.text().await?) } => text,
        () = stalled(moved, idle, answer) => Err(TransferError::timeout()),
    }
}

/// Ends once the connection takes no more of the file for `idle`, or the server doesn't answer
/// within `answer` of the last byte. `moved` has a new value for each chunk: whether it is the last.
async fn stalled(mut moved: watch::Receiver<bool>, idle: Duration, answer: Duration) {
    while !*moved.borrow_and_update() {
        match timeout(idle, moved.changed()).await {
            Ok(Ok(())) => {}
            // The server answered before it had the whole file.
            Ok(Err(_)) => break,
            Err(_) => return,
        }
    }

    sleep(answer).await;
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::{Arc, Mutex};

    use tauri::async_runtime::block_on;

    use super::*;
    use crate::tests::{serve, server, Folder};

    #[test]
    fn sends_the_file_as_the_body_with_its_length() {
        let folder = Folder::new();
        let file = folder.join("tour.mp4");
        let bytes: Vec<u8> = (0..200_000u32).map(|number| number as u8).collect();
        fs::write(&file, &bytes).unwrap();
        let (url, served) = server("HTTP/1.1 201 Created\r\nContent-Length: 5\r\n\r\nSaved");
        let headers = HashMap::from([
            ("Content-Type".to_owned(), "video/mp4".to_owned()),
            ("Content-Length".to_owned(), "1".to_owned()),
        ]);
        let last = Arc::new(Mutex::new((0, None)));
        let seen = last.clone();

        let answer = block_on(send_file(
            request(method(Some("put")).unwrap(), &url, Some(headers), None).unwrap(),
            &file,
            move |progress| *seen.lock().unwrap() = (progress.loaded, progress.total),
            IDLE,
            ANSWER,
        ));

        let (head, body) = served.join().unwrap();
        assert_eq!(answer.unwrap(), "Saved");
        assert!(head.starts_with("put /report.pdf "), "{head}");
        assert!(head.contains("content-type: video/mp4\r\n"), "{head}");
        assert_eq!(head.matches("content-length").count(), 1, "{head}");
        assert!(!head.contains("transfer-encoding"), "{head}");
        assert!(body == bytes);
        assert_eq!(*last.lock().unwrap(), (200_000, Some(200_000)));
    }

    #[test]
    fn a_refused_upload_has_the_status_and_the_body() {
        let folder = Folder::new();
        fs::write(folder.join("a.txt"), "a").unwrap();
        let (url, _served) = server("HTTP/1.1 422 Unprocessable Content\r\nContent-Length: 8\r\n\r\nToo big.");

        let request = request(Method::POST, &url, None, None).unwrap();
        let error = block_on(send_file(request, &folder.join("a.txt"), |_| (), IDLE, ANSWER)).unwrap_err();

        assert_eq!((error.code, error.status, error.body.as_deref()), (Some("http"), Some(422), Some("Too big.")));
    }

    #[test]
    fn a_server_that_takes_no_more_of_the_file_gives_timeout() {
        let folder = Folder::new();
        // More than the connection's own buffers hold.
        fs::write(folder.join("tour.mp4"), vec![0; 32 << 20]).unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());

        let request = request(Method::POST, &url, None, None).unwrap();
        let idle = Duration::from_millis(300);
        let error = block_on(send_file(request, &folder.join("tour.mp4"), |_| (), idle, ANSWER)).unwrap_err();

        assert_eq!(error.code, Some("timeout"));
    }

    #[test]
    fn a_server_has_longer_to_answer_than_to_take_the_file() {
        let folder = Folder::new();
        let idle = Duration::from_millis(100);
        for (file, answer, code) in [
            ("hello", Duration::from_secs(10), None),
            ("", Duration::from_secs(10), None),
            ("hello", Duration::from_millis(200), Some("timeout")),
        ] {
            fs::write(folder.join("a.txt"), file).unwrap();
            let (url, _served) = serve(vec![""], |stream| {
                std::thread::sleep(Duration::from_millis(500));
                let _ = std::io::Write::write_all(stream, b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
            });

            let request = request(Method::POST, &url, None, None).unwrap();
            let answered = block_on(send_file(request, &folder.join("a.txt"), |_| (), idle, answer));

            assert_eq!(answered.err().and_then(|error| error.code), code, "{file} {answer:?}");
        }
    }

    #[test]
    fn a_large_upload_gives_few_messages() {
        let folder = Folder::new();
        fs::write(folder.join("tour.mp4"), vec![0; 1000 * 64 * 1024]).unwrap();
        let (url, _served) = server("HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
        let messages = Arc::new(Mutex::new(Vec::new()));
        let seen = messages.clone();
        let started = std::time::Instant::now();

        let request = request(Method::POST, &url, None, None).unwrap();
        let progress = move |progress: Progress| seen.lock().unwrap().push(progress.loaded);
        block_on(send_file(request, &folder.join("tour.mp4"), progress, IDLE, ANSWER)).unwrap();

        let messages = messages.lock().unwrap();
        assert!(messages.len() as u128 <= started.elapsed().as_millis() / 100 + 2, "{}", messages.len());
        assert_eq!(messages.last(), Some(&(1000 * 64 * 1024)));
    }

    #[test]
    fn only_methods_with_a_body_send_a_file() {
        assert_eq!(method(None).unwrap(), Method::POST);
        assert_eq!(method(Some("PATCH")).unwrap(), Method::PATCH);
        assert_eq!(method(Some("GET")).unwrap_err().code, Some("notAllowed"));
    }
}

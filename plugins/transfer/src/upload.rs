//! Sends a file to a server as the body of a request.

use std::collections::HashMap;
use std::path::Path;

use futures_util::TryStreamExt;
use reqwest::header::CONTENT_LENGTH;
use reqwest::{Body, Method, RequestBuilder};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, Runtime};
use tokio::io::AsyncReadExt;
use tokio_util::io::ReaderStream;

use crate::{on_disk, request, send, Progress, Rules, TransferError};

/// Uploads the file at `path`, a full path or a bare name, resolving the server's answer as text.
#[tauri::command]
pub async fn upload<R: Runtime>(
    app: AppHandle<R>,
    url: String,
    path: String,
    method: Option<String>,
    headers: Option<HashMap<String, String>>,
    on_progress: Channel<Progress>,
) -> Result<String, TransferError> {
    let request = request(self::method(method.as_deref())?, &url, headers)?;
    let find = app.state::<Rules<R>>().upload;
    let file = on_disk(move || find(&app, &path).map_err(TransferError::not_allowed)).await?;

    send_file(request, &file, move |progress| {
        let _ = on_progress.send(progress);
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
    progress: impl Fn(Progress) + Send + 'static,
) -> Result<String, TransferError> {
    let unreadable = |error| TransferError::new(None, format!("`{}` could not be read: {error}.", path.display()));
    let file = tokio::fs::File::open(path).await.map_err(unreadable)?;
    let total = file.metadata().await.map_err(unreadable)?.len();

    // No more than the length the request gives, should the file grow meanwhile.
    let mut loaded = 0;
    let body = ReaderStream::with_capacity(file.take(total), 64 * 1024).inspect_ok(move |chunk| {
        loaded += chunk.len() as u64;
        progress(Progress { loaded, total: Some(total) });
    });

    let response = send(request.header(CONTENT_LENGTH, total).body(Body::wrap_stream(body))).await?;
    Ok(response.text().await?)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::{Arc, Mutex};

    use tauri::async_runtime::block_on;

    use super::*;
    use crate::tests::{server, Folder};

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
            request(method(Some("put")).unwrap(), &url, Some(headers)).unwrap(),
            &file,
            move |progress| *seen.lock().unwrap() = (progress.loaded, progress.total),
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

        let request = request(Method::POST, &url, None).unwrap();
        let error = block_on(send_file(request, &folder.join("a.txt"), |_| ())).unwrap_err();

        assert_eq!((error.code, error.status, error.body.as_deref()), (Some("http"), Some(422), Some("Too big.")));
    }

    #[test]
    fn only_methods_with_a_body_send_a_file() {
        assert_eq!(method(None).unwrap(), Method::POST);
        assert_eq!(method(Some("PATCH")).unwrap(), Method::PATCH);
        assert_eq!(method(Some("GET")).unwrap_err().code, Some("notAllowed"));
    }
}

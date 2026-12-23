//! The HTTP agent for Google Play, App Store Connect, and Lairport Cloud. A server that stops
//! answering ends in an error instead of a command that waits forever.

use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use ureq::Body;
use ureq::http::Response;

use crate::{cloud, ui};

/// How often a request, or one part of an upload, is sent before the command gives up.
pub const TRIES: u32 = 3;

/// An agent that waits 2 minutes for an answer.
pub fn agent() -> ureq::Agent {
    agent_waiting(Duration::from_secs(120))
}

/// An agent that waits `answer` for a server to answer, and as long for each later piece of the
/// answer. There is no limit on a whole request, so a slow upload that still moves goes on.
pub fn agent_waiting(answer: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_resolve(Some(Duration::from_secs(30)))
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_per_write(Some(Duration::from_secs(60)))
        .timeout_recv_response(Some(answer))
        // ureq also applies this one while it waits for the answer to start, so a shorter limit
        // here would cut that wait short.
        .timeout_per_read(Some(answer))
        .build()
        .into()
}

/// Sends `request` up to [`TRIES`] times, waiting longer each time, while the network fails or the
/// server is busy. Only for requests that are safe to send twice.
pub fn retry(request: impl Fn() -> Result<Response<Body>, ureq::Error>) -> Result<Response<String>, ureq::Error> {
    let mut failures = 0;
    loop {
        // An answer that was cut short counts as a failure too.
        let answer = request().and_then(|response| {
            let (parts, mut body) = response.into_parts();
            Ok(Response::from_parts(parts, body.read_to_string()?))
        });
        failures += 1;
        let busy = answer.as_ref().map_or(true, |answer| cloud::transient(answer.status().as_u16()));
        if !busy || failures == TRIES {
            return answer;
        }
        cloud::pause(failures);
    }
}

/// The response with its body as text, for a request that is sent once. A body that was cut short is
/// empty, as the status already says whether the request worked.
pub fn text(response: Response<Body>) -> Response<String> {
    let (parts, mut body) = response.into_parts();
    Response::from_parts(parts, body.read_to_string().unwrap_or_default())
}

/// How much of an upload has been sent. Says so every 10%, so a slow connection shows it is moving.
pub struct Progress {
    total: u64,
    sent: AtomicU64,
    /// The last tenth that was said, so a part that is sent again isn't counted out twice.
    shown: AtomicU64,
}

impl Progress {
    pub fn new(total: u64) -> Self {
        Self { total, sent: AtomicU64::new(0), shown: AtomicU64::new(0) }
    }

    /// `from`, whose bytes count as sent once they are read.
    pub fn reader<R: Read>(&self, from: R) -> ProgressReader<'_, R> {
        ProgressReader { progress: self, from, read: 0 }
    }

    /// Counts from `bytes`, which is what the server says it has.
    pub fn set(&self, bytes: u64) {
        self.sent.store(bytes, Ordering::Relaxed);
    }

    /// Counts `bytes` more, and returns the percent to show when they complete another 10%.
    fn add(&self, bytes: u64) -> Option<u64> {
        let sent = self.sent.fetch_add(bytes, Ordering::Relaxed) + bytes;
        let tenth = (sent * 10 / self.total.max(1)).min(10);
        (tenth > self.shown.fetch_max(tenth, Ordering::Relaxed)).then_some(tenth * 10)
    }
}

/// Reads one part of an upload for its [`Progress`].
pub struct ProgressReader<'a, R> {
    progress: &'a Progress,
    from: R,
    read: u64,
}

impl<R> ProgressReader<'_, R> {
    /// Takes back what this reader counted, because the server may not have it.
    pub fn undo(self) {
        self.progress.sent.fetch_sub(self.read, Ordering::Relaxed);
    }
}

impl<R: Read> Read for ProgressReader<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let read = self.from.read(buffer)?;
        self.read += read as u64;
        if let Some(percent) = self.progress.add(read as u64) {
            ui::info(format!("Uploaded {percent}%."));
        }
        Ok(read)
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::time::{Duration, Instant};

    /// A server that sends `answer` to its one visitor, then nothing more.
    fn server(answer: &'static str) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut visitor, _) = listener.accept().unwrap();
            let _ = visitor.read(&mut [0; 1024]);
            visitor.write_all(answer.as_bytes()).unwrap();
            // Holds the connection open until the visitor hangs up.
            let _ = visitor.read_to_end(&mut Vec::new());
        });
        url
    }

    #[test]
    fn a_silent_server_times_out() {
        let started = Instant::now();
        let error = super::agent_waiting(Duration::from_millis(200)).get(server("")).call().unwrap_err();
        assert!(matches!(error, ureq::Error::Timeout(_)), "{error}");
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_server_that_stops_in_the_middle_of_its_answer_times_out() {
        let url = server("HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nhalf");
        let started = Instant::now();
        let mut response = super::agent_waiting(Duration::from_millis(200)).get(url).call().unwrap();
        response.body_mut().read_to_string().unwrap_err();
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn progress_shows_every_tenth_once() {
        let progress = super::Progress::new(1_000_000);
        let shown: Vec<u64> = (0..1000).filter_map(|_| progress.add(1000)).collect();
        assert_eq!(shown, [10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);

        // A part that is sent again is counted once.
        let progress = super::Progress::new(100);
        let mut part = progress.reader(&[0; 60][..]);
        std::io::copy(&mut part, &mut std::io::sink()).unwrap();
        part.undo();
        assert_eq!(progress.add(60), None);
        assert_eq!(progress.add(40), Some(100));
    }

    #[test]
    fn waiting_for_an_answer_is_never_cut_short_by_the_limit_on_each_read() {
        let limits = super::agent().config().timeouts();
        assert_eq!(limits.recv_response, Some(Duration::from_secs(120)));
        assert_eq!(super::agent().config().timeout_per_read(), limits.recv_response);
    }
}

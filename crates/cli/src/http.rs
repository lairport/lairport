//! The HTTP agent for Google Play, App Store Connect, and Lairport Cloud. A server that stops
//! answering ends in an error instead of a command that waits forever.

use std::time::Duration;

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
    fn waiting_for_an_answer_is_never_cut_short_by_the_limit_on_each_read() {
        let limits = super::agent().config().timeouts();
        assert_eq!(limits.recv_response, Some(Duration::from_secs(120)));
        assert_eq!(super::agent().config().timeout_per_read(), limits.recv_response);
    }
}

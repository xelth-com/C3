//! One POST to the hub (`docs/votes-client.md`, K14, R13): the raw status, the body's bytes and the
//! raw `Retry-After`. What an answer means is decided in `c3_votes::classify`.

use std::io::Read;
use std::time::Duration;

/// The connect bound of a request.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// The bound of a whole request.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
/// An answer longer than this is cut (and then is no confirmed one).
const ANSWER_MAX: u64 = 65_536;

/// What came back from one request.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reply {
    /// The HTTP status; `None`: no answer.
    pub status: Option<u16>,
    /// The body as it came.
    pub body: Vec<u8>,
    /// The value of `Retry-After`; more than one, joined by a comma.
    pub retry_after: Option<Vec<u8>>,
    /// Why there is no answer, for a line.
    pub why: String,
}

impl Reply {
    fn none(why: String) -> Reply {
        Reply {
            why,
            ..Default::default()
        }
    }

    /// The answer in a few words, for a line: its status, or why there is none.
    pub fn words(&self) -> String {
        match self.status {
            Some(s) => format!("the hub answered {s}"),
            None => self.why.clone(),
        }
    }
}

/// POST `body`, unchanged, to `<intake>/v2/arena`: no redirect, 3 s to connect, at most
/// [`REQUEST_TIMEOUT`] and `left` in all. In test mode only a loopback intake is asked.
pub fn post(intake: &str, body: &[u8], left: Duration) -> Reply {
    if let Some(why) = test_mode_refuses(intake) {
        return Reply::none(why);
    }
    let timeout = REQUEST_TIMEOUT.min(left).max(Duration::from_millis(100));
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(CONNECT_TIMEOUT.min(timeout))
        .timeout(timeout)
        .redirects(0)
        .build();
    let url = format!("{}/v2/arena", intake.trim().trim_end_matches('/'));
    let resp = match agent
        .post(&url)
        .set("content-type", "application/json")
        .set("accept", "application/json")
        .send_bytes(body)
    {
        Ok(r) => r,
        Err(ureq::Error::Status(_, r)) => r,
        Err(e) => {
            let m = c3_core::one_line(&e.to_string());
            let lower = m.to_ascii_lowercase();
            return Reply::none(
                if lower.contains("timed out") || lower.contains("timeout") {
                    format!("no answer within {:.1} s", timeout.as_secs_f64())
                } else {
                    format!("no answer ({m})")
                },
            );
        }
    };
    let status = resp.status();
    let after = resp.all("retry-after");
    let retry_after = (!after.is_empty()).then(|| after.join(",").into_bytes());
    let mut body = Vec::new();
    // a body cut short is judged as it came: the status stands, and it confirms nothing
    let _ = resp.into_reader().take(ANSWER_MAX).read_to_end(&mut body);
    Reply {
        status: Some(status),
        body,
        retry_after,
        why: String::new(),
    }
}

/// Whether test mode keeps an intake out: messages go only to a loopback one there.
fn test_mode_refuses(intake: &str) -> Option<String> {
    (c3_core::test_hooks::mode_on() && !loopback(intake))
        .then(|| format!("test mode sends arena messages only to a loopback intake, not {intake}"))
}

/// Whether an intake's address is a loopback IP literal.
fn loopback(base: &str) -> bool {
    match url::Url::parse(base.trim())
        .ok()
        .and_then(|u| u.host().map(|h| h.to_owned()))
    {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    /// A server that answers one request with `answer` (the whole response); the request's head and
    /// body come back from the thread.
    fn once(answer: &'static str) -> (String, std::thread::JoinHandle<(String, Vec<u8>)>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/T", l.local_addr().unwrap());
        let t = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let (mut head, mut len) = (String::new(), 0usize);
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap();
                }
                head.push_str(&line);
            }
            let mut body = vec![0; len];
            r.read_exact(&mut body).unwrap();
            s.write_all(answer.as_bytes()).unwrap();
            (head, body)
        });
        (base, t)
    }

    #[test]
    fn the_body_goes_out_unchanged_and_the_answer_comes_back_raw() {
        let (base, t) = once("HTTP/1.1 429 Too Many\r\nRetry-After:  007 \r\ncontent-length: 3\r\nconnection: close\r\n\r\n\u{1}ab");
        let sent = b"{\"key\":\"k\",\"payload\":\"p\",\"sig\":\"s\"}";
        let r = post(&format!("{base}//"), sent, Duration::from_secs(5));
        let (head, body) = t.join().unwrap();
        assert!(head.starts_with("POST /T/v2/arena HTTP/1.1"), "{head}");
        assert_eq!(body, sent);
        assert_eq!(r.status, Some(429));
        assert_eq!(r.body, b"\x01ab");
        let after = r.retry_after.unwrap();
        assert_eq!(c3_votes::retry_after_delay(Some(&after)), 7);
    }

    #[test]
    fn a_redirect_is_an_answer_and_is_not_followed() {
        let (base, t) = once("HTTP/1.1 307 Temporary\r\nlocation: http://127.0.0.1:1/x\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
        let r = post(&base, b"{}", Duration::from_secs(5));
        t.join().unwrap();
        assert_eq!(r.status, Some(307), "{}", r.why);
    }

    #[test]
    fn a_server_that_does_not_answer_is_no_answer_within_the_bound() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/T", l.local_addr().unwrap());
        let t0 = std::time::Instant::now();
        let r = post(&base, b"{}", Duration::from_millis(400));
        assert_eq!(r.status, None);
        assert!(r.why.starts_with("no answer"), "{}", r.why);
        assert!(t0.elapsed() < Duration::from_secs(5), "{:?}", t0.elapsed());
    }

    #[test]
    fn only_a_loopback_literal_is_loopback() {
        assert!(loopback("http://127.0.0.1:9/T"));
        assert!(loopback("http://[::1]:9/T"));
        assert!(!loopback("http://localhost:9/T"));
        assert!(!loopback("https://xelth.com/T"));
        assert!(!loopback(""));
    }
}

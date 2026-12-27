//! One POST to the hub (`docs/votes-client.md`, K14, R13): the raw status, the body's bytes and the
//! raw `Retry-After`. What an answer means is decided in `c3_votes::classify`.

use std::net::{SocketAddr, ToSocketAddrs};
use std::time::Duration;

use crate::telemetry::answer::whole_body;
use crate::telemetry::lines::Heard;

/// The connect bound of a request.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// The bound of a whole request.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);

/// What came back from one request.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reply {
    /// The HTTP status; `None`: no answer.
    pub status: Option<u16>,
    /// The body as it came; empty when it did not come whole.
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

    /// The answer, for a line.
    pub fn heard(&self) -> Heard {
        match self.status {
            Some(status) => Heard::answer(status, &self.body),
            None => Heard::Nothing(self.why.clone()),
        }
    }
}

/// Asks the system for the addresses of `host:port`.
type LookUp = fn(&str) -> std::io::Result<Vec<SocketAddr>>;

fn system_look_up(host_port: &str) -> std::io::Result<Vec<SocketAddr>> {
    Ok(host_port.to_socket_addrs()?.collect())
}

/// `look_up` within `bound`. The system takes no bound for a name, so it is asked on a thread of its
/// own; one that never answers ends with the process.
fn resolve_within(
    host_port: &str,
    bound: Duration,
    look_up: LookUp,
) -> std::io::Result<Vec<SocketAddr>> {
    let (tell, told) = std::sync::mpsc::channel();
    let name = host_port.to_string();
    std::thread::Builder::new().spawn(move || tell.send(look_up(&name)))?;
    told.recv_timeout(bound).unwrap_or_else(|_| {
        Err(std::io::Error::other(format!(
            "the address of {host_port} was not found within {:.1} s",
            bound.as_secs_f64()
        )))
    })
}

/// POST `body`, unchanged, to `<intake>/v2/arena`: no redirect, 3 s to find the address and
/// connect, at most [`REQUEST_TIMEOUT`] and `left` in all. In test mode only a loopback intake is asked.
pub fn post(intake: &str, body: &[u8], left: Duration) -> Reply {
    post_by(intake, body, left, system_look_up)
}

fn post_by(intake: &str, body: &[u8], left: Duration, look_up: LookUp) -> Reply {
    if let Some(why) = test_mode_refuses(intake) {
        return Reply::none(why);
    }
    let timeout = REQUEST_TIMEOUT.min(left).max(Duration::from_millis(100));
    // for the address and the connection together; half of a short time is left for the answer
    let step = CONNECT_TIMEOUT.min(timeout / 2);
    let agent = ureq::AgentBuilder::new()
        .resolver(move |host_port: &str| resolve_within(host_port, step, look_up))
        .timeout_connect(step)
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
                    format!("none within {:.1} s", timeout.as_secs_f64())
                } else {
                    let unnamed = m.strip_prefix(&format!("{url}: "));
                    unnamed.unwrap_or(&m).to_string()
                },
            );
        }
    };
    let status = resp.status();
    let after = resp.all("retry-after");
    let retry_after = (!after.is_empty()).then(|| after.join(",").into_bytes());
    Reply {
        status: Some(status),
        // a body that did not come whole says nothing - its beginning could read as a confirmation; the
        // status stands
        body: whole_body(resp).unwrap_or_default(),
        retry_after,
        why: String::new(),
    }
}

/// Whether test mode keeps an intake out: messages go only to a loopback one there.
fn test_mode_refuses(intake: &str) -> Option<String> {
    (c3_core::test_hooks::mode_on() && !loopback(intake))
        .then(|| format!("test mode sends arena messages only to a loopback intake, not {intake}"))
}

/// No longer an address of the hub's page is printed.
const ADDRESS_MAX: usize = 200;

/// The address a `link` answer names, when it is one C3 prints (R52): `https://` on the host of the
/// key's intake - in `test` mode also `http://` on a loopback one -, at most 200 bytes, printable ASCII
/// without a space.
pub fn address<'a>(named: &'a str, intake: &str, test: bool) -> Option<&'a str> {
    let plain = named.len() <= ADDRESS_MAX && named.bytes().all(|b| b.is_ascii_graphic());
    let scheme =
        named.starts_with("https://") || (test && named.starts_with("http://") && loopback(named));
    let host = |u: &str| Some(url::Url::parse(u.trim()).ok()?.host()?.to_owned());
    (plain && scheme && host(named).is_some_and(|h| host(intake) == Some(h))).then_some(named)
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
    use crate::telemetry::answer::ANSWER_MAX;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::time::Instant;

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
        assert!(!r.why.is_empty() && !r.why.contains(&base), "{}", r.why);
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

    // R52: https and the host of the intake (test mode: http on loopback too), at most 200 bytes,
    // printable ASCII without a space.
    #[test]
    fn an_address_is_printed_only_on_the_intakes_host() {
        const HUB: &str = "https://xelth.com/T";
        let long = |n: usize| {
            let start = "https://xelth.com/";
            format!("{start}{}", "a".repeat(n - start.len()))
        };
        for good in [
            "https://xelth.com/F/arena",
            "https://XELTH.com/F/arena?x=1#y",
            "https://xelth.com",
            &long(200),
        ] {
            assert_eq!(address(good, HUB, false), Some(good));
        }
        for bad in [
            "",
            "xelth.com/F/arena",
            "/F/arena",
            "http://xelth.com/F/arena",
            "javascript://xelth.com/%0aalert(1)",
            "https:xelth.com/F/arena",
            "https://xelth.com.evil.example/F/arena",
            "https://www.xelth.com/F/arena",
            "https://xelth.com@evil.example/F/arena",
            "https://evil.example\\@xelth.com/",
            " https://xelth.com/F/arena",
            "https://xelth.com/F/ arena",
            "https://xelth.com/F/arena\n",
            "https://xelth.com/\u{1b}[2J",
            "https://xelth.com/\u{e4}",
            &long(201),
            &long(300),
        ] {
            for test in [false, true] {
                assert_eq!(address(bad, HUB, test), None, "{bad:?}");
            }
        }
        let (local, page) = ("http://127.0.0.1:9/T", "http://127.0.0.1:9/F/arena");
        assert_eq!(address(page, local, true), Some(page));
        assert_eq!(address(page, local, false), None);
        for bad in ["http://127.0.0.2:9/F", "http://localhost:9/F"] {
            assert_eq!(address(bad, local, true), None, "{bad}");
        }
        assert_eq!(address(page, HUB, true), None);
        assert_eq!(address("https://xelth.com/F", "", false), None);
    }

    // R13: a system that does not answer for the hub's name costs the bound of a step, not its own.
    #[test]
    fn a_name_the_system_does_not_answer_for_is_given_up() {
        fn silent(_: &str) -> std::io::Result<Vec<SocketAddr>> {
            std::thread::sleep(Duration::from_secs(20));
            Ok(Vec::new())
        }
        let t0 = Instant::now();
        let left = Duration::from_secs(1);
        let reply = post_by("http://hub.invalid/T", b"{}", left, silent);
        assert!(t0.elapsed() < Duration::from_secs(3), "{:?}", t0.elapsed());
        assert_eq!(reply.status, None);
        assert!(
            reply
                .why
                .contains("the address of hub.invalid:80 was not found within 0.5 s"),
            "{}",
            reply.why
        );
    }

    // K15-K17 (F39-1): an answer whose beginning is a whole confirmation, but which did not come whole -
    // too long, or cut off - is a 200 without a body, and confirms nothing.
    #[test]
    fn an_answer_that_did_not_come_whole_has_no_body() {
        let good = "{\"ok\":true}";
        let long = format!("{good}{}x", " ".repeat(ANSWER_MAX as usize - good.len()));
        for (body, says) in [(long.as_str(), long.len()), (good, good.len() + 7)] {
            let answer = format!("HTTP/1.1 200 OK\r\ncontent-length: {says}\r\n\r\n{body}");
            let (base, t) = once(Box::leak(answer.into_boxed_str()));
            let reply = post(&base, b"{}", Duration::from_secs(5));
            t.join().unwrap();
            assert_eq!(reply.status, Some(200));
            assert!(reply.body.is_empty(), "{} bytes", reply.body.len());
        }
        // in chunks, or without a length, nothing shows that it is whole: cut inside a chunk, with a length
        // beside it, before the last chunk, or not at all; a length is one number of digits
        for rest in [
            format!("transfer-encoding: chunked\r\n\r\nc\r\n{good}"),
            format!("content-length: 11\r\ntransfer-encoding: chunked\r\n\r\nc\r\n{good}"),
            format!("transfer-encoding: chunked\r\n\r\nb\r\n{good}\r\n"),
            format!("transfer-encoding: chunked\r\n\r\nb\r\n{good}\r\n0\r\n\r\n"),
            format!("connection: close\r\n\r\n{good}"),
            format!("content-length: +11\r\n\r\n{good}"),
            format!("content-length: 11\r\ncontent-length: 99\r\n\r\n{good}"),
        ] {
            let answer = format!("HTTP/1.1 200 OK\r\n{rest}");
            let (base, t) = once(Box::leak(answer.into_boxed_str()));
            let reply = post(&base, b"{}", Duration::from_secs(5));
            t.join().unwrap();
            assert_eq!(reply.status, Some(200));
            assert!(reply.body.is_empty(), "{rest}");
        }
        // the longest one there may be comes as it is
        let most = format!("{good}{}", " ".repeat(ANSWER_MAX as usize - good.len()));
        let answer = format!("HTTP/1.1 200 OK\r\ncontent-length: {ANSWER_MAX}\r\n\r\n{most}");
        let (base, t) = once(Box::leak(answer.into_boxed_str()));
        let reply = post(&base, b"{}", Duration::from_secs(5));
        t.join().unwrap();
        assert_eq!(reply.body, most.as_bytes());
    }
}

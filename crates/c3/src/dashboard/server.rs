//! The web server of `c3 dashboard`: 127.0.0.1 only, two pages, GET only, nothing written.
//!
//! - `/` is one HTML file with its style and script inside; it asks for nothing but `/api/state`.
//! - `/api/state` is the document of [`super::collect`].
//!
//! Another site's page must not read it: the `Host` header has to name this machine and port (a name
//! that was rebound to 127.0.0.1 does not), no CORS header is sent, and the page runs only its own script
//! (Content-Security-Policy with a nonce). One request a connection, each on its own thread, bounded in
//! size, time and number, so a slow client holds nobody up.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Utc;

use super::collect::Collector;

/// The port without `--port`; the next free one is taken when it is in use.
pub const DEFAULT_PORT: u16 = 7833;
/// How many ports after the default one are tried.
const PORT_TRIES: u16 = 50;
/// The longest request head.
const MAX_HEAD: usize = 8 * 1024;
/// The time a client has to send its request, and again to take the answer.
const CLIENT_TIME: Duration = Duration::from_secs(5);
/// Requests answered at the same time; one more is turned away.
const MAX_CLIENTS: usize = 32;
/// A state this young is given again instead of collected anew.
const STATE_AGE: Duration = Duration::from_secs(2);

const PAGE: &str = include_str!("page.html");

/// Listen on 127.0.0.1. `None`: the default port or the next free one; a port that was asked for is
/// taken or refused.
pub fn bind(port: Option<u16>) -> Result<TcpListener, String> {
    let on = |p: u16| TcpListener::bind((Ipv4Addr::LOCALHOST, p));
    if let Some(p) = port {
        return on(p).map_err(|e| format!("port {p} cannot be used ({e})"));
    }
    for p in DEFAULT_PORT..=DEFAULT_PORT + PORT_TRIES {
        match on(p) {
            Ok(l) => return Ok(l),
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {}
            Err(e) => return Err(format!("port {p} cannot be used ({e})")),
        }
    }
    Err(format!(
        "no free port from {DEFAULT_PORT} to {} - name one with --port",
        DEFAULT_PORT + PORT_TRIES
    ))
}

/// A state document, and when it was collected.
type Collected = (Instant, Arc<Vec<u8>>);

/// What the answers are made of.
struct Site {
    port: u16,
    nonce: String,
    page: Vec<u8>,
    here: Option<PathBuf>,
    state: Mutex<(Collector, Option<Collected>)>,
}

/// Serve until the process ends.
pub fn serve(listener: TcpListener, here: Option<PathBuf>) -> Result<(), String> {
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let nonce = uuid::Uuid::new_v4().simple().to_string();
    let site = Arc::new(Site {
        port,
        page: PAGE.replace("{{nonce}}", &nonce).into_bytes(),
        nonce,
        here,
        state: Mutex::default(),
    });
    let clients = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            std::thread::sleep(Duration::from_millis(50)); // out of file handles, say
            continue;
        };
        if clients.load(Ordering::SeqCst) >= MAX_CLIENTS {
            drop(stream);
            continue;
        }
        clients.fetch_add(1, Ordering::SeqCst);
        let leave = Leave(clients.clone());
        let site = site.clone();
        // a thread that cannot be started drops the closure: the connection closes, the count falls
        let _ = std::thread::Builder::new().spawn(move || {
            let _leave = leave;
            answer(&site, stream);
        });
    }
    Ok(())
}

struct Leave(Arc<AtomicUsize>);

impl Drop for Leave {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn answer(site: &Site, mut stream: TcpStream) {
    let head = match read_head(&mut stream) {
        Ok(h) => h,
        Err(None) => return,
        Err(Some(refusal)) => {
            return send(site, &mut stream, refusal.0, TEXT, refusal.1.as_bytes())
        }
    };
    match route(&head, site.port) {
        Route::Page => send(
            site,
            &mut stream,
            200,
            "text/html; charset=utf-8",
            &site.page,
        ),
        Route::State => match state(site) {
            Some(body) => send(site, &mut stream, 200, "application/json", &body),
            None => send(
                site,
                &mut stream,
                500,
                TEXT,
                b"the state could not be collected\n",
            ),
        },
        Route::Refused(code, why) => send(site, &mut stream, code, TEXT, why.as_bytes()),
    }
}

const TEXT: &str = "text/plain; charset=utf-8";

/// The state document; clients that ask at the same time get the same one. The lock is gone before
/// anything is sent.
fn state(site: &Site) -> Option<Arc<Vec<u8>>> {
    let mut held = match site.state.lock() {
        Ok(h) => h,
        Err(broken) => {
            // a collection that panicked: begin anew with nothing kept
            let mut h = broken.into_inner();
            *h = Default::default();
            site.state.clear_poison();
            h
        }
    };
    if let Some((at, body)) = &held.1 {
        if at.elapsed() < STATE_AGE {
            return Some(body.clone());
        }
    }
    let state = held.0.collect(site.here.as_deref(), Utc::now());
    let body = Arc::new(serde_json::to_vec(&state).ok()?);
    held.1 = Some((Instant::now(), body.clone()));
    Some(body)
}

type Refusal = (u16, &'static str);

/// The request head up to its empty line. `Err(None)`: the client went away or sent nothing.
fn read_head(stream: &mut TcpStream) -> Result<String, Option<Refusal>> {
    let until = Instant::now() + CLIENT_TIME;
    let mut head: Vec<u8> = Vec::new();
    let mut part = [0u8; 1024];
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Some((408, "the request took too long\n")));
        }
        let _ = stream.set_read_timeout(Some(left));
        let n = match stream.read(&mut part) {
            Ok(0) => return Err(None),
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue
            }
            Err(_) => return Err(None),
        };
        let from = head.len().saturating_sub(3);
        head.extend_from_slice(&part[..n]);
        if let Some(end) = head[from..].windows(4).position(|w| w == b"\r\n\r\n") {
            head.truncate(from + end);
            return String::from_utf8(head).map_err(|_| Some((400, "not a request\n")));
        }
        if head.len() > MAX_HEAD {
            return Err(Some((431, "the request is too large\n")));
        }
    }
}

#[derive(Debug, PartialEq)]
enum Route {
    Page,
    State,
    Refused(u16, &'static str),
}

/// What a request head asks for. The host is checked first: a foreign one learns nothing else.
fn route(head: &str, port: u16) -> Route {
    let mut lines = head.split("\r\n");
    let first: Vec<&str> = lines.next().unwrap_or("").split(' ').collect();
    let [method, target, version] = first[..] else {
        return Route::Refused(400, "not a request\n");
    };
    if !version.starts_with("HTTP/1.") {
        return Route::Refused(400, "not a request\n");
    }
    let hosts: Vec<&str> = lines
        .filter_map(|l| l.split_once(':'))
        .filter(|(name, _)| name.eq_ignore_ascii_case("host"))
        .map(|(_, value)| value.trim())
        .collect();
    let ours = |h: &str| {
        ["127.0.0.1", "localhost", "[::1]"]
            .iter()
            .any(|n| h.eq_ignore_ascii_case(&format!("{n}:{port}")))
    };
    match hosts[..] {
        [host] if ours(host) => {}
        _ => return Route::Refused(403, "this page is only served to this machine\n"),
    }
    if method != "GET" {
        return Route::Refused(405, "only GET\n");
    }
    match target {
        "/" => Route::Page,
        "/api/state" => Route::State,
        _ => Route::Refused(404, "no such page\n"),
    }
}

fn send(site: &Site, stream: &mut TcpStream, code: u16, kind: &str, body: &[u8]) {
    let phrase = match code {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        431 => "Request Header Fields Too Large",
        _ => "Internal Server Error",
    };
    let allow = if code == 405 { "Allow: GET\r\n" } else { "" };
    let head = format!(
        "HTTP/1.1 {code} {phrase}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n{allow}\
         Content-Security-Policy: default-src 'none'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; \
         connect-src 'self'; img-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n\
         X-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\n\
         Referrer-Policy: no-referrer\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len(),
        nonce = site.nonce,
    );
    let _ = stream.set_write_timeout(Some(CLIENT_TIME));
    if stream.write_all(head.as_bytes()).is_ok() && stream.write_all(body).is_ok() {
        // what the client still sends is read away for a moment, or the close would cut the answer
        let _ = stream.shutdown(Shutdown::Write);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
        let mut rest = [0u8; 1024];
        for _ in 0..16 {
            if !matches!(stream.read(&mut rest), Ok(n) if n > 0) {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(method: &str, target: &str, host: &str) -> Route {
        route(
            &format!("{method} {target} HTTP/1.1\r\nHost: {host}\r\nAccept: */*"),
            7833,
        )
    }

    fn code(r: Route) -> u16 {
        match r {
            Route::Refused(c, _) => c,
            _ => 200,
        }
    }

    #[test]
    fn only_this_machine_by_name_and_port_is_answered() {
        for host in [
            "127.0.0.1:7833",
            "localhost:7833",
            "LOCALHOST:7833",
            "[::1]:7833",
        ] {
            assert_eq!(ask("GET", "/", host), Route::Page, "{host}");
        }
        for host in [
            "evil.example:7833",
            "127.0.0.1",
            "127.0.0.1:80",
            "localhost.evil.example:7833",
            "192.168.1.5:7833",
            "",
        ] {
            assert_eq!(code(ask("GET", "/api/state", host)), 403, "{host:?}");
        }
        assert_eq!(code(route("GET / HTTP/1.1", 7833)), 403);
        let two = "GET / HTTP/1.1\r\nHost: localhost:7833\r\nHost: evil.example";
        assert_eq!(code(route(two, 7833)), 403);
    }

    #[test]
    fn two_pages_and_one_method() {
        let host = "127.0.0.1:7833";
        assert_eq!(ask("GET", "/api/state", host), Route::State);
        for method in ["POST", "HEAD", "OPTIONS", "PUT", "get"] {
            assert_eq!(code(ask(method, "/", host)), 405, "{method}");
        }
        for target in [
            "/api",
            "/api/state/",
            "/../etc/passwd",
            "/favicon.ico",
            "//",
            "/?x",
        ] {
            assert_eq!(code(ask("GET", target, host)), 404, "{target}");
        }
        assert_eq!(code(route("nonsense", 7833)), 400);
    }

    #[test]
    fn the_page_is_whole_and_inserts_text_only() {
        for foreign in [
            "http://",
            "https://",
            "innerHTML",
            "outerHTML",
            "insertAdjacentHTML",
            "eval(",
        ] {
            assert!(!PAGE.contains(foreign), "{foreign}");
        }
        assert_eq!(PAGE.matches("{{nonce}}").count(), 2);
        assert!(
            !PAGE.contains("style=\""),
            "an inline style is blocked by the policy"
        );
    }
}

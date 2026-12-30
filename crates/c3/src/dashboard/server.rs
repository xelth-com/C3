//! The web server of `c3 dashboard`: 127.0.0.1 only, two pages, GET only, nothing written.
//!
//! - `/` is one HTML file with its style and script inside; it asks for nothing but `/api/state`.
//! - `/api/state` is the document of [`super::collect`].
//!
//! Another site's page must not read it: the `Host` header has to name this machine and port (a name
//! that was rebound to 127.0.0.1 does not), no CORS header is sent, and the page runs only its own script
//! (Content-Security-Policy with a nonce). Another account of this machine reaches the port too, so
//! both pages need the run's key: random, in the printed address only, sent by the page as a header.
//! One request a connection, each on its own thread, bounded in size, time and number, so a slow client
//! holds nobody up; the state is collected on a thread of its own, so a slow file does not either.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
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
/// How long a request waits for a collection that runs before it gets the last state.
const PATIENCE: Duration = Duration::from_millis(500);
/// How long it waits when there is no state yet.
const FIRST_WAIT: Duration = Duration::from_secs(20);
/// The header with the key; the page sends it.
const KEY_HEADER: &str = "x-c3-key";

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

/// A key for one run: two random UUIDs, 244 random bits.
pub fn new_key() -> String {
    let part = || uuid::Uuid::new_v4().simple().to_string();
    part() + &part()
}

/// Whether `given` is the key; the time it takes says nothing about where they differ.
fn is_key(given: &str, key: &str) -> bool {
    let differ = given
        .bytes()
        .zip(key.bytes())
        .fold(0u8, |d, (a, b)| std::hint::black_box(d | (a ^ b)));
    given.len() == key.len() && !key.is_empty() && differ == 0
}

/// What the answers are made of.
struct Site {
    port: u16,
    key: String,
    nonce: String,
    page: Vec<u8>,
    here: Option<PathBuf>,
    collector: Arc<Mutex<Collector>>,
    latest: Arc<Latest>,
}

/// Serve until the process ends. `key`: what a request has to show.
pub fn serve(listener: TcpListener, key: String, here: Option<PathBuf>) -> Result<(), String> {
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let nonce = uuid::Uuid::new_v4().simple().to_string();
    let site = Arc::new(Site {
        port,
        key,
        page: PAGE.replace("{{nonce}}", &nonce).into_bytes(),
        nonce,
        here,
        collector: Arc::default(),
        latest: Arc::default(),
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
    match route(&head, site.port, &site.key) {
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
                503,
                TEXT,
                b"the state could not be collected yet\n",
            ),
        },
        Route::Refused(code, why) => send(site, &mut stream, code, TEXT, why.as_bytes()),
    }
}

const TEXT: &str = "text/plain; charset=utf-8";

/// The state document, or the last one while a newer one is being collected.
fn state(site: &Site) -> Option<Arc<Vec<u8>>> {
    let (collector, here) = (site.collector.clone(), site.here.clone());
    let collect = move || {
        // after a collection that panicked: begin anew with nothing kept
        let mut held = collector.lock().unwrap_or_else(|broken| {
            collector.clear_poison();
            let mut h = broken.into_inner();
            *h = Collector::default();
            h
        });
        serde_json::to_vec(&held.collect(here.as_deref(), Utc::now())).ok()
    };
    site.latest.get(STATE_AGE, PATIENCE, FIRST_WAIT, collect)
}

/// The last good state. One collection runs at a time, on a thread of its own, with nothing locked that
/// an answer needs: a file that holds it up makes the page old, never silent.
#[derive(Default)]
struct Latest {
    held: Mutex<Held>,
    ended: Condvar,
}

#[derive(Default)]
struct Held {
    good: Option<(Instant, Arc<Vec<u8>>)>,
    running: bool,
}

/// The end of a collection, also of one that panicked or whose thread never started.
struct Ended(Arc<Latest>);

impl Drop for Ended {
    fn drop(&mut self) {
        self.0.lock().running = false;
        self.0.ended.notify_all();
    }
}

impl Latest {
    fn lock(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A state younger than `age`, collected with `collect` when there is none; else the last good one
    /// after `patience`; `None` when there is none after `first`.
    fn get(
        self: &Arc<Self>,
        age: Duration,
        patience: Duration,
        first: Duration,
        collect: impl FnOnce() -> Option<Vec<u8>> + Send + 'static,
    ) -> Option<Arc<Vec<u8>>> {
        let mut held = self.lock();
        if let Some((_, body)) = held.good.as_ref().filter(|(at, _)| at.elapsed() < age) {
            return Some(body.clone());
        }
        if !held.running {
            held.running = true;
            let ended = Ended(self.clone());
            drop(held); // a thread that cannot be started drops `ended` here
            let _ = std::thread::Builder::new().spawn(move || {
                if let Some(body) = collect() {
                    ended.0.lock().good = Some((Instant::now(), Arc::new(body)));
                }
            });
            held = self.lock();
        }
        let wait = if held.good.is_some() { patience } else { first };
        let (held, _) = self
            .ended
            .wait_timeout_while(held, wait, |h| h.running)
            .unwrap_or_else(PoisonError::into_inner);
        held.good.as_ref().map(|(_, body)| body.clone())
    }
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

/// What a request head asks for. The host is checked first: a foreign one learns nothing else. The
/// page takes the key from its address, the state from the header the page sends.
fn route(head: &str, port: u16, key: &str) -> Route {
    let mut lines = head.split("\r\n");
    let first: Vec<&str> = lines.next().unwrap_or("").split(' ').collect();
    let [method, target, version] = first[..] else {
        return Route::Refused(400, "not a request\n");
    };
    if !version.starts_with("HTTP/1.") {
        return Route::Refused(400, "not a request\n");
    }
    let headers: Vec<(&str, &str)> = lines.filter_map(|l| l.split_once(':')).collect();
    let all = |wanted: &str| -> Vec<&str> {
        let named = headers
            .iter()
            .filter(|(n, _)| n.eq_ignore_ascii_case(wanted));
        named.map(|(_, value)| value.trim()).collect()
    };
    let ours = |h: &str| {
        ["127.0.0.1", "localhost", "[::1]"]
            .iter()
            .any(|n| h.eq_ignore_ascii_case(&format!("{n}:{port}")))
    };
    match all("host")[..] {
        [host] if ours(host) => {}
        _ => return Route::Refused(403, "this page is only served to this machine\n"),
    }
    if method != "GET" {
        return Route::Refused(405, "only GET\n");
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let (page, given) = match path {
        // the page itself holds no data: a reload finds it, and the tab still has the key
        "/" if query.is_empty() => return Route::Page,
        "/" => (Route::Page, query.strip_prefix("k=").unwrap_or("")),
        "/api/state" if query.is_empty() => match all(KEY_HEADER)[..] {
            [given] => (Route::State, given),
            _ => (Route::State, ""),
        },
        _ => return Route::Refused(404, "no such page\n"),
    };
    if !is_key(given, key) {
        return Route::Refused(
            403,
            "open the whole address that c3 dashboard printed (it ends in ?k=...)\n",
        );
    }
    page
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
        503 => "Service Unavailable",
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

    const KEY: &str = "0123456789abcdef";

    /// A request with the key where it belongs.
    fn ask(method: &str, target: &str, host: &str) -> Route {
        let target = if target == "/" {
            "/?k=0123456789abcdef"
        } else {
            target
        };
        let head = format!("{method} {target} HTTP/1.1\r\nHost: {host}\r\nX-C3-Key: {KEY}");
        route(&head, 7833, KEY)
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
        assert_eq!(
            code(route("GET /?k=0123456789abcdef HTTP/1.1", 7833, KEY)),
            403
        );
        let two = "GET /?k=0123456789abcdef HTTP/1.1\r\nHost: localhost:7833\r\nHost: evil.example";
        assert_eq!(code(route(two, 7833, KEY)), 403);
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
            "/api/state?k=0123456789abcdef",
        ] {
            assert_eq!(code(ask("GET", target, host)), 404, "{target}");
        }
        assert_eq!(code(route("nonsense", 7833, KEY)), 400);
    }

    #[test]
    fn no_data_is_answered_without_the_key() {
        let host = "Host: 127.0.0.1:7833";
        let get = |target: &str, more: &str| {
            route(&format!("GET {target} HTTP/1.1\r\n{host}{more}"), 7833, KEY)
        };
        assert_eq!(get("/?k=0123456789abcdef", ""), Route::Page);
        assert_eq!(get("/", ""), Route::Page);
        assert_eq!(
            get("/api/state", "\r\nx-c3-key: 0123456789abcdef"),
            Route::State
        );
        for (target, more) in [
            ("/?k=", ""),
            ("/?k=0123456789abcde", ""),
            ("/?k=0123456789abcdef0", ""),
            ("/?k=0123456789abcdeF", ""),
            ("/?x=1&k=0123456789abcdef", ""),
            ("/api/state", ""),
            ("/api/state", "\r\nX-C3-Key: 1123456789abcdef"),
            (
                "/api/state",
                "\r\nX-C3-Key: 0123456789abcdef\r\nX-C3-Key: 0",
            ),
        ] {
            assert_eq!(code(get(target, more)), 403, "{target} {more}");
        }
        assert_eq!(
            code(route(&format!("GET /?k= HTTP/1.1\r\n{host}"), 7833, "")),
            403
        );
        let (a, b) = (new_key(), new_key());
        assert!(a.len() == 64 && a != b, "{a} {b}");
    }

    #[test]
    fn the_last_good_state_is_served_while_a_collection_hangs() {
        let latest: Arc<Latest> = Arc::default();
        let (none, soon, long) = (
            Duration::ZERO,
            Duration::from_millis(50),
            Duration::from_secs(30),
        );
        let text = |b: Option<Arc<Vec<u8>>>| b.map(|b| String::from_utf8(b.to_vec()).unwrap());
        // nothing yet, and the collection hangs: no answer, but not for ever
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let hangs = move || {
            let _ = wait.recv();
            Some(b"one".to_vec())
        };
        assert_eq!(latest.get(none, soon, soon, hangs), None);
        // a second request starts no second collection
        let second = || -> Option<Vec<u8>> { panic!("a second collection") };
        assert_eq!(latest.get(none, soon, soon, second), None);
        drop(go);
        assert_eq!(text(latest.get(long, long, long, second)).unwrap(), "one");
        // the next one hangs: the last good state is given
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let hangs = move || {
            let _ = wait.recv();
            Some(b"two".to_vec())
        };
        assert_eq!(text(latest.get(none, soon, long, hangs)).unwrap(), "one");
        drop(go);
        assert_eq!(text(latest.get(none, long, long, || None)).unwrap(), "two");
        // one that panics ends too, and the state stays
        let broken = || -> Option<Vec<u8>> { panic!("on purpose") };
        assert_eq!(text(latest.get(none, long, long, broken)).unwrap(), "two");
        let three = || Some(b"three".to_vec());
        assert_eq!(text(latest.get(none, long, long, three)).unwrap(), "three");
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
        // the key leaves the address bar, goes out as the header, and a hung answer is given up
        for needed in [
            "history.replaceState(null, \"\", \"/\")",
            "\"X-C3-Key\": key",
            "AbortSignal.timeout(",
        ] {
            assert!(PAGE.contains(needed), "{needed}");
        }
        assert_eq!(PAGE.matches("{{nonce}}").count(), 2);
        assert!(
            !PAGE.contains("style=\""),
            "an inline style is blocked by the policy"
        );
    }
}

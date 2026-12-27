//! `c3 suggest` (`c3 complain`) end to end through the real `c3` binary, against an intake of this test on
//! the loopback address: what is shown, what goes, and that nothing goes without a yes.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread::JoinHandle;

fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!("c3-suggest-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(p.join("home")).unwrap();
    p
}

/// `c3 <args>` in `work` with a home of its own, a `y` in a pipe as standard input (no
/// terminal: nobody can say yes).
fn c3(work: &Path, hub: &str, args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_c3"));
    for (k, _) in std::env::vars() {
        if k.starts_with("CODEX_CONSULT_")
            || k.starts_with("C3_")
            || k.starts_with("CLAUDE")
            || c3_core::host::is_host_marker(&k)
        {
            cmd.env_remove(&k);
        }
    }
    let home = work.join("home");
    cmd.current_dir(work)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("CODEX_HOME", &home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("APPDATA", home.join("config"))
        .env("LOCALAPPDATA", home.join("local"))
        .env("CODEX_CONSULT_ROSTER", "none")
        .env("C3_TELEMETRY_HUB", hub)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("run c3");
    // a refused command may have ended before it reads
    let _ = child.stdin.take().unwrap().write_all(b"y\n");
    child.wait_with_output().unwrap()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n")
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).replace("\r\n", "\n")
}

/// The code a run printed for its payload.
fn code_in(text: &str) -> String {
    let code = text
        .lines()
        .find_map(|l| l.strip_prefix("Code of this payload: "))
        .unwrap_or_else(|| panic!("no code in: {text}"));
    assert!(
        code.len() == 12 && code.chars().all(|c| c.is_ascii_hexdigit()),
        "{code}"
    );
    code.to_string()
}

/// An intake for one request: answers it like the hub and hands back the request.
fn intake() -> (String, JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let hub = format!("http://{}", listener.local_addr().unwrap());
    let thread = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut got = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = stream.read(&mut buf).unwrap();
            got.extend_from_slice(&buf[..n]);
            let text = String::from_utf8_lossy(&got).to_string();
            if let Some(at) = text.find("\r\n\r\n") {
                let length: usize = text[..at]
                    .lines()
                    .find_map(|l| {
                        let (name, value) = l.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse().unwrap())
                    })
                    .expect("a content length");
                if got.len() >= at + 4 + length {
                    break;
                }
            }
            assert!(n > 0, "the request ended early");
        }
        let body = r#"{"ok":true,"public_ref":"T-7KQ4-M2XZ"}"#;
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        String::from_utf8_lossy(&got).to_string()
    });
    (hub, thread)
}

/// Without a terminal nobody can say yes: the payload is shown, nothing goes, and the line says how it
/// goes after a yes. The intake here refuses every connection, so an attempt would be an error.
#[test]
fn without_a_yes_the_payload_is_shown_and_nothing_goes() {
    let work = scratch("no-yes");
    let o = c3(
        &work,
        "http://127.0.0.1:9",
        &["suggest", "--kind", "idea", "a watcher for long runs"],
    );
    let text = out(&o);
    assert_eq!(o.status.code(), Some(0), "{text}{}", err(&o));
    assert!(
        text.contains(r#""text": "[idea] a watcher for long runs""#),
        "{text}"
    );
    assert!(
        text.contains("Not sent.")
            && text.contains(&format!(
                "  c3 suggest --kind idea --yes {} \"<the same text>\"",
                code_in(&text)
            )),
        "{text}"
    );
    // the code belongs to the payload: the kind counts, and a bare or a wrong yes sends nothing
    let code = code_in(&text);
    let hub = "http://127.0.0.1:9";
    let words = "a watcher for long runs";
    for (args, why) in [
        (
            vec!["suggest", "--kind", "idea", "--yes", words],
            "a bare --yes is no yes",
        ),
        (
            vec!["suggest", "--kind", "idea", words, "--yes"],
            "a bare --yes is no yes",
        ),
        (
            vec!["suggest", "--kind", "fault", "--yes", &code, words],
            "not the code of this payload",
        ),
        (
            vec!["idea", "--kind", "idea", "--yes", &code, "another text"],
            "not the code of this payload",
        ),
    ] {
        let o = c3(&work, hub, &args);
        let text = out(&o);
        assert_eq!(o.status.code(), Some(0), "{args:?}: {text}{}", err(&o));
        assert!(
            text.contains("Not sent.") && text.contains(why),
            "{args:?}: {text}"
        );
        assert_eq!(
            code_in(&text) == code,
            why.starts_with("a bare"),
            "{args:?}: {text}"
        );
    }
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn with_the_yes_a_file_goes_whole_and_the_reference_is_printed() {
    let work = scratch("file");
    std::fs::write(work.join("fault.md"), "first line\nsecond line\n").unwrap();
    let shown = c3(
        &work,
        "http://127.0.0.1:9",
        &["suggest", "--kind", "fault", "--file", "fault.md"],
    );
    let code = code_in(&out(&shown));
    let (hub, thread) = intake();
    let o = c3(
        &work,
        &hub,
        &[
            "suggest", "--kind", "fault", "--file", "fault.md", "--yes", &code,
        ],
    );
    let text = out(&o);
    assert_eq!(o.status.code(), Some(0), "{text}{}", err(&o));
    let request = thread.join().unwrap();
    assert!(request.starts_with("POST /v2/complaints "), "{request}");
    assert!(
        request.contains(r#""text":"[fault] first line\nsecond line""#),
        "{request}"
    );
    let body = request.split_once("\r\n\r\n").unwrap().1;
    assert_eq!(
        c3_core::sha256_hex(body.as_bytes())[..12],
        code,
        "the code is taken over the bytes that were sent"
    );
    assert!(
        request
            .to_ascii_lowercase()
            .contains("content-type: application/json"),
        "{request}"
    );
    assert!(text.contains("Public reference: T-7KQ4-M2XZ"), "{text}");
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn a_text_that_is_too_long_or_missing_is_refused() {
    let work = scratch("refused");
    std::fs::write(work.join("long.md"), "x".repeat(8193)).unwrap();
    let hub = "http://127.0.0.1:9";
    let o = c3(&work, hub, &["complain", "--file", "long.md", "--yes"]);
    assert_eq!(o.status.code(), Some(2), "{}", err(&o));
    assert!(err(&o).contains("nothing was cut"), "{}", err(&o));
    assert!(out(&o).is_empty(), "nothing is shown: {}", out(&o));
    for args in [&["suggest"][..], &["suggest", "x", "--file", "long.md"][..]] {
        let o = c3(&work, hub, args);
        assert_eq!(o.status.code(), Some(2), "{args:?}: {}", err(&o));
    }
    let _ = std::fs::remove_dir_all(&work);
}

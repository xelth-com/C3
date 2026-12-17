//! Sending: one signed message per request to `<hub>/v2/arena`, the hub's answer read into one
//! decision (pure), and the poster with its time limits (the spool's: no redirect, a connect bound,
//! one bound per request).

use std::time::Duration;

use serde_json::Value;

use crate::telemetry::spool::parse_retry_after;

/// The connect bound of one request.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// An answer longer than this is cut.
const ANSWER_TEXT_MAX: usize = 16_384;

/// One request's answer: the HTTP status (`None`: no answer), the body, `Retry-After` in seconds,
/// and why there was no answer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Answer {
    pub status: Option<u16>,
    pub body: String,
    pub retry_after: Option<i64>,
    pub why: String,
}

impl Answer {
    /// The body as a JSON object, if it is one.
    pub fn json(&self) -> Option<Value> {
        serde_json::from_str::<Value>(&self.body)
            .ok()
            .filter(Value::is_object)
    }

    /// The hub's `error`, else the body (one line, cut), else the status.
    pub fn words(&self) -> String {
        let error = self
            .json()
            .and_then(|j| j.get("error").and_then(Value::as_str).map(str::to_string))
            .filter(|e| !e.is_empty());
        let text = error.unwrap_or_else(|| {
            let t = c3_core::one_line(self.body.trim());
            t.chars().take(200).collect()
        });
        match self.status {
            Some(s) if text.is_empty() => format!("HTTP {s}"),
            Some(s) => format!("HTTP {s}: {text}"),
            None => self.why.clone(),
        }
    }
}

/// What an answer to a case means for its vote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The hub took it: `stored`, `duplicate` or `withdrawn`.
    Sent(String),
    /// 409 stale: the hub holds revision N; sent again as the next one.
    Stale(u64),
    /// 400, 401, 403, 413: the hub's words; sending the same again will not help.
    Refused(String),
    /// 429, 502, 503, no answer, anything else: later. `stop`: no more requests in this run.
    Later { why: String, stop: bool },
}

/// The decision for one answer to the case message with revision `rev`. Taken is only what the hub
/// says it took: a 200 that names this revision.
pub fn verdict(a: &Answer, rev: u64) -> Verdict {
    let Some(status) = a.status else {
        return Verdict::Later {
            why: a.why.clone(),
            stop: true,
        };
    };
    let json = a.json();
    let get = |k: &str| json.as_ref().and_then(|j| j.get(k));
    match status {
        200 => {
            let ok = get("ok").and_then(Value::as_bool) == Some(true)
                && get("rev").and_then(Value::as_u64) == Some(rev);
            match get("state").and_then(Value::as_str) {
                Some(s) if ok && ["stored", "duplicate", "withdrawn"].contains(&s) => {
                    Verdict::Sent(s.to_string())
                }
                _ => Verdict::Later {
                    why: format!("HTTP {status}, but not the hub's answer to revision {rev}"),
                    stop: true,
                },
            }
        }
        409 => match get("rev").and_then(Value::as_u64) {
            Some(n) if get("error").and_then(Value::as_str) == Some("stale") => Verdict::Stale(n),
            _ => Verdict::Later {
                why: a.words(),
                stop: true,
            },
        },
        400 | 401 | 403 | 413 => Verdict::Refused(a.words()),
        429 => Verdict::Later {
            why: match a.retry_after {
                Some(s) => format!("{} (Retry-After {s} s)", a.words()),
                None => a.words(),
            },
            stop: true,
        },
        _ => Verdict::Later {
            why: a.words(),
            stop: true,
        },
    }
}

/// The real POST of one envelope to `<hub>/v2/arena`, bounded by `timeout` (no redirect).
pub fn post(hub: &str, body: &str, timeout: Duration) -> Answer {
    let url = format!("{}/v2/arena", hub.trim_end_matches('/'));
    let timeout = timeout.max(Duration::from_millis(100));
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(CONNECT_TIMEOUT.min(timeout))
        .timeout(timeout)
        .redirects(0)
        .build();
    let resp = match agent
        .post(&url)
        .set("content-type", "application/json")
        .set("accept", "application/json")
        .send_string(body)
    {
        Ok(r) => r,
        Err(ureq::Error::Status(_, r)) => r,
        Err(e) => {
            let m = c3_core::one_line(&e.to_string());
            let lower = m.to_ascii_lowercase();
            return Answer {
                why: if lower.contains("timed out") || lower.contains("timeout") {
                    format!("no answer within {:.1} s", timeout.as_secs_f64())
                } else {
                    format!("no answer ({m})")
                },
                ..Default::default()
            };
        }
    };
    let status = resp.status();
    let retry_after = resp.header("retry-after").and_then(parse_retry_after);
    let mut text = resp.into_string().unwrap_or_default();
    if text.len() > ANSWER_TEXT_MAX {
        let mut cut = ANSWER_TEXT_MAX;
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        text.truncate(cut);
    }
    Answer {
        status: Some(status),
        body: text,
        retry_after,
        why: String::new(),
    }
}

/// Whether a hub base URL is a loopback IP literal (test mode sends votes only there).
pub fn loopback(base: &str) -> bool {
    match url::Url::parse(base)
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

    fn answer(status: u16, body: &str) -> Answer {
        Answer {
            status: Some(status),
            body: body.into(),
            ..Default::default()
        }
    }

    // Every answer of the contract, one decision each.
    #[test]
    fn each_answer_has_one_decision() {
        for s in ["stored", "duplicate", "withdrawn"] {
            assert_eq!(
                verdict(
                    &answer(200, &format!(r#"{{"ok":true,"state":"{s}","rev":1}}"#)),
                    1
                ),
                Verdict::Sent(s.into())
            );
        }
        assert_eq!(
            verdict(&answer(409, r#"{"ok":false,"error":"stale","rev":4}"#), 1),
            Verdict::Stale(4)
        );
        for (s, body, words) in [
            (
                400,
                r#"{"ok":false,"error":"players: 2..=32"}"#,
                "HTTP 400: players: 2..=32",
            ),
            (
                401,
                r#"{"ok":false,"error":"bad signature"}"#,
                "HTTP 401: bad signature",
            ),
            (
                403,
                r#"{"ok":false,"error":"over the cap of 2000 cases per voter"}"#,
                "HTTP 403: over the cap of 2000 cases per voter",
            ),
            (413, "", "HTTP 413"),
        ] {
            assert_eq!(verdict(&answer(s, body), 1), Verdict::Refused(words.into()));
        }
        let mut limited = answer(
            429,
            r#"{"ok":false,"error":"rate limited","retry_after":30}"#,
        );
        limited.retry_after = Some(30);
        assert_eq!(
            verdict(&limited, 1),
            Verdict::Later {
                why: "HTTP 429: rate limited (Retry-After 30 s)".into(),
                stop: true
            }
        );
        for s in [502, 503, 500, 404] {
            assert!(matches!(
                verdict(&answer(s, r#"{"ok":false,"error":"database"}"#), 1),
                Verdict::Later { stop: true, .. }
            ));
        }
        assert!(matches!(
            verdict(&answer(200, "<html>"), 1),
            Verdict::Later { .. }
        ));
        assert!(matches!(
            verdict(&answer(409, r#"{"ok":false}"#), 1),
            Verdict::Later { .. }
        ));
        let none = Answer {
            why: "no answer (connection refused)".into(),
            ..Default::default()
        };
        assert_eq!(
            verdict(&none, 1),
            Verdict::Later {
                why: "no answer (connection refused)".into(),
                stop: true
            }
        );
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

//! (0.2.19) The acceptor marks and the stand-in rule end to end through the real binary against a
//! fake codex: the acceptor draw of the bare default on a standing purpose, its fallback when no
//! acceptor is available, the stand-in rule of the walk and of the panel, and the roster refusal of a
//! stand-in that names itself. Every check is a `--dry-run` (or a roster refusal), so no model turn
//! runs.
//!
//! Windows only, like its neighbour `reviewer_protection.rs`: the reviewers are codex custom
//! providers on the z.ai host (three base URLs, so three endpoints with their own health), whose
//! preflight needs only the provider env key. A usage limit is fabricated the way
//! `compat_wave2b.rs` does it: a failed consult with `provider_failure` in another task's ledger,
//! keyed by the endpoint's fingerprint as a dry run records it.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn c3_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_c3"))
}

fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!("c3-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn git(repo: &Path, args: &[&str]) {
    let st = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .status()
        .expect("git on PATH");
    assert!(st.success(), "git {args:?}");
}

/// The fake codex: `--version` and `login status` (a dry run starts no turn).
const FAKE_CMD: &str = "@echo off\r\nset \"FAKE_CODEX_ARGS=%*\"\r\npowershell -NoProfile -ExecutionPolicy Bypass -File \"%~dp0fake-codex.ps1\"\r\nexit /b %ERRORLEVEL%\r\n";
const FAKE_PS1: &str = r#"$ErrorActionPreference = 'Stop'
$raw = [string]$env:FAKE_CODEX_ARGS
if ($raw -match '--version') { Write-Output 'codex-cli 0.155.1-fake'; exit 0 }
if ($raw -match '^\s*login\s+status(\s|$)') { [Console]::Error.WriteLine('Logged in using ChatGPT'); exit 0 }
[Console]::Error.WriteLine('no turn in this test'); exit 2
"#;

/// Three endpoints on the z.ai host, one key variable (a fabricated value).
const CODEX_TOML: &str = "model = \"gpt-5.1\"\n\n[model_providers.ZAI]\nbase_url = \"https://api.z.ai/api/v1\"\nenv_key = \"RT_ZAI_KEY\"\nwire_api = \"responses\"\n\n[model_providers.ZAIB]\nbase_url = \"https://api.z.ai/api/coding/v1\"\nenv_key = \"RT_ZAI_KEY\"\nwire_api = \"responses\"\n\n[model_providers.ZAIC]\nbase_url = \"https://api.z.ai/api/paas/v4\"\nenv_key = \"RT_ZAI_KEY\"\nwire_api = \"responses\"\n";

struct Fixture {
    work: PathBuf,
    repo: PathBuf,
    home: PathBuf,
    fake: PathBuf,
    roster: PathBuf,
}

fn setup(tag: &str, roster_json: &str) -> Fixture {
    let work = scratch(tag);
    let repo = work.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.email", "t@e.com"]);
    git(&repo, &["config", "user.name", "T"]);
    std::fs::write(repo.join("app.txt"), "one\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    let home = work.join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("config.toml"), CODEX_TOML).unwrap();
    let fake = work.join("fake-codex.cmd");
    std::fs::write(&fake, FAKE_CMD).unwrap();
    std::fs::write(work.join("fake-codex.ps1"), FAKE_PS1).unwrap();
    let roster = work.join("roster.json");
    std::fs::write(&roster, roster_json).unwrap();
    Fixture {
        work,
        repo,
        home,
        fake,
        roster,
    }
}

impl Fixture {
    fn cmd(&self) -> Command {
        let mut cmd = Command::new(c3_bin());
        for (k, _) in std::env::vars() {
            // no host marker either: the coordinator-lab rule reads the host, and these draws must
            // not depend on the coding host the tests run under
            if k.starts_with("CODEX_CONSULT_")
                || k.starts_with("FAKE_")
                || k.starts_with("C3_")
                || c3_core::host::is_host_marker(&k)
            {
                cmd.env_remove(&k);
            }
        }
        cmd.current_dir(&self.repo)
            .env("CODEX_HOME", &self.home)
            .env("RT_ZAI_KEY", "zai-test-key")
            .env("CODEX_CONSULT_EXE", &self.fake)
            .env("CODEX_CONSULT_ROSTER", &self.roster)
            .env("CODEX_CONSULT_TELEMETRY", "off")
            .env("C3_PRIORS", "off");
        cmd
    }

    /// `c3 consult --task t --prompt x <extra> --codex-exe <fake>`: (code, stdout + stderr).
    fn consult(&self, extra: &[&str]) -> (Option<i32>, String) {
        let out = self
            .cmd()
            .args(["consult", "--task", "t", "--prompt", "x"])
            .args(extra)
            .arg("--codex-exe")
            .arg(&self.fake)
            .output()
            .expect("run c3");
        (
            out.status.code(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            )
            .replace("\r\n", "\n"),
        )
    }

    /// The endpoint fingerprint of `provider` as a dry run records it.
    fn fingerprint(&self, provider: &str, model: &str) -> String {
        let (code, t) = self.consult(&["--provider", provider, "--model", model, "--dry-run"]);
        assert_eq!(code, Some(0), "{t}");
        regex::Regex::new(r#""provider_fingerprint":\s*"([0-9a-f]+)""#)
            .unwrap()
            .captures(&t)
            .map(|c| c[1].to_string())
            .unwrap_or_else(|| panic!("no fingerprint: {t}"))
    }

    /// Fabricate an active usage limit on each `(provider, model)` endpoint: failed consults with a
    /// quota `provider_failure` in another task's ledger, back in two hours.
    fn usage_limit(&self, routes: &[(&str, &str)]) {
        let now = chrono::Utc::now();
        let iso =
            |t: chrono::DateTime<chrono::Utc>| t.format("%Y-%m-%dT%H:%M:%S+00:00").to_string();
        let hit = iso(now - chrono::Duration::minutes(5));
        let back = iso(now + chrono::Duration::hours(2));
        let consults: Vec<serde_json::Value> = routes
            .iter()
            .enumerate()
            .map(|(i, (provider, model))| {
                serde_json::json!({
                    "n": i + 1, "when": hit, "finished_at": hit,
                    "bridge_outcome": "failed: provider error",
                    "reviewer": {"provider": provider, "model": model,
                        "provider_fingerprint": self.fingerprint(provider, model)},
                    "provider_failure": {"class": "quota", "code": "429",
                        "message": "usage limit reached", "when": hit, "retry_after": back}
                })
            })
            .collect();
        let other = self.repo.join(".collab").join("other");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(
            other.join("sessions.json"),
            serde_json::json!({"codex": {"consults": consults}}).to_string(),
        )
        .unwrap();
    }

    /// `c3 <args>`: (code, stdout + stderr).
    fn run(&self, args: &[&str]) -> (Option<i32>, String) {
        let out = self.cmd().args(args).output().expect("run c3");
        (
            out.status.code(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            )
            .replace("\r\n", "\n"),
        )
    }

    /// A ranking table (format 1, fetched now, published 2026-12-08) in the test's codex home,
    /// holding `rows` (`(name, rating)`).
    fn arena(&self, rows: &[(&str, f64)]) {
        let dir = self.home.join("c3").join("maintain");
        std::fs::create_dir_all(&dir).unwrap();
        let doc = serde_json::json!({
            "format": 1,
            "source": "lmarena-ai/leaderboard-dataset",
            "table": "webdev",
            "category": "overall",
            "license": "CC-BY-4.0",
            "fetched_at": chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
            "publish_date": "2026-12-08",
            "rows": rows.iter().map(|(name, rating)| serde_json::json!({
                "name": name, "org": "", "rating": rating, "votes": 100
            })).collect::<Vec<_>>(),
        });
        std::fs::write(dir.join("arena.json"), doc.to_string()).unwrap();
    }

    fn cleanup(self) {
        let _ = std::fs::remove_dir_all(&self.work);
    }
}

/// The reviewer line of a dry run.
fn reviewer_of(t: &str) -> String {
    t.lines()
        .find(|l| l.starts_with("reviewer    : "))
        .unwrap_or_else(|| panic!("no reviewer line: {t}"))
        .to_string()
}

// 1. A roster without marks: a bare acceptance consult takes the first available entry, no draw.
#[test]
fn without_marks_bare_acceptance_takes_the_first_available_entry() {
    let f = setup(
        "acc-nomark",
        r#"{"roster_version":1,"reviewers":[
            {"provider":"ZAIC","model":"glm-5.2"},
            {"provider":"ZAI","model":"glm-5.3"}
        ]}"#,
    );
    let (code, t) = f.consult(&["--purpose", "acceptance", "--dry-run"]);
    assert_eq!(code, Some(0), "{t}");
    assert!(
        reviewer_of(&t).starts_with("reviewer    : ZAIC :: glm-5.2 "),
        "{t}"
    );
    assert!(!t.contains("acceptor draw"), "{t}");
    assert!(!t.contains("no acceptor is available"), "{t}");
    // (F02-2) `c3 providers`: the "would select" line as before, no acceptor note
    let (code, t) = f.run(&["providers"]);
    assert_eq!(code, Some(0), "{t}");
    let line = t
        .lines()
        .find(|l| l.contains(" -> would select "))
        .unwrap_or_else(|| panic!("no would-select line: {t}"));
    assert!(line.ends_with(" -> would select ZAIC :: glm-5.2"), "{line}");
    f.cleanup();
}

/// #1 not an acceptor (first in the file), #2 and #3 acceptors of two labs.
const ROSTER_ACCEPTORS: &str = r#"{"roster_version":1,"reviewers":[
    {"provider":"ZAIC","model":"glm-5.2","lab":"lab-c"},
    {"provider":"ZAI","model":"glm-5.3","lab":"lab-a","ext":{"c3":{"acceptor":true}}},
    {"provider":"ZAIB","model":"glm-5.3-flash","lab":"lab-b","ext":{"c3":{"acceptor":true}}}
]}"#;

// 2. Two acceptors: over several seeds the pick is always an acceptor, and the draw is said.
#[test]
fn bare_acceptance_draws_among_the_acceptors() {
    let f = setup("acc-draw", ROSTER_ACCEPTORS);
    let mut seen: Vec<String> = Vec::new();
    for seed in ["s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8"] {
        let (code, t) = f.consult(&["--purpose", "acceptance", "--panel-seed", seed, "--dry-run"]);
        assert_eq!(code, Some(0), "{t}");
        assert!(
            t.contains("roster: acceptor draw (acceptance purpose) picked "),
            "{seed}: {t}"
        );
        assert!(
            t.contains("2 acceptors; no ranking table - equal ranks"),
            "{seed}: {t}"
        );
        let r = reviewer_of(&t);
        assert!(
            r.starts_with("reviewer    : ZAI :: glm-5.3 ")
                || r.starts_with("reviewer    : ZAIB :: glm-5.3-flash "),
            "{seed}: an acceptor is picked: {t}"
        );
        seen.push(r);
    }
    // the same seed draws the same acceptor
    let (_, again) = f.consult(&["--purpose", "acceptance", "--panel-seed", "s1", "--dry-run"]);
    assert_eq!(reviewer_of(&again), seen[0]);
    // (F02-2) `c3 providers`: the walk's pick, and that the standing purposes draw an acceptor
    let (code, t) = f.run(&["providers"]);
    assert_eq!(code, Some(0), "{t}");
    let line = t
        .lines()
        .find(|l| l.contains(" -> would select "))
        .unwrap_or_else(|| panic!("no would-select line: {t}"));
    assert!(
        line.ends_with(" -> would select ZAIC :: glm-5.2; acceptance and core-contract draw an acceptor first (c3 router explain --purpose acceptance)"),
        "{line}"
    );
    f.cleanup();
}

// 3. Both acceptors out: the walk's pick stands in, and the line says it is not an acceptor.
#[test]
fn with_both_acceptors_out_the_walk_stands_in() {
    let f = setup("acc-out", ROSTER_ACCEPTORS);
    f.usage_limit(&[("ZAI", "glm-5.3"), ("ZAIB", "glm-5.3-flash")]);
    let (code, t) = f.consult(&["--purpose", "acceptance", "--panel-seed", "s1", "--dry-run"]);
    assert_eq!(code, Some(0), "{t}");
    assert!(
        reviewer_of(&t).starts_with("reviewer    : ZAIC :: glm-5.2 "),
        "{t}"
    );
    assert!(
        t.contains("roster: no acceptor is available (2 out or held); ZAIC :: glm-5.2 stands in - not an acceptor"),
        "{t}"
    );
    assert!(!t.contains("acceptor draw"), "{t}");
    f.cleanup();
}

/// #1 stands in for #2; #3 an ordinary entry; three labs, so a two-seat panel holds any two.
fn roster_stand_in(on_request: bool) -> String {
    let extra = if on_request {
        r#","on_request":true"#
    } else {
        ""
    };
    format!(
        r#"{{"roster_version":1,"reviewers":[
            {{"provider":"ZAIB","model":"glm-5.3-flash","lab":"lab-b","ext":{{"c3":{{"stands_in_for":"ZAI :: glm-5.3"}}{extra}}}}},
            {{"provider":"ZAI","model":"glm-5.3","lab":"lab-a"}},
            {{"provider":"ZAIC","model":"glm-5.2","lab":"lab-c"}}
        ]}}"#
    )
}

const STANDIN_REASON: &str = "stand-in for #2; it runs when #2 is out (name it to run it now)";

/// The panel plan row of roster position `n` in a panel dry run.
fn panel_row(t: &str, n: usize) -> String {
    let head = format!("  #{n} ");
    t.lines()
        .find(|l| l.starts_with(&head))
        .unwrap_or_else(|| panic!("no row #{n}: {t}"))
        .to_string()
}

// 4. The stand-in rule: skipped while its primary is available (walk and panel), seated with its
// reason when the primary has a usage limit, never seated when it is also on request.
#[test]
fn a_stand_in_runs_only_while_its_primary_is_out() {
    // primary available: the walk passes over the stand-in and takes the primary
    let f = setup("acc-standin", &roster_stand_in(false));
    let (code, t) = f.consult(&["--purpose", "acceptance", "--dry-run"]);
    assert_eq!(code, Some(0), "{t}");
    assert!(
        reviewer_of(&t).starts_with("reviewer    : ZAI :: glm-5.3 "),
        "{t}"
    );
    assert!(t.contains(&format!("({STANDIN_REASON})")), "{t}");
    // ... and the panel holds it back
    let panel = [
        "--panel",
        "--purpose",
        "checkpoint",
        "--panel-size",
        "2",
        "--panel-seed",
        "s1",
        "--dry-run",
    ];
    let (code, t) = f.consult(&panel);
    assert_eq!(code, Some(0), "{t}");
    assert!(
        panel_row(&t, 1).ends_with(&format!("skipped: {STANDIN_REASON}")),
        "{t}"
    );
    assert!(panel_row(&t, 2).contains(" - member, "), "{t}");

    // primary out by a usage limit: the panel seats the stand-in and says for whom
    f.usage_limit(&[("ZAI", "glm-5.3")]);
    let (code, t) = f.consult(&panel);
    assert_eq!(code, Some(0), "{t}");
    let r1 = panel_row(&t, 1);
    assert!(
        r1.contains(" - member, ") && r1.contains(", stands in for #2 (usage limit until "),
        "{t}"
    );
    assert!(
        panel_row(&t, 2).contains(" - skipped: usage limit until "),
        "{t}"
    );
    // ... and so does the walk
    let (code, t) = f.consult(&["--purpose", "acceptance", "--dry-run"]);
    assert_eq!(code, Some(0), "{t}");
    assert!(
        reviewer_of(&t).starts_with("reviewer    : ZAIB :: glm-5.3-flash "),
        "{t}"
    );
    f.cleanup();

    // an on-request stand-in is never released, primary out or not
    let f = setup("acc-standin-req", &roster_stand_in(true));
    f.usage_limit(&[("ZAI", "glm-5.3")]);
    let (code, t) = f.consult(&panel);
    assert_eq!(code, Some(0), "{t}");
    assert!(
        panel_row(&t, 1).ends_with("skipped: on request only"),
        "{t}"
    );
    let (code, t) = f.consult(&["--purpose", "acceptance", "--dry-run"]);
    assert_eq!(code, Some(0), "{t}");
    assert!(
        reviewer_of(&t).starts_with("reviewer    : ZAIC :: glm-5.2 "),
        "{t}"
    );
    f.cleanup();
}

// 5. A stand-in that names itself refuses the roster, naming the entry and the key.
#[test]
fn a_stand_in_that_names_itself_refuses_the_roster() {
    let f = setup(
        "acc-self",
        r#"{"roster_version":1,"reviewers":[
            {"provider":"ZAI","model":"glm-5.3","ext":{"c3":{"stands_in_for":"ZAI :: glm-5.3"}}},
            {"provider":"ZAIC","model":"glm-5.2"}
        ]}"#,
    );
    let (code, t) = f.consult(&["--purpose", "acceptance", "--dry-run"]);
    assert_ne!(code, Some(0), "{t}");
    assert!(
        t.contains(
            "roster entry #1: ext.c3.stands_in_for: 'ZAI :: glm-5.3' names the entry itself"
        ),
        "{t}"
    );
    f.cleanup();
}

// 6. (F03-8 a) A ranking table in the codex home: the draw line names it, and the picked
// acceptor's rank is the one the board implies - GLM-5.3 1600 is the top (1.000), GLM-5.3-Flash
// 1400 is 200 points below (10^(-200/400) = 0.316) - never "equal ranks". `router explain` shows
// both ranks with their rows.
#[test]
fn the_ranking_table_weighs_the_acceptor_draw() {
    let f = setup("acc-arena", ROSTER_ACCEPTORS);
    f.arena(&[("GLM-5.3", 1600.0), ("GLM-5.3-Flash", 1400.0)]);
    let mut picks: Vec<bool> = Vec::new();
    for seed in ["s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8"] {
        let (code, t) = f.consult(&["--purpose", "acceptance", "--panel-seed", seed, "--dry-run"]);
        assert_eq!(code, Some(0), "{t}");
        let line = t
            .lines()
            .find(|l| l.starts_with("roster: acceptor draw (acceptance purpose) picked "))
            .unwrap_or_else(|| panic!("{seed}: no draw line: {t}"));
        assert!(
            line.contains("2 acceptors; Arena coding board of 2026-12-08)"),
            "{seed}: {line}"
        );
        assert!(!line.contains("equal ranks"), "{seed}: {line}");
        let top = reviewer_of(&t).starts_with("reviewer    : ZAI :: glm-5.3 ");
        let rank = if top { "rank 1.000" } else { "rank 0.316" };
        assert!(line.contains(rank), "{seed}: {line}");
        picks.push(top);
    }
    // the same seed draws the same acceptor
    let (_, again) = f.consult(&["--purpose", "acceptance", "--panel-seed", "s1", "--dry-run"]);
    assert_eq!(
        reviewer_of(&again).starts_with("reviewer    : ZAI :: glm-5.3 "),
        picks[0]
    );
    let (code, t) = f.run(&["router", "explain", "--purpose", "acceptance"]);
    assert_eq!(code, Some(0), "{t}");
    assert!(t.contains("rank 1.000 (row \"GLM-5.3\" 1600.0)"), "{t}");
    assert!(
        t.contains("rank 0.316 (row \"GLM-5.3-Flash\" 1400.0)"),
        "{t}"
    );
    assert!(t.contains("published 2026-12-08, licence CC-BY-4.0"), "{t}");
    f.cleanup();
}

// 7. (F03-8 b) An acceptor that is also a stand-in, its primary available: the acceptor draw never
// picks it - the other acceptor is the only candidate.
#[test]
fn an_acceptor_standing_in_for_an_available_primary_is_never_drawn() {
    let f = setup(
        "acc-standin-acceptor",
        r#"{"roster_version":1,"reviewers":[
            {"provider":"ZAIC","model":"glm-5.2","lab":"lab-c"},
            {"provider":"ZAI","model":"glm-5.3","lab":"lab-a","ext":{"c3":{"acceptor":true}}},
            {"provider":"ZAIB","model":"glm-5.3-flash","lab":"lab-b","ext":{"c3":{"acceptor":true,"stands_in_for":"ZAIC :: glm-5.2"}}}
        ]}"#,
    );
    for seed in ["s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8"] {
        let (code, t) = f.consult(&["--purpose", "acceptance", "--panel-seed", seed, "--dry-run"]);
        assert_eq!(code, Some(0), "{t}");
        assert!(
            reviewer_of(&t).starts_with("reviewer    : ZAI :: glm-5.3 "),
            "{seed}: {t}"
        );
        assert!(
            t.contains("roster: acceptor draw (acceptance purpose) picked ZAI :: glm-5.3")
                && t.contains(", 1 acceptor; "),
            "{seed}: {t}"
        );
    }
    f.cleanup();
}

// 8. (F03-2) `router explain` matches an acceptor's board row on the model its identity resolves
// to, as the draw does: a codex entry without `model` takes its config's (`gpt-5.1`).
#[test]
fn router_explain_matches_an_acceptor_row_on_its_resolved_model() {
    let f = setup(
        "acc-explain-model",
        r#"{"roster_version":1,"reviewers":[
            {"provider":"ZAIC","lab":"lab-c","ext":{"c3":{"acceptor":true}}},
            {"provider":"ZAI","model":"glm-5.3","lab":"lab-a","ext":{"c3":{"acceptor":true}}}
        ]}"#,
    );
    f.arena(&[("GPT-5.1", 1500.0), ("GLM-5.3", 1600.0)]);
    let (code, t) = f.run(&["router", "explain", "--purpose", "acceptance"]);
    assert_eq!(code, Some(0), "{t}");
    let row = t
        .lines()
        .find(|l| l.starts_with("  #1 "))
        .unwrap_or_else(|| panic!("no acceptor line #1: {t}"));
    assert!(row.contains("(row \"GPT-5.1\" 1500.0)"), "{t}");
    assert!(!row.contains("no row"), "{t}");
    f.cleanup();
}

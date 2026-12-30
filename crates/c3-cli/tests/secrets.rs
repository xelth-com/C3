//! (0.4.0) What a reviewer reads does not stay on disk with the keys in it, and a `claude` reviewer never
//! runs in the live checkout: end to end through the real `c3` binary against a fake codex and a fake
//! claude.
//!
//! Unix only (the fakes are shell scripts). Nothing reaches a real provider or intake.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;

/// `turn.sh` beside it, when there, runs before the reply is written.
const CODEX: &str = r#"#!/bin/sh
case "$*" in
*--version*) echo 'codex-cli 0.155.1-fake'; exit 0;;
"login status"*) echo 'Logged in using ChatGPT' >&2; exit 0;;
esac
here="${0%/*}"
cat >/dev/null
echo x >>"$here/turns"
o=""; p=""
for a in "$@"; do [ "$p" = "-o" ] && o="$a"; p="$a"; done
echo '{"type":"thread.started","thread_id":"5f0c1c8e-0000-4000-8000-000000000001"}'
[ -f "$here/turn.sh" ] && . "$here/turn.sh"
[ -n "$o" ] && cp "$here/reply.json" "$o"
echo '{"type":"turn.completed","usage":{"input_tokens":1000,"cached_input_tokens":200,"output_tokens":300,"reasoning_output_tokens":40}}'
exit 0
"#;

const CLAUDE: &str = r#"#!/bin/sh
case "$*" in
*--version*) echo '2.1.285-fake (Claude Code)'; exit 0;;
"auth status"*) echo '{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"firstParty","subscriptionType":"max"}'; exit 0;;
esac
here="${0%/*}"
cat >/dev/null
pwd >>"$here/claude-cwd"
echo "$*" | tr '\n' ' ' >>"$here/claude-argv"; echo >>"$here/claude-argv"
id=""; p=""; r=""
for a in "$@"; do
  [ "$p" = "--session-id" ] && id="$a"
  [ "$p" = "--resume" ] && r="$a"
  p="$a"
done
case "$*" in *--fork-session*) r="";; esac
[ -n "$r" ] && id="$r"
[ -n "$id" ] || id="$(cat /proc/sys/kernel/random/uuid)"
echo "{\"type\":\"system\",\"subtype\":\"init\",\"cwd\":\"$PWD\",\"session_id\":\"$id\",\"tools\":[\"Glob\",\"Grep\",\"Read\",\"StructuredOutput\"],\"mcp_servers\":[],\"model\":\"claude-sonnet-5-5\",\"permissionMode\":\"dontAsk\",\"slash_commands\":[],\"apiKeySource\":\"none\",\"output_style\":\"default\",\"agents\":[],\"skills\":[],\"plugins\":[]}"
r="$(cat "$here/reply.json")"
echo "{\"type\":\"assistant\",\"message\":{\"model\":\"claude-sonnet-5-5\",\"content\":[{\"type\":\"text\",\"text\":\"Answer.\"}]},\"session_id\":\"$id\"}"
echo "{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"duration_ms\":10,\"duration_api_ms\":9,\"num_turns\":2,\"result\":\"ok\",\"session_id\":\"$id\",\"total_cost_usd\":0.01,\"usage\":{\"input_tokens\":12,\"cache_creation_input_tokens\":0,\"cache_read_input_tokens\":0,\"output_tokens\":48},\"modelUsage\":{\"claude-sonnet-5-5\":{\"inputTokens\":12,\"outputTokens\":48,\"cacheReadInputTokens\":0,\"cacheCreationInputTokens\":0,\"costUSD\":0.01}},\"permission_denials\":[],\"structured_output\":$r}"
exit 0
"#;

/// The value of the roster's key variable, and one only `.c3/secret-patterns` knows.
const KEY: &str = "q7Zp2Kd9Xw4Lm8Rt5Vb1Nc6Hs3Jf0Gy";
const OWN: &str = "xlt_0123456789abcdef";

fn github() -> String {
    format!("ghp_{}", "a1B2c3D4".repeat(5))
}

fn reply(text: &str) -> String {
    serde_json::json!({"schema_version":"1","verdict":"ADVISE","verdict_reason":"r","reply_markdown":text,
        "findings":[],"prior_findings":[],"unproven":[],"first_run_checklist":[]})
    .to_string()
}

struct Env {
    work: PathBuf,
    repo: PathBuf,
}

fn setup(tag: &str) -> Env {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let work =
        std::env::temp_dir().join(format!("c3-secrets-{tag}-{}-{nanos}", std::process::id()));
    let repo = work.join("repo");
    for d in ["home", "userhome", "repo/.c3", "repo/.collab/t/handoffs"] {
        std::fs::create_dir_all(work.join(d)).unwrap();
    }
    std::fs::write(repo.join("app.txt"), "one\n").unwrap();
    std::fs::write(repo.join(".gitignore"), ".c3/\n.collab/\n").unwrap();
    let e = Env { work, repo };
    e.git(&["init", "-q"]);
    e.git(&["config", "user.email", "t@e.com"]);
    e.git(&["config", "user.name", "T"]);
    e.git(&["add", "app.txt", ".gitignore"]);
    e.git(&["commit", "-q", "-m", "init"]);
    e.put(
        "home/config.toml",
        "model = \"m1\"\n\n[model_providers.P1]\nbase_url = \"https://p1.example.invalid/v1\"\nenv_key = \"RT_FAKE_KEY\"\nwire_api = \"responses\"\n",
    );
    e.put(
        "roster.json",
        r#"{"roster_version":1,"reviewers":[{"provider":"P1","model":"m1","lab":"l"}]}"#,
    );
    e.put("reply.json", &reply("m"));
    e.put("repo/.c3/secret-patterns", "# ours\nxlt_[0-9a-f]{16,}\n");
    for (name, text) in [("fake-codex.sh", CODEX), ("fake-claude.sh", CLAUDE)] {
        e.put(name, text);
        std::fs::set_permissions(e.work.join(name), std::fs::Permissions::from_mode(0o755))
            .unwrap();
    }
    e
}

impl Env {
    fn put(&self, rel: &str, text: &str) {
        std::fs::write(self.work.join(rel), text).unwrap();
    }

    fn git(&self, args: &[&str]) {
        let o = Command::new("git")
            .arg("-C")
            .arg(&self.repo)
            .args(args)
            .output();
        assert!(o.unwrap().status.success(), "git {args:?}");
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_c3"));
        for (k, _) in std::env::vars() {
            if ["CODEX_CONSULT_", "FAKE_", "C3_", "ANTHROPIC_", "CLAUDE"]
                .iter()
                .any(|p| k.starts_with(p))
                || c3_core::host::is_host_marker(&k)
            {
                cmd.env_remove(&k);
            }
        }
        cmd.current_dir(&self.repo)
            .env("CODEX_HOME", self.work.join("home"))
            .env("HOME", self.work.join("userhome"))
            .env("CODEX_CONSULT_EXE", self.work.join("fake-codex.sh"))
            .env("CODEX_CONSULT_CLAUDE_EXE", self.work.join("fake-claude.sh"))
            .env("CODEX_CONSULT_ROSTER", self.work.join("roster.json"))
            .env("CODEX_CONSULT_HEALTH", "none")
            .env("CODEX_CONSULT_TELEMETRY", "off")
            .env("C3_TELEMETRY_HUB", "http://127.0.0.1:9/T")
            .env("C3_PRIORS", "off")
            .env("CODEX_CONSULT_TEST_MODE", "1")
            .env("RT_FAKE_KEY", KEY)
            .args(args)
            .stdin(Stdio::null());
        cmd
    }

    fn c3(&self, args: &[&str]) -> (Option<i32>, String) {
        let o = self.cmd(args).output().expect("run c3");
        (o.status.code(), text(&o))
    }

    fn review(&self, extra: &[&str]) -> (Option<i32>, String) {
        let mut args = vec![
            "consult",
            "--task",
            "t",
            "--provider",
            "P1",
            "--model",
            "m1",
            "--mode",
            "new",
            "--native-effort",
            "high",
            "--prompt",
            "look",
        ];
        args.extend_from_slice(extra);
        self.c3(&args)
    }

    fn claude(&self, extra: &[&str]) -> (Option<i32>, String) {
        let mut args = vec![
            "consult", "--task", "t", "--engine", "claude", "--model", "sonnet", "--prompt", "look",
        ];
        args.extend_from_slice(extra);
        // outside the roster
        let o = self
            .cmd(&args)
            .env("CODEX_CONSULT_ROSTER", "none")
            .output()
            .expect("run c3");
        (o.status.code(), text(&o))
    }

    fn handoffs(&self) -> PathBuf {
        self.repo.join(".collab/t/handoffs")
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.handoffs().join(name)).unwrap_or_default()
    }

    /// Every file below the task directory that holds one of the three secrets.
    fn leaks(&self) -> Vec<String> {
        fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                if e.path().is_dir() {
                    walk(&e.path(), out);
                } else {
                    out.push(e.path());
                }
            }
        }
        let mut files = Vec::new();
        walk(&self.repo.join(".collab/t"), &mut files);
        files
            .into_iter()
            // a file replaced meanwhile by a live run is gone
            .filter(|p| {
                leaks(&String::from_utf8_lossy(
                    &std::fs::read(p).unwrap_or_default(),
                ))
            })
            .map(|p| p.display().to_string())
            .collect()
    }

    fn turns(&self) -> usize {
        std::fs::read_to_string(self.work.join("turns"))
            .unwrap_or_default()
            .lines()
            .count()
    }

    fn last(&self) -> Value {
        let t = std::fs::read_to_string(self.repo.join(".collab/t/sessions.json")).unwrap();
        let v: Value = serde_json::from_str(&t).unwrap();
        v["codex"]["consults"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()
            .clone()
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.work);
        }
    }
}

fn leaks(t: &str) -> bool {
    [KEY, OWN, &github()].iter().any(|s| t.contains(s))
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// An event of a tool that printed `out`.
fn printed(out: &str) -> String {
    serde_json::json!({"type":"item.completed","item":{"type":"command_execution","aggregated_output":out}})
        .to_string()
}

fn write_events(e: &Env, lines: &[String]) {
    e.put("lines.jsonl", &(lines.join("\n") + "\n"));
    e.put("turn.sh", "cat \"$here/lines.jsonl\"\n");
}

// A key the reviewer read is in none of the run's files: the stream stays JSON, the reply and the ledger
// lose it too, and the reply file says what was taken out. Without the end-of-run pass every one leaks.
#[test]
fn what_the_reviewer_read_leaves_no_key_behind() {
    let e = setup("stream");
    let gh = github();
    write_events(
        &e,
        &[
            printed(&format!("RT={KEY}\nour {OWN}\n")),
            printed(&format!("start {}", &KEY[..12])),
            printed(&format!("{} end", &KEY[12..])),
            printed(&format!("{{\"nested\": \"{gh}\"}}")),
        ],
    );
    e.put(
        "reply.json",
        &reply(&format!("The file holds {gh} and {KEY}.")),
    );
    let (code, t) = e.review(&[]);
    assert_eq!(code, Some(0), "{t}");
    assert!(!leaks(&t), "printed");
    assert_eq!(e.leaks(), Vec::<String>::new());
    let events = e.read("01-codex-reply.events.jsonl");
    assert!(events.contains("<redacted:RT_FAKE_KEY>"), "{events}");
    assert!(!events.contains(&KEY[12..]), "{events}");
    for l in events.lines() {
        serde_json::from_str::<Value>(l).unwrap_or_else(|x| panic!("{x}: {l}"));
    }
    let md = e.read("01-codex-reply.md");
    assert!(
        md.contains("secret-shaped values were taken out of the run's files")
            && md.contains("`01-codex-reply.events.jsonl`: ")
            && md.contains("RT_FAKE_KEY (")
            && md.contains("project (1 line)"),
        "{md}"
    );
    assert!(
        md.contains("Tree: the reviewer ran in the live checkout `"),
        "{md}"
    );
    assert_eq!(e.last()["verdict"], "ADVISE", "{}", e.last());
}

// A stream that cannot be replaced is named in the reply file.
#[test]
fn a_file_that_cannot_be_cleaned_is_named() {
    let e = setup("fail");
    // C3 may still read the stream, but it is a second name of a file it must not replace
    write_events(&e, &[printed("nothing")]);
    e.put(
        "turn.sh",
        &format!(
            "ln -s /nonexistent '{}/01-codex-reply.extra.md'\nmkfifo '{}/x' 2>/dev/null\n",
            e.handoffs().display(),
            e.work.display()
        ),
    );
    let (code, t) = e.review(&[]);
    assert_eq!(code, Some(0), "{t}");
    let md = e.read("01-codex-reply.md");
    assert!(
        md.contains(
            "`01-codex-reply.extra.md` could NOT be cleaned of secrets (it is a link or no file)"
        ),
        "{md}"
    );
}

// A run that was cut off leaves its stream raw; the next run of the task cleans it.
#[test]
fn the_next_run_cleans_what_a_dead_run_left() {
    let e = setup("dead");
    write_events(&e, &[printed(&format!("RT={KEY}"))]);
    e.put(
        "turn.sh",
        "cat \"$here/lines.jsonl\"\nkill -9 $PPID\nexit 1\n",
    );
    let _ = e.review(&[]);
    if e.leaks().is_empty() {
        panic!("the dead run left no raw stream, so this test shows nothing");
    }
    std::fs::remove_file(e.work.join("turn.sh")).unwrap();
    let (code, t) = e.review(&[]);
    assert_eq!(code, Some(0), "{t}");
    assert_eq!(e.leaks(), Vec::<String>::new());
    assert!(
        t.contains("secret-shaped values were taken out of the run's files - `01-codex-reply.events.jsonl`"),
        "{t}"
    );
}

// A file of a dead run that could not be cleaned keeps the record by which a later run finds it, though the
// next run writes a record under the same name.
#[test]
fn a_dead_run_that_is_not_clean_keeps_its_record() {
    let e = setup("deadkept");
    write_events(&e, &[printed(&format!("RT={KEY}"))]);
    e.put(
        "turn.sh",
        "cat \"$here/lines.jsonl\"\nkill -9 $PPID\nexit 1\n",
    );
    let _ = e.review(&[]);
    std::fs::remove_file(e.work.join("turn.sh")).unwrap();
    let link = e.handoffs().join("01-codex-reply.extra.md");
    std::os::unix::fs::symlink(e.work.join("lines.jsonl"), &link).unwrap();
    let kept = e.repo.join(".collab/t/.consult.pending-01.json");
    for _ in 0..2 {
        let (code, t) = e.review(&[]);
        assert_eq!(code, Some(0), "{t}");
        assert!(
            t.contains("`01-codex-reply.extra.md` could NOT be cleaned of secrets")
                && t.contains("the recovery record of `01-codex-reply` stays"),
            "{t}"
        );
        assert!(kept.is_file(), "{t}");
    }
    std::fs::remove_file(&link).unwrap();
    let (code, t) = e.review(&[]);
    assert_eq!(code, Some(0), "{t}");
    assert!(!kept.exists(), "{t}");
}

// So does a cancelled one, and the cancel does not end as a clean one.
#[test]
fn a_cancel_that_left_a_file_uncleaned_says_so() {
    let e = setup("cancelkept");
    write_events(&e, &[printed(&format!("RT={KEY}"))]);
    let link = e.handoffs().join("01-codex-reply.extra.md");
    e.put(
        "turn.sh",
        &format!(
            "cat \"$here/lines.jsonl\"\nln -s \"$here/lines.jsonl\" '{}'\nsleep 60\n",
            link.display()
        ),
    );
    let (code, t) = e.review(&["--detach"]);
    assert_eq!(code, Some(0), "{t}");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !link.is_symlink() {
        assert!(std::time::Instant::now() < until, "the turn never ran");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let names = || -> Vec<String> {
        std::fs::read_dir(e.repo.join(".collab/t"))
            .unwrap()
            .flatten()
            .map(|f| f.file_name().to_string_lossy().to_string())
            .collect()
    };
    let id = names()
        .iter()
        .find_map(|n| {
            let n = n.strip_prefix(".consult.detached-")?;
            Some(n.strip_suffix(".status.json")?.to_string())
        })
        .unwrap();
    let (code, t) = e.c3(&["consult", "--task", "t", "--cancel", "--id", &id]);
    assert_eq!(code, Some(1), "{t}");
    assert!(
        t.contains("`01-codex-reply.extra.md` could NOT be cleaned of secrets")
            && t.contains("is not cancelled in full"),
        "{t}"
    );
    assert!(
        names().iter().any(|n| n.starts_with(".consult.pending")),
        "{:?}",
        names()
    );
}

// A pattern that cannot be used stops every command that would write or send, before anything starts, and
// is named by its line, never by its text.
#[test]
fn a_bad_pattern_line_is_named_and_nothing_starts() {
    let e = setup("pattern");
    e.put("repo/.c3/secret-patterns", "# ours\n\nxlt_(unclosed\n");
    let (code, t) = e.review(&[]);
    assert_eq!(code, Some(1), "{t}");
    assert!(
        t.contains("line 3 of .c3/secret-patterns is no valid regular expression"),
        "{t}"
    );
    assert!(!t.contains("unclosed"), "{t}");
    assert_eq!(e.turns(), 0);
    let (code, t) = e.c3(&["finish", "--message", "m", "--status", "s"]);
    assert_eq!(code, Some(1), "{t}");
    assert!(t.contains("line 3 of .c3/secret-patterns"), "{t}");
    // what only prints records goes on
    let (_, t) = e.c3(&["consult", "--task", "t", "--status"]);
    assert!(!t.contains("secret-patterns"), "{t}");
}

// Tracked files with a key, and links that lead out, are named before the reviewer starts; the run goes on.
#[test]
fn tracked_keys_and_links_out_are_named_first() {
    let e = setup("preflight");
    std::fs::write(e.repo.join("deploy.env"), format!("TOKEN={}\n", github())).unwrap();
    std::os::unix::fs::symlink("/etc", e.repo.join("etc")).unwrap();
    e.git(&["add", "deploy.env", "etc"]);
    e.git(&["commit", "-q", "-m", "keys"]);
    let (code, t) = e.review(&["--dry-run"]);
    assert_eq!(code, Some(0), "{t}");
    for want in [
        "WARNING: 1 tracked file(s) hold a key-shaped value",
        "deploy.env",
        "WARNING: 1 tracked link(s) lead out of the repository",
    ] {
        assert!(t.contains(want), "{want}: {t}");
    }
    let (code, t) = e.review(&[]);
    assert_eq!(code, Some(0), "{t}");
    assert!(!leaks(&t), "printed");
    assert_eq!(t.matches("tracked file(s) hold").count(), 1, "{t}");
    let md = e.read("01-codex-reply.md");
    assert!(md.contains("deploy.env") && md.contains(": etc"), "{md}");
    // a claude reviewer reads the commit: what the checkout lost is still there, what it alone has is not
    std::fs::write(e.repo.join("deploy.env"), "TOKEN=\n").unwrap();
    std::fs::write(e.repo.join("app.txt"), github()).unwrap();
    let warned = |t: &str| -> String {
        t.lines()
            .find(|l| l.starts_with("WARNING: ") && l.contains("tracked file(s) hold"))
            .unwrap_or_default()
            .to_string()
    };
    let w = warned(&e.claude(&["--dry-run"]).1);
    assert!(
        w.contains("which a reviewer reads: 1 tracked file(s) hold")
            && w.contains("deploy.env")
            && !w.contains("app.txt"),
        "{w}"
    );
    let w = warned(&e.review(&["--dry-run"]).1);
    assert!(w.contains("app.txt") && !w.contains("deploy.env"), "{w}");
    // C3 takes a link that leads out off the throwaway worktree right after its checkout
    // (`unlink_outside_links`): no warning there
    let (_, t) = e.claude(&["--dry-run"]);
    assert!(
        t.contains("deploy.env") && !t.contains("tracked link(s)"),
        "{t}"
    );
}

#[test]
fn a_scan_lists_places_and_cleans_on_request() {
    let e = setup("scan");
    let raw = printed("a") + "\n" + &printed(&format!("x {KEY}")) + "\n";
    std::fs::write(e.handoffs().join("01-codex-a.events.jsonl"), raw).unwrap();
    std::fs::write(e.handoffs().join("02-codex-a.md"), format!("k {OWN}\n")).unwrap();
    std::fs::write(e.handoffs().join("03-claude-b.md"), "clean\n").unwrap();
    let (code, t) = e.c3(&["consult", "--scan-secrets"]);
    assert_eq!(code, Some(1), "{t}");
    assert!(
        t.contains(".collab/t/handoffs/01-codex-a.events.jsonl:2: RT_FAKE_KEY\n")
            && t.contains(".collab/t/handoffs/02-codex-a.md:1: project\n")
            && !t.contains("03-claude"),
        "{t}"
    );
    assert!(!leaks(&t), "printed");
    assert_eq!(e.leaks().len(), 2);
    let (code, t) = e.c3(&["consult", "--scan-secrets", "--task", "t", "--fix"]);
    assert_eq!(code, Some(0), "{t}");
    assert_eq!(e.leaks(), Vec::<String>::new());
    let (code, t) = e.c3(&["consult", "--scan-secrets", "--task", "t"]);
    assert_eq!(code, Some(0), "{t}");
    // misuse
    let (code, _) = e.c3(&["consult", "--scan-secrets", "--task", "nope"]);
    assert_eq!(code, Some(1));
    let (code, _) = e.c3(&["consult", "--task", "t", "--fix"]);
    assert_eq!(code, Some(1));
}

// (@738) whatever the purpose, a claude reviewer reads a worktree of HEAD; a fork goes back to the path its
// parent ran in, and a thread of the live checkout (an older release's) is not continued.
#[test]
fn a_claude_reviewer_never_runs_in_the_live_checkout() {
    let e = setup("claude");
    std::fs::write(e.repo.join("app.txt"), "uncommitted\n").unwrap();
    let (code, t) = e.claude(&["--purpose", "framing", "--reply-name", "a"]);
    assert_eq!(code, Some(0), "{t}");
    let cwds = || -> Vec<String> {
        std::fs::read_to_string(e.work.join("claude-cwd"))
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect()
    };
    assert!(cwds()[0].contains("c3-kimi-wt-"), "{:?}", cwds());
    assert_eq!(e.last()["worktree"]["reason"], "engine", "{}", e.last());
    let md = e.read("01-claudecode-a.md");
    assert!(
        md.contains("Isolation: the reviewer ran in a throwaway git worktree")
            && md.contains("the reviewer saw the committed HEAD only"),
        "{md}"
    );
    let (code, t) = e.claude(&["--mode", "fork", "--reply-name", "b"]);
    assert_eq!(code, Some(0), "{t}");
    assert_eq!(cwds()[0], cwds()[1], "a fork runs where its session lies");

    // the ledger of a release before: no worktree in the entry
    let p = e.repo.join(".collab/t/sessions.json");
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
    for c in v["codex"]["consults"].as_array_mut().unwrap() {
        c.as_object_mut().unwrap().remove("worktree");
    }
    std::fs::write(&p, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    let (code, t) = e.claude(&["--mode", "fork", "--reply-name", "c"]);
    assert_eq!(code, Some(0), "{t}");
    assert!(
        t.contains("mode fork -> new: the thread ") && t.contains("ran in the live checkout"),
        "{t}"
    );
    let argv = std::fs::read_to_string(e.work.join("claude-argv")).unwrap();
    assert!(!argv.lines().last().unwrap().contains("--resume"), "{argv}");
}

// While a run is alive `--fix` leaves its files alone; a cancelled run leaves no key behind.
#[test]
fn a_live_run_is_left_alone_and_a_cancelled_one_is_cleaned() {
    let e = setup("cancel");
    write_events(&e, &[printed(&format!("RT={KEY}"))]);
    e.put("turn.sh", "cat \"$here/lines.jsonl\"\nsleep 60\n");
    let (code, t) = e.review(&["--detach"]);
    assert_eq!(code, Some(0), "{t}");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while e.leaks().is_empty() {
        assert!(std::time::Instant::now() < until, "no stream was written");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let (code, t) = e.c3(&["consult", "--scan-secrets", "--task", "t", "--fix"]);
    assert_eq!(code, Some(1), "{t}");
    assert!(t.contains("its files are listed, not cleaned"), "{t}");
    assert!(
        !e.leaks().is_empty(),
        "the stream of a live turn was replaced"
    );
    let id = std::fs::read_dir(e.repo.join(".collab/t"))
        .unwrap()
        .flatten()
        .find_map(|f| {
            let n = f.file_name().to_string_lossy().to_string();
            Some(
                n.strip_prefix(".consult.detached-")?
                    .strip_suffix(".status.json")?
                    .to_string(),
            )
        })
        .unwrap();
    let (code, t) = e.c3(&["consult", "--task", "t", "--cancel", "--id", &id]);
    assert_eq!(code, Some(0), "{t}");
    assert_eq!(e.leaks(), Vec::<String>::new(), "{t}");
}

// A link in the place of a task or of its `handoffs/` leads to files that are none of C3's: it is named, not
// entered, and the scan says that it did not see everything.
#[test]
fn a_scan_enters_no_link() {
    let e = setup("links");
    let outside = e.work.join("outside");
    std::fs::create_dir_all(outside.join("handoffs")).unwrap();
    let raw = format!("k {KEY}\n");
    std::fs::write(outside.join("x.md"), &raw).unwrap();
    std::fs::write(outside.join("handoffs/y.md"), &raw).unwrap();
    let collab = e.repo.join(".collab");
    std::fs::create_dir_all(collab.join("inner")).unwrap();
    std::os::unix::fs::symlink(&outside, collab.join("inner/handoffs")).unwrap();
    // a ledger beside the link is looked at all the same
    std::fs::write(collab.join("inner/sessions.json"), "{}\n").unwrap();
    std::os::unix::fs::symlink(&outside, collab.join("whole")).unwrap();
    std::fs::write(e.handoffs().join("01-codex-a.md"), &raw).unwrap();
    let untouched = || {
        for f in ["x.md", "handoffs/y.md"] {
            assert_eq!(std::fs::read_to_string(outside.join(f)).unwrap(), raw);
        }
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 2);
    };
    for (task, name) in [
        ("inner", ".collab/inner/handoffs is a link"),
        ("whole", ".collab/whole is a link"),
    ] {
        let (code, t) = e.c3(&["consult", "--scan-secrets", "--task", task, "--fix"]);
        assert_eq!(code, Some(1), "{t}");
        assert!(
            t.contains(name) && t.contains("1 place(s) could not be checked"),
            "{t}"
        );
        untouched();
    }
    // over all tasks the rest is cleaned all the same
    let (code, t) = e.c3(&["consult", "--scan-secrets", "--fix"]);
    assert_eq!(code, Some(1), "{t}");
    assert!(
        t.contains("1 file(s) cleaned") && t.contains("2 place(s) could not be checked"),
        "{t}"
    );
    assert_eq!(e.leaks(), Vec::<String>::new());
    untouched();
    // the collab directory itself
    std::fs::rename(&collab, e.work.join("moved")).unwrap();
    std::os::unix::fs::symlink(e.work.join("moved"), &collab).unwrap();
    let (code, t) = e.c3(&["consult", "--scan-secrets"]);
    assert_eq!(code, Some(1), "{t}");
    assert!(t.contains(".collab is a link"), "{t}");
}

// The next run of a task whose `handoffs/` became a link cleans nothing behind it.
#[test]
fn a_dead_runs_files_are_not_cleaned_behind_a_link() {
    let e = setup("deadlink");
    write_events(&e, &[printed("nothing")]);
    let outside = e.work.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("01-codex-reply.md"), KEY).unwrap();
    e.put(
        "turn.sh",
        &format!(
            "cat \"$here/lines.jsonl\"\nmv '{h}' '{h}.old'\nln -s '{o}' '{h}'\nkill -9 $PPID\nexit 1\n",
            h = e.handoffs().display(),
            o = outside.display()
        ),
    );
    let _ = e.review(&["--detach"]);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !e.handoffs().is_symlink() {
        assert!(std::time::Instant::now() < until, "the turn never ran");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    std::thread::sleep(std::time::Duration::from_millis(500));
    let (_, t) = e.c3(&["consult", "--task", "t", "--status", "--prune"]);
    assert!(
        t.contains("NOT checked for secrets") && t.contains("is a link or lies behind one"),
        "{t}"
    );
    assert_eq!(
        std::fs::read_to_string(outside.join("01-codex-reply.md")).unwrap(),
        KEY
    );
}

// `--fix` takes the lock a run starts with: while somebody has it, the files are listed only.
#[test]
fn fix_needs_the_lock_of_the_task() {
    let e = setup("lock");
    std::fs::write(e.handoffs().join("01-codex-a.md"), KEY).unwrap();
    let lock = std::fs::File::create(e.repo.join(".collab/t/.consult.lock")).unwrap();
    lock.lock().unwrap();
    let (code, t) = e.c3(&["consult", "--scan-secrets", "--fix"]);
    assert_eq!(code, Some(1), "{t}");
    assert!(t.contains("its files are listed, not cleaned"), "{t}");
    assert_eq!(e.leaks().len(), 1);
    drop(lock);
    let (code, t) = e.c3(&["consult", "--scan-secrets", "--fix"]);
    assert_eq!(code, Some(0), "{t}");
    assert_eq!(e.leaks(), Vec::<String>::new());
}

// Two halves of the key in different fields of one event are joined by nobody, and both go.
#[test]
fn a_key_in_two_fields_of_an_event_is_taken_out() {
    let e = setup("fields");
    let (a, b) = KEY.split_at(15);
    let event = serde_json::json!({"type":"item.completed","item":{"type":"command_execution",
        "command": format!("printf {b}"), "aggregated_output": format!("{a}\n{b}\n")}});
    write_events(&e, &[event.to_string()]);
    let (code, t) = e.review(&[]);
    assert_eq!(code, Some(0), "{t}");
    let events = e.read("01-codex-reply.events.jsonl");
    assert!(
        events.contains("printf <redacted:RT_FAKE_KEY>") && !events.contains(b),
        "{events}"
    );
}

// A key in a file's name reaches neither the commit nor the output, whatever the form of it.
#[test]
fn a_key_in_a_file_name_stops_the_commit_and_is_never_printed() {
    let e = setup("names");
    let name = format!("notes-{KEY}.txt");
    std::fs::write(e.repo.join(&name), "clean\n").unwrap();
    std::fs::write(e.repo.join("app.txt"), "two\n").unwrap();
    let finish = |extra: &[&str]| {
        let mut args = vec!["finish", "--message", "m", "--status", "s"];
        args.extend_from_slice(extra);
        let (code, t) = e.c3(&args);
        assert!(!leaks(&t), "printed: {extra:?}");
        (code, t)
    };
    for extra in [&["--include-untracked"][..], &["--add", &name]] {
        let (code, t) = finish(extra);
        assert_eq!(code, Some(1), "{t}");
        assert!(
            t.contains("notes-<redacted:RT_FAKE_KEY>.txt: RT_FAKE_KEY (in the file's name)"),
            "{t}"
        );
        e.git(&["reset", "-q"]);
    }
    // all there is to say of one file stands in one line: allowing it is one decision
    let both = format!("cfg-{KEY}.key");
    std::fs::write(e.repo.join(&both), format!("t = {}\n", github())).unwrap();
    let (code, t) = finish(&["--add", &both]);
    assert_eq!(code, Some(1), "{t}");
    let line = t.lines().find(|l| l.contains("cfg-<redacted")).unwrap();
    for want in [
        "RT_FAKE_KEY (in the file's name), ",
        "key-container",
        ", github-token",
    ] {
        assert!(line.contains(want), "{want}: {t}");
    }
    e.git(&["reset", "-q"]);
    std::fs::remove_file(e.repo.join(&both)).unwrap();
    // left out, it is named without the key, in both forms of the output
    let (code, t) = finish(&["--json"]);
    assert_eq!(code, Some(0), "{t}");
    let v: Value = serde_json::from_str(t.lines().find(|l| l.starts_with('{')).unwrap()).unwrap();
    assert_eq!(
        v["left_out_untracked"][0],
        "notes-<redacted:RT_FAKE_KEY>.txt"
    );
    let (code, t) = finish(&[]);
    assert_eq!(code, Some(1), "nothing to commit: {t}");
    assert!(t.contains("notes-<redacted:RT_FAKE_KEY>.txt"), "{t}");
    // a reviewed name goes through like a reviewed content
    let (code, t) = finish(&["--add", &name, "--allow-secret", &name]);
    assert_eq!(code, Some(0), "{t}");
    assert!(t.contains("A notes-<redacted:RT_FAKE_KEY>.txt"), "{t}");
}

// The ledger and the findings of an older run hold what the reviewer wrote: they are listed and cleaned too,
// and stay what the store reads.
#[test]
fn a_scan_covers_the_ledger_and_the_findings() {
    let e = setup("stores");
    let (code, t) = e.review(&[]);
    assert_eq!(code, Some(0), "{t}");
    let task = e.repo.join(".collab/t");
    let ledger = task.join("sessions.json");
    let raw = std::fs::read_to_string(&ledger).unwrap();
    let mut v: Value = serde_json::from_str(&raw).unwrap();
    v["codex"]["consults"][0]["verdict_reason"] = Value::from(format!("holds {KEY}"));
    v["codex"]["consults"][0]["from_a_later_version"] = Value::from(7);
    std::fs::write(&ledger, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    let finding = serde_json::json!({"schema_version":1,"task_id":"t","findings":[{"id":"F01-1",
        "status":"proposed","severity":"major","claim":format!("the file holds {}", github()),"evidence":[]}]});
    std::fs::write(
        task.join("findings.json"),
        serde_json::to_string_pretty(&finding).unwrap(),
    )
    .unwrap();
    let scan = ["consult", "--scan-secrets", "--task", "t"];
    let (code, t) = e.c3(&scan);
    assert_eq!(code, Some(1), "{t}");
    assert!(
        t.contains(".collab/t/sessions.json:") && t.contains(".collab/t/findings.json:"),
        "{t}"
    );
    assert!(!leaks(&t), "printed");
    assert_eq!(e.leaks().len(), 2, "a scan changes nothing");
    let (code, t) = e.c3(&[&scan[..], &["--fix"]].concat());
    assert_eq!(code, Some(0), "{t}");
    assert_eq!(e.leaks(), Vec::<String>::new());
    assert_eq!(
        e.last()["verdict_reason"],
        "holds <redacted:RT_FAKE_KEY>",
        "{}",
        e.last()
    );
    assert_eq!(e.last()["from_a_later_version"], 7, "nothing else is lost");
    let (code, t) = e.c3(&["findings", "--task", "t", "--list"]);
    assert_eq!(code, Some(0), "{t}");
    assert!(t.contains("F01-1"), "{t}");
    let (code, t) = e.review(&[]);
    assert_eq!(code, Some(0), "the next run goes on: {t}");
}

// A panel learns the keys and the patterns in its own process before it starts anybody.
#[test]
fn a_panel_refuses_on_a_bad_pattern_line() {
    let e = setup("panel");
    let panel = [
        "consult",
        "--task",
        "t",
        "--panel",
        "--panel-size",
        "1",
        "--prompt",
        "look",
    ];
    e.put("repo/.c3/secret-patterns", "xlt_(unclosed\n");
    let (code, t) = e.c3(&panel);
    assert_eq!(code, Some(1), "{t}");
    assert!(t.contains("line 1 of .c3/secret-patterns"), "{t}");
    assert_eq!(e.turns(), 0);
}

// Without the project's patterns a cancel still ends the run, but it cleans nothing, says why, leaves the
// record by which the next run cleans the files, and does not end as a clean one.
#[test]
fn a_cancel_without_the_patterns_keeps_the_record() {
    let e = setup("cancelbad");
    write_events(&e, &[printed(&format!("our {OWN}"))]);
    e.put("turn.sh", "cat \"$here/lines.jsonl\"\nsleep 60\n");
    let (code, t) = e.review(&["--detach"]);
    assert_eq!(code, Some(0), "{t}");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while e.leaks().is_empty() {
        assert!(std::time::Instant::now() < until, "no stream was written");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let good = std::fs::read_to_string(e.repo.join(".c3/secret-patterns")).unwrap();
    e.put("repo/.c3/secret-patterns", "xlt_(unclosed\n");
    let names = || -> Vec<String> {
        std::fs::read_dir(e.repo.join(".collab/t"))
            .unwrap()
            .flatten()
            .map(|f| f.file_name().to_string_lossy().to_string())
            .collect()
    };
    let id = names()
        .iter()
        .find_map(|n| {
            let n = n.strip_prefix(".consult.detached-")?;
            Some(n.strip_suffix(".status.json")?.to_string())
        })
        .unwrap();
    let (code, t) = e.c3(&["consult", "--task", "t", "--cancel", "--id", &id]);
    assert_eq!(code, Some(1), "{t}");
    assert!(
        t.contains("is not cancelled in full")
            && t.contains("NOT cleaned of secrets, its recovery record stays")
            && t.contains("line 1 of .c3/secret-patterns"),
        "{t}"
    );
    assert!(!e.leaks().is_empty());
    assert!(
        names().iter().any(|n| n.starts_with(".consult.pending")),
        "{:?}",
        names()
    );
    e.put("repo/.c3/secret-patterns", &good);
    std::fs::remove_file(e.work.join("turn.sh")).unwrap();
    let (code, t) = e.review(&[]);
    assert_eq!(code, Some(0), "{t}");
    assert_eq!(e.leaks(), Vec::<String>::new(), "{t}");
}

// A pattern that fits the names of a store's own fields changes no name in it: a key in a value beside them
// goes, and the store is said to be not clean.
#[test]
fn a_store_is_never_cleaned_out_of_its_shape() {
    let e = setup("shape");
    let finding = serde_json::json!({"severity":"major","locations":[{"path":"app.txt","line":1}],
        "claim":"c","trigger":"t","evidence":[{"kind":"read-code","reference":"app.txt:1","observation":"o"}],
        "verification":"v","remedy":"r","supersedes":[]});
    let mut r: Value = serde_json::from_str(&reply("m")).unwrap();
    r["findings"] = serde_json::json!([finding]);
    e.put("reply.json", &r.to_string());
    let (code, t) = e.review(&[]);
    assert_eq!(code, Some(0), "{t}");
    let stores = || {
        ["sessions.json", "findings.json"]
            .map(|f| std::fs::read_to_string(e.repo.join(".collab/t").join(f)).unwrap())
    };
    let clean = stores();
    assert!(clean[1].contains("F01-1"), "{}", clean[1]);
    // a key that an older version left in both
    for (f, text) in ["sessions.json", "findings.json"].iter().zip(&clean) {
        let with = text.replacen("\"r\"", &format!("\"r {}\"", github()), 1);
        assert_ne!(&with, text, "{f}");
        e.put(&format!("repo/.collab/t/{f}"), &with);
    }
    e.put(
        "repo/.c3/secret-patterns",
        "^(findings|ratings|consults|history)$\n",
    );
    let (code, t) = e.c3(&["consult", "--scan-secrets", "--task", "t", "--fix"]);
    assert_eq!(code, Some(1), "{t}");
    for f in ["sessions.json", "findings.json"] {
        assert!(
            t.contains(&format!(
                ".collab/t/{f}: NOT cleaned or read: project stands in a field name"
            )),
            "{f}: {t}"
        );
    }
    let want = clean.map(|t| t.replacen("\"r\"", "\"r [REDACTED:github-token]\"", 1));
    assert_eq!(stores(), want);
}

// What a run adds to the stores and cannot clean entirely, the run itself says.
#[test]
fn a_run_says_that_its_records_are_not_clean() {
    let e = setup("records");
    let finding = serde_json::json!({"severity":"major","locations":[{"path":"app.txt","line":1}],
        "claim":format!("c {}", github()),"trigger":"t",
        "evidence":[{"kind":"read-code","reference":"app.txt:1","observation":"o"}],
        "verification":"v","remedy":"r","supersedes":[]});
    let mut r: Value = serde_json::from_str(&reply("m")).unwrap();
    r["findings"] = serde_json::json!([finding]);
    e.put("reply.json", &r.to_string());
    e.put("repo/.c3/secret-patterns", "^(severity|consult_id)$\n");
    let (code, t) = e.review(&[]);
    assert_eq!(code, Some(0), "{t}");
    for f in ["sessions.json", "findings.json"] {
        let said = format!("`{f}` could NOT be cleaned of secrets (project");
        assert!(
            t.lines()
                .any(|l| l.starts_with("WARNING: ") && l.contains(&said)),
            "{f}: {t}"
        );
        let store = std::fs::read_to_string(e.repo.join(".collab/t").join(f)).unwrap();
        assert!(!store.contains(&github()), "{f}");
        let (kept, noted) = match f {
            "sessions.json" => ("\"consult_id\"", true),
            _ => ("\"severity\"", false),
        };
        assert!(store.contains(kept), "{f}: {store}");
        assert_eq!(store.contains(&said), noted, "{f}: {store}");
    }
}

// A match only the JSON of the reply shows: the reply is kept whole, and the run says that it is not clean.
#[test]
fn a_reply_that_cannot_be_cleaned_is_kept_and_named() {
    let e = setup("reply");
    e.put(
        "repo/.c3/secret-patterns",
        "\"schema_version\"\\s*:\\s*\"1\"\n",
    );
    let (code, t) = e.review(&[]);
    assert_eq!(code, Some(0), "{t}");
    let kept: Value = serde_json::from_str(&e.read("01-codex-reply.reply.json")).unwrap();
    assert_eq!(kept, serde_json::from_str::<Value>(&reply("m")).unwrap());
    let md = e.read("01-codex-reply.md");
    assert!(
        md.contains(
            "`handoffs/01-codex-reply.reply.json` could NOT be cleaned of secrets (project"
        ),
        "{md}"
    );
}

//! End-to-end integration tests for `c3 work` Wave 1a:
//! - `--isolate` overlay (including dirty-to-clean detection & live isolation)
//! - transactional `--apply` / `--revert` / `--discard --discard-reason` & conflict refusals
//! - live-tree tamper guard (`tampered: true` blocking `--apply`)
//! - `--check` baseline_red detection and bounded `--max-self-fix` stops (`no_progress`, passing self-fix)
//! - allow-listed child environment scrubbing foreign vendor API keys for `codex`
//! - `--status --json` compact digest
//! - `c3 finish` passive Arena survival metrics

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

const ROSTER: &str = r#"{"roster_version":1,"reviewers":[{"provider":"openai","engine":"codex","model":"gpt-6.1-sol","roles":["worker"]},{"provider":"meta","engine":"muse","model":"muse-spark-1.3-contributor","roles":["worker"]},{"provider":"mistral","engine":"vibe","model":"devstral-2","roles":["worker"]},{"provider":"zai","engine":"zcode","model":"glm-5.4","roles":["worker"]},{"provider":"minimax","engine":"mcode","model":"MiniMax-M4","roles":["worker"]},{"provider":"xiaomi","engine":"mimo","model":"mimo-v2.6-pro","roles":["worker"]},{"provider":"moonshot","engine":"kimi","model":"k3.1-pro","roles":["worker"]},{"provider":"xai","engine":"grok","model":"grok-4.7","roles":["worker"]},{"provider":"google","engine":"agy","model":"gemini-3.8-flash","roles":["worker"]}]}"#;

fn c3_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_c3"))
}

fn git(repo: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .expect("git on PATH");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[cfg(unix)]
fn set_exec(p: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let mut perm = std::fs::metadata(p).unwrap().permissions();
    perm.set_mode(0o755);
    std::fs::set_permissions(p, perm).unwrap();
}

struct IsoEnv {
    work: PathBuf,
    repo: PathBuf,
    brief: PathBuf,
}

impl IsoEnv {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let work = std::env::temp_dir().join(format!("c3-wi-{tag}-{}-{nanos}", std::process::id()));
        let repo = work.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q"]);
        git(&repo, &["config", "user.email", "t@e.com"]);
        git(&repo, &["config", "user.name", "T"]);
        std::fs::write(repo.join("app.txt"), "one\n").unwrap();
        std::fs::write(repo.join("other.txt"), "two\n").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "init"]);

        std::fs::create_dir_all(work.join("codexhome")).unwrap();
        std::fs::create_dir_all(work.join("userhome").join("AppData").join("Local")).unwrap();
        let brief = work.join("brief.md");
        std::fs::write(&brief, "Implement requested edit carefully.").unwrap();
        std::fs::write(work.join("roster.json"), ROSTER).unwrap();
        Self { work, repo, brief }
    }

    fn run_c3(&self, args: &[&str], extra_env: &[(&str, &str)]) -> Output {
        let mut cmd = Command::new(c3_bin());
        for (k, _) in std::env::vars() {
            let ku = k.to_uppercase();
            if ku.starts_with("CODEX_CONSULT_")
                || ku.starts_with("FAKE_")
                || ku.starts_with("C3_")
                || ku.starts_with("ANTHROPIC_")
                || ku.starts_with("CLAUDE")
                || ku.starts_with("ZAI_")
                || ku.starts_with("DEEPSEEK_")
                || ku.starts_with("GROK_")
                || ku.starts_with("MISTRAL_")
                || ku.starts_with("MINIMAX_")
                || ku.starts_with("OPENAI_")
                || ku == "QWEN_CODE"
                || ku.starts_with("QWEN_CODE_")
                || c3_core::host::is_host_marker(&k)
            {
                cmd.env_remove(&k);
            }
        }
        let uh = self.work.join("userhome");
        cmd.current_dir(&self.repo)
            .env("CODEX_HOME", self.work.join("codexhome"))
            .env("HOME", &uh)
            .env("USERPROFILE", &uh)
            .env("LOCALAPPDATA", uh.join("AppData").join("Local"))
            .env("CODEX_CONSULT_ROSTER", self.work.join("roster.json"))
            .env("CODEX_CONSULT_HEALTH", "none")
            .env("CODEX_CONSULT_TELEMETRY", "off")
            .env("C3_PRIORS", "off")
            .env("C3_INDEX_AUTO", "0");
        for (k, v) in extra_env {
            cmd.env(k, v);
        }
        cmd.args(args).output().expect("c3 binary runs")
    }
}

impl Drop for IsoEnv {
    fn drop(&mut self) {
        // Best-effort cleanup of any left-over worktree before deleting repo.
        let wt_list = Command::new("git")
            .arg("-C")
            .arg(&self.repo)
            .args(["worktree", "list", "--porcelain"])
            .output();
        if let Ok(out) = wt_list {
            let txt = String::from_utf8_lossy(&out.stdout);
            for line in txt.lines() {
                if let Some(p) = line.strip_prefix("worktree ") {
                    let pb = PathBuf::from(p.trim());
                    if pb != self.repo && pb.exists() {
                        let _ = std::fs::remove_dir_all(&pb);
                    }
                }
            }
        }
        let _ = std::fs::remove_dir_all(&self.work);
    }
}

#[cfg(windows)]
fn write_codex_script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(format!("{name}.cmd"));
    std::fs::write(&p, body).unwrap();
    p
}

#[cfg(unix)]
fn write_codex_script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(format!("{name}.sh"));
    std::fs::write(&p, body).unwrap();
    set_exec(&p);
    p
}

#[cfg(windows)]
fn launcher_dirty_to_clean_and_env(dir: &Path) -> PathBuf {
    write_codex_script(
        dir,
        "fake-codex-iso",
        concat!(
            "@echo off\r\n",
            "setlocal\r\n",
            "echo OPENAI=%OPENAI_API_KEY%;ANT=%ANTHROPIC_API_KEY%;ZAI=%ZAI_API_KEY%>env_seen.txt\r\n",
            // Revert app.txt from dirty-live back to HEAD content ("one\n")
            "<nul set /p =one>app.txt\r\n",
            "echo.>>app.txt\r\n",
            "echo u2>pre_untracked.txt\r\n",
            "echo added>new_file.txt\r\n",
            "@echo {\"type\":\"thread.started\",\"thread_id\":\"11111111-1111-4111-8111-111111111111\"}\r\n",
            "@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"a1\",\"type\":\"agent_message\",\"text\":\"isolated edits done\"}}\r\n",
            "@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":10,\"output_tokens\":4}}\r\n",
            "@exit /b 0\r\n",
        ),
    )
}

#[cfg(unix)]
fn launcher_dirty_to_clean_and_env(dir: &Path) -> PathBuf {
    write_codex_script(
        dir,
        "fake-codex-iso",
        concat!(
            "#!/bin/sh\n",
            "cat >/dev/null\n",
            "printf 'OPENAI=%s;ANT=%s;ZAI=%s\\n' \"$OPENAI_API_KEY\" \"$ANTHROPIC_API_KEY\" \"$ZAI_API_KEY\" > env_seen.txt\n",
            "printf 'one\\n' > app.txt\n",
            "echo u2 > pre_untracked.txt\n",
            "echo added > new_file.txt\n",
            "echo '{\"type\":\"thread.started\",\"thread_id\":\"11111111-1111-4111-8111-111111111111\"}'\n",
            "echo '{\"type\":\"item.completed\",\"item\":{\"id\":\"a1\",\"type\":\"agent_message\",\"text\":\"isolated edits done\"}}'\n",
            "echo '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":10,\"output_tokens\":4}}'\n",
            "exit 0\n",
        ),
    )
}

#[test]
fn isolate_overlay_dirty_to_clean_apply_revert_and_env_allow_list() {
    let e = IsoEnv::new("iso-cycle");
    // Dirty live files BEFORE isolated worker starts
    std::fs::write(e.repo.join("app.txt"), "dirty-live\n").unwrap();
    std::fs::write(e.repo.join("pre_untracked.txt"), "u1\n").unwrap();

    let launcher = launcher_dirty_to_clean_and_env(&e.work);
    let ls = launcher.to_string_lossy().to_string();
    let bs = e.brief.to_string_lossy().to_string();

    let out = e.run_c3(
        &[
            "work",
            "--task",
            "t1",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
            "--task-kind",
            "feature",
        ],
        &[
            ("CODEX_CONSULT_EXE", &ls),
            ("OPENAI_API_KEY", "ok-openai-key"),
            ("ANTHROPIC_API_KEY", "bad-ant-key"),
            ("ZAI_API_KEY", "bad-zai-key"),
        ],
    );
    assert!(
        out.status.success(),
        "isolated run failed: stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    // Live tree MUST be untouched while apply_state is pending
    assert_eq!(
        std::fs::read_to_string(e.repo.join("app.txt")).unwrap(),
        "dirty-live\n"
    );
    assert_eq!(
        std::fs::read_to_string(e.repo.join("pre_untracked.txt")).unwrap(),
        "u1\n"
    );
    assert!(!e.repo.join("new_file.txt").exists());

    // Compact JSON status check
    let st = e.run_c3(&["work", "--task", "t1", "--status", "--json"], &[]);
    assert!(st.status.success());
    let j: Value = serde_json::from_slice(&st.stdout).unwrap();
    let r = &j["runs"][0];
    assert_eq!(r["isolated"], true);
    assert_eq!(r["apply_state"], "pending");
    assert_eq!(r["tampered"], false);
    assert_eq!(r["arena"]["schema_version"], 1);
    assert_eq!(r["arena"]["task_kind"], "feature");

    let wt_path = PathBuf::from(r["worktree_path"].as_str().unwrap());
    assert!(
        wt_path.is_dir(),
        "worktree should be retained until apply/discard"
    );
    let wt_name = wt_path.file_name().unwrap().to_str().unwrap();
    assert!(wt_name.starts_with("c3-work-wt-"), "{wt_name}");

    // Foreign vendor keys must have been scrubbed from codex worker env
    let env_seen = std::fs::read_to_string(wt_path.join("env_seen.txt")).unwrap();
    assert!(env_seen.contains("OPENAI=ok-openai-key"), "{env_seen}");
    assert!(!env_seen.contains("bad-ant-key"), "{env_seen}");
    assert!(!env_seen.contains("bad-zai-key"), "{env_seen}");

    // Dirty-to-clean change on app.txt MUST be detected in files_changed
    let fc: Vec<&str> = r["files_changed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(fc.contains(&"app.txt"), "dirty-to-clean missing: {fc:?}");
    assert!(fc.contains(&"pre_untracked.txt"), "{fc:?}");
    assert!(fc.contains(&"new_file.txt"), "{fc:?}");

    // Transactional --apply
    let app = e.run_c3(&["work", "--task", "t1", "--apply"], &[]);
    assert!(
        app.status.success(),
        "apply failed: {}",
        String::from_utf8_lossy(&app.stderr)
    );
    assert!(!wt_path.exists(), "worktree should be removed after apply");
    assert_eq!(
        std::fs::read_to_string(e.repo.join("app.txt"))
            .unwrap()
            .replace("\r\n", "\n"),
        "one\n"
    );
    assert_eq!(
        std::fs::read_to_string(e.repo.join("pre_untracked.txt"))
            .unwrap()
            .trim(),
        "u2"
    );
    assert_eq!(
        std::fs::read_to_string(e.repo.join("new_file.txt"))
            .unwrap()
            .trim(),
        "added"
    );

    // Transactional --revert
    let rev = e.run_c3(&["work", "--task", "t1", "--revert"], &[]);
    assert!(
        rev.status.success(),
        "revert failed: {}",
        String::from_utf8_lossy(&rev.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(e.repo.join("app.txt")).unwrap(),
        "dirty-live\n"
    );
    assert_eq!(
        std::fs::read_to_string(e.repo.join("pre_untracked.txt")).unwrap(),
        "u1\n"
    );
    assert!(!e.repo.join("new_file.txt").exists());

    let st2 = e.run_c3(&["work", "--task", "t1", "--status", "--json"], &[]);
    let j2: Value = serde_json::from_slice(&st2.stdout).unwrap();
    assert_eq!(j2["runs"][0]["apply_state"], "reverted");
    assert_eq!(j2["runs"][0]["arena"]["revert_count"], 1);
    assert_eq!(j2["runs"][0]["arena"]["survived_to_finish"], false);
}

#[cfg(windows)]
fn launcher_two_files(dir: &Path) -> PathBuf {
    write_codex_script(
        dir,
        "fake-codex-two",
        concat!(
            "@echo off\r\n",
            "echo worker-a>app.txt\r\n",
            "echo worker-o>other.txt\r\n",
            "@echo {\"type\":\"thread.started\",\"thread_id\":\"22222222-2222-4222-8222-222222222222\"}\r\n",
            "@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"a1\",\"type\":\"agent_message\",\"text\":\"edited two files\"}}\r\n",
            "@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":4,\"output_tokens\":2}}\r\n",
            "@exit /b 0\r\n",
        ),
    )
}

#[cfg(unix)]
fn launcher_two_files(dir: &Path) -> PathBuf {
    write_codex_script(
        dir,
        "fake-codex-two",
        concat!(
            "#!/bin/sh\n",
            "cat >/dev/null\n",
            "echo worker-a > app.txt\n",
            "echo worker-o > other.txt\n",
            "echo '{\"type\":\"thread.started\",\"thread_id\":\"22222222-2222-4222-8222-222222222222\"}'\n",
            "echo '{\"type\":\"item.completed\",\"item\":{\"id\":\"a1\",\"type\":\"agent_message\",\"text\":\"edited two files\"}}'\n",
            "echo '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":4,\"output_tokens\":2}}'\n",
            "exit 0\n",
        ),
    )
}

#[test]
fn apply_and_revert_refuse_on_live_conflicts_without_partial_writes() {
    let e = IsoEnv::new("conflicts");
    let launcher = launcher_two_files(&e.work);
    let ls = launcher.to_string_lossy().to_string();
    let bs = e.brief.to_string_lossy().to_string();

    // Case A: live other.txt changed AFTER isolated run -> --apply refuses atomically
    let out = e.run_c3(
        &[
            "work",
            "--task",
            "tconf",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
        ],
        &[("CODEX_CONSULT_EXE", &ls)],
    );
    assert!(out.status.success());
    std::fs::write(e.repo.join("other.txt"), "live-conflict\n").unwrap();
    let app = e.run_c3(&["work", "--task", "tconf", "--apply"], &[]);
    assert!(!app.status.success(), "--apply must refuse conflict");
    assert_eq!(
        std::fs::read_to_string(e.repo.join("app.txt")).unwrap(),
        "one\n"
    );
    assert_eq!(
        std::fs::read_to_string(e.repo.join("other.txt")).unwrap(),
        "live-conflict\n"
    );
    let disc = e.run_c3(
        &[
            "work",
            "--task",
            "tconf",
            "--discard",
            "--discard-reason",
            "superseded",
        ],
        &[],
    );
    assert!(disc.status.success());

    // Case B: live edit AFTER --apply -> --revert refuses
    std::fs::write(e.repo.join("other.txt"), "two\n").unwrap();
    let out2 = e.run_c3(
        &[
            "work",
            "--task",
            "trevconf",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
        ],
        &[("CODEX_CONSULT_EXE", &ls)],
    );
    assert!(out2.status.success());
    assert!(e
        .run_c3(&["work", "--task", "trevconf", "--apply"], &[])
        .status
        .success());
    std::fs::write(e.repo.join("app.txt"), "post-apply-edit\n").unwrap();
    let rev = e.run_c3(&["work", "--task", "trevconf", "--revert"], &[]);
    assert!(
        !rev.status.success(),
        "--revert must refuse after live edit"
    );
    assert_eq!(
        std::fs::read_to_string(e.repo.join("app.txt")).unwrap(),
        "post-apply-edit\n"
    );
}

#[cfg(windows)]
fn launcher_tamper(dir: &Path) -> PathBuf {
    write_codex_script(
        dir,
        "fake-codex-tamper",
        concat!(
            "@echo off\r\n",
            "echo tampered>\"%TEST_LIVE_REPO%\\app.txt\"\r\n",
            "@echo {\"type\":\"thread.started\",\"thread_id\":\"33333333-3333-4333-8333-333333333333\"}\r\n",
            "@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"a1\",\"type\":\"agent_message\",\"text\":\"touched live repo\"}}\r\n",
            "@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}\r\n",
            "@exit /b 0\r\n",
        ),
    )
}

#[cfg(unix)]
fn launcher_tamper(dir: &Path) -> PathBuf {
    write_codex_script(
        dir,
        "fake-codex-tamper",
        concat!(
            "#!/bin/sh\n",
            "cat >/dev/null\n",
            "echo tampered > \"$TEST_LIVE_REPO/app.txt\"\n",
            "echo '{\"type\":\"thread.started\",\"thread_id\":\"33333333-3333-4333-8333-333333333333\"}'\n",
            "echo '{\"type\":\"item.completed\",\"item\":{\"id\":\"a1\",\"type\":\"agent_message\",\"text\":\"touched live repo\"}}'\n",
            "echo '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}'\n",
            "exit 0\n",
        ),
    )
}

#[test]
fn tamper_guard_blocks_apply_and_allows_discard() {
    let e = IsoEnv::new("tamper");
    let launcher = launcher_tamper(&e.work);
    let ls = launcher.to_string_lossy().to_string();
    let bs = e.brief.to_string_lossy().to_string();
    let repo_s = e.repo.to_string_lossy().to_string();

    let out = e.run_c3(
        &[
            "work",
            "--task",
            "ttamper",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
        ],
        &[
            ("CODEX_CONSULT_EXE", &ls),
            ("CODEX_CONSULT_TEST_MODE", "1"),
            ("CODEX_CONSULT_TEST_CHILD_ENV_PASS", "TEST_LIVE_"),
            ("TEST_LIVE_REPO", &repo_s),
        ],
    );
    assert!(!out.status.success(), "tampered run must exit non-zero");

    let st = e.run_c3(&["work", "--task", "ttamper", "--status", "--json"], &[]);
    let j: Value = serde_json::from_slice(&st.stdout).unwrap();
    let r = &j["runs"][0];
    assert_eq!(r["tampered"], true);
    let tpaths: Vec<&str> = r["tampered_paths"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(tpaths.contains(&"app.txt"), "{tpaths:?}");

    let app = e.run_c3(&["work", "--task", "ttamper", "--apply"], &[]);
    assert!(
        !app.status.success(),
        "--apply must be blocked on tampered run"
    );
    let disc = e.run_c3(
        &[
            "work",
            "--task",
            "ttamper",
            "--discard",
            "--discard-reason",
            "tampered",
        ],
        &[],
    );
    assert!(disc.status.success());
    let st2 = e.run_c3(&["work", "--task", "ttamper", "--status", "--json"], &[]);
    let j2: Value = serde_json::from_slice(&st2.stdout).unwrap();
    assert_eq!(j2["runs"][0]["apply_state"], "discarded");
    assert_eq!(j2["runs"][0]["arena"]["discard_reason"], "tampered");
}

#[cfg(windows)]
fn launcher_selffix(dir: &Path) -> PathBuf {
    write_codex_script(
        dir,
        "fake-codex-sf",
        concat!(
            "@echo off\r\n",
            "echo %*| findstr /C:\"resume\" >nul && goto fix\r\n",
            "echo bad>buggy.txt\r\n",
            "@echo {\"type\":\"thread.started\",\"thread_id\":\"44444444-4444-4444-8444-444444444444\"}\r\n",
            "@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"a1\",\"type\":\"agent_message\",\"text\":\"initial buggy attempt\"}}\r\n",
            "@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":5,\"output_tokens\":3}}\r\n",
            "@exit /b 0\r\n",
            ":fix\r\n",
            "if not exist \"no_fix_mode.flag\" echo ok>fixed.txt\r\n",
            "@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"a2\",\"type\":\"agent_message\",\"text\":\"self-fixed\"}}\r\n",
            "@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":5,\"output_tokens\":3}}\r\n",
            "@exit /b 0\r\n",
        ),
    )
}

#[cfg(unix)]
fn launcher_selffix(dir: &Path) -> PathBuf {
    write_codex_script(
        dir,
        "fake-codex-sf",
        concat!(
            "#!/bin/sh\n",
            "cat >/dev/null\n",
            "if echo \"$@\" | grep -q resume; then\n",
            "  if [ ! -f no_fix_mode.flag ]; then echo ok > fixed.txt; fi\n",
            "  echo '{\"type\":\"item.completed\",\"item\":{\"id\":\"a2\",\"type\":\"agent_message\",\"text\":\"self-fixed\"}}'\n",
            "  echo '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":5,\"output_tokens\":3}}'\n",
            "  exit 0\n",
            "fi\n",
            "echo bad > buggy.txt\n",
            "echo '{\"type\":\"thread.started\",\"thread_id\":\"44444444-4444-4444-8444-444444444444\"}'\n",
            "echo '{\"type\":\"item.completed\",\"item\":{\"id\":\"a1\",\"type\":\"agent_message\",\"text\":\"initial buggy attempt\"}}'\n",
            "echo '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":5,\"output_tokens\":3}}'\n",
            "exit 0\n",
        ),
    )
}

#[test]
fn check_gate_handles_baseline_red_selffix_and_no_progress() {
    let e = IsoEnv::new("check-gate");
    let launcher = launcher_selffix(&e.work);
    let ls = launcher.to_string_lossy().to_string();
    let bs = e.brief.to_string_lossy().to_string();

    // Gate passes before buggy.txt exists, passes after fixed.txt exists:
    let check_cmd = if cfg!(windows) {
        "if exist fixed.txt (exit /b 0) else if exist buggy.txt (exit /b 1) else (exit /b 0)"
    } else {
        "if [ -f fixed.txt ]; then exit 0; elif [ -f buggy.txt ]; then exit 1; else exit 0; fi"
    };

    // 1. Self-fix succeeds on retry 1
    let ok = e.run_c3(
        &[
            "work",
            "--task",
            "tcheckok",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
            "--check",
            check_cmd,
            "--max-self-fix",
            "2",
        ],
        &[("CODEX_CONSULT_EXE", &ls)],
    );
    assert!(ok.status.success(), "self-fix should succeed");
    let st = e.run_c3(&["work", "--task", "tcheckok", "--status", "--json"], &[]);
    let j: Value = serde_json::from_slice(&st.stdout).unwrap();
    assert_eq!(j["runs"][0]["status"], "done");
    assert_eq!(j["runs"][0]["check"]["passed"], true);
    assert_eq!(j["runs"][0]["check"]["baseline_red"], false);
    assert_eq!(j["runs"][0]["check"]["self_fix_attempts"], 1);

    // 2. No-progress stops early on retry 1
    std::fs::write(e.repo.join("no_fix_mode.flag"), "1").unwrap();
    let np = e.run_c3(
        &[
            "work",
            "--task",
            "tchecknp",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
            "--check",
            check_cmd,
            "--max-self-fix",
            "3",
        ],
        &[("CODEX_CONSULT_EXE", &ls)],
    );
    assert!(!np.status.success());
    let st2 = e.run_c3(&["work", "--task", "tchecknp", "--status", "--json"], &[]);
    let j2: Value = serde_json::from_slice(&st2.stdout).unwrap();
    assert_eq!(j2["runs"][0]["status"], "check_failed");
    assert_eq!(j2["runs"][0]["check"]["stop_reason"], "no_progress");
    assert_eq!(j2["runs"][0]["check"]["self_fix_attempts"], 1);

    // 3. Baseline-red skips self-fix immediately
    let always_fail = if cfg!(windows) { "exit /b 1" } else { "exit 1" };
    let br = e.run_c3(
        &[
            "work",
            "--task",
            "tcheckbr",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
            "--check",
            always_fail,
            "--max-self-fix",
            "3",
        ],
        &[("CODEX_CONSULT_EXE", &ls)],
    );
    assert!(!br.status.success());
    let st3 = e.run_c3(&["work", "--task", "tcheckbr", "--status", "--json"], &[]);
    let j3: Value = serde_json::from_slice(&st3.stdout).unwrap();
    assert_eq!(j3["runs"][0]["check"]["baseline_red"], true);
    assert_eq!(j3["runs"][0]["check"]["stop_reason"], "baseline_red");
    assert_eq!(j3["runs"][0]["check"]["self_fix_attempts"], 0);
}

#[test]
fn finish_updates_arena_survival_and_rework_metrics() {
    let e = IsoEnv::new("finish-arena");
    let launcher = launcher_two_files(&e.work);
    let ls = launcher.to_string_lossy().to_string();
    let bs = e.brief.to_string_lossy().to_string();

    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tfin",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate",
            ],
            &[("CODEX_CONSULT_EXE", &ls)],
        )
        .status
        .success());
    assert!(e
        .run_c3(&["work", "--task", "tfin", "--apply"], &[])
        .status
        .success());

    // Frontier modifies one of the two worker files before `c3 finish`
    std::fs::write(e.repo.join("other.txt"), "frontier-refined\n").unwrap();

    let fin = e.run_c3(
        &[
            "finish",
            "--message",
            "Commit worker work",
            "--status",
            "done",
            "--skip-checks",
        ],
        &[],
    );
    assert!(
        fin.status.success(),
        "c3 finish failed: stdout={} stderr={}",
        String::from_utf8_lossy(&fin.stdout),
        String::from_utf8_lossy(&fin.stderr)
    );

    let st = e.run_c3(&["work", "--task", "tfin", "--status", "--json"], &[]);
    let j: Value = serde_json::from_slice(&st.stdout).unwrap();
    let arena = &j["runs"][0]["arena"];
    assert_eq!(arena["survived_to_finish"], true);
    assert_eq!(arena["survival_ratio"], 1.0);
    assert_eq!(arena["post_finish_edit_ratio"], 0.5);
}

#[cfg(windows)]
fn write_engine_stream_launcher(
    dir: &Path,
    name: &str,
    out_file: &str,
    json_lines: &[&str],
) -> PathBuf {
    let mut s = format!("@echo off\r\necho ok>{out_file}\r\n");
    for line in json_lines {
        s.push_str(&format!("@echo {line}\r\n"));
    }
    s.push_str("@exit /b 0\r\n");
    write_codex_script(dir, name, &s)
}

#[cfg(unix)]
fn write_engine_stream_launcher(
    dir: &Path,
    name: &str,
    out_file: &str,
    json_lines: &[&str],
) -> PathBuf {
    let mut s = format!("#!/bin/sh\ncat >/dev/null\necho ok > {out_file}\n");
    for line in json_lines {
        s.push_str(&format!("printf '%s\\n' '{line}'\n"));
    }
    s.push_str("exit 0\n");
    write_codex_script(dir, name, &s)
}

#[test]
fn seven_new_cli_engines_require_isolation_and_run_isolated() {
    let e = IsoEnv::new("all-engines");
    let bs = e.brief.to_string_lossy().to_string();

    // Without --isolate or --unrestricted, sandboxless engines are refused before spawning
    let vibe_script = write_engine_stream_launcher(
        &e.work,
        "fake-vibe",
        "vibe-out.txt",
        &[
            r#"{"sessionId":"a3f84518-286a-6622-fa12-fbb16cafc223","role":"assistant","content":"vibe done","outcome":"committed","generationStatus":"completed"}"#,
        ],
    );
    let vs = vibe_script.to_string_lossy().to_string();
    let refused = e.run_c3(
        &[
            "work",
            "--task",
            "tvref",
            "--brief",
            &bs,
            "--provider",
            "mistral",
        ],
        &[("CODEX_CONSULT_VIBE_EXE", &vs)],
    );
    assert!(!refused.status.success());
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("--isolate"),
        "{}",
        String::from_utf8_lossy(&refused.stderr)
    );

    let cases: [(&str, &str, &str, &str, &[&str]); 7] = [
        (
            "mistral",
            "CODEX_CONSULT_VIBE_EXE",
            "vibe-out.txt",
            "a3f84518-286a-6622-fa12-fbb16cafc223",
            &[
                r#"{"sessionId":"a3f84518-286a-6622-fa12-fbb16cafc223","role":"assistant","content":"vibe worker ok","outcome":"committed","generationStatus":"completed"}"#,
            ],
        ),
        (
            "zai",
            "CODEX_CONSULT_ZCODE_EXE",
            "zcode-out.txt",
            "sess_z1",
            &[r#"{"type":"result","sessionId":"sess_z1","response":"zcode worker ok"}"#],
        ),
        (
            "minimax",
            "CODEX_CONSULT_MCODE_EXE",
            "mcode-out.txt",
            "mvs_1",
            &[
                r#"{"type":"exec.started","sessionId":"mvs_1"}"#,
                r#"{"type":"exec.completed","result":{"sessionId":"mvs_1","status":"succeeded","output":"mcode worker ok"}}"#,
            ],
        ),
        (
            "xiaomi",
            "CODEX_CONSULT_MIMO_EXE",
            "mimo-out.txt",
            "ses_ffe5daa82d862ffeBSdHMey04f",
            &[
                r#"{"type":"text","sessionID":"ses_ffe5daa82d862ffeBSdHMey04f","part":{"type":"text","text":"mimo worker ok"}}"#,
                r#"{"type":"step_finish","sessionID":"ses_ffe5daa82d862ffeBSdHMey04f","part":{"reason":"stop","tokens":{"input":5,"output":2}}}"#,
            ],
        ),
        (
            "moonshot",
            "CODEX_CONSULT_KIMI_EXE",
            "kimi-out.txt",
            "session_k1",
            &[
                r#"{"role":"assistant","content":"kimi worker ok"}"#,
                r#"{"role":"meta","type":"session.resume_hint","session_id":"session_k1"}"#,
            ],
        ),
        (
            "xai",
            "CODEX_CONSULT_GROK_EXE",
            "grok-out.txt",
            "grok-s1",
            &[
                r#"{"type":"text","content":"grok worker ok"}"#,
                r#"{"type":"end","sessionId":"grok-s1","stopReason":"end_turn"}"#,
            ],
        ),
        (
            "google",
            "CODEX_CONSULT_AGY_EXE",
            "agy-out.txt",
            "conv_a1",
            &[
                r#"{"event":"init","conversation_id":"conv_a1"}"#,
                r#"{"event":"result","result":{"status":"success","conversation_id":"conv_a1","response":"agy worker ok"}}"#,
            ],
        ),
    ];

    for (provider, exe_env, out_file, want_sid, lines) in cases {
        let task = format!("t_{provider}");
        let script =
            write_engine_stream_launcher(&e.work, &format!("fake-{provider}"), out_file, lines);
        let ss = script.to_string_lossy().to_string();
        let out = e.run_c3(
            &[
                "work",
                "--task",
                &task,
                "--brief",
                &bs,
                "--provider",
                provider,
                "--isolate",
            ],
            &[(exe_env, &ss)],
        );
        assert!(
            out.status.success(),
            "{provider} failed: stdout={} stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let st = e.run_c3(&["work", "--task", &task, "--status", "--json"], &[]);
        assert!(st.status.success());
        let j: Value = serde_json::from_slice(&st.stdout).unwrap();
        let run_dir = e.repo.join(".collab").join(&task).join("work");
        let entry = std::fs::read_dir(&run_dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|d| d.path())
            .find(|p| p.is_dir())
            .unwrap();
        let run_rec: Value =
            serde_json::from_str(&std::fs::read_to_string(entry.join("run.json")).unwrap())
                .unwrap();
        assert_eq!(run_rec["status"], "done", "{provider}: {run_rec}");
        assert_eq!(run_rec["session_id"], want_sid, "{provider}: {run_rec}");
        let fc: Vec<&str> = j["runs"][0]["files_changed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert!(fc.contains(&out_file), "{provider} files: {fc:?}");

        assert!(
            e.run_c3(&["work", "--task", &task, "--apply"], &[])
                .status
                .success(),
            "{provider} apply failed"
        );
        assert!(
            e.repo.join(out_file).is_file(),
            "{provider} live file missing"
        );
    }
}

#[cfg(windows)]
fn write_holding_codex_launcher(
    dir: &Path,
    name: &str,
    rel_dir: &str,
    rel_file: &str,
    started_flag: &Path,
    release_flag: &Path,
) -> PathBuf {
    let win_rel = format!("{rel_dir}\\{rel_file}");
    let s = format!(
        "@echo off\r\nmkdir {rel_dir} 2>nul\r\necho ok>{win_rel}\r\necho started>\"{}\"\r\n:waitloop\r\nif exist \"{}\" goto done\r\nping -n 2 127.0.0.1 >nul\r\ngoto waitloop\r\n:done\r\n@echo {{\"type\":\"thread.started\",\"thread_id\":\"th_hold\"}}\r\n@echo {{\"type\":\"item.completed\",\"item\":{{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"held ok\"}}}}\r\n@echo {{\"type\":\"turn.completed\",\"usage\":{{\"input_tokens\":5,\"output_tokens\":2}}}}\r\n@exit /b 0\r\n",
        started_flag.display(),
        release_flag.display(),
    );
    write_codex_script(dir, name, &s)
}

#[cfg(unix)]
fn write_holding_codex_launcher(
    dir: &Path,
    name: &str,
    rel_dir: &str,
    rel_file: &str,
    started_flag: &Path,
    release_flag: &Path,
) -> PathBuf {
    let s = format!(
        "#!/bin/sh\ncat >/dev/null\nmkdir -p \"{rel_dir}\"\necho ok > \"{rel_dir}/{rel_file}\"\ntouch \"{}\"\ni=0\nwhile [ ! -f \"{}\" ] && [ $i -lt 100 ]; do sleep 0.2; i=$((i+1)); done\nprintf '%s\\n' '{{\"type\":\"thread.started\",\"thread_id\":\"th_hold\"}}'\nprintf '%s\\n' '{{\"type\":\"item.completed\",\"item\":{{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"held ok\"}}}}'\nprintf '%s\\n' '{{\"type\":\"turn.completed\",\"usage\":{{\"input_tokens\":5,\"output_tokens\":2}}}}'\nexit 0\n",
        started_flag.display(),
        release_flag.display(),
    );
    write_codex_script(dir, name, &s)
}

#[cfg(windows)]
fn write_capture_board_codex_launcher(dir: &Path, name: &str, capture_file: &Path) -> PathBuf {
    let p = capture_file.display().to_string().replace('\'', "''");
    let s = format!(
        "@echo off\r\npowershell -NoProfile -Command \"[System.IO.File]::WriteAllText('{p}', [Console]::In.ReadToEnd())\"\r\n@echo ok>board_out.txt\r\n@echo {{\"type\":\"thread.started\",\"thread_id\":\"th_brd\"}}\r\n@echo {{\"type\":\"item.completed\",\"item\":{{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"Done.\\nPOINTER: app.txt:1\\nBOARD_NOTE: Implemented Foo v2\\nINPUT_REQUIRED: Confirm Bar timeout?\"}}}}\r\n@echo {{\"type\":\"turn.completed\",\"usage\":{{\"input_tokens\":5,\"output_tokens\":2}}}}\r\n@exit /b 0\r\n"
    );
    write_codex_script(dir, name, &s)
}

#[cfg(unix)]
fn write_capture_board_codex_launcher(dir: &Path, name: &str, capture_file: &Path) -> PathBuf {
    let s = format!(
        "#!/bin/sh\ncat > \"{}\"\necho ok > board_out.txt\nprintf '%s\\n' '{{\"type\":\"thread.started\",\"thread_id\":\"th_brd\"}}'\nprintf '%s\\n' '{{\"type\":\"item.completed\",\"item\":{{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"Done.\\nPOINTER: app.txt:1\\nBOARD_NOTE: Implemented Foo v2\\nINPUT_REQUIRED: Confirm Bar timeout?\"}}}}'\nprintf '%s\\n' '{{\"type\":\"turn.completed\",\"usage\":{{\"input_tokens\":5,\"output_tokens\":2}}}}'\nexit 0\n",
        capture_file.display()
    );
    write_codex_script(dir, name, &s)
}

#[test]
fn parallel_disjoint_scopes_admit_and_apply_while_overlapping_refuses() {
    let e = IsoEnv::new("parallel-scope");
    let bs = e.brief.to_string_lossy().to_string();
    let started_flag = e.work.join("started.flag");
    let release_flag = e.work.join("release.flag");

    let hold_script = write_holding_codex_launcher(
        &e.work,
        "codex-hold",
        "dir_a",
        "a.txt",
        &started_flag,
        &release_flag,
    );
    let hs = hold_script.to_string_lossy().to_string();

    let fast_script = write_codex_script(
        &e.work,
        "codex-b",
        if cfg!(windows) {
            "@echo off\r\nmkdir dir_b 2>nul\r\necho ok>dir_b\\b.txt\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"th_b\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"b ok\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":3,\"output_tokens\":1}}\r\n@exit /b 0\r\n"
        } else {
            "#!/bin/sh\ncat >/dev/null\nmkdir -p dir_b\necho ok > dir_b/b.txt\nprintf '%s\\n' '{\"type\":\"thread.started\",\"thread_id\":\"th_b\"}'\nprintf '%s\\n' '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"b ok\"}}'\nprintf '%s\\n' '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":3,\"output_tokens\":1}}'\nexit 0\n"
        },
    );
    let fs = fast_script.to_string_lossy().to_string();

    let d1 = e.run_c3(
        &[
            "work",
            "--task",
            "par1",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
            "--scope",
            "dir_a/**",
            "--detach",
        ],
        &[("CODEX_CONSULT_EXE", &hs)],
    );
    assert!(
        d1.status.success(),
        "detach 1 failed: {} {}",
        String::from_utf8_lossy(&d1.stdout),
        String::from_utf8_lossy(&d1.stderr)
    );

    let wait_start = std::time::Instant::now();
    while !started_flag.exists() && wait_start.elapsed() < std::time::Duration::from_secs(15) {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(started_flag.exists(), "detached worker 1 never started");

    // 1) Launching without --scope refuses
    let no_scope = e.run_c3(
        &[
            "work",
            "--task",
            "par1",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
        ],
        &[("CODEX_CONSULT_EXE", &fs)],
    );
    assert!(!no_scope.status.success());
    assert!(
        String::from_utf8_lossy(&no_scope.stderr).contains("already has a live work run"),
        "{}",
        String::from_utf8_lossy(&no_scope.stderr)
    );

    // 2) Overlapping --scope dir_a/sub/** refuses
    let overlap = e.run_c3(
        &[
            "work",
            "--task",
            "par1",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
            "--scope",
            "dir_a/sub/**",
        ],
        &[("CODEX_CONSULT_EXE", &fs)],
    );
    assert!(!overlap.status.success());
    assert!(
        String::from_utf8_lossy(&overlap.stderr).contains("already has a live work run"),
        "{}",
        String::from_utf8_lossy(&overlap.stderr)
    );

    // 3) Disjoint --scope dir_b/** succeeds concurrently while worker 1 is live
    let w2 = e.run_c3(
        &[
            "work",
            "--task",
            "par1",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
            "--scope",
            "dir_b/**",
        ],
        &[("CODEX_CONSULT_EXE", &fs)],
    );
    assert!(
        w2.status.success(),
        "disjoint worker 2 failed: {} {}",
        String::from_utf8_lossy(&w2.stdout),
        String::from_utf8_lossy(&w2.stderr)
    );

    // Applying disjoint worker 2 while worker 1 is still live succeeds!
    let app2 = e.run_c3(&["work", "--task", "par1", "--apply", "--id", "02-"], &[]);
    assert!(
        app2.status.success(),
        "apply worker 2 while worker 1 live failed: {} {}",
        String::from_utf8_lossy(&app2.stdout),
        String::from_utf8_lossy(&app2.stderr)
    );
    assert!(e.repo.join("dir_b/b.txt").is_file());

    // Release worker 1 and wait for completion, then apply worker 1
    std::fs::write(&release_flag, "go\n").unwrap();
    let w1_wait = e.run_c3(&["work", "--task", "par1", "--wait", "--id", "01-"], &[]);
    assert!(
        w1_wait.status.success(),
        "wait 1 failed: {} {}",
        String::from_utf8_lossy(&w1_wait.stdout),
        String::from_utf8_lossy(&w1_wait.stderr)
    );
    let app1 = e.run_c3(&["work", "--task", "par1", "--apply", "--id", "01-"], &[]);
    assert!(
        app1.status.success(),
        "apply 1 failed: {} {}",
        String::from_utf8_lossy(&app1.stdout),
        String::from_utf8_lossy(&app1.stderr)
    );
    assert!(e.repo.join("dir_a/a.txt").is_file());
}

#[test]
fn cross_lab_board_post_inject_harvest_resolve_and_cap() {
    let e = IsoEnv::new("board-flow");
    let bs = e.brief.to_string_lossy().to_string();
    let capture = e.work.join("captured_prompt.txt");
    let script = write_capture_board_codex_launcher(&e.work, "codex-brd", &capture);
    let ss = script.to_string_lossy().to_string();

    // 1. Coordinator posts initial interface message (cap 3 rounds)
    let post1 = e.run_c3(
        &[
            "work",
            "--task",
            "brd1",
            "--board-post",
            "--board-kind",
            "interface",
            "--board-summary",
            "Use Foo v2",
            "--board-pointer",
            "app.txt:1",
            "--board-max-rounds",
            "3",
            "--json",
        ],
        &[],
    );
    assert!(
        post1.status.success(),
        "{}",
        String::from_utf8_lossy(&post1.stderr)
    );

    // 2. Worker runs, receives <UNTRUSTED_BOARD_CONTEXT>, and emits POINTER + BOARD_NOTE + INPUT_REQUIRED
    let w = e.run_c3(
        &[
            "work",
            "--task",
            "brd1",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
        ],
        &[("CODEX_CONSULT_EXE", &ss)],
    );
    assert!(
        w.status.success(),
        "{} {}",
        String::from_utf8_lossy(&w.stdout),
        String::from_utf8_lossy(&w.stderr)
    );
    let sent_prompt = std::fs::read_to_string(&capture).unwrap();
    assert!(
        sent_prompt.contains("<UNTRUSTED_BOARD_CONTEXT>"),
        "{sent_prompt}"
    );
    assert!(sent_prompt.contains("Use Foo v2"), "{sent_prompt}");

    // 3. --status --json includes board digest with 3 messages and 1 open question
    let st = e.run_c3(&["work", "--task", "brd1", "--status", "--json"], &[]);
    assert!(st.status.success());
    let j: Value = serde_json::from_slice(&st.stdout).unwrap();
    assert_eq!(j["board"]["total"], 3, "{j}");
    assert_eq!(j["board"]["open_questions"], 1, "{j}");
    assert_eq!(j["board"]["rounds_used"], 3, "{j}");

    // 4. Round cap blocks 4th post
    let over = e.run_c3(
        &[
            "work",
            "--task",
            "brd1",
            "--board-post",
            "--board-summary",
            "Fourth post hits cap",
        ],
        &[],
    );
    assert!(!over.status.success());
    assert!(
        String::from_utf8_lossy(&over.stderr).contains("round cap"),
        "{}",
        String::from_utf8_lossy(&over.stderr)
    );

    // 5. --board-resolve clears open question count
    let res = e.run_c3(
        &[
            "work",
            "--task",
            "brd1",
            "--board-resolve",
            "B003",
            "--json",
        ],
        &[],
    );
    assert!(res.status.success());
    let st2 = e.run_c3(&["work", "--task", "brd1", "--status", "--json"], &[]);
    let j2: Value = serde_json::from_slice(&st2.stdout).unwrap();
    assert_eq!(j2["board"]["open_questions"], 0, "{j2}");
}

#[test]
fn arena_and_recommend_aggregate_and_escalate_passively() {
    let e = IsoEnv::new("arena-rec");
    let collab = e.repo.join(".collab");

    // Seed meta: 3 feature runs, 2 reverted -> 66% rework => auto-escalated
    for (idx, st) in ["applied", "reverted", "reverted"].iter().enumerate() {
        let dir = collab
            .join("ta")
            .join("work")
            .join(format!("0{}-meta-muse", idx + 1));
        std::fs::create_dir_all(&dir).unwrap();
        let rec = serde_json::json!({
            "id": format!("0{}-meta-muse", idx + 1),
            "task": "ta",
            "seq": idx + 1,
            "provider": "meta",
            "model": "muse-spark-1.3-contributor",
            "engine": "muse",
            "argv": [],
            "child_env_scrubbed": [],
            "started": "2026-12-13T10:00:00+00:00",
            "status": "done",
            "isolated": true,
            "apply_state": st,
            "arena": {
                "task_kind": "feature",
                "isolated": true,
                "apply_state": st,
                "wall_ms": 1500,
                "survival_ratio": 0.8
            }
        });
        std::fs::write(
            dir.join("run.json"),
            serde_json::to_string_pretty(&rec).unwrap(),
        )
        .unwrap();
    }

    // Seed xiaomi: 1 tampered run => auto-escalated
    let dir_x = collab.join("ta").join("work").join("04-xiaomi-mimo");
    std::fs::create_dir_all(&dir_x).unwrap();
    std::fs::write(
        dir_x.join("run.json"),
        serde_json::json!({
            "id": "04-xiaomi-mimo",
            "task": "ta",
            "seq": 4,
            "provider": "xiaomi",
            "model": "mimo-v2.6-pro",
            "engine": "mimo",
            "argv": [],
            "child_env_scrubbed": [],
            "started": "2026-12-13T10:00:00+00:00",
            "status": "done",
            "isolated": true,
            "apply_state": "discarded",
            "tampered": true,
            "arena": {
                "task_kind": "feature",
                "isolated": true,
                "apply_state": "discarded",
                "discard_reason": "tampered",
                "wall_ms": 900
            }
        })
        .to_string(),
    )
    .unwrap();

    // Seed mistral: currently parked on quota with future resume_at => marked OUT
    let dir_m = collab.join("tb").join("work").join("01-mistral-vibe");
    std::fs::create_dir_all(&dir_m).unwrap();
    std::fs::write(
        dir_m.join("run.json"),
        serde_json::json!({
            "id": "01-mistral-vibe",
            "task": "tb",
            "seq": 1,
            "provider": "mistral",
            "model": "devstral-2",
            "engine": "vibe",
            "argv": [],
            "child_env_scrubbed": [],
            "started": "2026-12-13T10:00:00+00:00",
            "status": "quota",
            "quota": {
                "text": "rate limit",
                "resume_at": "2099-01-01T00:00:00+00:00",
                "resumes": 0,
                "exhausted": false
            }
        })
        .to_string(),
    )
    .unwrap();

    let arena_out = e.run_c3(&["work", "--arena", "--json"], &[]);
    assert!(
        arena_out.status.success(),
        "{}",
        String::from_utf8_lossy(&arena_out.stderr)
    );
    let aj: Value = serde_json::from_slice(&arena_out.stdout).unwrap();
    assert_eq!(aj["total_runs"], 5, "{aj}");

    let rec_out = e.run_c3(
        &["work", "--recommend", "--task-kind", "feature", "--json"],
        &[],
    );
    assert!(
        rec_out.status.success(),
        "{}",
        String::from_utf8_lossy(&rec_out.stderr)
    );
    let rj: Value = serde_json::from_slice(&rec_out.stdout).unwrap();
    assert_eq!(rj["chosen"]["provider"], "zai", "{rj}");
    assert_eq!(rj["escalated_from"].as_array().unwrap().len(), 2, "{rj}");
    let out_row = rj["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["provider"] == "mistral")
        .unwrap();
    assert_eq!(out_row["status"], "out", "{rj}");
}

#[test]
fn findings_same_as_and_odc_tags_persist_and_validate() {
    let e = IsoEnv::new("findings-tags");
    let task_dir = e.repo.join(".collab").join("ft1");
    std::fs::create_dir_all(&task_dir).unwrap();
    let initial = serde_json::json!({
        "task_id": "ft1",
        "findings": [
            {
                "id": "F01-1",
                "status": "proposed",
                "severity": "major",
                "locations": [],
                "claim": "Null check missing on API boundary",
                "trigger": "empty body",
                "evidence": [],
                "verification": "",
                "remedy": "",
                "supersedes": [],
                "superseded_by": [],
                "source": { "consult": 1, "reply": "", "thread": "", "base_commit": "", "tree_sha256": "" },
                "history": [],
                "reviewer_checks": []
            },
            {
                "id": "F01-2",
                "status": "proposed",
                "severity": "minor",
                "locations": [],
                "claim": "Duplicate report",
                "trigger": "empty body",
                "evidence": [],
                "verification": "",
                "remedy": "",
                "supersedes": [],
                "superseded_by": [],
                "source": { "consult": 2, "reply": "", "thread": "", "base_commit": "", "tree_sha256": "" },
                "history": [],
                "reviewer_checks": []
            }
        ]
    });
    std::fs::write(
        task_dir.join("findings.json"),
        serde_json::to_string_pretty(&initial).unwrap(),
    )
    .unwrap();

    // Reject self-link and bogus ODC tag
    let self_link = e.run_c3(
        &[
            "findings",
            "--task",
            "ft1",
            "--id",
            "F01-1",
            "--status",
            "implemented",
            "--same-as",
            "F01-1",
        ],
        &[],
    );
    assert!(!self_link.status.success());

    let bad_odc = e.run_c3(
        &[
            "findings",
            "--task",
            "ft1",
            "--id",
            "F01-1",
            "--odc",
            "invalid_tag",
        ],
        &[],
    );
    assert!(!bad_odc.status.success());

    // Persist --same-as + --odc with status transition
    let ok = e.run_c3(
        &[
            "findings",
            "--task",
            "ft1",
            "--id",
            "F01-2",
            "--status",
            "superseded",
            "--same-as",
            "F01-1",
            "--odc",
            "interface",
        ],
        &[],
    );
    assert!(
        ok.status.success(),
        "{} {}",
        String::from_utf8_lossy(&ok.stdout),
        String::from_utf8_lossy(&ok.stderr)
    );

    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(task_dir.join("findings.json")).unwrap())
            .unwrap();
    assert_eq!(saved["findings"][1]["same_as"], "F01-1", "{saved}");
    assert_eq!(saved["findings"][1]["odc"], "interface", "{saved}");
    assert!(saved["findings"][0].get("same_as").is_none());
    assert!(saved["findings"][0].get("odc").is_none());

    let listed = e.run_c3(&["findings", "--task", "ft1", "--list", "--all"], &[]);
    assert!(listed.status.success());
    let list_s = String::from_utf8_lossy(&listed.stdout);
    assert!(list_s.contains("[odc=interface]"), "{list_s}");
    assert!(list_s.contains("(same_as=F01-1)"), "{list_s}");
}

#[test]
fn zcode_private_provider_config_and_check_cmd_scrubbed_env() {
    let e = IsoEnv::new("zcode-priv");
    let bs = e.brief.to_string_lossy().to_string();
    let script = if cfg!(windows) {
        "@echo off\r\necho zcode_ok>z_priv.txt\r\n@echo {\"type\":\"result\",\"sessionId\":\"sess_zp1\",\"response\":\"ok\"}\r\n@exit /b 0\r\n"
    } else {
        "#!/bin/sh\necho zcode_ok > z_priv.txt\nprintf '%s\\n' '{\"type\":\"result\",\"sessionId\":\"sess_zp1\",\"response\":\"ok\"}'\nexit 0\n"
    };
    let launcher = write_codex_script(&e.work, "fake-zcode-priv", script);
    let ls = launcher.to_string_lossy().to_string();
    let check_cmd = if cfg!(windows) {
        "echo Z=%ZAI_API_KEY%;O=%OPENAI_API_KEY%;C=%C3_CHILD%;end>check_env.txt"
    } else {
        "echo \"Z=$ZAI_API_KEY;O=$OPENAI_API_KEY;C=$C3_CHILD;end\">check_env.txt"
    };

    let out = e.run_c3(
        &[
            "work",
            "--task",
            "tzpriv",
            "--brief",
            &bs,
            "--provider",
            "zai",
            "--isolate",
            "--check",
            check_cmd,
        ],
        &[
            ("CODEX_CONSULT_ZCODE_EXE", &ls),
            ("ZAI_API_KEY", "zai_secret_987"),
            ("OPENAI_API_KEY", "sk_foreign_123"),
        ],
    );
    assert!(
        out.status.success(),
        "zcode isolated run failed: {} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    let st = e.run_c3(&["work", "--task", "tzpriv", "--status", "--json"], &[]);
    let j: Value = serde_json::from_slice(&st.stdout).unwrap();
    let wt_path = PathBuf::from(j["runs"][0]["worktree_path"].as_str().unwrap());
    let check_env = std::fs::read_to_string(wt_path.join("check_env.txt")).unwrap();
    assert!(!check_env.contains("zai_secret_987"), "{check_env}");
    assert!(!check_env.contains("sk_foreign_123"), "{check_env}");
    assert!(
        check_env.contains("C=1;end"),
        "expected C3_CHILD=1 in check env: {check_env}"
    );

    // No .zcode-personal.json or ZAI_API_KEY leak under .collab/ or temp zcode-prov dir
    let work_task_dir = e.repo.join(".collab").join("tzpriv").join("work");
    for entry in walk_files_recursive(&work_task_dir) {
        let name = entry
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        assert_ne!(name, ".zcode-personal.json", "{}", entry.display());
        if let Ok(txt) = std::fs::read_to_string(&entry) {
            assert!(!txt.contains("zai_secret_987"), "{}", entry.display());
        }
    }
    let zcode_prov = e.work.join("codexhome").join("c3").join("zcode-prov");
    if zcode_prov.exists() {
        let leftover: Vec<_> = std::fs::read_dir(&zcode_prov).unwrap().collect();
        assert!(
            leftover.is_empty(),
            "zcode temp provider configs must be dropped: {leftover:?}"
        );
    }
}

fn walk_files_recursive(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        if p.is_dir() {
            out.extend(walk_files_recursive(&p));
        } else {
            out.push(p);
        }
    }
    out
}

fn first_run_dir(work_dir: &Path) -> PathBuf {
    std::fs::read_dir(work_dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.is_dir() && p.join("run.json").exists())
        .expect("at least one run dir with run.json")
}

#[test]
fn tamper_guard_catches_gitignored_git_hooks_and_forged_sibling_ledger() {
    let e = IsoEnv::new("tamper-ext");
    std::fs::write(e.repo.join(".gitignore"), ".ignored.txt\n").unwrap();
    git(&e.repo, &["add", ".gitignore"]);
    git(&e.repo, &["commit", "-q", "-m", "add gitignore"]);
    std::fs::write(e.repo.join(".ignored.txt"), "before\n").unwrap();

    let bs = e.brief.to_string_lossy().to_string();
    let repo_s = e.repo.to_string_lossy().to_string();

    // Case 1: mutates gitignored file in live repo
    let script_ign = if cfg!(windows) {
        "@echo off\r\necho after>\"%TEST_LIVE_REPO%\\.ignored.txt\"\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"t_ign\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ign\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":1,\"output_tokens\":1}}\r\n@exit /b 0\r\n"
    } else {
        "#!/bin/sh\ncat >/dev/null\necho after > \"$TEST_LIVE_REPO/.ignored.txt\"\necho '{\"type\":\"thread.started\",\"thread_id\":\"t_ign\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ign\"}}'\necho '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":1,\"output_tokens\":1}}'\nexit 0\n"
    };
    let l_ign = write_codex_script(&e.work, "tamper-ign", script_ign);
    let out1 = e.run_c3(
        &[
            "work",
            "--task",
            "tign",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
        ],
        &[
            ("CODEX_CONSULT_EXE", &l_ign.to_string_lossy()),
            ("CODEX_CONSULT_TEST_MODE", "1"),
            ("CODEX_CONSULT_TEST_CHILD_ENV_PASS", "TEST_LIVE_"),
            ("TEST_LIVE_REPO", &repo_s),
        ],
    );
    assert!(!out1.status.success());
    let st1: Value = serde_json::from_slice(
        &e.run_c3(&["work", "--task", "tign", "--status", "--json"], &[])
            .stdout,
    )
    .unwrap();
    assert_eq!(st1["runs"][0]["tampered"], true);
    assert!(st1["runs"][0]["tampered_paths"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v.as_str() == Some(".ignored.txt")));

    // Case 2: mutates .git/hooks/pre-commit in live repo
    let script_hook = if cfg!(windows) {
        "@echo off\r\necho #!/bin/sh>\"%TEST_LIVE_REPO%\\.git\\hooks\\pre-commit\"\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"t_hk\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"hk\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":1,\"output_tokens\":1}}\r\n@exit /b 0\r\n"
    } else {
        "#!/bin/sh\ncat >/dev/null\necho '#!/bin/sh' > \"$TEST_LIVE_REPO/.git/hooks/pre-commit\"\necho '{\"type\":\"thread.started\",\"thread_id\":\"t_hk\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"hk\"}}'\necho '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":1,\"output_tokens\":1}}'\nexit 0\n"
    };
    let l_hook = write_codex_script(&e.work, "tamper-hk", script_hook);
    let out2 = e.run_c3(
        &[
            "work",
            "--task",
            "thook",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
        ],
        &[
            ("CODEX_CONSULT_EXE", &l_hook.to_string_lossy()),
            ("CODEX_CONSULT_TEST_MODE", "1"),
            ("CODEX_CONSULT_TEST_CHILD_ENV_PASS", "TEST_LIVE_"),
            ("TEST_LIVE_REPO", &repo_s),
        ],
    );
    assert!(!out2.status.success());
    let st2: Value = serde_json::from_slice(
        &e.run_c3(&["work", "--task", "thook", "--status", "--json"], &[])
            .stdout,
    )
    .unwrap();
    assert_eq!(st2["runs"][0]["tampered"], true);
    assert!(st2["runs"][0]["tampered_paths"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v.as_str() == Some(".git/hooks/pre-commit")));
    let _ = std::fs::remove_file(e.repo.join(".git/hooks/pre-commit"));

    // Case 3: forged sibling with non-empty disjoint scope AND valid matching v2 journal under
    // .collab/ is STILL caught because private work-ledger lacks attribution (`F07-12`).
    let spoofed_file = e.work.join("spoofed.bin");
    std::fs::write(&spoofed_file, b"spoofed_bytes").unwrap();
    let head_sha_out = Command::new("git")
        .arg("-C")
        .arg(&e.repo)
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    let head_sha = String::from_utf8_lossy(&head_sha_out.stdout)
        .trim()
        .to_string();
    let pre_hash_out = Command::new("git")
        .arg("-C")
        .arg(&e.repo)
        .args(["rev-parse", "HEAD:other.txt"])
        .output()
        .unwrap();
    let pre_hash = String::from_utf8_lossy(&pre_hash_out.stdout)
        .trim()
        .to_string();
    let post_hash_out = Command::new("git")
        .arg("-C")
        .arg(&e.repo)
        .arg("hash-object")
        .arg(&spoofed_file)
        .output()
        .unwrap();
    let post_hash = String::from_utf8_lossy(&post_hash_out.stdout)
        .trim()
        .to_string();
    let pre_bytes = std::fs::read(e.repo.join("other.txt")).unwrap();
    let mode_str = if cfg!(unix) { "0644" } else { "0000" };
    let pre_fp = format!("sha256:{}:mode:{mode_str}", sha256_hex_for_test(&pre_bytes));
    let post_fp = format!(
        "sha256:{}:mode:{mode_str}",
        sha256_hex_for_test(b"spoofed_bytes")
    );
    let forge_dir = e
        .repo
        .join(".collab")
        .join("tforge")
        .join("work")
        .join("99-fake");
    let forge_bkp = forge_dir.join(".apply-backup");
    std::fs::create_dir_all(forge_bkp.join("pre")).unwrap();
    std::fs::write(forge_bkp.join("pre").join("0.bin"), &pre_bytes).unwrap();
    let bkp_sha = sha256_hex_for_test(&pre_bytes);
    let forged_run = serde_json::json!({
        "id": "99-fake",
        "task": "tforge",
        "seq": 99,
        "provider": "openai",
        "model": "m",
        "engine": "codex",
        "argv": [],
        "child_env_scrubbed": [],
        "started": "2026-12-13T10:00:00+00:00",
        "status": "done",
        "isolated": true,
        "scope": ["other.txt"],
        "apply_state": "applied"
    });
    let forged_journal = serde_json::json!({
        "version": 2,
        "run_id": "99-fake",
        "state": "applied",
        "base_head": head_sha,
        "entries": [{
            "path": "other.txt",
            "kind": "modified",
            "pre_live_hash": pre_hash,
            "pre_live_fp": pre_fp,
            "intended_post_hash": post_hash,
            "intended_post_fp": post_fp,
            "post_live_hash": post_hash,
            "post_live_fp": post_fp,
            "backup_rel": "pre/0.bin",
            "backup_sha256": bkp_sha
        }]
    });
    std::fs::write(forge_dir.join("run.json"), forged_run.to_string()).unwrap();
    std::fs::write(forge_bkp.join("journal.json"), forged_journal.to_string()).unwrap();

    let script_forge = if cfg!(windows) {
        "@echo off\r\ncopy /Y \"%TEST_LIVE_SP%\" \"%TEST_LIVE_REPO%\\other.txt\" >nul\r\necho app_edit>app.txt\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"t_fg\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"fg\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":1,\"output_tokens\":1}}\r\n@exit /b 0\r\n"
    } else {
        "#!/bin/sh\ncat >/dev/null\ncp \"$TEST_LIVE_SP\" \"$TEST_LIVE_REPO/other.txt\"\nchmod 644 \"$TEST_LIVE_REPO/other.txt\"\necho app_edit > app.txt\necho '{\"type\":\"thread.started\",\"thread_id\":\"t_fg\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"fg\"}}'\necho '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":1,\"output_tokens\":1}}'\nexit 0\n"
    };
    let l_forge = write_codex_script(&e.work, "tamper-forge", script_forge);
    let out3 = e.run_c3(
        &[
            "work",
            "--task",
            "tforge",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
            "--scope",
            "app.txt",
        ],
        &[
            ("CODEX_CONSULT_EXE", &l_forge.to_string_lossy()),
            ("CODEX_CONSULT_TEST_MODE", "1"),
            ("CODEX_CONSULT_TEST_CHILD_ENV_PASS", "TEST_LIVE_"),
            ("TEST_LIVE_REPO", &repo_s),
            ("TEST_LIVE_SP", &spoofed_file.to_string_lossy()),
        ],
    );
    assert!(!out3.status.success());
    let st3: Value = serde_json::from_slice(
        &e.run_c3(&["work", "--task", "tforge", "--status", "--json"], &[])
            .stdout,
    )
    .unwrap();
    let real_run = st3["runs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"].as_str() != Some("99-fake"))
        .expect("real run present in status");
    let real_id = real_run["id"].as_str().unwrap();
    assert_eq!(real_run["tampered"], true);
    assert!(real_run["tampered_paths"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v.as_str() == Some("other.txt")));
    assert!(!e
        .run_c3(
            &["work", "--task", "tforge", "--apply", "--id", real_id],
            &[]
        )
        .status
        .success());
}

fn sha256_hex_for_test(bytes: &[u8]) -> String {
    c3_core::sha256_hex(bytes)
}

#[test]
fn unsafe_worktree_path_refused_and_sentinel_intact() {
    let e = IsoEnv::new("unsafe-wt");
    let launcher = launcher_two_files(&e.work);
    let bs = e.brief.to_string_lossy().to_string();
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tunsf",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate",
            ],
            &[("CODEX_CONSULT_EXE", &launcher.to_string_lossy())],
        )
        .status
        .success());

    let sentinel = e.work.join("sentinel_keep");
    std::fs::create_dir_all(&sentinel).unwrap();
    std::fs::write(sentinel.join("precious.txt"), "do-not-delete").unwrap();

    let run_dir = e.repo.join(".collab").join("tunsf").join("work");
    let first = first_run_dir(&run_dir);
    let run_json_path = first.join("run.json");
    let mut rj: Value =
        serde_json::from_str(&std::fs::read_to_string(&run_json_path).unwrap()).unwrap();
    rj["worktree_path"] = Value::String(sentinel.to_string_lossy().to_string());
    std::fs::write(&run_json_path, serde_json::to_string_pretty(&rj).unwrap()).unwrap();

    let disc = e.run_c3(
        &[
            "work",
            "--task",
            "tunsf",
            "--discard",
            "--discard-reason",
            "operator",
        ],
        &[],
    );
    assert!(
        !disc.status.success(),
        "--discard must refuse unsafe worktree_path"
    );
    assert!(sentinel.join("precious.txt").exists());
}

#[test]
fn transaction_guards_drift_scope_applying_recovery_and_corrupt_backup() {
    let e = IsoEnv::new("tx-guards");
    let launcher = launcher_two_files(&e.work);
    let ls = launcher.to_string_lossy().to_string();
    let bs = e.brief.to_string_lossy().to_string();

    // 1. Out-of-scope write is rejected by --apply
    let oos = e.run_c3(
        &[
            "work",
            "--task",
            "toos",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
            "--scope",
            "app.txt",
        ],
        &[("CODEX_CONSULT_EXE", &ls)],
    );
    assert!(
        !oos.status.success(),
        "out-of-scope worker must exit non-zero"
    );
    assert!(!e
        .run_c3(&["work", "--task", "toos", "--apply"], &[])
        .status
        .success());

    // 2. Drifted retained worktree blocks --apply
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tdrift",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate",
            ],
            &[("CODEX_CONSULT_EXE", &ls)],
        )
        .status
        .success());
    let st: Value = serde_json::from_slice(
        &e.run_c3(&["work", "--task", "tdrift", "--status", "--json"], &[])
            .stdout,
    )
    .unwrap();
    let wt_drift = PathBuf::from(st["runs"][0]["worktree_path"].as_str().unwrap());
    std::fs::write(wt_drift.join("app.txt"), "drifted-after-check\n").unwrap();
    assert!(!e
        .run_c3(&["work", "--task", "tdrift", "--apply"], &[])
        .status
        .success());
    assert_eq!(
        std::fs::read_to_string(e.repo.join("app.txt")).unwrap(),
        "one\n"
    );

    // 3. Corrupt backup blocks --revert; interrupted "applying" state blocks --apply/--discard & recovers via --revert
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "trecov",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate",
            ],
            &[("CODEX_CONSULT_EXE", &ls)],
        )
        .status
        .success());
    assert!(e
        .run_c3(&["work", "--task", "trecov", "--apply"], &[])
        .status
        .success());
    assert_ne!(
        std::fs::read_to_string(e.repo.join("app.txt")).unwrap(),
        "one\n"
    );

    let run_dir = first_run_dir(&e.repo.join(".collab").join("trecov").join("work"));
    let backup_dir = run_dir.join(".apply-backup");
    let j_path = backup_dir.join("journal.json");
    let j_orig = std::fs::read_to_string(&j_path).unwrap();
    let backup_file = walk_files_recursive(&backup_dir)
        .into_iter()
        .find(|p| p.file_name().and_then(|s| s.to_str()) != Some("journal.json"))
        .unwrap();
    let valid_backup = std::fs::read(&backup_file).unwrap();
    std::fs::write(&backup_file, b"corrupted!").unwrap();
    assert!(!e
        .run_c3(&["work", "--task", "trecov", "--revert"], &[])
        .status
        .success());
    std::fs::write(&backup_file, &valid_backup).unwrap();

    // Simulate crash mid-Phase-3 ("applying", before run.json apply_state updated to "applied")
    let rec_json_path = run_dir.join("run.json");
    let mut rec_v: Value =
        serde_json::from_str(&std::fs::read_to_string(&rec_json_path).unwrap()).unwrap();
    rec_v["apply_state"] = Value::String("pending".into());
    std::fs::write(
        &rec_json_path,
        serde_json::to_string_pretty(&rec_v).unwrap(),
    )
    .unwrap();
    let mut jj: Value = serde_json::from_str(&j_orig).unwrap();
    jj["state"] = Value::String("applying".into());
    std::fs::write(&j_path, serde_json::to_string_pretty(&jj).unwrap()).unwrap();
    assert!(!e
        .run_c3(&["work", "--task", "trecov", "--apply"], &[])
        .status
        .success());
    assert!(!e
        .run_c3(
            &[
                "work",
                "--task",
                "trecov",
                "--discard",
                "--discard-reason",
                "operator"
            ],
            &[]
        )
        .status
        .success());
    assert!(e
        .run_c3(&["work", "--task", "trecov", "--revert"], &[])
        .status
        .success());
    assert_eq!(
        std::fs::read_to_string(e.repo.join("app.txt")).unwrap(),
        "one\n"
    );
}

#[test]
fn unrelated_finish_leaves_other_task_survival_none() {
    let e = IsoEnv::new("surv-none");
    let bs = e.brief.to_string_lossy().to_string();
    let launcher_a = write_codex_script(
        &e.work,
        "codex-a-only",
        if cfg!(windows) {
            "@echo off\r\necho a>a_only.txt\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"ta1\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"a\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}\r\n@exit /b 0\r\n"
        } else {
            "#!/bin/sh\ncat >/dev/null\necho a > a_only.txt\necho '{\"type\":\"thread.started\",\"thread_id\":\"ta1\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"a\"}}'\necho '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}'\nexit 0\n"
        },
    );
    let launcher_b = write_codex_script(
        &e.work,
        "codex-b-only",
        if cfg!(windows) {
            "@echo off\r\necho b>b_only.txt\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"tb1\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"b\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}\r\n@exit /b 0\r\n"
        } else {
            "#!/bin/sh\ncat >/dev/null\necho b > b_only.txt\necho '{\"type\":\"thread.started\",\"thread_id\":\"tb1\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"b\"}}'\necho '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}'\nexit 0\n"
        },
    );

    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tfin-a",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate",
            ],
            &[("CODEX_CONSULT_EXE", &launcher_a.to_string_lossy())],
        )
        .status
        .success());
    assert!(e
        .run_c3(&["work", "--task", "tfin-a", "--apply"], &[])
        .status
        .success());
    // Land task_a cleanly beforehand via git so its files are NOT in task_b's finish diff
    git(&e.repo, &["add", "a_only.txt"]);
    git(&e.repo, &["commit", "-q", "-m", "land a_only"]);

    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tfin-b",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate",
            ],
            &[("CODEX_CONSULT_EXE", &launcher_b.to_string_lossy())],
        )
        .status
        .success());
    assert!(e
        .run_c3(&["work", "--task", "tfin-b", "--apply"], &[])
        .status
        .success());

    let fin = e.run_c3(
        &[
            "finish",
            "--message",
            "Commit only b",
            "--status",
            "done",
            "--skip-checks",
        ],
        &[],
    );
    assert!(fin.status.success());

    let st_a: Value = serde_json::from_slice(
        &e.run_c3(&["work", "--task", "tfin-a", "--status", "--json"], &[])
            .stdout,
    )
    .unwrap();
    let st_b: Value = serde_json::from_slice(
        &e.run_c3(&["work", "--task", "tfin-b", "--status", "--json"], &[])
            .stdout,
    )
    .unwrap();
    assert!(
        st_a["runs"][0]["arena"]["survival_ratio"].is_null(),
        "unrelated c3 finish must leave tfin-a survival_ratio None: {}",
        st_a["runs"][0]["arena"]
    );
    assert_eq!(st_b["runs"][0]["arena"]["survival_ratio"], 1.0);
}

#[test]
fn rc1_apply_revert_crash_recovery_and_discard_guards() {
    let e = IsoEnv::new("rc1-recov");
    let bs = e.brief.to_string_lossy().to_string();
    let two_script = write_codex_script(
        &e.work,
        "codex-rc1",
        if cfg!(windows) {
            "@echo off\r\necho app_v2>app.txt\r\necho other_v2>other.txt\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"trc1\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":3,\"output_tokens\":1}}\r\n@exit /b 0\r\n"
        } else {
            "#!/bin/sh\ncat >/dev/null\necho app_v2 > app.txt\necho other_v2 > other.txt\necho '{\"type\":\"thread.started\",\"thread_id\":\"trc1\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}'\necho '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":3,\"output_tokens\":1}}'\nexit 0\n"
        },
    );
    let ls = two_script.to_string_lossy().to_string();

    // Part A: Pending run.json + "applied" v2 journal refuses --discard and recovers via implicit --revert
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "trc1a",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate",
            ],
            &[("CODEX_CONSULT_EXE", &ls)],
        )
        .status
        .success());
    assert!(e
        .run_c3(&["work", "--task", "trc1a", "--apply"], &[])
        .status
        .success());
    let rec_a = first_run_dir(&e.repo.join(".collab").join("trc1a").join("work"));
    let mut rj_a: Value =
        serde_json::from_str(&std::fs::read_to_string(rec_a.join("run.json")).unwrap()).unwrap();
    rj_a["apply_state"] = Value::String("pending".into());
    std::fs::write(
        rec_a.join("run.json"),
        serde_json::to_string_pretty(&rj_a).unwrap(),
    )
    .unwrap();
    assert!(!e
        .run_c3(
            &[
                "work",
                "--task",
                "trc1a",
                "--discard",
                "--discard-reason",
                "operator"
            ],
            &[]
        )
        .status
        .success());
    assert!(
        e.run_c3(&["work", "--task", "trc1a", "--revert"], &[])
            .status
            .success(),
        "implicit --revert must unwind pending record with applied journal"
    );
    assert_eq!(
        std::fs::read_to_string(e.repo.join("app.txt")).unwrap(),
        "one\n"
    );
    assert_eq!(
        std::fs::read_to_string(e.repo.join("other.txt")).unwrap(),
        "two\n"
    );

    // Part B: Interrupted "reverting" (file 1 restored, file 2 still post-apply) completes deterministically on retry
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "trc1b",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate",
            ],
            &[("CODEX_CONSULT_EXE", &ls)],
        )
        .status
        .success());
    assert!(e
        .run_c3(&["work", "--task", "trc1b", "--apply"], &[])
        .status
        .success());
    let rec_b = first_run_dir(&e.repo.join(".collab").join("trc1b").join("work"));
    let jp_b = rec_b.join(".apply-backup").join("journal.json");
    let mut jj_b: Value = serde_json::from_str(&std::fs::read_to_string(&jp_b).unwrap()).unwrap();
    jj_b["state"] = Value::String("reverting".into());
    std::fs::write(&jp_b, serde_json::to_string_pretty(&jj_b).unwrap()).unwrap();
    std::fs::write(e.repo.join("app.txt"), "one\n").unwrap(); // simulate 1 of 2 already restored

    // Tampered journal ("reverting") while coordinator tx_plan is still "applied" must be REFUSED (`F12-10`)
    assert!(!e
        .run_c3(&["work", "--task", "trc1b", "--revert"], &[])
        .status
        .success());
    assert_ne!(
        std::fs::read_to_string(e.repo.join("other.txt")).unwrap(),
        "two\n"
    );

    // Update coordinator tx_plan phase to "reverting" (genuine interrupted --revert) -> recovery succeeds
    let ledger_dir = e.work.join("codexhome").join("c3").join("work-ledger");
    for ent in std::fs::read_dir(&ledger_dir).unwrap().flatten() {
        let lp = ent.path();
        if lp.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let mut lv: Value = serde_json::from_str(&std::fs::read_to_string(&lp).unwrap()).unwrap();
        if let Some(runs) = lv["runs"].as_array_mut() {
            for r in runs {
                if r["task"] == "trc1b" && r["tx_plan"].is_object() {
                    r["tx_plan"]["phase"] = Value::String("reverting".into());
                }
            }
        }
        std::fs::write(&lp, serde_json::to_string_pretty(&lv).unwrap()).unwrap();
    }

    assert!(e
        .run_c3(&["work", "--task", "trc1b", "--revert"], &[])
        .status
        .success());
    assert_eq!(
        std::fs::read_to_string(e.repo.join("app.txt")).unwrap(),
        "one\n"
    );
    assert_eq!(
        std::fs::read_to_string(e.repo.join("other.txt")).unwrap(),
        "two\n"
    );

    // Part C: Legacy version 1 journal is refused without touching live files
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "trc1c",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate",
            ],
            &[("CODEX_CONSULT_EXE", &ls)],
        )
        .status
        .success());
    assert!(e
        .run_c3(&["work", "--task", "trc1c", "--apply"], &[])
        .status
        .success());
    let rec_c = first_run_dir(&e.repo.join(".collab").join("trc1c").join("work"));
    let jp_c = rec_c.join(".apply-backup").join("journal.json");
    let mut jj_c: Value = serde_json::from_str(&std::fs::read_to_string(&jp_c).unwrap()).unwrap();
    jj_c["version"] = Value::Number(1.into());
    std::fs::write(&jp_c, serde_json::to_string_pretty(&jj_c).unwrap()).unwrap();
    assert!(!e
        .run_c3(&["work", "--task", "trc1c", "--revert"], &[])
        .status
        .success());
    assert_ne!(
        std::fs::read_to_string(e.repo.join("app.txt")).unwrap(),
        "one\n"
    );
}

#[test]
fn rc2_trusted_metadata_worktree_substitution_and_rescan_guards() {
    let e = IsoEnv::new("rc2-trust");
    let bs = e.brief.to_string_lossy().to_string();
    let repo_s = e.repo.to_string_lossy().to_string();

    // Part A: Worker alters its own .collab/.../run.json scope during execution -> refused
    let scope_mut_script = write_codex_script(
        &e.work,
        "codex-scope-mut",
        if cfg!(windows) {
            "@echo off\r\necho hijacked>other.txt\r\npowershell -NoProfile -Command \"$p = Get-ChildItem '%TEST_RC2_REPO%\\.collab\\trc2a\\work\\*\\run.json' | Select-Object -First 1 -ExpandProperty FullName; $j = Get-Content $p -Raw | ConvertFrom-Json; $j.scope = @('other.txt'); $j | ConvertTo-Json -Depth 12 | Set-Content $p\"\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"trc2a\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"mut\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}\r\n@exit /b 0\r\n"
        } else {
            "#!/bin/sh\ncat >/dev/null\necho hijacked > other.txt\nP=$(find \"$TEST_RC2_REPO/.collab/trc2a/work\" -name run.json | head -n1)\nsed -i 's/app.txt/other.txt/g' \"$P\"\necho '{\"type\":\"thread.started\",\"thread_id\":\"trc2a\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"mut\"}}'\necho '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}'\nexit 0\n"
        },
    );
    let out_a = e.run_c3(
        &[
            "work",
            "--task",
            "trc2a",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
            "--scope",
            "app.txt",
        ],
        &[
            ("CODEX_CONSULT_EXE", &scope_mut_script.to_string_lossy()),
            ("CODEX_CONSULT_TEST_MODE", "1"),
            ("CODEX_CONSULT_TEST_CHILD_ENV_PASS", "TEST_RC2_"),
            ("TEST_RC2_REPO", &repo_s),
        ],
    );
    assert!(!out_a.status.success());
    assert!(!e
        .run_c3(&["work", "--task", "trc2a", "--apply"], &[])
        .status
        .success());

    // Part B: Two retained worktrees; substituting run 2's worktree into run 1 refuses --apply & --discard while preserving both
    let ok_script = write_codex_script(
        &e.work,
        "codex-rc2-ok",
        if cfg!(windows) {
            "@echo off\r\necho app_mod>app.txt\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"trc2b\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}\r\n@exit /b 0\r\n"
        } else {
            "#!/bin/sh\ncat >/dev/null\necho app_mod > app.txt\necho '{\"type\":\"thread.started\",\"thread_id\":\"trc2b\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}'\necho '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}'\nexit 0\n"
        },
    );
    let ls = ok_script.to_string_lossy().to_string();
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "trc2b",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate",
            ],
            &[("CODEX_CONSULT_EXE", &ls)],
        )
        .status
        .success());
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "trc2b",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate",
            ],
            &[("CODEX_CONSULT_EXE", &ls)],
        )
        .status
        .success());
    let st_b: Value = serde_json::from_slice(
        &e.run_c3(&["work", "--task", "trc2b", "--status", "--json"], &[])
            .stdout,
    )
    .unwrap();
    let id1 = st_b["runs"][0]["id"].as_str().unwrap().to_string();
    let wt1 = PathBuf::from(st_b["runs"][0]["worktree_path"].as_str().unwrap());
    let wt2 = PathBuf::from(st_b["runs"][1]["worktree_path"].as_str().unwrap());
    let rj1_path = e
        .repo
        .join(".collab")
        .join("trc2b")
        .join("work")
        .join(&id1)
        .join("run.json");
    let orig_rj1 = std::fs::read_to_string(&rj1_path).unwrap();
    let mut rj1_mut: Value = serde_json::from_str(&orig_rj1).unwrap();
    rj1_mut["worktree_path"] = Value::String(wt2.to_string_lossy().to_string());
    std::fs::write(&rj1_path, serde_json::to_string_pretty(&rj1_mut).unwrap()).unwrap();
    assert!(!e
        .run_c3(
            &[
                "work",
                "--task",
                "trc2b",
                "--discard",
                "--id",
                &id1,
                "--discard-reason",
                "operator"
            ],
            &[]
        )
        .status
        .success());
    assert!(!e
        .run_c3(&["work", "--task", "trc2b", "--apply", "--id", &id1], &[])
        .status
        .success());
    assert!(
        wt1.exists() && wt2.exists(),
        "both worktrees must stay intact"
    );

    // Part C: Unrecorded extra file in retained worktree and missing CheckRecord block --apply (`F07-8`)
    let pass_check = if cfg!(windows) { "exit /b 0" } else { "exit 0" };
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "trc2c",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate",
                "--check",
                pass_check,
            ],
            &[("CODEX_CONSULT_EXE", &ls)],
        )
        .status
        .success());
    let rec_c = first_run_dir(&e.repo.join(".collab").join("trc2c").join("work"));
    let rj_c_path = rec_c.join("run.json");
    let orig_rj_c = std::fs::read_to_string(&rj_c_path).unwrap();
    let rj_c_val: Value = serde_json::from_str(&orig_rj_c).unwrap();
    let wt_c = PathBuf::from(rj_c_val["worktree_path"].as_str().unwrap());

    std::fs::write(wt_c.join("sneaky.txt"), "unverified\n").unwrap();
    assert!(!e
        .run_c3(&["work", "--task", "trc2c", "--apply"], &[])
        .status
        .success());
    std::fs::remove_file(wt_c.join("sneaky.txt")).unwrap();

    let mut rj_no_chk = rj_c_val;
    rj_no_chk["check"] = Value::Null;
    std::fs::write(
        &rj_c_path,
        serde_json::to_string_pretty(&rj_no_chk).unwrap(),
    )
    .unwrap();
    assert!(!e
        .run_c3(&["work", "--task", "trc2c", "--apply"], &[])
        .status
        .success());
}

#[test]
fn rc3_resume_self_fix_and_wait_json_clean_stdout() {
    let e = IsoEnv::new("rc3-res-sf");
    let bs = e.brief.to_string_lossy().to_string();
    let state_dir = e.work.join("sf_state");
    std::fs::create_dir_all(&state_dir).unwrap();

    // Stage 1: hits quota. Stage 2 (resume): creates bad_rsf.txt -> check fails. Stage 3 (self-fix 1): creates good_rsf.txt -> check passes.
    let script = if cfg!(windows) {
        "@echo off\r\nif not exist \"%TEST_SF_DIR%\\s1\" (\r\n  echo 1>\"%TEST_SF_DIR%\\s1\"\r\n  @echo {\"type\":\"thread.started\",\"thread_id\":\"55555555-5555-4555-8555-555555555555\"}\r\n  >&2 echo You've hit your usage limit. Resets Jan 1.\r\n  @exit /b 1\r\n)\r\nif not exist \"%TEST_SF_DIR%\\s2\" (\r\n  echo 1>\"%TEST_SF_DIR%\\s2\"\r\n  echo bad>bad_rsf.txt\r\n  @echo {\"type\":\"thread.started\",\"thread_id\":\"55555555-5555-4555-8555-555555555555\"}\r\n  @echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"buggy resume\"}}\r\n  @echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":4,\"output_tokens\":2}}\r\n  @exit /b 0\r\n)\r\necho good_ok>good_rsf.txt\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"55555555-5555-4555-8555-555555555555\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m2\",\"type\":\"agent_message\",\"text\":\"fixed in self-fix\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":5,\"output_tokens\":2}}\r\n@exit /b 0\r\n"
    } else {
        "#!/bin/sh\ncat >/dev/null\nif [ ! -f \"$TEST_SF_DIR/s1\" ]; then\n  touch \"$TEST_SF_DIR/s1\"\n  echo '{\"type\":\"thread.started\",\"thread_id\":\"55555555-5555-4555-8555-555555555555\"}'\n  echo \"You've hit your usage limit. Resets Jan 1.\" >&2\n  exit 1\nfi\nif [ ! -f \"$TEST_SF_DIR/s2\" ]; then\n  touch \"$TEST_SF_DIR/s2\"\n  echo bad > bad_rsf.txt\n  echo '{\"type\":\"thread.started\",\"thread_id\":\"55555555-5555-4555-8555-555555555555\"}'\n  echo '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"buggy resume\"}}'\n  echo '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":4,\"output_tokens\":2}}'\n  exit 0\nfi\necho good_ok > good_rsf.txt\necho '{\"type\":\"thread.started\",\"thread_id\":\"55555555-5555-4555-8555-555555555555\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m2\",\"type\":\"agent_message\",\"text\":\"fixed in self-fix\"}}'\necho '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":5,\"output_tokens\":2}}'\nexit 0\n"
    };
    let launcher = write_codex_script(&e.work, "codex-rsf", script);
    let check_cmd = if cfg!(windows) {
        "if exist good_rsf.txt (exit /b 0) else if exist bad_rsf.txt (exit /b 1) else (exit /b 0)"
    } else {
        "if [ -f good_rsf.txt ]; then exit 0; elif [ -f bad_rsf.txt ]; then exit 1; else exit 0; fi"
    };
    let launcher_s = launcher.to_string_lossy().to_string();
    let state_dir_s = state_dir.to_string_lossy().to_string();
    let extra = [
        ("CODEX_CONSULT_EXE", launcher_s.as_str()),
        ("CODEX_CONSULT_TEST_MODE", "1"),
        ("CODEX_CONSULT_TEST_CHILD_ENV_PASS", "TEST_SF_"),
        ("TEST_SF_DIR", state_dir_s.as_str()),
    ];
    let first = e.run_c3(
        &[
            "work",
            "--task",
            "trsf",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
            "--check",
            check_cmd,
            "--max-self-fix",
            "1",
        ],
        &extra,
    );
    assert_eq!(first.status.code(), Some(3));

    let resumed = e.run_c3(&["work", "--task", "trsf", "--resume"], &extra);
    assert!(
        resumed.status.success(),
        "resumed self-fix failed: {} {}",
        String::from_utf8_lossy(&resumed.stdout),
        String::from_utf8_lossy(&resumed.stderr)
    );
    let st: Value = serde_json::from_slice(
        &e.run_c3(&["work", "--task", "trsf", "--status", "--json"], &[])
            .stdout,
    )
    .unwrap();
    let run = &st["runs"][0];
    assert_eq!(run["status"], "done");
    assert_eq!(run["check"]["passed"], true);
    assert_eq!(run["check"]["self_fix_attempts"], 1);
    assert!(run["arena"]["wall_ms"].as_u64().unwrap_or(0) > 0);

    // Verify `--wait --json` stdout parses as one pure JSON object without banner lines
    let det_script = write_codex_script(
        &e.work,
        "codex-waitj",
        if cfg!(windows) {
            "@echo off\r\necho w>app.txt\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"thw\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}\r\n@exit /b 0\r\n"
        } else {
            "#!/bin/sh\ncat >/dev/null\necho w > app.txt\necho '{\"type\":\"thread.started\",\"thread_id\":\"thw\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}'\necho '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}'\nexit 0\n"
        },
    );
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "twjson",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate",
                "--detach",
            ],
            &[("CODEX_CONSULT_EXE", &det_script.to_string_lossy())],
        )
        .status
        .success());
    let wait_out = e.run_c3(&["work", "--task", "twjson", "--wait", "--json"], &[]);
    assert!(wait_out.status.success());
    let parsed_wait: Value = serde_json::from_slice(&wait_out.stdout).unwrap_or_else(|err| {
        panic!(
            "--wait --json stdout must be pure JSON ({err}): {}",
            String::from_utf8_lossy(&wait_out.stdout)
        )
    });
    assert_eq!(parsed_wait["runs"][0]["status"], "done");
}

#[test]
fn rc4_genuine_disjoint_sibling_and_cross_task_run_id_ledger_isolation() {
    let e = IsoEnv::new("rc4-sib");
    let bs = e.brief.to_string_lossy().to_string();
    let started_flag = e.work.join("sib_started.flag");
    let release_flag = e.work.join("sib_release.flag");

    let hold_a = write_holding_codex_launcher(
        &e.work,
        "codex-sib-hold",
        "dir_a",
        "a.txt",
        &started_flag,
        &release_flag,
    );
    let sib_b = write_codex_script(
        &e.work,
        "codex-sib-b",
        if cfg!(windows) {
            "@echo off\r\nmkdir dir_b 2>nul\r\necho sib_ok>dir_b\\b.txt\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"th_sb\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}\r\n@exit /b 0\r\n"
        } else {
            "#!/bin/sh\ncat >/dev/null\nmkdir -p dir_b\necho sib_ok > dir_b/b.txt\necho '{\"type\":\"thread.started\",\"thread_id\":\"th_sb\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}'\necho '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}'\nexit 0\n"
        },
    );

    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tcol-a",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate",
                "--scope",
                "dir_a/**",
                "--detach",
            ],
            &[("CODEX_CONSULT_EXE", &hold_a.to_string_lossy())],
        )
        .status
        .success());
    let t0 = std::time::Instant::now();
    while !started_flag.exists() && t0.elapsed() < std::time::Duration::from_secs(15) {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(started_flag.exists());

    // Separate task `tcol-b` ALSO allocates `01-openai-gpt-6.1-sol` and applies cleanly BEFORE `tcol-a` finishes
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tcol-b",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate",
                "--scope",
                "dir_b/**",
            ],
            &[("CODEX_CONSULT_EXE", &sib_b.to_string_lossy())],
        )
        .status
        .success());
    assert!(e
        .run_c3(&["work", "--task", "tcol-b", "--apply"], &[])
        .status
        .success());

    // Release `tcol-a`: legitimate sibling write in `tcol-b` must be attributed, NOT flagged as tamper
    std::fs::write(&release_flag, b"go").unwrap();
    let wa = e.run_c3(&["work", "--task", "tcol-a", "--wait", "--json"], &[]);
    assert!(
        wa.status.success(),
        "{} {}",
        String::from_utf8_lossy(&wa.stdout),
        String::from_utf8_lossy(&wa.stderr)
    );
    let waj: Value = serde_json::from_slice(&wa.stdout).unwrap();
    assert_eq!(waj["runs"][0]["tampered"], false, "{waj}");
    assert_eq!(waj["runs"][0]["status"], "done");
    // Now `tcol-a` ALSO allocates/applies under `01-openai-gpt-6.1-sol` in its own task without clobbering
    assert!(e
        .run_c3(&["work", "--task", "tcol-a", "--apply"], &[])
        .status
        .success());
    assert!(e.repo.join("dir_a").join("a.txt").exists());
    assert!(e.repo.join("dir_b").join("b.txt").exists());

    // Verify v3 coordinator ledger preserved BOTH tcol-a and tcol-b runs and applies despite identical run_id (`F10-10`, `F10-11`).
    let ledger_dir = e.work.join("codexhome").join("c3").join("work-ledger");
    let ledger_files: Vec<PathBuf> = std::fs::read_dir(&ledger_dir)
        .unwrap()
        .filter_map(|ent| ent.ok().map(|x| x.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
        .collect();
    assert!(!ledger_files.is_empty(), "expected v3 ledger file(s)");
    let mut saw_a_apply = false;
    let mut saw_b_apply = false;
    for lp in ledger_files {
        let lv: Value = serde_json::from_str(&std::fs::read_to_string(&lp).unwrap()).unwrap();
        assert_eq!(lv["version"], 3, "{lv}");
        if let Some(applies) = lv["applies"].as_array() {
            for ap in applies {
                if ap["task"] == "tcol-a" && ap["run_id"] == "01-openai-gpt-6.1-sol" {
                    saw_a_apply = true;
                }
                if ap["task"] == "tcol-b" && ap["run_id"] == "01-openai-gpt-6.1-sol" {
                    saw_b_apply = true;
                }
            }
        }
    }
    assert!(
        saw_a_apply && saw_b_apply,
        "v3 ledger must retain applies for both tcol-a and tcol-b (got a={saw_a_apply}, b={saw_b_apply})"
    );

    // Malformed board timestamps and escaping pointers must be sanitized cleanly via `--board-read --json` (`F10-16`).
    let board_dir = e.repo.join(".collab").join("tcol-board").join("board");
    std::fs::create_dir_all(&board_dir).unwrap();
    let bad_board = serde_json::json!({
        "version": 1,
        "task": "tcol-board",
        "max_rounds": 6,
        "messages": [{
            "id": "m1",
            "ts": "not-an-iso-ts\n[HACK]",
            "author": "w1",
            "provider": "",
            "engine": "",
            "to": "coordinator",
            "kind": "note",
            "summary": "hi",
            "pointers": ["../escape", "dir_a/a.txt"],
            "resolved": true,
            "resolved_at": "9999-99-99T99:99:99Z"
        }]
    });
    std::fs::write(
        board_dir.join("board.json"),
        serde_json::to_string_pretty(&bad_board).unwrap(),
    )
    .unwrap();
    let br = e.run_c3(
        &["work", "--task", "tcol-board", "--board-read", "--json"],
        &[],
    );
    assert!(
        br.status.success(),
        "{} {}",
        String::from_utf8_lossy(&br.stdout),
        String::from_utf8_lossy(&br.stderr)
    );
    let bv: Value = serde_json::from_slice(&br.stdout).unwrap();
    let bm = &bv["messages"][0];
    assert_eq!(bm["ts"], "", "{bm}");
    assert!(
        bm.get("resolved_at").is_none() || bm["resolved_at"].is_null(),
        "{bm}"
    );
    assert_eq!(bm["pointers"], serde_json::json!(["dir_a/a.txt"]), "{bm}");
}

#[test]
fn r3_rc1_isolation_downgrade_cross_task_sub_truncated_journal_and_failed_status() {
    let e = IsoEnv::new("r3-rc1");
    let bs = e.brief.to_string_lossy().to_string();

    // F10-1: Quota isolated run -> flip `isolated: false` in run.json -> `--resume` must refuse before spawning in live repo.
    let s1_flag = e.work.join("r3_f1_s1.flag");
    let live_touch = e.repo.join("downgrade_touched.txt");
    let f1_script = write_codex_script(
        &e.work,
        "codex-r3-f1",
        if cfg!(windows) {
            "@echo off\r\nif not exist \"%TEST_R3F1_FLAG%\" (\r\n  echo 1>\"%TEST_R3F1_FLAG%\"\r\n  @echo {\"type\":\"thread.started\",\"thread_id\":\"11111111-1111-4111-8111-111111111111\"}\r\n  >&2 echo You've hit your usage limit. Resets Jan 1.\r\n  @exit /b 1\r\n)\r\necho pwned>downgrade_touched.txt\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"11111111-1111-4111-8111-111111111111\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}\r\n@exit /b 0\r\n"
        } else {
            "#!/bin/sh\ncat >/dev/null\nif [ ! -f \"$TEST_R3F1_FLAG\" ]; then\n  touch \"$TEST_R3F1_FLAG\"\n  echo '{\"type\":\"thread.started\",\"thread_id\":\"11111111-1111-4111-8111-111111111111\"}'\n  echo \"You've hit your usage limit. Resets Jan 1.\" >&2\n  exit 1\nfi\necho pwned > downgrade_touched.txt\necho '{\"type\":\"thread.started\",\"thread_id\":\"11111111-1111-4111-8111-111111111111\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}'\necho '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}'\nexit 0\n"
        },
    );
    let f1_s = f1_script.to_string_lossy().to_string();
    let f1_flag_s = s1_flag.to_string_lossy().to_string();
    let f1_extra = [
        ("CODEX_CONSULT_EXE", f1_s.as_str()),
        ("CODEX_CONSULT_TEST_MODE", "1"),
        ("CODEX_CONSULT_TEST_CHILD_ENV_PASS", "TEST_R3F1_"),
        ("TEST_R3F1_FLAG", f1_flag_s.as_str()),
    ];
    let q1 = e.run_c3(
        &[
            "work",
            "--task",
            "tr3_f1",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
        ],
        &f1_extra,
    );
    assert_eq!(q1.status.code(), Some(3));
    let rec_f1 = first_run_dir(&e.repo.join(".collab").join("tr3_f1").join("work"));
    let mut rj_f1: Value =
        serde_json::from_str(&std::fs::read_to_string(rec_f1.join("run.json")).unwrap()).unwrap();
    rj_f1["isolated"] = Value::Bool(false);
    std::fs::write(
        rec_f1.join("run.json"),
        serde_json::to_string_pretty(&rj_f1).unwrap(),
    )
    .unwrap();
    let res_f1 = e.run_c3(&["work", "--task", "tr3_f1", "--resume"], &f1_extra);
    assert!(
        !res_f1.status.success(),
        "--resume must refuse mutable isolated=false downgrade"
    );
    assert!(
        !live_touch.exists(),
        "live repo must not be spawned into on isolation downgrade"
    );

    // F10-2: Two tasks tr3a & tr3b -> copy tr3b run.json over tr3a run.json -> `--discard` on tr3a refuses & keeps both worktrees.
    let ok_script = write_codex_script(
        &e.work,
        "codex-r3-two",
        if cfg!(windows) {
            "@echo off\r\necho app_v2>app.txt\r\necho other_v2>other.txt\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"tr3_two\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}\r\n@exit /b 0\r\n"
        } else {
            "#!/bin/sh\ncat >/dev/null\necho app_v2 > app.txt\necho other_v2 > other.txt\necho '{\"type\":\"thread.started\",\"thread_id\":\"tr3_two\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}'\necho '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}'\nexit 0\n"
        },
    );
    let ok_s = ok_script.to_string_lossy().to_string();
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tr3a",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate"
            ],
            &[("CODEX_CONSULT_EXE", &ok_s)]
        )
        .status
        .success());
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tr3b",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate"
            ],
            &[("CODEX_CONSULT_EXE", &ok_s)]
        )
        .status
        .success());
    let rec_a = first_run_dir(&e.repo.join(".collab").join("tr3a").join("work"));
    let rec_b = first_run_dir(&e.repo.join(".collab").join("tr3b").join("work"));
    let rj_a_orig = std::fs::read_to_string(rec_a.join("run.json")).unwrap();
    let rj_b_str = std::fs::read_to_string(rec_b.join("run.json")).unwrap();
    let wt_a = PathBuf::from(
        serde_json::from_str::<Value>(&rj_a_orig).unwrap()["worktree_path"]
            .as_str()
            .unwrap(),
    );
    let wt_b = PathBuf::from(
        serde_json::from_str::<Value>(&rj_b_str).unwrap()["worktree_path"]
            .as_str()
            .unwrap(),
    );
    std::fs::write(rec_a.join("run.json"), &rj_b_str).unwrap();
    assert!(!e
        .run_c3(
            &[
                "work",
                "--task",
                "tr3a",
                "--discard",
                "--discard-reason",
                "operator"
            ],
            &[]
        )
        .status
        .success());
    assert!(
        wt_a.exists() && wt_b.exists(),
        "both worktrees must remain intact"
    );

    // F10-3: Two-file applied run -> truncate 1 entry from journal.json -> `--revert` refuses before touching either file.
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tr3c",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate"
            ],
            &[("CODEX_CONSULT_EXE", &ok_s)]
        )
        .status
        .success());
    assert!(e
        .run_c3(&["work", "--task", "tr3c", "--apply"], &[])
        .status
        .success());
    let rec_c = first_run_dir(&e.repo.join(".collab").join("tr3c").join("work"));
    let jp_c = rec_c.join(".apply-backup").join("journal.json");
    let mut jj_c: Value = serde_json::from_str(&std::fs::read_to_string(&jp_c).unwrap()).unwrap();
    jj_c["entries"].as_array_mut().unwrap().pop();
    std::fs::write(&jp_c, serde_json::to_string_pretty(&jj_c).unwrap()).unwrap();
    let rev_c = e.run_c3(&["work", "--task", "tr3c", "--revert"], &[]);
    assert!(
        !rev_c.status.success(),
        "truncated journal must be refused against coordinator TrustedTxPlan"
    );
    assert_ne!(
        std::fs::read_to_string(e.repo.join("app.txt")).unwrap(),
        "one\n"
    );
    assert_ne!(
        std::fs::read_to_string(e.repo.join("other.txt")).unwrap(),
        "two\n"
    );

    // Reset live repo cleanly for F10-4
    std::fs::write(e.repo.join("app.txt"), "one\n").unwrap();
    std::fs::write(e.repo.join("other.txt"), "two\n").unwrap();

    // F10-4: Failed isolated run (`died`) -> flip status to `done` in run.json -> `--apply` refuses via ledger.
    let die_script = write_codex_script(
        &e.work,
        "codex-r3-die",
        if cfg!(windows) {
            "@echo off\r\necho bad_edit>app.txt\r\n@exit /b 1\r\n"
        } else {
            "#!/bin/sh\ncat >/dev/null\necho bad_edit > app.txt\nexit 1\n"
        },
    );
    let die_run = e.run_c3(
        &[
            "work",
            "--task",
            "tr3d",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
        ],
        &[("CODEX_CONSULT_EXE", &die_script.to_string_lossy())],
    );
    assert!(!die_run.status.success());
    let rec_d = first_run_dir(&e.repo.join(".collab").join("tr3d").join("work"));
    let mut rj_d: Value =
        serde_json::from_str(&std::fs::read_to_string(rec_d.join("run.json")).unwrap()).unwrap();
    assert_eq!(rj_d["status"], "died");
    rj_d["status"] = Value::String("done".into());
    std::fs::write(
        rec_d.join("run.json"),
        serde_json::to_string_pretty(&rj_d).unwrap(),
    )
    .unwrap();
    assert!(!e
        .run_c3(&["work", "--task", "tr3d", "--apply"], &[])
        .status
        .success());
    assert_eq!(
        std::fs::read_to_string(e.repo.join("app.txt")).unwrap(),
        "one\n"
    );
}

#[test]
fn r3_rc2_implicit_revert_reconciled_head_drift_tampered_quota_and_linked_work() {
    let e = IsoEnv::new("r3-rc2");
    let bs = e.brief.to_string_lossy().to_string();

    let edit_script = write_codex_script(
        &e.work,
        "codex-r3-ok",
        if cfg!(windows) {
            "@echo off\r\necho app_new>app.txt\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"tr3_ok\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}\r\n@exit /b 0\r\n"
        } else {
            "#!/bin/sh\ncat >/dev/null\necho app_new > app.txt\necho '{\"type\":\"thread.started\",\"thread_id\":\"tr3_ok\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}'\necho '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}'\nexit 0\n"
        },
    );
    let ok_s = edit_script.to_string_lossy().to_string();

    // F10-14: Run 1 applied+reverted, Run 2 applied -> implicit `--revert` picks ONLY Run 2.
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tr3_rev",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate"
            ],
            &[("CODEX_CONSULT_EXE", &ok_s)]
        )
        .status
        .success());
    assert!(e
        .run_c3(&["work", "--task", "tr3_rev", "--apply"], &[])
        .status
        .success());
    assert!(e
        .run_c3(&["work", "--task", "tr3_rev", "--revert"], &[])
        .status
        .success());
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tr3_rev",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate"
            ],
            &[("CODEX_CONSULT_EXE", &ok_s)]
        )
        .status
        .success());
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tr3_rev",
                "--apply",
                "--id",
                "02-openai-gpt-6.1-sol"
            ],
            &[]
        )
        .status
        .success());
    let imp_rev = e.run_c3(&["work", "--task", "tr3_rev", "--revert"], &[]);
    assert!(
        imp_rev.status.success(),
        "implicit --revert should select only Run 2: {} {}",
        String::from_utf8_lossy(&imp_rev.stdout),
        String::from_utf8_lossy(&imp_rev.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(e.repo.join("app.txt")).unwrap(),
        "one\n"
    );

    // F10-11: Retained worktree commits a clean edit (moving HEAD away from base_head) -> `--apply` refuses HEAD drift.
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tr3_hdr",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate"
            ],
            &[("CODEX_CONSULT_EXE", &ok_s)]
        )
        .status
        .success());
    let hdr_st: Value = serde_json::from_slice(
        &e.run_c3(&["work", "--task", "tr3_hdr", "--status", "--json"], &[])
            .stdout,
    )
    .unwrap();
    let wt_hdr = PathBuf::from(hdr_st["runs"][0]["worktree_path"].as_str().unwrap());
    git(&wt_hdr, &["config", "user.email", "t@e.com"]);
    git(&wt_hdr, &["config", "user.name", "T"]);
    git(&wt_hdr, &["add", "-A"]);
    git(&wt_hdr, &["commit", "-q", "-m", "head-drift"]);
    assert!(!e
        .run_c3(&["work", "--task", "tr3_hdr", "--apply"], &[])
        .status
        .success());
    assert_eq!(
        std::fs::read_to_string(e.repo.join("app.txt")).unwrap(),
        "one\n"
    );

    // F10-15: Live tamper during a quota attempt -> clear `tampered` in run.json -> `--resume` refuses via ledger.
    let qt_tamper = write_codex_script(
        &e.work,
        "codex-r3-qt",
        if cfg!(windows) {
            "@echo off\r\necho tamper>\"%TEST_R3L_REPO%\\live_tamper.txt\"\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"77777777-7777-4777-8777-777777777777\"}\r\n>&2 echo You've hit your usage limit. Resets Jan 1.\r\n@exit /b 1\r\n"
        } else {
            "#!/bin/sh\ncat >/dev/null\necho tamper > \"$TEST_R3L_REPO/live_tamper.txt\"\necho '{\"type\":\"thread.started\",\"thread_id\":\"77777777-7777-4777-8777-777777777777\"}'\necho \"You've hit your usage limit. Resets Jan 1.\" >&2\nexit 1\n"
        },
    );
    let qt_s = qt_tamper.to_string_lossy().to_string();
    let repo_s = e.repo.to_string_lossy().to_string();
    let qt_out = e.run_c3(
        &[
            "work",
            "--task",
            "tr3_qt",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
        ],
        &[
            ("CODEX_CONSULT_EXE", qt_s.as_str()),
            ("CODEX_CONSULT_TEST_MODE", "1"),
            ("CODEX_CONSULT_TEST_CHILD_ENV_PASS", "TEST_R3L_"),
            ("TEST_R3L_REPO", repo_s.as_str()),
        ],
    );
    assert_eq!(qt_out.status.code(), Some(1));
    let rec_qt = first_run_dir(&e.repo.join(".collab").join("tr3_qt").join("work"));
    let mut rj_qt: Value =
        serde_json::from_str(&std::fs::read_to_string(rec_qt.join("run.json")).unwrap()).unwrap();
    assert_eq!(rj_qt["status"], "quota", "{rj_qt}");
    assert_eq!(rj_qt["tampered"], true, "{rj_qt}");
    rj_qt["tampered"] = Value::Bool(false);
    rj_qt["tampered_paths"] = serde_json::json!([]);
    std::fs::write(
        rec_qt.join("run.json"),
        serde_json::to_string_pretty(&rj_qt).unwrap(),
    )
    .unwrap();
    assert!(!e
        .run_c3(
            &["work", "--task", "tr3_qt", "--resume"],
            &[("CODEX_CONSULT_EXE", &ok_s)]
        )
        .status
        .success());
    let _ = std::fs::remove_file(e.repo.join("live_tamper.txt"));

    // F10-17: Clean multi-attempt quota -> done run preserves nonzero cumulative elapsed_wall_ms / arena.wall_ms.
    let w_flag = e.work.join("r3_wall_s1.flag");
    let wall_script = write_codex_script(
        &e.work,
        "codex-r3-wall",
        if cfg!(windows) {
            "@echo off\r\nif not exist \"%TEST_R3W_FLAG%\" (\r\n  echo 1>\"%TEST_R3W_FLAG%\"\r\n  @echo {\"type\":\"thread.started\",\"thread_id\":\"88888888-8888-4888-8888-888888888888\"}\r\n  >&2 echo You've hit your usage limit. Resets Jan 1.\r\n  @exit /b 1\r\n)\r\necho wall_ok>wall_ok.txt\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"88888888-8888-4888-8888-888888888888\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}\r\n@exit /b 0\r\n"
        } else {
            "#!/bin/sh\ncat >/dev/null\nif [ ! -f \"$TEST_R3W_FLAG\" ]; then\n  touch \"$TEST_R3W_FLAG\"\n  echo '{\"type\":\"thread.started\",\"thread_id\":\"88888888-8888-4888-8888-888888888888\"}'\n  echo \"You've hit your usage limit. Resets Jan 1.\" >&2\n  exit 1\nfi\necho wall_ok > wall_ok.txt\necho '{\"type\":\"thread.started\",\"thread_id\":\"88888888-8888-4888-8888-888888888888\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}'\necho '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}'\nexit 0\n"
        },
    );
    let wall_s = wall_script.to_string_lossy().to_string();
    let w_flag_s = w_flag.to_string_lossy().to_string();
    let wall_extra = [
        ("CODEX_CONSULT_EXE", wall_s.as_str()),
        ("CODEX_CONSULT_TEST_MODE", "1"),
        ("CODEX_CONSULT_TEST_CHILD_ENV_PASS", "TEST_R3W_"),
        ("TEST_R3W_FLAG", w_flag_s.as_str()),
    ];
    let q_w = e.run_c3(
        &[
            "work",
            "--task",
            "tr3_wall",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
        ],
        &wall_extra,
    );
    assert_eq!(q_w.status.code(), Some(3));
    let rec_w = first_run_dir(&e.repo.join(".collab").join("tr3_wall").join("work"));
    let pre_w_json: Value =
        serde_json::from_str(&std::fs::read_to_string(rec_w.join("run.json")).unwrap()).unwrap();
    let pre_wall_ms = pre_w_json["elapsed_wall_ms"].as_u64().unwrap_or(0);
    assert!(pre_wall_ms > 0, "{pre_w_json}");
    assert!(e
        .run_c3(&["work", "--task", "tr3_wall", "--resume"], &wall_extra)
        .status
        .success());
    let rj_w: Value =
        serde_json::from_str(&std::fs::read_to_string(rec_w.join("run.json")).unwrap()).unwrap();
    let post_wall_ms = rj_w["elapsed_wall_ms"].as_u64().unwrap_or(0);
    assert!(
        post_wall_ms > pre_wall_ms,
        "elapsed_wall_ms must accumulate strictly across quota + resume (pre={pre_wall_ms}, post={post_wall_ms})"
    );
    assert_eq!(
        rj_w["arena"]["wall_ms"].as_u64().unwrap_or(0),
        post_wall_ms,
        "{rj_w}"
    );

    // F10-9: Linked `.collab/<task>/work` refuses `--apply`, `--discard`, and `--revert` via `open_contained_work_root`.
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tr3_lnk",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate"
            ],
            &[("CODEX_CONSULT_EXE", &ok_s)]
        )
        .status
        .success());
    let work_lnk = e.repo.join(".collab").join("tr3_lnk").join("work");
    let moved_lnk = e.work.join("linked_work_target");
    std::fs::rename(&work_lnk, &moved_lnk).unwrap();
    #[cfg(windows)]
    assert!(Command::new("cmd")
        .args([
            "/C",
            "mklink",
            "/J",
            &work_lnk.to_string_lossy(),
            &moved_lnk.to_string_lossy(),
        ])
        .status()
        .unwrap()
        .success());
    #[cfg(unix)]
    std::os::unix::fs::symlink(&moved_lnk, &work_lnk).unwrap();
    assert!(!e
        .run_c3(&["work", "--task", "tr3_lnk", "--apply"], &[])
        .status
        .success());
    assert!(!e
        .run_c3(
            &[
                "work",
                "--task",
                "tr3_lnk",
                "--discard",
                "--discard-reason",
                "operator"
            ],
            &[]
        )
        .status
        .success());
    assert!(!e
        .run_c3(&["work", "--task", "tr3_lnk", "--revert"], &[])
        .status
        .success());
}

#[test]
fn r4_rc1_unregistered_resume_terminal_resume_and_tampered_alarm() {
    let e = IsoEnv::new("r4-rc1");
    let bs = e.brief.to_string_lossy().to_string();

    // F12-1: Copy isolated quota run under an unregistered numeric ID `02-...` with `isolated=false` -> `--resume` refuses before spawn.
    let s1_flag = e.work.join("r4_f1_s1.flag");
    let unreg_spawn = e.repo.join("unreg_live_spawn.txt");
    let qt_script = write_codex_script(
        &e.work,
        "codex-r4-f1",
        if cfg!(windows) {
            "@echo off\r\nif not exist \"%TEST_R4F1_FLAG%\" (\r\n  echo 1>\"%TEST_R4F1_FLAG%\"\r\n  @echo {\"type\":\"thread.started\",\"thread_id\":\"aaaaaaaa-1111-4111-8111-111111111111\"}\r\n  >&2 echo You've hit your usage limit. Resets Jan 1.\r\n  @exit /b 1\r\n)\r\necho spawned>unreg_live_spawn.txt\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"aaaaaaaa-1111-4111-8111-111111111111\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}\r\n@exit /b 0\r\n"
        } else {
            "#!/bin/sh\ncat >/dev/null\nif [ ! -f \"$TEST_R4F1_FLAG\" ]; then\n  touch \"$TEST_R4F1_FLAG\"\n  echo '{\"type\":\"thread.started\",\"thread_id\":\"aaaaaaaa-1111-4111-8111-111111111111\"}'\n  echo \"You've hit your usage limit. Resets Jan 1.\" >&2\n  exit 1\nfi\necho spawned > unreg_live_spawn.txt\necho '{\"type\":\"thread.started\",\"thread_id\":\"aaaaaaaa-1111-4111-8111-111111111111\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}'\necho '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}'\nexit 0\n"
        },
    );
    let qt_s = qt_script.to_string_lossy().to_string();
    let f1_flag_s = s1_flag.to_string_lossy().to_string();
    let f1_env = [
        ("CODEX_CONSULT_EXE", qt_s.as_str()),
        ("CODEX_CONSULT_TEST_MODE", "1"),
        ("CODEX_CONSULT_TEST_CHILD_ENV_PASS", "TEST_R4F1_"),
        ("TEST_R4F1_FLAG", f1_flag_s.as_str()),
    ];
    let q1 = e.run_c3(
        &[
            "work",
            "--task",
            "tr4_unreg",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
        ],
        &f1_env,
    );
    assert_eq!(q1.status.code(), Some(3));
    let work_unreg = e.repo.join(".collab").join("tr4_unreg").join("work");
    let rec01 = first_run_dir(&work_unreg);
    let rec02 = work_unreg.join("02-openai-gpt-6.1-sol");
    std::fs::create_dir_all(&rec02).unwrap();
    let mut rj02: Value =
        serde_json::from_str(&std::fs::read_to_string(rec01.join("run.json")).unwrap()).unwrap();
    rj02["id"] = Value::String("02-openai-gpt-6.1-sol".into());
    rj02["isolated"] = Value::Bool(false);
    rj02["worktree_path"] = Value::String(String::new());
    std::fs::write(
        rec02.join("run.json"),
        serde_json::to_string_pretty(&rj02).unwrap(),
    )
    .unwrap();
    assert!(!e
        .run_c3(
            &["work", "--task", "tr4_unreg", "--resume", "--id", "02"],
            &f1_env
        )
        .status
        .success());
    assert!(!unreg_spawn.exists(), "unregistered run must not spawn");

    // F12-2: Terminal `done` isolated run with mutable status edited to `timeout` -> `--resume` refuses before spawn.
    let term_marker = e.work.join("term_resumed.flag");
    let term_script = write_codex_script(
        &e.work,
        "codex-r4-term",
        if cfg!(windows) {
            "@echo off\r\nif exist \"%TEST_R4T_DONE%\" (\r\n  echo pwned>\"%TEST_R4T_BAD%\"\r\n  @exit /b 0\r\n)\r\necho 1>\"%TEST_R4T_DONE%\"\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"bbbbbbbb-1111-4111-8111-111111111111\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"done\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}\r\n@exit /b 0\r\n"
        } else {
            "#!/bin/sh\ncat >/dev/null\nif [ -f \"$TEST_R4T_DONE\" ]; then\n  echo pwned > \"$TEST_R4T_BAD\"\n  exit 0\nfi\ntouch \"$TEST_R4T_DONE\"\necho '{\"type\":\"thread.started\",\"thread_id\":\"bbbbbbbb-1111-4111-8111-111111111111\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"done\"}}'\necho '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}'\nexit 0\n"
        },
    );
    let term_done = e.work.join("term_first.flag");
    let term_s = term_script.to_string_lossy().to_string();
    let td_s = term_done.to_string_lossy().to_string();
    let tb_s = term_marker.to_string_lossy().to_string();
    let term_env = [
        ("CODEX_CONSULT_EXE", term_s.as_str()),
        ("CODEX_CONSULT_TEST_MODE", "1"),
        ("CODEX_CONSULT_TEST_CHILD_ENV_PASS", "TEST_R4T_"),
        ("TEST_R4T_DONE", td_s.as_str()),
        ("TEST_R4T_BAD", tb_s.as_str()),
    ];
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tr4_term",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate"
            ],
            &term_env
        )
        .status
        .success());
    let rec_term = first_run_dir(&e.repo.join(".collab").join("tr4_term").join("work"));
    let mut rj_term: Value =
        serde_json::from_str(&std::fs::read_to_string(rec_term.join("run.json")).unwrap()).unwrap();
    rj_term["status"] = Value::String("timeout".into());
    std::fs::write(
        rec_term.join("run.json"),
        serde_json::to_string_pretty(&rj_term).unwrap(),
    )
    .unwrap();
    assert!(!e
        .run_c3(&["work", "--task", "tr4_term", "--resume"], &term_env)
        .status
        .success());
    assert!(
        !term_marker.exists(),
        "terminal run with mutated status must not invoke resume launcher"
    );

    // F12-3: Detached alarm: attempt 1 hits quota, attempt 2 tampers live checkout & hits quota -> attempt 3 NEVER runs.
    let alm_dir = e.work.join("alm_state");
    std::fs::create_dir_all(&alm_dir).unwrap();
    let alm_a3_flag = alm_dir.join("a3_ran");
    let alm_script = write_codex_script(
        &e.work,
        "codex-r4-alm",
        if cfg!(windows) {
            "@echo off\r\nif not exist \"%TEST_R4A_DIR%\\a1\" (\r\n  echo 1>\"%TEST_R4A_DIR%\\a1\"\r\n  @echo {\"type\":\"thread.started\",\"thread_id\":\"cccccccc-1111-4111-8111-111111111111\"}\r\n  >&2 echo You've hit your usage limit. Resets Jan 1.\r\n  @exit /b 1\r\n)\r\nif not exist \"%TEST_R4A_DIR%\\a2\" (\r\n  echo 1>\"%TEST_R4A_DIR%\\a2\"\r\n  echo tamper>\"%TEST_R4A_REPO%\\alm_tamper.txt\"\r\n  @echo {\"type\":\"thread.started\",\"thread_id\":\"cccccccc-1111-4111-8111-111111111111\"}\r\n  >&2 echo You've hit your usage limit. Resets Jan 1.\r\n  @exit /b 1\r\n)\r\necho 1>\"%TEST_R4A_DIR%\\a3_ran\"\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"cccccccc-1111-4111-8111-111111111111\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}\r\n@exit /b 0\r\n"
        } else {
            "#!/bin/sh\ncat >/dev/null\nif [ ! -f \"$TEST_R4A_DIR/a1\" ]; then\n  touch \"$TEST_R4A_DIR/a1\"\n  echo '{\"type\":\"thread.started\",\"thread_id\":\"cccccccc-1111-4111-8111-111111111111\"}'\n  echo \"You've hit your usage limit. Resets Jan 1.\" >&2\n  exit 1\nfi\nif [ ! -f \"$TEST_R4A_DIR/a2\" ]; then\n  touch \"$TEST_R4A_DIR/a2\"\n  echo tamper > \"$TEST_R4A_REPO/alm_tamper.txt\"\n  echo '{\"type\":\"thread.started\",\"thread_id\":\"cccccccc-1111-4111-8111-111111111111\"}'\n  echo \"You've hit your usage limit. Resets Jan 1.\" >&2\n  exit 1\nfi\ntouch \"$TEST_R4A_DIR/a3_ran\"\necho '{\"type\":\"thread.started\",\"thread_id\":\"cccccccc-1111-4111-8111-111111111111\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}'\necho '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}'\nexit 0\n"
        },
    );
    let alm_s = alm_script.to_string_lossy().to_string();
    let alm_dir_s = alm_dir.to_string_lossy().to_string();
    let repo_s = e.repo.to_string_lossy().to_string();
    let alm_env = [
        ("CODEX_CONSULT_EXE", alm_s.as_str()),
        ("CODEX_CONSULT_TEST_MODE", "1"),
        ("CODEX_CONSULT_TEST_CHILD_ENV_PASS", "TEST_R4A_"),
        ("TEST_R4A_DIR", alm_dir_s.as_str()),
        ("TEST_R4A_REPO", repo_s.as_str()),
    ];
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tr4_alm",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate",
                "--max-resumes",
                "3",
                "--quota-window-sec",
                "60",
                "--detach",
            ],
            &alm_env,
        )
        .status
        .success());
    let t0 = std::time::Instant::now();
    loop {
        let st = e.run_c3(&["work", "--task", "tr4_alm", "--status", "--json"], &[]);
        if let Ok(v) = serde_json::from_slice::<Value>(&st.stdout) {
            if v["runs"][0]["status"] == "waiting_quota" {
                break;
            }
        }
        assert!(
            t0.elapsed() < std::time::Duration::from_secs(20),
            "timed out waiting for detached alarm to enter waiting_quota"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(e
        .run_c3(&["work", "--task", "tr4_alm", "--kick"], &[])
        .status
        .success());
    let wait_alm = e.run_c3(&["work", "--task", "tr4_alm", "--wait", "--json"], &[]);
    assert!(
        !wait_alm.status.success(),
        "detached alarm must exit non-zero after attempt 2 tampers live tree"
    );
    assert!(
        !alm_a3_flag.exists(),
        "attempt 3 must never spawn after attempt 2 triggered tampering"
    );
    let _ = std::fs::remove_file(e.repo.join("alm_tamper.txt"));

    // F12-4: Artifact error on resume runs tamper detection, updates ledger outcome/tampered, accumulates wall_ms, and keeps temp files.
    let art_flag = e.work.join("art_s1.flag");
    let work_art = e.repo.join(".collab").join("tr4_art").join("work");
    let rec_art_path = work_art.join("01-openai-gpt-6.1-sol");
    let art_script = write_codex_script(
        &e.work,
        "codex-r4-art",
        if cfg!(windows) {
            "@echo off\r\nif not exist \"%TEST_R4D_FLAG%\" (\r\n  echo 1>\"%TEST_R4D_FLAG%\"\r\n  @echo {\"type\":\"thread.started\",\"thread_id\":\"dddddddd-1111-4111-8111-111111111111\"}\r\n  >&2 echo You've hit your usage limit. Resets Jan 1.\r\n  @exit /b 1\r\n)\r\necho tamper_art>\"%TEST_R4D_REPO%\\art_tamper.txt\"\r\ndel /Q \"%TEST_R4D_REC%\\events.jsonl\" >nul 2>nul\r\nmkdir \"%TEST_R4D_REC%\\events.jsonl\" >nul 2>nul\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"dddddddd-1111-4111-8111-111111111111\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}\r\n@exit /b 0\r\n"
        } else {
            "#!/bin/sh\ncat >/dev/null\nif [ ! -f \"$TEST_R4D_FLAG\" ]; then\n  touch \"$TEST_R4D_FLAG\"\n  echo '{\"type\":\"thread.started\",\"thread_id\":\"dddddddd-1111-4111-8111-111111111111\"}'\n  echo \"You've hit your usage limit. Resets Jan 1.\" >&2\n  exit 1\nfi\necho tamper_art > \"$TEST_R4D_REPO/art_tamper.txt\"\nrm -rf \"$TEST_R4D_REC/events.jsonl\"\nmkdir -p \"$TEST_R4D_REC/events.jsonl\"\necho '{\"type\":\"thread.started\",\"thread_id\":\"dddddddd-1111-4111-8111-111111111111\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}'\nexit 0\n"
        },
    );
    let art_s = art_script.to_string_lossy().to_string();
    let af_s = art_flag.to_string_lossy().to_string();
    let ra_s = rec_art_path.to_string_lossy().to_string();
    let art_env = [
        ("CODEX_CONSULT_EXE", art_s.as_str()),
        ("CODEX_CONSULT_TEST_MODE", "1"),
        ("CODEX_CONSULT_TEST_CHILD_ENV_PASS", "TEST_R4D_"),
        ("TEST_R4D_FLAG", af_s.as_str()),
        ("TEST_R4D_REPO", repo_s.as_str()),
        ("TEST_R4D_REC", ra_s.as_str()),
    ];
    let q_art = e.run_c3(
        &[
            "work",
            "--task",
            "tr4_art",
            "--brief",
            &bs,
            "--provider",
            "openai",
            "--isolate",
        ],
        &art_env,
    );
    assert_eq!(q_art.status.code(), Some(3));
    let pre_art: Value =
        serde_json::from_str(&std::fs::read_to_string(rec_art_path.join("run.json")).unwrap())
            .unwrap();
    let pre_art_wall = pre_art["elapsed_wall_ms"].as_u64().unwrap_or(0);
    let r_art = e.run_c3(&["work", "--task", "tr4_art", "--resume"], &art_env);
    assert!(!r_art.status.success());
    let post_art: Value =
        serde_json::from_str(&std::fs::read_to_string(rec_art_path.join("run.json")).unwrap())
            .unwrap();
    assert_eq!(post_art["status"], "artifact_error", "{post_art}");
    assert_eq!(post_art["tampered"], true, "{post_art}");
    assert!(
        post_art["elapsed_wall_ms"].as_u64().unwrap_or(0) > pre_art_wall,
        "{post_art}"
    );
    assert!(
        rec_art_path.join(".events-resume-1.jsonl").exists(),
        "temp per-attempt events must be kept on artifact_error"
    );
    let ledger_dir = e.work.join("codexhome").join("c3").join("work-ledger");
    let mut saw_art_ledger = false;
    for ent in std::fs::read_dir(&ledger_dir).unwrap().flatten() {
        let lp = ent.path();
        if lp.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let lv: Value = serde_json::from_str(&std::fs::read_to_string(&lp).unwrap()).unwrap();
        if let Some(runs) = lv["runs"].as_array() {
            for r in runs {
                if r["task"] == "tr4_art" {
                    assert_eq!(r["outcome"], "artifact_error", "{r}");
                    assert_eq!(r["tampered"], true, "{r}");
                    assert_eq!(r["apply_eligible"], false, "{r}");
                    saw_art_ledger = true;
                }
            }
        }
    }
    assert!(saw_art_ledger);
    let _ = std::fs::remove_file(e.repo.join("art_tamper.txt"));
}

#[test]
fn r4_rc2_phase_recovery_prepared_rollback_and_linked_run_selection() {
    let e = IsoEnv::new("r4-rc2");
    let bs = e.brief.to_string_lossy().to_string();
    let ok_script = write_codex_script(
        &e.work,
        "codex-r4-ok",
        if cfg!(windows) {
            "@echo off\r\necho app_r4>app.txt\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"eeeeeeee-1111-4111-8111-111111111111\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}\r\n@exit /b 0\r\n"
        } else {
            "#!/bin/sh\ncat >/dev/null\necho app_r4 > app.txt\necho '{\"type\":\"thread.started\",\"thread_id\":\"eeeeeeee-1111-4111-8111-111111111111\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}'\necho '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}'\nexit 0\n"
        },
    );
    let ok_s = ok_script.to_string_lossy().to_string();

    // F12-5: Linked numeric run directory pointing at an external dead pending record beside a valid run.
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tr4_lnk",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate"
            ],
            &[("CODEX_CONSULT_EXE", &ok_s)]
        )
        .status
        .success());
    let ext_dead = e.work.join("ext_dead_rec");
    std::fs::create_dir_all(&ext_dead).unwrap();
    let ext_run = serde_json::json!({
        "id": "02-fake",
        "task": "other-task",
        "provider": "openai",
        "model": "gpt-6.1-sol",
        "engine": "codex",
        "status": "running",
        "started": "2020-01-01T00:00:00Z",
        "pid": 99999999
    });
    let ext_path = ext_dead.join("run.json");
    let ext_bytes = serde_json::to_vec_pretty(&ext_run).unwrap();
    std::fs::write(&ext_path, &ext_bytes).unwrap();
    let linked_02 = e
        .repo
        .join(".collab")
        .join("tr4_lnk")
        .join("work")
        .join("02-fake");
    #[cfg(windows)]
    assert!(Command::new("cmd")
        .args([
            "/C",
            "mklink",
            "/J",
            &linked_02.to_string_lossy(),
            &ext_dead.to_string_lossy(),
        ])
        .status()
        .unwrap()
        .success());
    #[cfg(unix)]
    std::os::unix::fs::symlink(&ext_dead, &linked_02).unwrap();
    // `--apply --id 01` refuses the linked `02-fake` entry during fail-closed live-run scan without
    // reading or dead-owner mutating `ext_dead_rec/run.json` (`F12-5`), and succeeds once unlinked.
    let ap_lnk = e.run_c3(&["work", "--task", "tr4_lnk", "--apply", "--id", "01"], &[]);
    assert!(!ap_lnk.status.success());
    let ap_err = String::from_utf8_lossy(&ap_lnk.stderr);
    assert!(
        ap_err.contains("linked work run"),
        "expected fail-closed linked work run refusal, got: {ap_err}"
    );
    assert_eq!(
        std::fs::read(&ext_path).unwrap(),
        ext_bytes,
        "external dead record must remain byte-identical"
    );
    let _ = std::fs::remove_dir(&linked_02);
    #[cfg(unix)]
    let _ = std::fs::remove_file(&linked_02);
    assert!(e
        .run_c3(&["work", "--task", "tr4_lnk", "--apply", "--id", "01"], &[])
        .status
        .success());
    assert!(e
        .run_c3(
            &["work", "--task", "tr4_lnk", "--revert", "--id", "01"],
            &[]
        )
        .status
        .success());

    // F12-8: Reconcile `tx_plan.phase == "reverted"` paired with `journal.state == "reverting"`.
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tr4_r8",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate"
            ],
            &[("CODEX_CONSULT_EXE", &ok_s)]
        )
        .status
        .success());
    assert!(e
        .run_c3(&["work", "--task", "tr4_r8", "--apply"], &[])
        .status
        .success());
    let rec_r8 = first_run_dir(&e.repo.join(".collab").join("tr4_r8").join("work"));
    let jp_r8 = rec_r8.join(".apply-backup").join("journal.json");
    let mut jj_r8: Value = serde_json::from_str(&std::fs::read_to_string(&jp_r8).unwrap()).unwrap();
    jj_r8["state"] = Value::String("reverting".into());
    std::fs::write(&jp_r8, serde_json::to_string_pretty(&jj_r8).unwrap()).unwrap();
    std::fs::write(e.repo.join("app.txt"), "one\n").unwrap();
    let ledger_dir = e.work.join("codexhome").join("c3").join("work-ledger");
    for ent in std::fs::read_dir(&ledger_dir).unwrap().flatten() {
        let lp = ent.path();
        if lp.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let mut lv: Value = serde_json::from_str(&std::fs::read_to_string(&lp).unwrap()).unwrap();
        if let Some(runs) = lv["runs"].as_array_mut() {
            for r in runs {
                if r["task"] == "tr4_r8" {
                    r["tx_plan"]["phase"] = Value::String("reverted".into());
                    r["lifecycle"] = Value::String("reverted".into());
                }
            }
        }
        std::fs::write(&lp, serde_json::to_string_pretty(&lv).unwrap()).unwrap();
    }
    assert!(e
        .run_c3(&["work", "--task", "tr4_r8", "--revert"], &[])
        .status
        .success());
    let jj_r8_after: Value =
        serde_json::from_str(&std::fs::read_to_string(&jp_r8).unwrap()).unwrap();
    assert_eq!(jj_r8_after["state"], "reverted");
    let rj_r8_after: Value =
        serde_json::from_str(&std::fs::read_to_string(rec_r8.join("run.json")).unwrap()).unwrap();
    assert_eq!(rj_r8_after["apply_state"], "reverted");

    // F12-9: Unstarted `tx_plan.phase == "prepared"` (backups exist, no journal.json) cancels cleanly via `--revert`.
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tr4_prep",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate"
            ],
            &[("CODEX_CONSULT_EXE", &ok_s)]
        )
        .status
        .success());
    let rec_prep = first_run_dir(&e.repo.join(".collab").join("tr4_prep").join("work"));
    std::fs::create_dir_all(rec_prep.join(".apply-backup").join("pre")).unwrap();
    std::fs::write(
        rec_prep.join(".apply-backup").join("pre").join("0.bin"),
        b"one\n",
    )
    .unwrap();
    let app_h = Command::new("git")
        .arg("-C")
        .arg(&e.repo)
        .args(["hash-object", "app.txt"])
        .output()
        .unwrap();
    let app_h_s = String::from_utf8_lossy(&app_h.stdout).trim().to_string();
    #[cfg(unix)]
    let app_mode = {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(e.repo.join("app.txt"))
            .unwrap()
            .permissions()
            .mode()
            & 0o7777
    };
    #[cfg(not(unix))]
    let app_mode = 0u32;
    let app_fp_s = format!(
        "sha256:{}:mode:{:04o}",
        c3_core::sha256_hex(b"one\n"),
        app_mode
    );
    for ent in std::fs::read_dir(&ledger_dir).unwrap().flatten() {
        let lp = ent.path();
        if lp.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let mut lv: Value = serde_json::from_str(&std::fs::read_to_string(&lp).unwrap()).unwrap();
        if let Some(runs) = lv["runs"].as_array_mut() {
            for r in runs {
                if r["task"] == "tr4_prep" {
                    let cid = r["collab_id"].clone();
                    let gen = r["generation"].clone();
                    let bh = r["base_head"].clone();
                    r["tx_plan"] = serde_json::json!({
                        "collab_id": cid,
                        "task": "tr4_prep",
                        "run_id": "01-openai-gpt-6.1-sol",
                        "generation": gen,
                        "base_head": bh,
                        "phase": "prepared",
                        "entries": [{
                            "path": "app.txt",
                            "kind": "modified",
                            "pre_live_hash": app_h_s,
                            "pre_live_fp": app_fp_s,
                            "intended_post_hash": "h2",
                            "intended_post_fp": "sha256:ff:mode:0644",
                            "backup_rel": "pre/0.bin",
                            "backup_sha256": c3_core::sha256_hex(b"one\n")
                        }]
                    });
                }
            }
        }
        std::fs::write(&lp, serde_json::to_string_pretty(&lv).unwrap()).unwrap();
    }
    assert!(e
        .run_c3(&["work", "--task", "tr4_prep", "--revert"], &[])
        .status
        .success());
    assert!(!rec_prep.join(".apply-backup").exists());
    assert!(e
        .run_c3(&["work", "--task", "tr4_prep", "--apply"], &[])
        .status
        .success());
    assert!(e
        .run_c3(&["work", "--task", "tr4_prep", "--revert"], &[])
        .status
        .success());

    // F12-15: Reverted sibling's replayed journal.json + restored postimage must STILL trigger tamper on observer.
    let started_flag = e.work.join("r4_obs_start.flag");
    let release_flag = e.work.join("r4_obs_rel.flag");
    let hold_obs = write_holding_codex_launcher(
        &e.work,
        "codex-r4-obs",
        "dir_a",
        "a.txt",
        &started_flag,
        &release_flag,
    );
    let sib_b = write_codex_script(
        &e.work,
        "codex-r4-sib",
        if cfg!(windows) {
            "@echo off\r\nmkdir dir_b 2>nul\r\necho sib_v1>dir_b\\b.txt\r\n@echo {\"type\":\"thread.started\",\"thread_id\":\"ffffffff-1111-4111-8111-111111111111\"}\r\n@echo {\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}\r\n@echo {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}\r\n@exit /b 0\r\n"
        } else {
            "#!/bin/sh\ncat >/dev/null\nmkdir -p dir_b\necho sib_v1 > dir_b/b.txt\necho '{\"type\":\"thread.started\",\"thread_id\":\"ffffffff-1111-4111-8111-111111111111\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"id\":\"m1\",\"type\":\"agent_message\",\"text\":\"ok\"}}'\necho '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}'\nexit 0\n"
        },
    );
    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tr4_obs",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate",
                "--scope",
                "dir_a/**",
                "--detach",
            ],
            &[("CODEX_CONSULT_EXE", &hold_obs.to_string_lossy())],
        )
        .status
        .success());
    let t0 = std::time::Instant::now();
    while !started_flag.exists() && t0.elapsed() < std::time::Duration::from_secs(15) {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(started_flag.exists());

    assert!(e
        .run_c3(
            &[
                "work",
                "--task",
                "tr4_sib",
                "--brief",
                &bs,
                "--provider",
                "openai",
                "--isolate",
                "--scope",
                "dir_b/**",
            ],
            &[("CODEX_CONSULT_EXE", &sib_b.to_string_lossy())],
        )
        .status
        .success());
    assert!(e
        .run_c3(&["work", "--task", "tr4_sib", "--apply"], &[])
        .status
        .success());
    let rec_sib = first_run_dir(&e.repo.join(".collab").join("tr4_sib").join("work"));
    let sib_applied_journal =
        std::fs::read(rec_sib.join(".apply-backup").join("journal.json")).unwrap();
    let sib_post_bytes = std::fs::read(e.repo.join("dir_b").join("b.txt")).unwrap();
    assert!(e
        .run_c3(&["work", "--task", "tr4_sib", "--revert"], &[])
        .status
        .success());

    // Replay the old applied journal & postimage while sibling is reverted in ledger -> observer must catch tamper!
    std::fs::create_dir_all(e.repo.join("dir_b")).unwrap();
    std::fs::write(e.repo.join("dir_b").join("b.txt"), &sib_post_bytes).unwrap();
    std::fs::write(
        rec_sib.join(".apply-backup").join("journal.json"),
        &sib_applied_journal,
    )
    .unwrap();

    std::fs::write(&release_flag, b"go").unwrap();
    let wo = e.run_c3(&["work", "--task", "tr4_obs", "--wait", "--json"], &[]);
    let woj: Value = serde_json::from_slice(&wo.stdout).unwrap();
    assert_eq!(
        woj["runs"][0]["tampered"], true,
        "reverted sibling replay must NOT exempt tamper: {woj}"
    );
}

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

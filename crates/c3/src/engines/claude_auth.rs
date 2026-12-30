//! The `claude` engine's credential side (plugin 0.6.0, wave 29 / 29b): THE child environment of
//! every claude process (an ALLOW list; D2/D3), the launcher probes run in it
//! (`Invoke-ClaudeProbe`: `claude auth status`, `claude --version`), the sign-in check
//! (`Get-ClaudeSignIn`, its facts cached per launcher and auth - `$script:ClaudeSignInCache`), the
//! local check no ledger evidence replaces (`Test-ClaudeLocalCredential`), the engine's credential
//! for the preflight and the listing (`Get-EngineCredential`), the harness string
//! (`Get-ClaudeHarness`) and the launch check (`Get-ClaudeLaunchProblem`). The turn itself is
//! [`super::claude`]. (Wave 4g) The `--version` probe of an endpoint entry runs in the endpoint
//! turn's environment minus its token ([`probe_env`], F32-1); the transcript guard derives the
//! projects directory from the child's environment as Claude Code does and refuses when it cannot
//! ([`projects_directory`], F32-2).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use c3_core::claude::{ChildEnv, ClaudeEndpoint, CLAUDE_AUTH_MODES};
use c3_core::credential::CredentialResult;

fn one_line(s: &str) -> String {
    c3_core::one_line(s)
}

fn re(pat: &str) -> regex::Regex {
    regex::Regex::new(pat).expect("a valid built-in regex")
}

// --------------------------------------------------------------------------- the child environment

/// This process's variables (the ones with a Unicode name and value) and the test pass prefix
/// (`CODEX_CONSULT_TEST_CHILD_ENV_PASS`, test mode only) - the inputs of every child environment.
fn parent_vars() -> (Vec<(String, String)>, String) {
    let vars: Vec<(String, String)> = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect();
    let pass = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_CHILD_ENV_PASS")
        .map(|v| c3_core::claude::valid_pass_prefix(&v))
        .unwrap_or_default();
    (vars, pass)
}

/// THE child environment of a claude process for `auth` (this process's environment, the test
/// hook `CODEX_CONSULT_TEST_CHILD_ENV_PASS` in test mode, the endpoint's token read NOW).
pub fn child_env(auth: &str, endpoint: Option<&ClaudeEndpoint>) -> ChildEnv {
    let (vars, pass) = parent_vars();
    let token = if auth == "endpoint" {
        endpoint
            .and_then(|ep| std::env::var(&ep.env_key).ok())
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_default()
    } else {
        String::new()
    };
    c3_core::claude::child_environment(&vars, auth, endpoint, &pass, cfg!(windows), &token)
}

/// (wave 4g, F32-1) The environment of a launcher's `--version` probe for an entry of `auth`
/// ([`c3_core::claude::probe_environment`]): auth endpoint - the endpoint turn's child environment
/// without its token (`ANTHROPIC_BASE_URL` and `API_TIMEOUT_MS` as the turn gets them, no
/// `ANTHROPIC_AUTH_TOKEN`; the token variable is not even read); every other auth - auth
/// subscription's, as the plugin's harness probe.
pub fn probe_env(auth: &str, endpoint: Option<&ClaudeEndpoint>) -> ChildEnv {
    let (vars, pass) = parent_vars();
    c3_core::claude::probe_environment(&vars, auth, endpoint, &pass, cfg!(windows))
}

/// A launcher probe's result (`Invoke-ClaudeProbe`).
#[derive(Debug, Clone, Default)]
pub struct Probe {
    pub started: bool,
    pub why: String,
    pub exit: i32,
    pub timed_out: bool,
    pub out: String,
    pub err: String,
    /// (0.2.6) After a timeout: what was still running, read BEFORE the kill - the names and pids
    /// of the launcher's process and its descendants - and what it had printed (one line, cut).
    /// `""` otherwise, and when the process table could not be read.
    pub hung: String,
}

/// (0.2.6) The launcher's process and its descendants as `name pid, name pid ...` from one read of
/// the process table (`""` when it cannot be read): names and pids only, never a command line.
fn hung_tree(root: u32) -> String {
    let Ok(table) = crate::liveness::proc::enumerate_processes_checked() else {
        return String::new();
    };
    let mut pids = vec![root];
    pids.extend(crate::liveness::proc::descendants_in(&table, root));
    pids.iter()
        .filter_map(|pid| table.iter().find(|p| p.pid == *pid))
        .map(|p| format!("{} {}", p.name, p.pid))
        .collect::<Vec<_>>()
        .join(", ")
}

/// How long a probe's readers get once its process has ended: something it started may still hold a
/// pipe, and must not hang the caller. What was read until then is the output; the reader of a held
/// pipe is left behind and ends with the pipe, or with this process.
const READERS_WAIT: Duration = Duration::from_secs(5);

/// The two readers of a probe's output, each copying what it reads into `sink`.
struct Readers {
    out: std::thread::JoinHandle<Vec<u8>>,
    err: std::thread::JoinHandle<Vec<u8>>,
    sink: crate::bounded::OutputSink,
}

impl Readers {
    fn start(
        out: impl std::io::Read + Send + 'static,
        err: impl std::io::Read + Send + 'static,
    ) -> Readers {
        use crate::bounded::read_copying;
        let sink = crate::bounded::OutputSink::default();
        let (a, b) = (sink.clone(), sink.clone());
        Readers {
            out: std::thread::spawn(move || read_copying(out, Some((a, false)))),
            err: std::thread::spawn(move || read_copying(err, Some((b, true)))),
            sink,
        }
    }

    /// Stdout and stderr: whole when the readers end within `limit`, else what they have read so
    /// far (its last 64 KiB).
    fn finish(self, limit: Duration) -> (String, String) {
        let until = Instant::now() + limit;
        while Instant::now() < until && !(self.out.is_finished() && self.err.is_finished()) {
            std::thread::sleep(Duration::from_millis(10));
        }
        let so_far = {
            let g = self.sink.lock().unwrap_or_else(|e| e.into_inner());
            (g.0.clone(), g.1.clone())
        };
        let take = |h: std::thread::JoinHandle<Vec<u8>>, so_far: Vec<u8>| {
            let all = if h.is_finished() {
                h.join().unwrap_or(so_far)
            } else {
                so_far
            };
            String::from_utf8_lossy(&all).to_string()
        };
        (take(self.out, so_far.0), take(self.err, so_far.1))
    }
}

/// (0.2.6) What a killed probe had printed, as one short line; its readers get two seconds.
fn printed_so_far(readers: Readers) -> String {
    let (out, err) = readers.finish(Duration::from_secs(2));
    let line = one_line(format!("{out} {err}").trim());
    line.chars().take(160).collect()
}

/// (0.2.6) The note of a probe that ran into its limit: `still running: <tree>; printed: <text>`
/// with either half left out when it is unknown or empty (`""` when both are).
fn hung_note(tree: &str, printed: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !tree.is_empty() {
        parts.push(format!("still running: {tree}"));
    }
    parts.push(if printed.is_empty() {
        "printed nothing".to_string()
    } else {
        format!("printed: {printed}")
    });
    if tree.is_empty() && printed.is_empty() {
        return String::new();
    }
    parts.join("; ")
}

/// `Invoke-ClaudeProbe`: `<launcher> <args>` in the child environment of `auth` (D3), nothing on
/// stdin, stdout and stderr as UTF-8, killed (its tree) after `timeout_sec`.
pub fn probe(launcher: &str, args: &[&str], timeout_sec: u64, env: &ChildEnv) -> Probe {
    use std::process::{Command, Stdio};
    let mut p = Probe {
        exit: -1,
        ..Default::default()
    };
    let mut cmd = Command::new(launcher);
    // (wave 4g, F32-1) the launcher and its arguments started as the turn starts them
    // (`run_turn`: the same program, CRT quoting for a batch launcher)
    let argv: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    super::subprocess::apply_launcher_args_quoted(&mut cmd, launcher, &argv, true);
    cmd.env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in &env.env {
        cmd.env(k, v);
    }
    // (0.2.5, F02-5 / F04-6) a probe is a child C3 started: marked like a turn (the allow list
    // already carries the mark; set here too, so a hand-built environment cannot drop it)
    cmd.env(super::C3_CHILD_ENV, "1");
    let spawned_at = chrono::Utc::now();
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            p.why = one_line(&e.to_string());
            return p;
        }
    };
    p.started = true;
    let readers = Readers::start(
        child.stdout.take().expect("piped"),
        child.stderr.take().expect("piped"),
    );
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                p.exit = status.code().unwrap_or(-1);
                (p.out, p.err) = readers.finish(READERS_WAIT);
                return p;
            }
            Ok(None) => {
                if start.elapsed() >= Duration::from_secs(timeout_sec) {
                    // (0.2.6) who was still there, before the kill: the next hang names itself
                    let tree = hung_tree(child.id());
                    let left = super::subprocess::kill_tree_by_pid(child.id(), spawned_at, None);
                    let _ = child.kill();
                    let gone = super::subprocess::root_exited_within(&mut child, 10_000);
                    p.timed_out = true;
                    p.hung = hung_note(&tree, &printed_so_far(readers));
                    if !gone {
                        p.hung += "; the process itself still runs";
                    }
                    if let Some(why) = left {
                        p.hung += &format!("; not everything may be stopped: {why}");
                    }
                    return p;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                p.why = one_line(&e.to_string());
                return p;
            }
        }
    }
}

/// What `claude auth status` reported in this process (`$script:ClaudeSignInCache`): only
/// authMethod, apiProvider and projectsDirectory - never the account's e-mail or organisation.
#[derive(Debug, Clone, Default)]
pub struct SignInInfo {
    pub auth_method: String,
    pub api_provider: String,
    pub projects_directory: String,
}

fn sign_in_cache() -> &'static Mutex<HashMap<String, (SignInInfo, CredentialResult)>> {
    static C: OnceLock<Mutex<HashMap<String, (SignInInfo, CredentialResult)>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The cached `claude auth status` facts of `launcher|auth` (`None` when it did not run).
pub fn sign_in_info(launcher: &str, auth: &str) -> Option<SignInInfo> {
    sign_in_cache()
        .lock()
        .ok()?
        .get(&format!("{launcher}|{auth}"))
        .map(|(i, _)| i.clone())
}

/// `Test-ClaudeLocalCredential`: the local part of a claude entry's sign-in that no ledger evidence
/// replaces - auth api-key: `ANTHROPIC_API_KEY` set now; auth endpoint: a usable endpoint and its
/// token variable set now. `""` or the reason (a name, never a value).
pub fn local_credential(auth: &str, endpoint: Option<&ClaudeEndpoint>) -> String {
    if auth == "endpoint" {
        let ep = c3_core::claude::endpoint_problem(endpoint);
        if !ep.is_empty() {
            return ep;
        }
        let e = endpoint.expect("checked");
        let set = std::env::var(&e.env_key)
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false);
        if !set {
            return format!("env {} not set", e.env_key);
        }
        return String::new();
    }
    if auth != "api-key" {
        return String::new();
    }
    let set = std::env::var("ANTHROPIC_API_KEY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);
    if set {
        String::new()
    } else {
        "ANTHROPIC_API_KEY is not set (roster auth api-key)".to_string()
    }
}

/// `Get-ClaudeSignIn`: `claude auth status` (local, free) in the child environment of `auth`,
/// its JSON read BEFORE its exit code; auth endpoint: no `claude auth status` (E3: it reads the
/// local login and ignores the base URL) - the endpoint, its token variable and (wave 4f, F25-1;
/// wave 4g, F32-1) the launcher's `--version` probe in the endpoint turn's environment minus its
/// token ([`launcher_problem`]), then `ok: env <NAME> set`. One probe per `launcher|auth` per
/// process.
pub fn sign_in(
    launcher: &str,
    timeout_sec: u64,
    auth: &str,
    endpoint: Option<&ClaudeEndpoint>,
) -> CredentialResult {
    let auth = if CLAUDE_AUTH_MODES.contains(&auth) {
        auth
    } else {
        "subscription"
    };
    if launcher.is_empty() {
        return CredentialResult::missing("claude CLI not found on PATH");
    }
    if auth == "endpoint" {
        let ep = c3_core::claude::endpoint_problem(endpoint);
        if !ep.is_empty() {
            return CredentialResult::missing(ep);
        }
        let e = endpoint.expect("checked");
        let set = std::env::var(&e.env_key)
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false);
        if !set {
            return CredentialResult::missing(format!("env {} not set", e.env_key));
        }
        if let Some(r) = launcher_problem(launcher, auth, Some(e)) {
            return r;
        }
        return CredentialResult::ok(format!("env {} set", e.env_key));
    }
    if auth == "api-key" {
        let w = local_credential(auth, endpoint);
        if !w.is_empty() {
            return CredentialResult::missing(w);
        }
    }
    let key = format!("{launcher}|{auth}");
    if let Some((_, r)) = sign_in_cache()
        .lock()
        .ok()
        .and_then(|c| c.get(&key).cloned())
    {
        return r;
    }
    let t = if timeout_sec > 0 {
        timeout_sec.min(15)
    } else {
        15
    };
    let env = child_env(auth, None);
    let cap = probe(launcher, &["auth", "status"], t, &env);
    if !cap.started {
        return CredentialResult::unknown(format!(
            "not checked - `claude auth status` could not be started{}",
            if cap.why.is_empty() {
                String::new()
            } else {
                format!(" ({})", cap.why)
            }
        ));
    }
    if cap.timed_out {
        // (0.2.16, W2b-1) a fixed text only: what the hung `claude auth status` had printed is its
        // account (e-mail, organization, projects directory), and this reason is recorded in the
        // tracked sessions file - never the probe's output or process list.
        return CredentialResult::unknown(format!(
            "not checked - `claude auth status` did not finish within {t} s"
        ));
    }
    let out = cap.out.clone();
    let obj: Option<Value> = match (out.find('{'), out.rfind('}')) {
        (Some(a), Some(b)) if b > a => serde_json::from_str(&out[a..=b]).ok(),
        _ => None,
    };
    let Some(o) = obj.filter(|v| v.is_object()) else {
        return CredentialResult::unknown(format!(
            "not checked - `claude auth status` printed no JSON object (exit {})",
            cap.exit
        ));
    };
    let li = o.get("loggedIn").and_then(|v| v.as_bool());
    let am = c3_core::claude::token(o.get("authMethod"));
    let ap = c3_core::claude::token(o.get("apiProvider"));
    let pd = o
        .get("projectsDirectory")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let info = SignInInfo {
        auth_method: am.clone(),
        api_provider: ap.clone(),
        projects_directory: pd,
    };
    let result = if li == Some(false) {
        CredentialResult::missing(
            "not signed in (`claude auth status`: loggedIn false; run `claude auth login`)",
        )
    } else if li != Some(true) {
        CredentialResult::unknown(format!(
            "not checked - `claude auth status` names no loggedIn (exit {})",
            cap.exit
        ))
    } else if !ap.is_empty() && ap != "firstParty" {
        CredentialResult::missing(format!("apiProvider {ap} - routes other than Anthropic's own API (a gateway, Bedrock, Vertex, Foundry) are out of scope for the claude engine"))
    } else if auth == "subscription" {
        if am != "claude.ai" {
            CredentialResult::missing(format!("signed in with authMethod {}, not the claude.ai subscription the roster names (auth subscription; an API key is auth api-key)", if am.is_empty() { "(none)" } else { &am }))
        } else {
            CredentialResult::ok("signed in (claude.ai subscription)")
        }
    } else {
        CredentialResult::ok(format!(
            "signed in (ANTHROPIC_API_KEY set{})",
            if am.is_empty() {
                String::new()
            } else {
                format!("; authMethod {am}")
            }
        ))
    };
    if let Ok(mut c) = sign_in_cache().lock() {
        c.insert(key, (info, result.clone()));
    }
    result
}

/// `Get-EngineCredential` for the claude engine (the preflight and the listing): no launcher ->
/// missing; the LOCAL check that no ledger evidence replaces (auth api-key: `ANTHROPIC_API_KEY`
/// set now; auth endpoint: the endpoint and its token variable); auth endpoint is checked every
/// time (`ok: env <NAME> set` - no `claude auth status`; wave 4f, F25-1: the launcher must answer
/// `--version` - wave 4g, F32-1: in the endpoint turn's environment minus its token - except under
/// `-NoNetwork`, which starts nothing); then a usable reply of this
/// endpoint within 60 minutes evidences the sign-in; `-NoNetwork` (the SessionStart hook) starts
/// nothing; else `claude auth status` (`CODEX_CONSULT_TEST_LOGIN_TIMEOUT` shortens the 15 s in
/// test mode).
pub fn engine_credential(
    launcher: &str,
    auth: &str,
    endpoint: Option<&ClaudeEndpoint>,
    health: Option<&c3_core::health::EndpointHealth>,
    no_network: bool,
) -> CredentialResult {
    let auth = if CLAUDE_AUTH_MODES.contains(&auth) {
        auth
    } else {
        "subscription"
    };
    if launcher.is_empty() {
        return CredentialResult::missing("claude CLI not found on PATH");
    }
    let local = local_credential(auth, endpoint);
    if !local.is_empty() {
        return CredentialResult::missing(local);
    }
    if auth == "endpoint" {
        if no_network {
            // the SessionStart hook starts no process: the local check above is the whole answer
            let e = endpoint.expect("checked by the local check");
            return CredentialResult::ok(format!("env {} set", e.env_key));
        }
        return sign_in(launcher, 0, auth, endpoint);
    }
    if let Some(ru) = health.and_then(|h| h.recent_usable.as_ref()) {
        return CredentialResult::ok(format!(
            "signed in (usable reply {} min ago)",
            ru.age_minutes
        ));
    }
    if no_network {
        return CredentialResult::with_detail(
            c3_core::credential::State::Unknown,
            "sign-in not checked",
            format!(
                "not checked (launcher present; run {})",
                c3_core::spelling::providers_cmd()
            ),
        );
    }
    let mut timeout = 45u64;
    if let Some(hook) = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_LOGIN_TIMEOUT") {
        if let Ok(n) = hook.trim().parse::<u64>() {
            if n > 0 {
                timeout = n;
            }
        }
    }
    sign_in(launcher, timeout, auth, None)
}

/// `Get-ClaudeLaunchProblem` (item 2): where the engine keeps its transcripts must not lie in the
/// repository under review - `CLAUDE_CONFIG_DIR`, and the projects directory
/// ([`projects_directory`]: the one `claude auth status` reported, else - wave 4f, F25-2 - the one
/// Claude Code derives, so auth endpoint, which runs no `claude auth status`, is checked too).
/// (Wave 4g, F32-2) The inputs are read from the CHILD's environment - the allow list the turn
/// gets, which passes `CLAUDE_CONFIG_DIR`, `USERPROFILE` and `HOME` unchanged in every auth mode -
/// and the guard is fail-closed: a location that cannot be established refuses the run.
pub fn launch_problem(repo_root: &Path, launcher: &str, auth: &str) -> String {
    let env = child_env(auth, None);
    let reported = sign_in_info(launcher, auth)
        .map(|i| i.projects_directory)
        .unwrap_or_default();
    launch_problem_of(repo_root, &env.env, &reported, cfg!(windows))
}

/// [`launch_problem`] over its inputs: the child's environment `env` (name, value - the names
/// compared case-insensitively when `windows`), the projects directory `claude auth status`
/// reported (`""` = none) and the platform (`windows`: which variable is the home, [`home_var`]).
/// The plugin's two refusals verbatim, and (wave 4g, F32-2) `the transcript location cannot be
/// established (<why>); set CLAUDE_CONFIG_DIR to a directory outside the repository` when
/// [`projects_directory`] cannot derive it. A relative directory is taken against the child's
/// working directory, the repository root. (Wave 7, F36-2) Both checks compare every form
/// ([`path_inside_any_form`]): as written and NFC-normalised, the root likewise - Claude Code
/// normalises its config directory to NFC, so a decomposed `CLAUDE_CONFIG_DIR` whose NFC form lies
/// in the repository is refused, and fail-closed: one form inside refuses.
pub fn launch_problem_of(
    repo_root: &Path,
    env: &[(String, String)],
    reported: &str,
    windows: bool,
) -> String {
    if let Some(cfg) = env_value(env, "CLAUDE_CONFIG_DIR", windows)
        .map(str::trim)
        .filter(|c| !c.is_empty())
    {
        if path_inside_any_form(repo_root, &in_child_cwd(repo_root, cfg)) {
            return format!("CLAUDE_CONFIG_DIR ({cfg}) lies inside the repository under review: the engine's transcripts would change the tree; point it elsewhere");
        }
    }
    match projects_directory(repo_root, env, reported, windows) {
        Err(why) => format!("the transcript location cannot be established ({why}); set CLAUDE_CONFIG_DIR to a directory outside the repository"),
        Ok(pd) if path_inside_any_form(repo_root, Path::new(&pd)) => format!("the claude projectsDirectory ({pd}) lies inside the repository under review: the engine's transcripts would change the tree"),
        Ok(_) => String::new(),
    }
}

/// (wave 4f, F25-2; wave 4g, F32-2) The directory Claude Code writes its transcripts under, from
/// the child's environment `env`: the projectsDirectory `claude auth status` reported when it ran
/// (`reported`, trimmed), else the one Claude Code derives - `(CLAUDE_CONFIG_DIR ??
/// join(os.homedir(), ".claude"))/projects` (its bundle, 2.1.29x: `??`, so a SET
/// `CLAUDE_CONFIG_DIR` is taken as it is), the home as `os.homedir()` resolves it
/// ([`home_var`]), a relative value against the child's working directory (`repo_root`), `.` and
/// `..` folded as `path.join` folds them, and (wave 7, F36-2) NFC-normalised as Claude Code
/// normalises it (`.normalize("NFC")` before `projects` is appended). `Err(why)` - fail-closed -
/// when that cannot be established here: a blank `CLAUDE_CONFIG_DIR` (Claude Code would write relative to its working
/// directory, the repository), the home variable unset (`os.homedir()` falls back to the
/// account's profile directory or user-database home, which c3 does not resolve) or blank.
pub fn projects_directory(
    repo_root: &Path,
    env: &[(String, String)],
    reported: &str,
    windows: bool,
) -> Result<String, String> {
    let r = reported.trim();
    if !r.is_empty() {
        return Ok(r.to_string());
    }
    let base = match env_value(env, "CLAUDE_CONFIG_DIR", windows) {
        Some(c) if !c.trim().is_empty() => in_child_cwd(repo_root, c),
        Some(_) => {
            return Err("CLAUDE_CONFIG_DIR is set but blank: Claude Code would take it as it is, relative to its working directory - the repository".to_string())
        }
        None => {
            let hv = home_var(windows);
            match env_value(env, hv, windows) {
                Some(h) if !h.trim().is_empty() => in_child_cwd(repo_root, h).join(".claude"),
                Some(_) => return Err(format!("CLAUDE_CONFIG_DIR is not set and {hv} is blank")),
                None => {
                    return Err(format!(
                        "neither CLAUDE_CONFIG_DIR nor {hv} is set: Claude Code would fall back to {}, which c3 does not resolve",
                        if windows {
                            "the account's profile directory from the system"
                        } else {
                            "the account's home from the user database"
                        }
                    ))
                }
            }
        }
    };
    Ok(nfc_path(&base)
        .join("projects")
        .to_string_lossy()
        .to_string())
}

/// (Wave 7, F36-2) `p` NFC-normalised (a path that is not Unicode as it is).
fn nfc_path(p: &Path) -> PathBuf {
    match p.to_str() {
        Some(s) => PathBuf::from(s.nfc().collect::<String>()),
        None => p.to_path_buf(),
    }
}

/// (Wave 7, F36-2) The forms of `p` the guard compares: as written and, when it differs,
/// NFC-normalised.
fn path_forms(p: &Path) -> Vec<PathBuf> {
    let n = nfc_path(p);
    if n.as_os_str() == p.as_os_str() {
        vec![n]
    } else {
        vec![p.to_path_buf(), n]
    }
}

/// (Wave 7, F36-2) [`path_inside`] over every form of both sides ([`path_forms`]: as written and
/// NFC-normalised): `p` lies inside `root` when any form of it lies inside any form of the root.
/// Fail-closed by design - Claude Code writes under the NFC form of its config directory, the
/// filesystem may keep the composed and the decomposed name apart (NTFS) or fold them (APFS),
/// so the guard refuses when either reading puts the transcripts in the repository; the
/// comparison is the strings', no filesystem folding is relied on.
pub fn path_inside_any_form(root: &Path, p: &Path) -> bool {
    let roots = path_forms(root);
    path_forms(p)
        .iter()
        .any(|q| roots.iter().any(|r| path_inside(r, q)))
}

/// (wave 4g, F32-2) The variable `os.homedir()` reads - libuv's `uv_os_homedir`, under node and
/// Bun (Claude Code's runtime) alike: `USERPROFILE` on Windows, where `HOME`, `HOMEDRIVE` and
/// `HOMEPATH` are NOT read (`USERPROFILE` unset: the account's profile directory from the system;
/// blank: the lookup fails - checked with node 24 and Bun 1.4); `HOME` elsewhere (unset: the user
/// database's home).
pub fn home_var(windows: bool) -> &'static str {
    if windows {
        "USERPROFILE"
    } else {
        "HOME"
    }
}

/// The value of `name` in `env` (names case-insensitive when `windows`); `None` when unset.
fn env_value<'a>(env: &'a [(String, String)], name: &str, windows: bool) -> Option<&'a str> {
    env.iter()
        .find(|(k, _)| {
            if windows {
                k.eq_ignore_ascii_case(name)
            } else {
                k == name
            }
        })
        .map(|(_, v)| v.as_str())
}

/// `p` as the child resolves it: against the child's working directory (the repository root)
/// when relative, `.` and `..` folded lexically (as `path.join` does).
fn in_child_cwd(repo_root: &Path, p: &str) -> PathBuf {
    let p = Path::new(p);
    let full = if p.is_absolute() {
        p.to_path_buf()
    } else {
        repo_root.join(p)
    };
    let mut out = PathBuf::new();
    for c in full.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Whether `p` lies inside `root` (or is it): lexically, as `Get-RepoRelativePath` decides (a
/// relative `p` against the current directory), or (wave 4f, F25-2) once the links on the way are
/// resolved - the deepest existing ancestor of `p` and the root canonicalised - so a junction or a
/// symbolic link into the repository is caught too.
pub fn path_inside(root: &Path, p: &Path) -> bool {
    let full = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(p)
    };
    if c3_core::paths::repo_relative(root, &full).is_some() {
        return true;
    }
    match (resolve_existing(root), resolve_existing(&full)) {
        (Some(r), Some(f)) => c3_core::paths::repo_relative(&r, &f).is_some(),
        _ => false,
    }
}

/// `p` with its deepest existing ancestor canonicalised (links resolved, the verbatim prefix
/// dropped) and the rest appended; `None` when no ancestor exists.
fn resolve_existing(p: &Path) -> Option<PathBuf> {
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    let mut cur = p.to_path_buf();
    loop {
        if let Ok(c) = std::fs::canonicalize(&cur) {
            let mut out = crate::providers::dunce_simplify(c);
            for part in rest.iter().rev() {
                out.push(part);
            }
            return Some(out);
        }
        rest.push(cur.file_name()?.to_os_string());
        cur = cur.parent()?.to_path_buf();
    }
}

/// The launcher's `--version` probe (`Get-ClaudeHarness`'s; wave 4f, F25-1: also the endpoint
/// preflight's proof that the launcher runs), run once per launcher and probe environment per
/// process. (Wave 4g, F32-1) The environment is [`probe_env`] of the entry: auth endpoint - the
/// endpoint turn's child environment without its token (the allow list, `DISABLE_AUTOUPDATER`,
/// the roster's `ANTHROPIC_BASE_URL` and `API_TIMEOUT_MS`; no `ANTHROPIC_AUTH_TOKEN`, the token
/// variable not even read: no credential reaches a launcher not yet proven); every other auth -
/// auth subscription's, as the plugin's harness probe.
#[derive(Debug, Clone, Default)]
pub struct VersionProbe {
    pub started: bool,
    /// Why it did not start (`""` when it did).
    pub why: String,
    pub timed_out: bool,
    /// The exit code (`-1` when it did not exit).
    pub exit: i32,
    /// The version token it printed (`""` = none).
    pub version: String,
    /// (0.2.6) After a timeout: [`Probe::hung`].
    pub hung: String,
}

/// ` (<text>)`, or nothing for an empty text.
fn in_brackets(text: &str) -> String {
    if text.is_empty() {
        String::new()
    } else {
        format!(" ({text})")
    }
}

/// The time the `--version` probe gets (`Get-ClaudeHarness`: 15 s).
pub const VERSION_PROBE_SEC: u64 = 15;

/// The probe environment's part of the [`version_probe`] cache key: `endpoint|<base_url>|<timeout>`
/// for an endpoint entry (the variables the route sets), else `subscription`.
fn probe_key(auth: &str, endpoint: Option<&ClaudeEndpoint>) -> String {
    match (auth, endpoint) {
        ("endpoint", Some(e)) => format!("endpoint|{}|{}", e.base_url, e.timeout_ms),
        ("endpoint", None) => "endpoint|".to_string(),
        _ => "subscription".to_string(),
    }
}

/// [`VersionProbe`] of `launcher` in the probe environment of `auth` (and, auth endpoint, its
/// `endpoint`), cached per launcher and probe environment; the cache stays locked while a probe
/// runs, so concurrent callers (a panel's members) start one probe per launcher and environment.
/// The endpoint preflight ([`launcher_problem`]) and the harness string ([`harness`]) of one entry
/// share it: a dry run starts one `--version`.
pub fn version_probe(
    launcher: &str,
    auth: &str,
    endpoint: Option<&ClaudeEndpoint>,
) -> VersionProbe {
    static C: OnceLock<Mutex<HashMap<String, VersionProbe>>> = OnceLock::new();
    let cache = C.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = cache.lock().ok();
    let key = format!("{launcher}|{}", probe_key(auth, endpoint));
    if let Some(v) = guard.as_ref().and_then(|c| c.get(&key).cloned()) {
        return v;
    }
    let ver_re = re(r"^v?[0-9]+\.[0-9]+[0-9A-Za-z.+_-]{0,48}$");
    let cap = probe(
        launcher,
        &["--version"],
        VERSION_PROBE_SEC,
        &probe_env(auth, endpoint),
    );
    let mut v = VersionProbe {
        started: cap.started,
        why: cap.why.clone(),
        timed_out: cap.timed_out,
        exit: cap.exit,
        version: String::new(),
        hung: cap.hung.clone(),
    };
    if cap.started && !cap.timed_out && cap.exit == 0 {
        for tok in format!("{}\n{}", cap.out, cap.err).split_whitespace() {
            if ver_re.is_match(tok) {
                v.version = tok.to_string();
                break;
            }
        }
    }
    if let Some(c) = guard.as_mut() {
        c.insert(key, v.clone());
    }
    v
}

/// (wave 4f, F25-1) Whether the launcher runs, by its `--version` probe: `None` when it started and
/// exited 0; else the credential result - not started or a non-zero exit: missing (the launcher
/// does not run: `--engine-exe` or the configured launcher names a wrong file); no exit within the
/// probe's time: unknown (not checked), as a hung `claude auth status` is.
pub fn launcher_verdict(v: &VersionProbe) -> Option<CredentialResult> {
    if !v.started {
        return Some(CredentialResult::missing(format!(
            "the claude launcher does not run - `claude --version` could not be started{}",
            if v.why.is_empty() {
                String::new()
            } else {
                format!(" ({})", v.why)
            }
        )));
    }
    if v.timed_out {
        return Some(CredentialResult::unknown(format!(
            "not checked - `claude --version` did not finish within {VERSION_PROBE_SEC} s{}",
            in_brackets(&v.hung)
        )));
    }
    if v.exit != 0 {
        return Some(CredentialResult::missing(format!(
            "the claude launcher does not run - `claude --version` exited {}",
            v.exit
        )));
    }
    None
}

/// [`launcher_verdict`] of `launcher`'s (cached) `--version` probe in the probe environment of
/// `auth` / `endpoint` (wave 4g, F32-1: an endpoint entry's launcher must answer in the endpoint
/// turn's environment minus its token - one that answers only without the route's variables is
/// unavailable).
pub fn launcher_problem(
    launcher: &str,
    auth: &str,
    endpoint: Option<&ClaudeEndpoint>,
) -> Option<CredentialResult> {
    launcher_verdict(&version_probe(launcher, auth, endpoint))
}

/// `Get-ClaudeHarness`: `claude-cli <version>` from `<launcher> --version` in the probe
/// environment of the entry's `auth` / `endpoint` ([`probe_env`]; 15 s; the launcher's file
/// metadata is not read by c3), else `claude-cli (version unknown)`. Cached per launcher and probe
/// environment (the probe is [`version_probe`], the endpoint preflight's own).
pub fn harness(launcher: &str, auth: &str, endpoint: Option<&ClaudeEndpoint>) -> String {
    if launcher.is_empty() {
        return "claude-cli (version unknown)".to_string();
    }
    let v = version_probe(launcher, auth, endpoint);
    if v.version.is_empty() {
        "claude-cli (version unknown)".to_string()
    } else {
        format!("claude-cli {}", v.version.trim_start_matches('v'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use c3_core::credential::State;

    /// A probe whose process ended while something it started still holds a pipe: its output so far
    /// is the answer, after a limit - the caller does not wait for the pipe.
    #[test]
    fn a_held_pipe_does_not_hang_the_probes_readers() {
        struct Held(bool, std::sync::mpsc::Receiver<()>);
        impl std::io::Read for Held {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if std::mem::replace(&mut self.0, true) {
                    let _ = self.1.recv(); // held until the test ends
                    return Ok(0);
                }
                buf[..6].copy_from_slice(b"signed");
                Ok(6)
            }
        }
        let (hold, held) = std::sync::mpsc::channel();
        let readers = Readers::start(Held(false, held), &b"a note"[..]);
        let start = Instant::now();
        let (out, err) = readers.finish(Duration::from_millis(500));
        assert!(start.elapsed() < Duration::from_secs(30));
        assert_eq!((out.as_str(), err.as_str()), ("signed", "a note"));
        drop(hold);
        // both ended: no waiting at all
        let readers = Readers::start(&b"out"[..], &b""[..]);
        let (out, err) = readers.finish(Duration::from_secs(600));
        assert_eq!((out.as_str(), err.as_str()), ("out", ""));
    }

    fn scratch(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let d = std::env::temp_dir().join(format!("c3-w4f-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A launcher that answers `--version` with `exit` (a batch file on Windows, a shell script
    /// elsewhere).
    fn script_launcher(dir: &Path, exit: i32) -> PathBuf {
        if cfg!(windows) {
            let p = dir.join("claude.cmd");
            std::fs::write(
                &p,
                format!("@echo 2.1.0-w4f (Claude Code)\r\n@exit /b {exit}\r\n"),
            )
            .unwrap();
            p
        } else {
            let p = dir.join("claude");
            std::fs::write(
                &p,
                format!("#!/bin/sh\necho '2.1.0-w4f (Claude Code)'\nexit {exit}\n"),
            )
            .unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            p
        }
    }

    /// A directory link `link` -> `target` (a junction on Windows, a symbolic link elsewhere).
    fn dir_link(link: &Path, target: &Path) {
        if cfg!(windows) {
            let st = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .arg(link)
                .arg(target)
                .stdout(std::process::Stdio::null())
                .status()
                .unwrap();
            assert!(st.success(), "mklink /J");
        } else {
            #[cfg(unix)]
            std::os::unix::fs::symlink(target, link).unwrap();
        }
    }

    fn endpoint(env_key: &str) -> ClaudeEndpoint {
        c3_core::claude::endpoint_from_value(
            &serde_json::json!({"base_url": "https://api.z.ai/api/anthropic", "env_key": env_key}),
            "",
        )
        .unwrap()
    }

    /// (0.2.6) A probe that runs into its limit says what was still running - names and pids of
    /// the launcher's tree, read before the kill - and what it had printed; the verdict carries it
    /// in brackets after the unchanged sentence. (Why: twice a Windows CI run failed on "`claude
    /// --version` did not finish within 15 s" and nothing said which process had hung.)
    #[test]
    fn a_probe_that_hits_its_limit_names_what_was_still_running() {
        let d = scratch("hung-probe");
        let launcher = if cfg!(windows) {
            let p = d.join("claude.cmd");
            std::fs::write(&p, "@echo started 9.9.9\r\n@ping -n 30 127.0.0.1 >nul\r\n").unwrap();
            p
        } else {
            let p = d.join("claude");
            std::fs::write(&p, "#!/bin/sh\necho 'started 9.9.9'\nsleep 30\n").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            p
        };
        let started = Instant::now();
        let cap = probe(
            &launcher.to_string_lossy(),
            &["--version"],
            2,
            &probe_env("subscription", None),
        );
        assert!(cap.started && cap.timed_out, "{cap:?}");
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "the kill and the read-back are bounded"
        );
        assert!(
            cap.hung.contains("still running: ") && cap.hung.contains("printed: started 9.9.9"),
            "{}",
            cap.hung
        );
        if cfg!(windows) {
            assert!(cap.hung.to_lowercase().contains("cmd.exe"), "{}", cap.hung);
        }
        // the verdict: the sentence as it always was, then the note in brackets
        let v = VersionProbe {
            started: true,
            timed_out: true,
            exit: -1,
            hung: cap.hung.clone(),
            ..Default::default()
        };
        let r = launcher_verdict(&v).unwrap();
        assert_eq!(r.state, State::Unknown);
        assert_eq!(
            r.reason,
            format!(
                "not checked - `claude --version` did not finish within 15 s ({})",
                cap.hung
            )
        );
        // the note's halves
        assert_eq!(hung_note("", ""), "");
        assert_eq!(
            hung_note("a.exe 1", ""),
            "still running: a.exe 1; printed nothing"
        );
        assert_eq!(hung_note("", "x"), "printed: x");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// (0.2.16, W2b-1) A `claude auth status` that runs into its limit gives a FIXED reason: what it
    /// had printed (its account: e-mail, projects directory) and its process list never reach the
    /// verdict, which is recorded in the tracked sessions file.
    #[test]
    fn a_hung_auth_status_puts_none_of_its_output_into_the_verdict() {
        let d = scratch("hung-auth");
        let launcher = if cfg!(windows) {
            let p = d.join("claude.cmd");
            std::fs::write(
                &p,
                "@echo {\"loggedIn\":true,\"email\":\"fake-person@example.test\",\"projectsDirectory\":\"C:\\fake-home\\projects\"}\r\n@ping -n 30 127.0.0.1 >nul\r\n",
            )
            .unwrap();
            p
        } else {
            let p = d.join("claude");
            std::fs::write(
                &p,
                "#!/bin/sh\necho '{\"loggedIn\":true,\"email\":\"fake-person@example.test\",\"projectsDirectory\":\"/fake-home/projects\"}'\nsleep 30\n",
            )
            .unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            p
        };
        let r = sign_in(&launcher.to_string_lossy(), 1, "subscription", None);
        assert_eq!(r.state, State::Unknown);
        assert_eq!(
            r.reason,
            "not checked - `claude auth status` did not finish within 1 s"
        );
        for leak in [
            "fake-person",
            "example.test",
            "fake-home",
            "printed",
            "running",
        ] {
            assert!(!r.reason.contains(leak), "{}", r.reason);
            assert!(!r.detail.contains(leak), "{}", r.detail);
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// (F25-1) The launcher verdict of the `--version` probe: not started or a non-zero exit is
    /// missing, a hang is not checked, a clean exit passes.
    #[test]
    fn the_launcher_verdict_of_the_version_probe() {
        let not_started = VersionProbe {
            why: "%1 is not a valid Win32 application. (os error 193)".into(),
            exit: -1,
            ..Default::default()
        };
        let r = launcher_verdict(&not_started).unwrap();
        assert_eq!(r.state, State::Missing);
        assert_eq!(r.reason, "the claude launcher does not run - `claude --version` could not be started (%1 is not a valid Win32 application. (os error 193))");
        let failed = VersionProbe {
            started: true,
            exit: 3,
            ..Default::default()
        };
        assert_eq!(
            launcher_verdict(&failed).unwrap().reason,
            "the claude launcher does not run - `claude --version` exited 3"
        );
        let hung = VersionProbe {
            started: true,
            timed_out: true,
            exit: -1,
            ..Default::default()
        };
        let h = launcher_verdict(&hung).unwrap();
        assert_eq!(h.state, State::Unknown);
        assert_eq!(
            h.reason,
            "not checked - `claude --version` did not finish within 15 s"
        );
        let ok = VersionProbe {
            started: true,
            exit: 0,
            version: "2.1.0".into(),
            ..Default::default()
        };
        assert!(launcher_verdict(&ok).is_none());
    }

    /// (F25-1, RC1) A valid auth endpoint with its token variable set: a launcher that does not
    /// run (a file that is no program; one whose `--version` fails) is unavailable before any
    /// turn; a runnable one is available with the plugin's `env <NAME> set`.
    #[test]
    fn an_endpoint_launcher_that_does_not_run_is_unavailable() {
        let d = scratch("launcher");
        let var = format!("C3_W4F_TOKEN_{}", std::process::id());
        std::env::set_var(&var, "fake-token-w4f-unit");
        let ep = endpoint(&var);
        // not a program at all
        let junk = d.join("not-claude.exe");
        std::fs::write(&junk, "this is not a program\n").unwrap();
        let junk_s = junk.to_string_lossy().to_string();
        let r = sign_in(&junk_s, 0, "endpoint", Some(&ep));
        assert_eq!(r.state, State::Missing, "{}", r.reason);
        assert!(
            r.reason.starts_with(
                "the claude launcher does not run - `claude --version` could not be started"
            ),
            "{}",
            r.reason
        );
        // a program whose `--version` fails
        let bad_dir = d.join("bad");
        std::fs::create_dir_all(&bad_dir).unwrap();
        let bad = script_launcher(&bad_dir, 3);
        let b = sign_in(&bad.to_string_lossy(), 0, "endpoint", Some(&ep));
        assert_eq!(b.state, State::Missing, "{}", b.reason);
        assert_eq!(
            b.reason,
            "the claude launcher does not run - `claude --version` exited 3"
        );
        // a runnable launcher: available, and its version is the harness string (one probe)
        let good_dir = d.join("good");
        std::fs::create_dir_all(&good_dir).unwrap();
        let good = script_launcher(&good_dir, 0);
        let good_s = good.to_string_lossy().to_string();
        let g = sign_in(&good_s, 0, "endpoint", Some(&ep));
        assert_eq!(g.state, State::Ok, "{}", g.reason);
        assert_eq!(g.reason, format!("env {var} set"));
        assert_eq!(
            harness(&good_s, "endpoint", Some(&ep)),
            "claude-cli 2.1.0-w4f"
        );
        // -NoNetwork starts nothing: the local check answers, even for the junk launcher
        let n = engine_credential(&junk_s, "endpoint", Some(&ep), None, true);
        assert_eq!(n.state, State::Ok);
        assert_eq!(n.reason, format!("env {var} set"));
        std::env::remove_var(&var);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The child's environment of a test: (name, value) pairs.
    fn vars(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    /// A launcher whose `--version` answers only in one environment (a batch file on Windows, a
    /// shell script elsewhere): `endpoint_env` false - only WITHOUT `ANTHROPIC_BASE_URL` (exit 4
    /// under the endpoint turn's environment); true - only WITH the route's `ANTHROPIC_BASE_URL`
    /// and `API_TIMEOUT_MS 3000000` and WITHOUT `ANTHROPIC_AUTH_TOKEN` (exit 5, 7 or 6 otherwise).
    fn env_launcher(dir: &Path, endpoint_env: bool) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        if cfg!(windows) {
            let p = dir.join("claude.cmd");
            let body = if endpoint_env {
                "@if not defined ANTHROPIC_BASE_URL exit /b 5\r\n@if defined ANTHROPIC_AUTH_TOKEN exit /b 6\r\n@if not \"%API_TIMEOUT_MS%\"==\"3000000\" exit /b 7\r\n@echo 2.1.0-w4g (Claude Code)\r\n@exit /b 0\r\n"
            } else {
                "@if defined ANTHROPIC_BASE_URL exit /b 4\r\n@echo 2.1.0-w4g (Claude Code)\r\n@exit /b 0\r\n"
            };
            std::fs::write(&p, body).unwrap();
            p
        } else {
            let p = dir.join("claude");
            let body = if endpoint_env {
                "#!/bin/sh\n[ -n \"${ANTHROPIC_BASE_URL+x}\" ] || exit 5\n[ -n \"${ANTHROPIC_AUTH_TOKEN+x}\" ] && exit 6\n[ \"$API_TIMEOUT_MS\" = 3000000 ] || exit 7\necho '2.1.0-w4g (Claude Code)'\nexit 0\n"
            } else {
                "#!/bin/sh\n[ -n \"${ANTHROPIC_BASE_URL+x}\" ] && exit 4\necho '2.1.0-w4g (Claude Code)'\nexit 0\n"
            };
            std::fs::write(&p, body).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            p
        }
    }

    /// (wave 4g, F32-1, RC1) The endpoint preflight probes the launcher in the endpoint turn's
    /// environment minus its token: a launcher that answers `--version` only without the route's
    /// variables is unavailable (the 4f probe in auth subscription's environment called it
    /// available); one that answers only with them - and only without a token - is available
    /// (the 4f probe rejected it), and its version is the entry's harness string.
    #[test]
    fn the_endpoint_launcher_is_probed_in_the_endpoint_environment() {
        let d = scratch("probeenv");
        let var = format!("C3_W4G_TOKEN_{}", std::process::id());
        std::env::set_var(&var, "fake-token-w4g-unit");
        let ep = endpoint(&var);
        // answers only WITHOUT ANTHROPIC_BASE_URL: fails under the endpoint environment
        let off = env_launcher(&d.join("off"), false);
        let off_s = off.to_string_lossy().to_string();
        let r = sign_in(&off_s, 0, "endpoint", Some(&ep));
        assert_eq!(r.state, State::Missing, "{}", r.reason);
        assert_eq!(
            r.reason,
            "the claude launcher does not run - `claude --version` exited 4"
        );
        let n = engine_credential(&off_s, "endpoint", Some(&ep), None, false);
        assert_eq!(n.state, State::Missing, "{}", n.reason);
        assert_eq!(
            harness(&off_s, "endpoint", Some(&ep)),
            "claude-cli (version unknown)"
        );
        // ... while auth subscription's environment (the 4f probe's) would have passed it
        assert!(launcher_problem(&off_s, "subscription", None).is_none());
        assert_eq!(
            harness(&off_s, "subscription", None),
            "claude-cli 2.1.0-w4g"
        );
        // answers only WITH the route's variables and WITHOUT a token: available
        let on = env_launcher(&d.join("on"), true);
        let on_s = on.to_string_lossy().to_string();
        let g = sign_in(&on_s, 0, "endpoint", Some(&ep));
        assert_eq!(g.state, State::Ok, "{}", g.reason);
        assert_eq!(g.reason, format!("env {var} set"));
        assert_eq!(
            harness(&on_s, "endpoint", Some(&ep)),
            "claude-cli 2.1.0-w4g"
        );
        // ... which auth subscription's environment would have rejected
        assert_eq!(
            launcher_problem(&on_s, "subscription", None)
                .map(|r| r.reason)
                .unwrap_or_default(),
            "the claude launcher does not run - `claude --version` exited 5"
        );
        // the probe environment: the route's variables, never the token
        let pe = probe_env("endpoint", Some(&ep));
        assert!(pe.names.iter().any(|n| n == "ANTHROPIC_BASE_URL"));
        assert!(!pe
            .names
            .iter()
            .any(|n| n == "ANTHROPIC_AUTH_TOKEN" || *n == var));
        assert!(!pe.env.iter().any(|(_, v)| v == "fake-token-w4g-unit"));
        std::env::remove_var(&var);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// (F25-2, RC2) The transcript guard in every auth mode: the projectsDirectory `claude auth
    /// status` reported, else the one Claude Code derives (`<CLAUDE_CONFIG_DIR or ~/.claude>/
    /// projects`), links resolved - refused inside the repository with the plugin's text, allowed
    /// outside.
    #[test]
    fn the_projects_directory_inside_the_repository_is_refused_in_every_auth_mode() {
        let d = scratch("projdir");
        let repo = d.join("repo");
        std::fs::create_dir_all(repo.join("transcripts")).unwrap();
        let cfg_out = d.join("claude-config");
        std::fs::create_dir_all(&cfg_out).unwrap();
        let home_out = d.join("home");
        std::fs::create_dir_all(&home_out).unwrap();
        let cfg_s = cfg_out.to_string_lossy().to_string();
        let home_s = home_out.to_string_lossy().to_string();
        let w = cfg!(windows);
        let hv = home_var(w);
        let both = vars(&[("CLAUDE_CONFIG_DIR", &cfg_s), (hv, &home_s)]);
        let home_only = vars(&[(hv, &home_s)]);
        // outside: allowed (the derived <cfg>/projects; the derived ~/.claude/projects)
        assert_eq!(launch_problem_of(&repo, &both, "", w), "");
        assert_eq!(launch_problem_of(&repo, &home_only, "", w), "");
        assert_eq!(
            projects_directory(&repo, &both, "", w).unwrap(),
            cfg_out.join("projects").to_string_lossy()
        );
        assert_eq!(
            projects_directory(&repo, &home_only, "", w).unwrap(),
            home_out.join(".claude").join("projects").to_string_lossy()
        );
        // reported by `claude auth status` (subscription, api-key) inside: refused
        let inside = repo.join("projects").to_string_lossy().to_string();
        assert_eq!(
            launch_problem_of(&repo, &both, &inside, w),
            format!("the claude projectsDirectory ({inside}) lies inside the repository under review: the engine's transcripts would change the tree")
        );
        // CLAUDE_CONFIG_DIR inside: the plugin's first refusal
        let cfg_in = repo.join("cfg").to_string_lossy().to_string();
        assert_eq!(
            launch_problem_of(&repo, &vars(&[("CLAUDE_CONFIG_DIR", &cfg_in), (hv, &home_s)]), "", w),
            format!("CLAUDE_CONFIG_DIR ({cfg_in}) lies inside the repository under review: the engine's transcripts would change the tree; point it elsewhere")
        );
        // no CLAUDE_CONFIG_DIR and the home inside the repository: the derived directory is refused
        let home_in = repo.join("home");
        let derived_in = home_in
            .join(".claude")
            .join("projects")
            .to_string_lossy()
            .to_string();
        assert_eq!(
            launch_problem_of(&repo, &vars(&[(hv, &home_in.to_string_lossy())]), "", w),
            format!("the claude projectsDirectory ({derived_in}) lies inside the repository under review: the engine's transcripts would change the tree")
        );
        // CLAUDE_CONFIG_DIR outside, its projects directory a link into the repository: refused
        let cfg_link = d.join("claude-config-linked");
        std::fs::create_dir_all(&cfg_link).unwrap();
        dir_link(&cfg_link.join("projects"), &repo.join("transcripts"));
        let link_s = cfg_link.to_string_lossy().to_string();
        let pd = cfg_link.join("projects").to_string_lossy().to_string();
        assert_eq!(
            launch_problem_of(&repo, &vars(&[("CLAUDE_CONFIG_DIR", &link_s), (hv, &home_s)]), "", w),
            format!("the claude projectsDirectory ({pd}) lies inside the repository under review: the engine's transcripts would change the tree")
        );
        assert!(path_inside(
            &repo,
            &cfg_link.join("projects").join("a-session")
        ));
        assert!(!path_inside(&repo, &cfg_out.join("projects")));
        let _ = std::fs::remove_dir(cfg_link.join("projects"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// (wave 4g, F32-2, RC2) The home exactly as Claude Code's `os.homedir()` resolves it, from the
    /// child's environment, and fail-closed: Windows reads `USERPROFILE` only (not `HOME`,
    /// `HOMEDRIVE`, `HOMEPATH`), elsewhere `HOME` only; neither `CLAUDE_CONFIG_DIR` nor the home
    /// variable set, or either blank -> `the transcript location cannot be established (...)`;
    /// the home inside the repository -> the plugin's projectsDirectory text; a relative
    /// directory is the child's, against the repository root.
    #[test]
    fn the_transcript_location_that_cannot_be_established_is_refused() {
        let d = scratch("nohome");
        let repo = d.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let out = d.join("home");
        let out_s = out.to_string_lossy().to_string();
        let home_in = repo.join("home");
        let in_s = home_in.to_string_lossy().to_string();
        let derived_in = home_in
            .join(".claude")
            .join("projects")
            .to_string_lossy()
            .to_string();
        let refused_in = format!("the claude projectsDirectory ({derived_in}) lies inside the repository under review: the engine's transcripts would change the tree");
        let fix = "; set CLAUDE_CONFIG_DIR to a directory outside the repository";
        // Windows: neither CLAUDE_CONFIG_DIR nor USERPROFILE - refused, whatever HOME, HOMEDRIVE
        // and HOMEPATH say (inside the repository or not: Claude Code does not read them)
        let win_why = "neither CLAUDE_CONFIG_DIR nor USERPROFILE is set: Claude Code would fall back to the account's profile directory from the system, which c3 does not resolve";
        for env in [
            vars(&[("Path", "x")]),
            vars(&[("HOME", &out_s)]),
            vars(&[("HOME", &in_s), ("HOMEDRIVE", "C:"), ("HOMEPATH", &in_s)]),
        ] {
            assert_eq!(
                projects_directory(&repo, &env, "", true),
                Err(win_why.to_string())
            );
            assert_eq!(
                launch_problem_of(&repo, &env, "", true),
                format!("the transcript location cannot be established ({win_why}){fix}")
            );
        }
        // elsewhere: neither CLAUDE_CONFIG_DIR nor HOME - refused, whatever USERPROFILE says
        let unix_why = "neither CLAUDE_CONFIG_DIR nor HOME is set: Claude Code would fall back to the account's home from the user database, which c3 does not resolve";
        assert_eq!(
            launch_problem_of(&repo, &vars(&[("USERPROFILE", &out_s)]), "", false),
            format!("the transcript location cannot be established ({unix_why}){fix}")
        );
        // blank: refused too
        assert_eq!(
            launch_problem_of(&repo, &vars(&[("USERPROFILE", "  ")]), "", true),
            format!("the transcript location cannot be established (CLAUDE_CONFIG_DIR is not set and USERPROFILE is blank){fix}")
        );
        assert_eq!(
            launch_problem_of(&repo, &vars(&[("CLAUDE_CONFIG_DIR", ""), ("USERPROFILE", &out_s)]), "", true),
            format!("the transcript location cannot be established (CLAUDE_CONFIG_DIR is set but blank: Claude Code would take it as it is, relative to its working directory - the repository){fix}")
        );
        // the home variable inside the repository: the plugin's text (USERPROFILE on Windows,
        // HOME elsewhere; the name compared case-insensitively on Windows)
        assert_eq!(
            launch_problem_of(&repo, &vars(&[("USERPROFILE", &in_s)]), "", true),
            refused_in
        );
        assert_eq!(
            launch_problem_of(&repo, &vars(&[("UserProfile", &in_s)]), "", true),
            refused_in
        );
        assert_eq!(
            launch_problem_of(&repo, &vars(&[("HOME", &in_s)]), "", false),
            refused_in
        );
        // the variable the platform does not read changes nothing
        assert_eq!(
            launch_problem_of(
                &repo,
                &vars(&[("USERPROFILE", &out_s), ("HOME", &in_s)]),
                "",
                true
            ),
            ""
        );
        assert_eq!(
            launch_problem_of(
                &repo,
                &vars(&[("HOME", &out_s), ("USERPROFILE", &in_s)]),
                "",
                false
            ),
            ""
        );
        // CLAUDE_CONFIG_DIR set: the home is not needed
        let cfg_out = d.join("cfg").to_string_lossy().to_string();
        assert_eq!(
            launch_problem_of(&repo, &vars(&[("CLAUDE_CONFIG_DIR", &cfg_out)]), "", true),
            ""
        );
        // a projectsDirectory `claude auth status` reported needs no derivation
        let rep = d.join("reported").to_string_lossy().to_string();
        assert_eq!(launch_problem_of(&repo, &vars(&[]), &rep, true), "");
        // a relative directory is the child's: against the repository root, `..` folded
        assert_eq!(
            launch_problem_of(&repo, &vars(&[("CLAUDE_CONFIG_DIR", "cfg-rel")]), "", true),
            "CLAUDE_CONFIG_DIR (cfg-rel) lies inside the repository under review: the engine's transcripts would change the tree; point it elsewhere"
        );
        let up = Path::new("..").join("cfg-up").to_string_lossy().to_string();
        assert_eq!(
            launch_problem_of(&repo, &vars(&[("CLAUDE_CONFIG_DIR", &up)]), "", true),
            ""
        );
        assert_eq!(
            projects_directory(&repo, &vars(&[("CLAUDE_CONFIG_DIR", &up)]), "", true).unwrap(),
            d.join("cfg-up").join("projects").to_string_lossy()
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// (Wave 7, F36-1, RC1) A Unicode `CLAUDE_CONFIG_DIR` outside the repository whose byte at the
    /// root prefix's length lies inside a char: the guard returns - no panic - and allows it; the
    /// portable shape (`/repo`, `/日本/.claude`) on every platform.
    #[test]
    fn a_unicode_config_dir_outside_the_repository_does_not_panic() {
        let w = cfg!(windows);
        let env = vars(&[
            ("CLAUDE_CONFIG_DIR", "/日本/.claude"),
            (home_var(w), "/日本"),
        ]);
        assert_eq!(launch_problem_of(Path::new("/repo"), &env, "", w), "");
        assert!(!path_inside(Path::new("/repo"), Path::new("/日本/.claude")));
        assert!(!path_inside_any_form(
            Path::new("/repo"),
            Path::new("/日本/.claude/projects")
        ));
    }

    /// (F36-1, RC1) The reviewer's case: root `C:\repo`, `CLAUDE_CONFIG_DIR=C:\日本\.claude`, no
    /// reported projects directory -> `launch_problem_of` returns normally (allowed: outside).
    #[cfg(windows)]
    #[test]
    fn rc1_a_unicode_config_dir_on_another_drive_path_does_not_panic() {
        let env = vars(&[
            ("CLAUDE_CONFIG_DIR", r"C:\日本\.claude"),
            ("USERPROFILE", r"C:\Users\x"),
        ]);
        assert_eq!(launch_problem_of(Path::new(r"C:\repo"), &env, "", true), "");
        assert_eq!(
            projects_directory(Path::new(r"C:\repo"), &env, "", true).unwrap(),
            r"C:\日本\.claude\projects"
        );
        // the home in Unicode likewise
        let home = vars(&[("USERPROFILE", r"C:\日本")]);
        assert_eq!(
            launch_problem_of(Path::new(r"C:\repo"), &home, "", true),
            ""
        );
        // and inside a Unicode repository: refused, not sliced
        let inside = vars(&[("CLAUDE_CONFIG_DIR", r"C:\日本\.claude")]);
        assert_eq!(
            launch_problem_of(Path::new(r"C:\日本"), &inside, "", true),
            r"CLAUDE_CONFIG_DIR (C:\日本\.claude) lies inside the repository under review: the engine's transcripts would change the tree; point it elsewhere"
        );
    }

    /// (Wave 7, F36-2, RC3) Claude Code writes under the NFC form of its config directory: a
    /// decomposed (NFD) `CLAUDE_CONFIG_DIR` - or home - whose NFC form lies in a repository named
    /// in NFC is refused, though the strings differ ordinally and lexically; the reverse (an NFD
    /// repository, an NFC configuration) is refused too (fail-closed). Pure strings: the paths
    /// need not exist, no filesystem folding is relied on.
    #[test]
    fn a_decomposed_config_dir_whose_nfc_form_is_in_the_repository_is_refused() {
        let w = cfg!(windows);
        let hv = home_var(w);
        let d = scratch("nfc");
        let repo = d.join("caf\u{e9}");
        let repo_nfd = d.join("cafe\u{301}");
        assert_ne!(repo.as_os_str(), repo_nfd.as_os_str());
        let cfg_nfd = repo_nfd.join(".claude").to_string_lossy().to_string();
        // the old comparison saw it outside: lexically ...
        assert_eq!(
            c3_core::paths::repo_relative(&repo, Path::new(&cfg_nfd)),
            None
        );
        // ... the new one refuses it
        let out = d.join("home").to_string_lossy().to_string();
        assert_eq!(
            launch_problem_of(&repo, &vars(&[("CLAUDE_CONFIG_DIR", &cfg_nfd), (hv, &out)]), "", w),
            format!("CLAUDE_CONFIG_DIR ({cfg_nfd}) lies inside the repository under review: the engine's transcripts would change the tree; point it elsewhere")
        );
        assert!(path_inside_any_form(&repo, Path::new(&cfg_nfd)));
        // the derived location is the NFC one, as Claude Code's
        assert_eq!(
            projects_directory(&repo, &vars(&[("CLAUDE_CONFIG_DIR", &cfg_nfd)]), "", w).unwrap(),
            repo.join(".claude").join("projects").to_string_lossy()
        );
        // the home in NFD inside the NFC repository: the derived (NFC) location is refused
        let home_nfd = repo_nfd.join("home").to_string_lossy().to_string();
        let derived = repo
            .join("home")
            .join(".claude")
            .join("projects")
            .to_string_lossy()
            .to_string();
        assert_eq!(
            launch_problem_of(&repo, &vars(&[(hv, &home_nfd)]), "", w),
            format!("the claude projectsDirectory ({derived}) lies inside the repository under review: the engine's transcripts would change the tree")
        );
        // the reverse: an NFD repository, the NFC configuration - refused (either form inside)
        let cfg_nfc = repo.join(".claude").to_string_lossy().to_string();
        assert_eq!(
            launch_problem_of(&repo_nfd, &vars(&[("CLAUDE_CONFIG_DIR", &cfg_nfc), (hv, &out)]), "", w),
            format!("CLAUDE_CONFIG_DIR ({cfg_nfc}) lies inside the repository under review: the engine's transcripts would change the tree; point it elsewhere")
        );
        // a reported projectsDirectory in NFD inside: refused too
        let rep_nfd = repo_nfd.join("p").to_string_lossy().to_string();
        assert_eq!(
            launch_problem_of(&repo, &vars(&[(hv, &out)]), &rep_nfd, w),
            format!("the claude projectsDirectory ({rep_nfd}) lies inside the repository under review: the engine's transcripts would change the tree")
        );
        // outside in either form: allowed
        let elsewhere = d.join("cafe\u{301}-cfg").to_string_lossy().to_string();
        assert_eq!(
            launch_problem_of(
                &repo,
                &vars(&[("CLAUDE_CONFIG_DIR", &elsewhere), (hv, &out)]),
                "",
                w
            ),
            ""
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}

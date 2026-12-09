//! The `mimo` engine adapter: run one Xiaomi MiMo Code CLI turn
//! (`mimo --print-logs --log-level WARN run --format json -m <provider>/<model> ...`, the prompt on
//! stdin) and turn its JSON event stream - or, when that stream came back empty, the session's
//! `mimo export` - into an [`AttemptOutcome`].
//!
//! Two auth modes ([`c3_core::mimo::AUTH_MODES`]): `login`, the default - the CLI's own sign-in, no
//! key variable in the child; its specifics are the "login mode" section below
//! ([`mimo_resolve_login_provider`], [`SignInLink`], [`mimo_login_sign_in`],
//! [`mimo_login_failure_class`]): a signed-in run uses a built-in Token Plan provider (the roster
//! entry's `ext.c3.login_provider`, else the one `mimo models` lists) and runs in C3's private home
//! with EXACTLY the sign-in shared, and only while its process runs - the default data directory's
//! `auth.json` reached through a file link made under the home lock and removed with the process,
//! the content never opened by C3 - and `endpoint`, explicit only, which the rest of this header
//! describes (provider `c3-mimo`).
//!
//! The base argv is built by [`c3_core::engine::SubprocessEngine`] (`plan_mimo`); this runtime
//! adapter gives the child its WHOLE environment, measured on mimo 0.1.18:
//!
//! * an allow list ([`mimo_child_env`]): the shared system variables, the ONE variable the endpoint
//!   names as holding the key (by name; its value only ever reaches the child), nothing else - no
//!   other vendor's credential, and every inherited `MIMOCODE_*` dropped;
//! * C3's own `MIMOCODE_*` settings on top ([`mimo_forced_env`], applied after the host-marker
//!   scrub): the private home `<codex home>/c3/mimo-home`, the inline config
//!   (`MIMOCODE_CONFIG_CONTENT`: one provider `c3-mimo` at the endpoint's base URL with
//!   `apiKey: "{env:<NAME>}"` - never the key -, the effort variants, the repository's `AGENTS.md`
//!   as the only instructions), the deny-by-default `MIMOCODE_PERMISSION` (read with the `.env`
//!   denials, glob, grep; every other tool and every directory outside the worktree denied), and the
//!   isolation switches (project config, plugins, skills, Claude Code compatibility, checkpoints,
//!   models fetch, provider env, analytics, cron and git all off - `MIMOCODE_DISABLE_GIT=1` writes
//!   nothing into the reviewed repository's `.git`).
//!
//! Every turn runs in the run's throwaway worktree ([`super::kimi::is_throwaway_worktree`]); a
//! session is bound to that directory (a resume from another one fails with `OwnershipError`).
//! Two mimo processes on one home collide on its SQLite database (measured: `SQLITE_BUSY`, an empty
//! event stream, a hung process), so the panel runs mimo members one at a time (the engine's
//! scheduling group) and a turn holds the home's lock file while it runs.
//!
//! The stream (`--format json`): `step_start`, `text` (a COMPLETE text part), `tool_use` (emitted
//! when a call completed or failed, two or three times per call - deduplicated by `callID`),
//! `step_finish` (`reason` `stop` | `tool-calls`, the step's tokens) and `error`
//! (`{name, data{message, statusCode}}`). A turn is complete when its last `step_finish` says
//! `stop`. Exit codes are 0 for every in-run failure, so failures are read from the `error` event,
//! the assistant message's `error` in the export, and the `ERROR` log lines on stderr.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use c3_core::claude::ClaudeEndpoint;
use c3_core::engine::{
    AttemptOutcome, Capabilities, ConversationId, ConversationTrust, Engine, EngineError,
    EngineKind, LaunchPlan, Mode, PromptDelivery, RawReply, Reply, Request, StructuredReply,
    SubprocessEngine, TurnKind, TurnRequest,
};
use c3_core::health::{convert_from_provider_error_text, provider_failure_class};
use c3_core::ledger::Usage;
use serde_json::Value;

use super::codex::TurnFiles;
use super::kimi::is_throwaway_worktree;
use super::subprocess::{run_turn, SpawnRequest};

/// The runtime `mimo` engine: the resolved launcher, the throwaway working directory, the per-turn
/// stream files and the endpoint. `plan`/`capabilities` delegate to [`SubprocessEngine`].
#[derive(Clone)]
pub struct MimoEngine {
    pub launcher: String,
    /// The run's throwaway worktree (a linked worktree with a `.git` file); never the live checkout.
    pub cwd: PathBuf,
    /// The primary turn's streams.
    pub primary: TurnFiles,
    /// The secondary turn's streams (format repair / timeout continuation / read-insist).
    pub secondary: TurnFiles,
    /// The stall cut in seconds for the PRIMARY turn (`0` = off).
    pub stall_sec: i64,
    /// The consultation purpose (`acceptance`, `framing`, ...).
    pub purpose: String,
    /// The operator's kick file for the PRIMARY turn (`None` = no kick watch).
    pub kick_path: Option<PathBuf>,
    /// Called once per turn, right after the child spawns and before it is waited on.
    pub on_running: Option<std::sync::Arc<dyn Fn(u32, String) + Send + Sync>>,
    /// Told around every tree kill of a turn (`SpawnRequest::on_kill`).
    pub on_kill: Option<super::subprocess::KillHook>,
    /// (0.2.5 D7) The sentence a resume refused for another directory adds (`""` = none).
    pub resume_note: String,
    /// The route: `Some` = auth `endpoint` - the base URL and the NAME of the key variable (roster
    /// `endpoint`, or `--base-url`/`--key-env`); `None` = auth `login`, the mimo CLI's own sign-in.
    pub endpoint: Option<ClaudeEndpoint>,
    /// The roster entry accepted per-token billing (`ext.c3.api_billing: "accepted"`).
    pub api_billing_accepted: bool,
    /// The route came from a roster entry (a direct run takes the Token Plan only).
    pub endpoint_from_roster: bool,
    /// Auth login: the mimo CLI provider of the turn (the roster entry's `ext.c3.login_provider`, or
    /// the one the orchestrator discovered); `""` = discover it under the home lock
    /// ([`mimo_resolve_login_provider`]).
    pub login_provider: String,
}

/// The provider id of the inline config (`-m c3-mimo/<model>`).
pub const MIMO_PROVIDER_ID: &str = SubprocessEngine::MIMO_PROVIDER_ID;

/// The effort variants the inline config defines (`--variant <v>`): measured on mimo 0.1.18, a
/// variant the config does not define is silently ignored, so all three are always defined.
pub const MIMO_VARIANTS: [&str; 3] = ["low", "medium", "high"];

/// The deny-by-default permission of a reviewer turn (`MIMOCODE_PERMISSION`): `read` (but not the
/// `.env` files, the example kept), `glob` and `grep`; every other tool - edit, write, bash, web,
/// task, skill, MCP - and every directory outside the worktree (`external_directory`) is denied by
/// `"*": "deny"` without asking.
pub const MIMO_PERMISSION: &str = r#"{"*":"deny","read":{"*":"allow","*.env":"deny","*.env.*":"deny","*.env.example":"allow"},"glob":"allow","grep":"allow"}"#;

/// The isolation switches every reviewer child gets (after the host-marker scrub), measured on
/// mimo 0.1.18: `PURE` (no external plugins), no project config (`.mimocode/`, its `AGENTS.md`
/// included - re-added through `instructions`), no default plugins, no Claude Code compatibility
/// (`CLAUDE.md`, `.claude/skills`, its MCP servers), no agents/builtin/official skills, no checkpoints, no
/// models.dev fetch, no LSP download, no provider keys read from the environment
/// (`DISABLE_PROVIDER_ENV` - only the `{env:<NAME>}` of the inline config), no git (nothing written
/// into the reviewed repository's `.git`), no analytics, no cron, no auto-update.
pub const MIMO_ISOLATION_ENV: [(&str, &str); 16] = [
    ("MIMOCODE_PURE", "1"),
    ("MIMOCODE_DISABLE_AUTOUPDATE", "1"),
    ("MIMOCODE_DISABLE_DEFAULT_PLUGINS", "1"),
    ("MIMOCODE_DISABLE_PROJECT_CONFIG", "1"),
    ("MIMOCODE_DISABLE_CLAUDE_CODE", "1"),
    ("MIMOCODE_DISABLE_AGENTS_SKILLS", "1"),
    ("MIMOCODE_DISABLE_BUILTIN_SKILLS", "1"),
    ("MIMOCODE_DISABLE_OFFICIAL_SKILLS", "1"),
    ("MIMOCODE_DISABLE_CHECKPOINT", "1"),
    ("MIMOCODE_DISABLE_MODELS_FETCH", "1"),
    ("MIMOCODE_DISABLE_LSP_DOWNLOAD", "1"),
    ("MIMOCODE_DISABLE_PROVIDER_ENV", "1"),
    ("MIMOCODE_DISABLE_GIT", "1"),
    ("MIMOCODE_DISABLE_CRON", "1"),
    ("MIMOCODE_EXPERIMENTAL_CRON", "false"),
    ("MIMOCODE_ENABLE_ANALYSIS", "false"),
];

/// The prefix of mimo's own settings: never inherited by a reviewer child (only C3's values).
pub const MIMO_ENV_PREFIX: &str = "MIMOCODE_";

/// (C3) Whether a variable of this process reaches a mimo child: the claude engine's allow list of
/// system variables (`PATH`, `SystemRoot`, `USERPROFILE`, `APPDATA`, the proxy and CA settings, ...),
/// the key variable the endpoint names (auth endpoint; `key_env` is `""` in login mode), and (test
/// mode only) the test pass prefix. Never an inherited `MIMOCODE_*` (C3 sets its own), never another
/// vendor's key, and never a MiMo key variable ([`c3_core::mimo::API_KEY_VARS`]) the endpoint does
/// not name - a login-mode child gets no key at all (the grok engine's `XAI_API_KEY` rule; the
/// endpoint mode is the explicit opt-in).
pub fn mimo_child_env_name_allowed(name: &str, key_env: &str, pass_prefix: &str) -> bool {
    if name.to_uppercase().starts_with(MIMO_ENV_PREFIX) {
        return false;
    }
    if !key_env.is_empty() && name.eq_ignore_ascii_case(key_env) {
        return true;
    }
    if c3_core::mimo::API_KEY_VARS
        .iter()
        .any(|k| name.eq_ignore_ascii_case(k))
    {
        return false;
    }
    c3_core::claude::child_env_name_allowed(name, "subscription", pass_prefix)
}

/// The WHOLE environment of a mimo child over the parent's variables `vars` (an allow list: the
/// inherited environment is replaced, never scrubbed), marked as a C3 child. No value is logged.
pub fn mimo_child_env_from(
    vars: &[(String, String)],
    key_env: &str,
    pass_prefix: &str,
) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = vars
        .iter()
        .filter(|(k, _)| {
            !k.is_empty()
                && !k.contains('=')
                && !k.eq_ignore_ascii_case(super::C3_CHILD_ENV)
                && mimo_child_env_name_allowed(k, key_env, pass_prefix)
        })
        .cloned()
        .collect();
    env.push((super::C3_CHILD_ENV.to_string(), "1".to_string()));
    env
}

/// [`mimo_child_env_from`] over this process's environment and the test pass prefix
/// `CODEX_CONSULT_TEST_CHILD_ENV_PASS` (test mode only).
pub fn mimo_child_env(key_env: &str) -> Vec<(String, String)> {
    let vars: Vec<(String, String)> = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect();
    let pass = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_CHILD_ENV_PASS")
        .map(|v| c3_core::claude::valid_pass_prefix(&v))
        .unwrap_or_default();
    mimo_child_env_from(&vars, key_env, &pass)
}

/// The inline config of a reviewer turn (`MIMOCODE_CONFIG_CONTENT`): one provider
/// ([`MIMO_PROVIDER_ID`], OpenAI-compatible) at the endpoint's base URL whose key is the reference
/// `{env:<NAME>}` (mimo resolves it in the child; the key is never written anywhere), the one model
/// with the effort variants, the default model, no auto-update/share/snapshot, and the
/// repository's `AGENTS.md` (when the worktree has one) as the only instructions.
pub fn mimo_config_json(
    base_url: &str,
    key_env: &str,
    model: &str,
    agents_md: Option<&Path>,
) -> String {
    let mut variants = serde_json::Map::new();
    for v in MIMO_VARIANTS {
        variants.insert(v.to_string(), serde_json::json!({ "reasoningEffort": v }));
    }
    let mut models = serde_json::Map::new();
    models.insert(
        model.to_string(),
        serde_json::json!({
            "name": model,
            "tool_call": true,
            "reasoning": true,
            "variants": Value::Object(variants),
        }),
    );
    let mut provider = serde_json::Map::new();
    provider.insert(
        MIMO_PROVIDER_ID.to_string(),
        serde_json::json!({
            "npm": "@ai-sdk/openai-compatible",
            "name": "C3 MiMo reviewer",
            "options": {
                "baseURL": base_url,
                "apiKey": format!("{{env:{key_env}}}"),
            },
            "models": Value::Object(models),
        }),
    );
    let mut cfg = serde_json::Map::new();
    cfg.insert(
        "$schema".into(),
        Value::String("https://mimo.xiaomi.com/mimocode/config.json".into()),
    );
    cfg.insert("provider".into(), Value::Object(provider));
    cfg.insert(
        "model".into(),
        Value::String(format!("{MIMO_PROVIDER_ID}/{model}")),
    );
    cfg.insert("autoupdate".into(), Value::Bool(false));
    cfg.insert("share".into(), Value::String("disabled".into()));
    cfg.insert("snapshot".into(), Value::Bool(false));
    let instructions: Vec<Value> = agents_md
        .map(|p| vec![Value::String(p.to_string_lossy().into_owned())])
        .unwrap_or_default();
    cfg.insert("instructions".into(), Value::Array(instructions));
    serde_json::to_string(&Value::Object(cfg)).unwrap_or_default()
}

/// The `MIMOCODE_*` values every reviewer child gets, applied AFTER the host-marker scrub
/// (`SpawnRequest::extra_env`): the home (`None` = the CLI's default directories - a login turn that
/// fell back to the operator's own home, [`LoginHome::Operator`]), the inline config, the permission
/// and [`MIMO_ISOLATION_ENV`] - on every path.
pub fn mimo_forced_env(home: Option<&Path>, config_json: &str) -> Vec<(String, String)> {
    let mut env = match home {
        Some(h) => mimo_base_env(h),
        None => MIMO_ISOLATION_ENV
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    };
    env.push((
        "MIMOCODE_CONFIG_CONTENT".to_string(),
        config_json.to_string(),
    ));
    env.push((
        "MIMOCODE_PERMISSION".to_string(),
        MIMO_PERMISSION.to_string(),
    ));
    env
}

/// The home and [`MIMO_ISOLATION_ENV`] - what a local probe (`mimo --version`) gets: every mimo
/// process C3 starts names its home, or mimo would create its database under the operator's own
/// data directory.
pub fn mimo_base_env(home: &Path) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = vec![(
        "MIMOCODE_HOME".to_string(),
        home.to_string_lossy().into_owned(),
    )];
    env.extend(
        MIMO_ISOLATION_ENV
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string())),
    );
    env
}

/// Run a local `mimo` subcommand (`export <id>`, `session list --format json`, `--version` - no
/// model turn) in `cwd` with the reviewer environment (`child_env` replaces the inherited one,
/// `forced_env` follows the host-marker scrub). Its stdout when it exited 0 within `timeout`, else
/// why not (never anything secret). The output goes through a file in the private `home`, removed
/// afterwards.
pub fn run_mimo_local(
    launcher: &str,
    args: &[&str],
    cwd: &Path,
    child_env: &[(String, String)],
    forced_env: &[(String, String)],
    home: &Path,
    timeout: std::time::Duration,
) -> Result<String, String> {
    let tag = uuid::Uuid::new_v4().simple().to_string();
    let out = home.join(format!("c3-local-{tag}.out"));
    let err = home.join(format!("c3-local-{tag}.err"));
    let argv: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let spawn = SpawnRequest {
        launcher,
        argv: &argv,
        cwd,
        prompt_delivery: PromptDelivery::PromptFile,
        stdin_text: "",
        events_path: &out,
        stderr_path: &err,
        timeout,
        stall_sec: 0,
        kick_path: None,
        tool_flight: None,
        on_running: None,
        on_kill: None,
        env: Some(child_env),
        crt_quote: true,
        extra_env: forced_env,
        budget: None,
    };
    let r = run_turn(&spawn);
    let text = read_text(&out);
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&err);
    use super::subprocess::TurnStop;
    if !r.started {
        return Err(r.error.unwrap_or_else(|| "it did not start".into()));
    }
    if !matches!(r.stop, TurnStop::Exited) {
        return Err(format!("it did not end within {} s", timeout.as_secs()));
    }
    match r.exit_code {
        Some(0) => Ok(text),
        Some(c) => Err(format!("exit {c}")),
        None => Err("no exit code".into()),
    }
}

/// `mimo --version` with the reviewer environment and C3's home: the version (`0.1.18`), or why it
/// did not run.
pub fn mimo_version(launcher: &str) -> Result<String, String> {
    if launcher.trim().is_empty() {
        return Err("the mimo CLI was not found".into());
    }
    // (0.2.17, F08-1) a reading child starts no process of the vendor CLI
    if crate::budget::in_reading_child() {
        return Err("not run inside a C3 child".into());
    }
    let home = mimo_home()?;
    let out = run_mimo_local(
        launcher,
        &["--version"],
        &home,
        &mimo_child_env(""),
        &mimo_base_env(&home),
        &home,
        std::time::Duration::from_secs(30),
    )?;
    out.split_whitespace()
        .map(|t| t.trim_start_matches('v'))
        .find(|t| {
            let mut it = t.split('.');
            it.next()
                .is_some_and(|a| !a.is_empty() && a.chars().all(|c| c.is_ascii_digit()))
                && it
                    .next()
                    .is_some_and(|b| b.chars().take_while(|c| c.is_ascii_digit()).count() > 0)
        })
        .map(str::to_string)
        .ok_or_else(|| "it printed no version".to_string())
}

/// (C3) How far a mimo credential check may reach ([`mimo_credential`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MimoCheck {
    /// (0.2.17) Nothing is started or touched - a reading child
    /// ([`crate::budget::in_reading_child`]) or `--no-network`: the login route's sign-in is "not
    /// checked" (no `mimo models`, no sign-in link, no leftover removed); the endpoint route checks
    /// its key variable by NAME only.
    NotChecked,
    /// Local files only (the consult preflight): the sign-in file exists / the key variable is set.
    Local,
    /// Local plus one process: `mimo models` with the sign-in linked for the listing (login) or
    /// `mimo --version` (endpoint).
    Probe,
}

/// (C3) The mimo engine's credential for `c3 providers` and the consult preflight - never a live
/// request. Auth login (`endpoint` `None`): the launcher and [`mimo_login_sign_in`] (not at all
/// with [`MimoCheck::NotChecked`]). Auth endpoint: the launcher, the key variable set (by NAME; the
/// value is never read beyond "not empty"), and - [`MimoCheck::Probe`] - that `mimo --version`
/// runs. A recorded usable reply on this route answers like the other engines.
pub fn mimo_credential(
    launcher: &str,
    endpoint: Option<&ClaudeEndpoint>,
    recent_usable_minutes: Option<i64>,
    check: MimoCheck,
) -> c3_core::credential::CredentialResult {
    use c3_core::credential::{CredentialResult, State};
    if launcher.trim().is_empty() {
        return CredentialResult::missing("mimo CLI not found on PATH");
    }
    let probe_version = check == MimoCheck::Probe;
    let Some(ep) = endpoint else {
        if let Some(m) = recent_usable_minutes {
            return CredentialResult::ok(format!(
                "signed in (mimo CLI sign-in); usable reply {m} min ago"
            ));
        }
        if check == MimoCheck::NotChecked {
            if crate::budget::in_reading_child() {
                return crate::providers::child_sign_in_not_checked();
            }
            return CredentialResult::with_detail(
                State::Unknown,
                "sign-in not checked",
                format!(
                    "not checked (launcher present; run {})",
                    c3_core::spelling::providers_cmd()
                ),
            );
        }
        return mimo_login_sign_in(launcher, probe_version);
    };
    let set = std::env::var(&ep.env_key)
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);
    if !set {
        return CredentialResult::missing(format!(
            "env {} not set (the key of the mimo endpoint {})",
            ep.env_key, ep.base_url
        ));
    }
    if let Some(m) = recent_usable_minutes {
        return CredentialResult::ok(format!(
            "env {} set; usable reply {m} min ago; endpoint {}",
            ep.env_key, ep.base_url
        ));
    }
    if !probe_version {
        return CredentialResult::ok(format!(
            "env {} set; endpoint {} (the key itself is checked by the first turn)",
            ep.env_key, ep.base_url
        ));
    }
    match mimo_version(launcher) {
        Ok(v) => CredentialResult::ok(format!(
            "env {} set; mimo {v} runs; endpoint {} (the key itself is checked by the first turn)",
            ep.env_key, ep.base_url
        )),
        Err(why) => CredentialResult::missing(format!(
            "env {} set, but `mimo --version` did not run: {why}",
            ep.env_key
        )),
    }
}

/// The mimo home of C3's reviewer turns: `<codex home>/c3/mimo-home`, a folder only this account
/// can open ([`crate::state_dir::ensure_private_dir`]) - it holds the sessions (the reviewed code a
/// turn read included). Stable across runs, so a session can be resumed and exported.
pub fn mimo_home() -> Result<PathBuf, String> {
    let codex_home = crate::providers::get_codex_home();
    if codex_home.trim().is_empty() {
        return Err("no Codex home (CODEX_HOME / ~/.codex) for the mimo home".to_string());
    }
    let home = Path::new(&codex_home).join("c3").join("mimo-home");
    crate::state_dir::ensure_private_dir(&home)?;
    Ok(home)
}

// --------------------------------------------------------------------------- login mode
//
// (C3) Auth `login`, the default: the mimo CLI's own sign-in; C3 never handles a credential and the
// child gets no key variable ([`mimo_child_env_name_allowed`]). Measured on mimo 0.1.18 under the
// operator's sign-in (2026-12-08, no auth file ever read):
//
// * the sign-in lives in the default data directory's `auth.json` (`mimo debug paths`: data
//   `~/.local/share/mimocode`, or `<MIMOCODE_HOME>/data` when that variable is set);
// * `mimo models` lists the pay-as-you-go `xiaomi/<model>` entries with or without a sign-in, and
//   the Token Plan ones (`xiaomi-token-plan-<region>/<model>`) only while the CLI sees that
//   credential - no model request, no account data ([`parse_login_providers`]); `mimo providers
//   whoami` prints the account's user id and is never used;
// * the pay-as-you-go `xiaomi` route answered 402 "Insufficient account balance" - the billing guard
//   ([`c3_core::mimo::login_billing_problem`]) keeps it refused without `api_billing`;
// * a private `MIMOCODE_HOME` without the sign-in answers 401 "Invalid API Key: Please provide valid
//   API Key" (exit 0) - the missing-sign-in shape, failure class `auth`;
// * `mimo export` and `mimo session list` read the home's own database and need no sign-in (a
//   session made with the link was listed and exported after the link was removed);
// * the CLI's own hand-over of a sign-in is `MIMOCODE_AUTH_CONTENT` (the auth JSON as a variable's
//   value), which needs the parent to hold the credential - forbidden to C3. So a login process
//   shares EXACTLY one file of the user's home, and only while it runs: [`SignInLink`] gives the
//   private home's `data/auth.json` another name for the operator's own sign-in file (a hard link on
//   Windows, where a file symlink needs Administrator rights - measured; a symlink elsewhere), made
//   with the home lock held and removed - C3's own directory entry, never the operator's file - when
//   the process ended. Everything else of the user's home stays out (the private home owns the
//   data, cache, config and state directories and its own session database; the isolation switches
//   keep project config, plugins, skills, Claude Code imports and provider env keys off).

/// The provider an argv shows while the login provider is not known yet (no roster key, nothing
/// discovered): the shape of the id a Token Plan sign-in gives.
pub const MIMO_LOGIN_PROVIDER_PLACEHOLDER: &str = "xiaomi-token-plan-<region>";

/// `-m` of a signed-in run: the provider `/` the model ([`MIMO_LOGIN_PROVIDER_PLACEHOLDER`] while
/// the provider is unknown).
pub fn mimo_login_model_ref(provider: &str, model: &str) -> String {
    let p = provider.trim();
    let p = if p.is_empty() {
        MIMO_LOGIN_PROVIDER_PLACEHOLDER
    } else {
        p
    };
    format!("{p}/{}", model.trim())
}

/// The default data directory of the mimo CLI (where its sign-in lives): `<MIMOCODE_HOME>/data`
/// when that variable is set to an absolute path, else `$XDG_DATA_HOME/mimocode` (default
/// `~/.local/share/mimocode` - measured with `mimo debug paths` on 0.1.18). Never opens anything.
pub fn mimo_user_data_dir() -> Option<PathBuf> {
    user_data_dir(
        std::env::var_os("MIMOCODE_HOME").as_deref(),
        std::env::var_os("XDG_DATA_HOME").as_deref(),
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .as_deref(),
    )
}

/// [`mimo_user_data_dir`] over explicit values (its unit test).
fn user_data_dir(
    mimocode_home: Option<&std::ffi::OsStr>,
    xdg_data_home: Option<&std::ffi::OsStr>,
    home: Option<&std::ffi::OsStr>,
) -> Option<PathBuf> {
    if let Some(h) = mimocode_home {
        let p = PathBuf::from(h);
        if p.is_absolute() {
            return Some(p.join("data"));
        }
    }
    if let Some(x) = xdg_data_home {
        let p = PathBuf::from(x);
        if p.is_absolute() {
            return Some(p.join("mimocode"));
        }
    }
    let home = PathBuf::from(home?);
    if home.as_os_str().is_empty() {
        return None;
    }
    Some(home.join(".local").join("share").join("mimocode"))
}

/// The operator's sign-in file (`auth.json` in [`mimo_user_data_dir`]) - named so a login process
/// can share exactly this one file; C3 never opens its content.
pub fn mimo_user_auth_path() -> Option<PathBuf> {
    Some(mimo_user_data_dir()?.join("auth.json"))
}

/// The operator's own `MIMOCODE_HOME` (absolute) - the home a login turn that falls back to the
/// operator's home runs with (inherited `MIMOCODE_*` never reach a child, so it is named again);
/// `None` = the CLI's default directories.
fn operator_mimocode_home() -> Option<PathBuf> {
    std::env::var_os("MIMOCODE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

/// Test mode only (`CODEX_CONSULT_TEST_MIMO_LINK_FAIL=1`): the sign-in link "cannot be made" - how
/// the tests reach the fallback to the operator's own home without a second volume.
const LINK_FAIL_HOOK: &str = "CODEX_CONSULT_TEST_MIMO_LINK_FAIL";

/// The private home's name for the operator's sign-in file while a login process runs.
fn sign_in_link_path(home: &Path) -> PathBuf {
    home.join("data").join("auth.json")
}

/// Whether `a` and `b` name the same directory entry (parents resolved; ASCII case ignored on
/// Windows) - a hard link's two names are two entries, so this is about the NAME, not the file.
fn same_entry(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| -> String {
        let parent = p
            .parent()
            .and_then(|d| std::fs::canonicalize(d).ok())
            .unwrap_or_else(|| p.parent().map(Path::to_path_buf).unwrap_or_default());
        let full = parent.join(p.file_name().unwrap_or_default());
        let s = full.to_string_lossy().replace('/', "\\");
        if cfg!(windows) {
            s.to_ascii_lowercase()
        } else {
            s
        }
    };
    norm(a) == norm(b)
}

/// Remove C3's own `<home>/data/auth.json` entry: the sign-in link of a process that ended, or one
/// a crashed run left. Only that directory entry - a hard link's other name (the operator's file)
/// and a symlink's target stay as they are; a directory there is left alone, and nothing is removed
/// when that entry IS the operator's sign-in file (an operator `MIMOCODE_HOME` naming C3's home).
/// `Ok(true)` = an entry was removed.
fn remove_sign_in_link(home: &Path) -> Result<bool, String> {
    let link = sign_in_link_path(home);
    let Ok(meta) = link.symlink_metadata() else {
        return Ok(false);
    };
    if meta.is_dir() {
        return Err(format!(
            "{} is a directory, not a sign-in link; left alone",
            link.display()
        ));
    }
    if mimo_user_auth_path().is_some_and(|user| same_entry(&link, &user)) {
        return Err(format!(
            "{} is the operator's own sign-in file (MIMOCODE_HOME names C3's mimo home); left alone",
            link.display()
        ));
    }
    std::fs::remove_file(&link)
        .map(|_| true)
        .map_err(|e| format!("cannot remove the sign-in link {}: {e}", link.display()))
}

/// The operator's sign-in shared into C3's private mimo home for exactly as long as this guard
/// lives: made with the home lock held, right before a login process starts, and removed when the
/// guard is dropped - after the process ended, on every early return and while unwinding. Only
/// C3's own directory entry is ever removed ([`remove_sign_in_link`]).
pub struct SignInLink {
    home: PathBuf,
    /// `false` once [`SignInLink::remove`] ran (the drop then has nothing left to do).
    armed: bool,
}

impl SignInLink {
    /// The link's path (`<home>/data/auth.json`).
    pub fn path(&self) -> PathBuf {
        sign_in_link_path(&self.home)
    }

    /// Remove the link now (its process ended), saying why when it could not be removed (a process
    /// of the tree still holding it open) - the next start or sign-in check removes it then.
    pub fn remove(mut self) -> Result<(), String> {
        self.armed = false;
        remove_sign_in_link(&self.home).map(|_| ())
    }
}

impl Drop for SignInLink {
    fn drop(&mut self) {
        if self.armed {
            let _ = remove_sign_in_link(&self.home);
        }
    }
}

/// Give `<home>/data/auth.json` another name for `user_auth` - a hard link on Windows (a file
/// symlink needs Administrator rights or Developer Mode - measured), a symlink elsewhere - after
/// removing a leftover there. The content is never opened. CALL WITH THE HOME LOCK HELD.
fn link_sign_in(home: &Path, user_auth: &Path) -> Result<SignInLink, String> {
    if c3_core::test_hooks::hook(LINK_FAIL_HOOK).is_some_and(|v| v.trim() == "1") {
        return Err("the file system refused the link (test hook)".to_string());
    }
    let link = sign_in_link_path(home);
    if same_entry(&link, user_auth) {
        return Err(format!(
            "the operator's sign-in file already is {} (MIMOCODE_HOME names C3's mimo home)",
            link.display()
        ));
    }
    let dir = home.join("data");
    std::fs::create_dir_all(&dir).map_err(|e| {
        format!(
            "cannot create the mimo home's data directory {}: {e}",
            dir.display()
        )
    })?;
    remove_sign_in_link(home)?;
    #[cfg(windows)]
    std::fs::hard_link(user_auth, &link)
        .map_err(|e| format!("cannot hard-link the sign-in file: {e}"))?;
    #[cfg(not(windows))]
    std::os::unix::fs::symlink(user_auth, &link)
        .map_err(|e| format!("cannot symlink the sign-in file: {e}"))?;
    Ok(SignInLink {
        home: home.to_path_buf(),
        armed: true,
    })
}

/// Where a login-mode mimo process runs, prepared with the home lock held ([`prepare_login_home`]).
pub enum LoginHome {
    /// C3's private home; `link` shares the sign-in while the value lives (`None` when the operator
    /// has no sign-in file - the CLI then answers 401 and the turn fails `auth`).
    Private { link: Option<SignInLink> },
    /// The operator's own mimo home: the link could not be made (`why`).
    Operator { why: String },
}

impl LoginHome {
    /// The process's `MIMOCODE_HOME` (`None` = the CLI's default directories).
    fn run_home(&self, home: &Path) -> Option<PathBuf> {
        match self {
            LoginHome::Private { .. } => Some(home.to_path_buf()),
            LoginHome::Operator { .. } => operator_mimocode_home(),
        }
    }

    /// The run's notice when the process runs in the operator's own home.
    pub fn notice(&self) -> Option<String> {
        match self {
            LoginHome::Operator { why } => Some(mimo_login_fallback_notice(why)),
            LoginHome::Private { .. } => None,
        }
    }

    /// End the sharing (the process ended): the link removed now; `Some` = the notice of a link that
    /// could not be removed (it goes at the next start or sign-in check).
    pub fn end(self) -> Option<String> {
        match self {
            LoginHome::Private { link: Some(l) } => l.remove().err().map(|why| {
                format!("mimo: {why}; C3 removes it at the next mimo turn or sign-in check")
            }),
            _ => None,
        }
    }
}

/// Share the sign-in into C3's private `home` for one login process, or - when the link cannot be
/// made (a hard link joins two names on ONE volume: a codex home on another drive is the realistic
/// case) - fall back to the operator's own mimo home. CALL WITH THE HOME LOCK HELD.
fn prepare_login_home(home: &Path) -> LoginHome {
    let Some(user_auth) = mimo_user_auth_path().filter(|p| p.is_file()) else {
        return LoginHome::Private { link: None };
    };
    match link_sign_in(home, &user_auth) {
        Ok(link) => LoginHome::Private { link: Some(link) },
        Err(why) => LoginHome::Operator { why },
    }
}

/// The one notice line of a login turn that ran in the operator's own mimo home.
pub fn mimo_login_fallback_notice(why: &str) -> String {
    format!(
        "mimo: the sign-in could not be linked into C3's private mimo home ({why}), so this login turn ran in the operator's own mimo home - the operator's global mimo configuration is read there and the session is listed in the operator's session list; C3's read-only permission (MIMOCODE_PERMISSION, deny by default) and the isolation switches still applied"
    )
}

/// The `MIMOCODE_*` values of a local listing (`mimo models`): the home (`None` = the CLI's default
/// directories) and the isolation switches - no inline config, no permission.
fn mimo_listing_env(run_home: Option<&Path>) -> Vec<(String, String)> {
    match run_home {
        Some(h) => mimo_base_env(h),
        None => MIMO_ISOLATION_ENV
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    }
}

/// The Token Plan provider ids a `mimo models` listing names (`<provider>/<model> - window ...`,
/// one model per line): every distinct `xiaomi-token-plan-<region>`
/// ([`c3_core::mimo::plan_provider`]), sorted. Other providers (the pay-as-you-go `xiaomi`, listed
/// with or without a sign-in) are left out.
pub fn parse_login_providers(models_out: &str) -> Vec<String> {
    let mut ids: Vec<String> = models_out
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .filter_map(|tok| tok.split_once('/').map(|(p, _)| p.to_string()))
        .filter(|p| c3_core::mimo::plan_provider(p))
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// The discovered Token Plan providers of this process, per launcher (a successful listing only).
fn discovery_cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, Vec<String>>> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, Vec<String>>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn cached_discovery(launcher: &str) -> Option<Vec<String>> {
    discovery_cache()
        .lock()
        .ok()
        .and_then(|m| m.get(launcher).cloned())
}

fn cache_discovery(launcher: &str, ids: &[String]) {
    if let Ok(mut m) = discovery_cache().lock() {
        m.insert(launcher.to_string(), ids.to_vec());
    }
}

/// (0.2.17) Drop the discovered providers of `launcher`: a login turn that failed `auth` (no
/// provider, or the CLI's 401) makes the next turn of this process - a long-lived MCP server
/// included - list them again, so a sign-in made meanwhile is seen.
fn forget_discovery(launcher: &str) {
    if let Ok(mut m) = discovery_cache().lock() {
        m.remove(launcher);
    }
}

/// `mimo models` with the sign-in visible (`login_home` prepared, the home lock held): the Token
/// Plan provider ids it lists. `home` holds the output files.
fn discover_in(launcher: &str, home: &Path, login_home: &LoginHome) -> Result<Vec<String>, String> {
    let run_home = login_home.run_home(home);
    let out = run_mimo_local(
        launcher,
        &["models"],
        home,
        &mimo_child_env(""),
        &mimo_listing_env(run_home.as_deref()),
        home,
        MIMO_LOCAL_TIMEOUT,
    )?;
    Ok(parse_login_providers(&out))
}

/// The signed-in Token Plan providers, listed once per process (cached per launcher): with C3's
/// mimo home locked (waiting up to `wait` for a running turn), a leftover link removed, and the
/// sign-in linked for the listing only.
pub fn mimo_login_providers(
    launcher: &str,
    wait: std::time::Duration,
) -> Result<Vec<String>, String> {
    if launcher.trim().is_empty() {
        return Err("the mimo CLI was not found".to_string());
    }
    if let Some(ids) = cached_discovery(launcher) {
        return Ok(ids);
    }
    // (0.2.17) a reading child starts no mimo process and makes no sign-in link
    if crate::budget::in_reading_child() {
        return Err("not listed inside a C3 child".to_string());
    }
    let home = mimo_home()?;
    let _lock = lock_home(&home, wait)?;
    let _ = remove_sign_in_link(&home);
    let login_home = prepare_login_home(&home);
    let ids = discover_in(launcher, &home, &login_home);
    drop(login_home);
    let ids = ids?;
    cache_discovery(launcher, &ids);
    Ok(ids)
}

/// The provider of a login turn: the roster entry's `ext.c3.login_provider` (`roster_value`), else
/// the ONE discovered Token Plan provider. `Err((class, why))`: several -> `capability`, naming the
/// roster key; none -> `auth` with the sign-in step.
pub fn pick_login_provider(
    roster_value: &str,
    discovered: &[String],
) -> Result<String, (String, String)> {
    if !roster_value.trim().is_empty() {
        return Ok(roster_value.trim().to_string());
    }
    match discovered {
        [one] => Ok(one.clone()),
        [] => Err((
            "auth".to_string(),
            format!(
                "the mimo CLI lists no signed-in Xiaomi MiMo Token Plan provider {}",
                mimo_login_hint("")
            ),
        )),
        many => Err((
            "capability".to_string(),
            format!(
                "the mimo CLI lists several signed-in Token Plan providers ({}); name the one to use in the roster entry's {}",
                many.join(", "),
                c3_core::mimo::LOGIN_PROVIDER_KEY
            ),
        )),
    }
}

/// [`pick_login_provider`] over [`mimo_login_providers`]: the provider of a login turn, or why there
/// is none (a listing that did not run is class `unknown`).
pub fn mimo_resolve_login_provider(
    roster_value: &str,
    launcher: &str,
    wait: std::time::Duration,
) -> Result<String, (String, String)> {
    if !roster_value.trim().is_empty() {
        return Ok(roster_value.trim().to_string());
    }
    let ids = mimo_login_providers(launcher, wait).map_err(|why| {
        (
            "unknown".to_string(),
            format!("`mimo models` did not list the signed-in providers: {why}"),
        )
    })?;
    pick_login_provider("", &ids)
}

/// The local "signed in" check of auth login for `c3 providers` and the preflight: never a secret's
/// content and never a model request. A leftover sign-in link is removed first (only when no turn
/// holds C3's mimo home - a running turn's link is its own). `probe` = the check may start a
/// process: `mimo models` with the sign-in linked for the listing only, naming the Token Plan
/// providers ([`parse_login_providers`]).
pub fn mimo_login_sign_in(launcher: &str, probe: bool) -> c3_core::credential::CredentialResult {
    use c3_core::credential::CredentialResult;
    if launcher.trim().is_empty() {
        return CredentialResult::missing("mimo CLI not found on PATH");
    }
    // (0.2.17) a reading child checks nothing here: no lock, no link, no process
    if crate::budget::in_reading_child() {
        return crate::providers::child_sign_in_not_checked();
    }
    let Some(auth) = mimo_user_auth_path() else {
        return CredentialResult::unknown(
            "the mimo sign-in file's directory could not be resolved (HOME / XDG_DATA_HOME / MIMOCODE_HOME)"
                .to_string(),
        );
    };
    let home = match mimo_home() {
        Ok(h) => h,
        Err(why) => return CredentialResult::unknown(why),
    };
    let lock = lock_home(&home, std::time::Duration::ZERO).ok();
    if lock.is_some() {
        let _ = remove_sign_in_link(&home);
    }
    if !auth.is_file() {
        return CredentialResult::missing(format!(
            "no mimo sign-in file at {} {}",
            auth.display(),
            mimo_login_hint("")
        ));
    }
    if !probe {
        return CredentialResult::ok(format!(
            "a mimo sign-in file exists at {} (its content is never read; a probed check names the signed-in provider)",
            auth.display()
        ));
    }
    let ids = match cached_discovery(launcher) {
        Some(ids) => ids,
        None => {
            if lock.is_none() {
                return CredentialResult::ok(format!(
                    "a mimo sign-in file exists at {} (a mimo turn holds C3's mimo home right now, so its providers were not listed)",
                    auth.display()
                ));
            }
            let login_home = prepare_login_home(&home);
            let listed = discover_in(launcher, &home, &login_home);
            drop(login_home);
            match listed {
                Ok(ids) => {
                    cache_discovery(launcher, &ids);
                    ids
                }
                Err(why) => {
                    return CredentialResult::unknown(format!(
                        "`mimo models` did not run: {why} (a sign-in file exists at {})",
                        auth.display()
                    ))
                }
            }
        }
    };
    drop(lock);
    match ids.as_slice() {
        [one] => CredentialResult::ok(format!(
            "signed in (Token Plan provider {one}; the mimo CLI's own credential in {}, never read by C3)",
            auth.display()
        )),
        [] => CredentialResult::missing(format!(
            "the mimo sign-in at {} gives no Xiaomi MiMo Token Plan provider {}",
            auth.display(),
            mimo_login_hint("")
        )),
        many => CredentialResult::ok(format!(
            "signed in (Token Plan providers {}: a login entry names its one in {}; the credential in {} is never read by C3)",
            many.join(", "),
            c3_core::mimo::LOGIN_PROVIDER_KEY,
            auth.display()
        )),
    }
}

/// The failure class of a missing or expired sign-in, from a login turn's error (`None` = not a
/// sign-in failure; the turn keeps [`mimo_failure_class`]'s). Measured, no sign-in in the home
/// answers `APIError` 401 "Invalid API Key: Please provide valid API Key" (a resumed turn on
/// stderr: `AI_APICallError` 401 "Invalid API Key"); an expired sign-in is unmeasured (it would
/// answer from the same key check) and is not distinguished here.
pub fn mimo_login_failure_class(e: &MimoError) -> Option<&'static str> {
    (e.status == Some(401) || e.message.to_ascii_lowercase().contains("invalid api key"))
        .then_some("auth")
}

/// What a login turn whose sign-in failed adds to its failure (C3 never signs in or out): the
/// operator's step, naming the provider when one is known (`""` = none was found).
pub fn mimo_login_hint(provider: &str) -> String {
    let p = provider.trim();
    if p.is_empty() {
        "(the mimo CLI's sign-in is missing or expired: sign in with `mimo providers login` - the operator's own step; C3 never signs in)".to_string()
    } else {
        format!("(the mimo CLI's sign-in is missing or expired: sign in with `mimo providers login -p {p}` - the operator's own step; C3 never signs in)")
    }
}

/// The inline config of a login turn (`MIMOCODE_CONFIG_CONTENT`): no provider of C3's - the
/// signed-in CLI's own built-in one ([`mimo_login_model_ref`]) - no auto-update/share/snapshot, and
/// the repository's `AGENTS.md` as the only instructions. No `variants`: measured on 0.1.18, the
/// built-in models' catalog entries declare only a reasoning toggle (`reasoning_options:
/// [{type:"toggle"}]`, no effort levels), so `--variant` is accepted and silently ignored on this
/// route (the endpoint route's inline config is what defines low/medium/high there).
pub fn mimo_login_config_json(provider: &str, model: &str, agents_md: Option<&Path>) -> String {
    let mut cfg = serde_json::Map::new();
    cfg.insert(
        "$schema".into(),
        Value::String("https://mimo.xiaomi.com/mimocode/config.json".into()),
    );
    cfg.insert(
        "model".into(),
        Value::String(mimo_login_model_ref(provider, model)),
    );
    cfg.insert("autoupdate".into(), Value::Bool(false));
    cfg.insert("share".into(), Value::String("disabled".into()));
    cfg.insert("snapshot".into(), Value::Bool(false));
    let instructions: Vec<Value> = agents_md
        .map(|p| vec![Value::String(p.to_string_lossy().into_owned())])
        .unwrap_or_default();
    cfg.insert("instructions".into(), Value::Array(instructions));
    serde_json::to_string(&Value::Object(cfg)).unwrap_or_default()
}

/// Point a planned mimo argv at its route: `login_provider` `Some` (auth login) replaces the
/// `-m <provider>/<model>` value with [`mimo_login_model_ref`] of that provider; `None` (auth
/// endpoint) keeps `plan_mimo`'s `c3-mimo/<model>`.
pub fn mimo_route_args(args: &mut [String], login_provider: Option<&str>) {
    let Some(provider) = login_provider else {
        return;
    };
    if let Some(i) = args.iter().position(|a| a == "-m") {
        if let Some(v) = args.get_mut(i + 1) {
            let model = v
                .split_once('/')
                .map(|(_, m)| m.to_string())
                .unwrap_or_else(|| v.clone());
            *v = mimo_login_model_ref(provider, &model);
        }
    }
}

/// The home's lock: held while a turn (and its export) runs, released when dropped. Two mimo
/// processes on one home collide on its SQLite database.
struct HomeLock(#[allow(dead_code)] std::fs::File);

/// Take the home's lock (`<home>/c3-run.lock`), waiting up to `wait` for another C3 mimo turn to
/// end. `Err` names why (never anything secret).
fn lock_home(home: &Path, wait: std::time::Duration) -> Result<HomeLock, String> {
    let path = home.join("c3-run.lock");
    let f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(|e| format!("cannot open the mimo home's lock {}: {e}", path.display()))?;
    let start = std::time::Instant::now();
    let mut delay = std::time::Duration::from_millis(50);
    loop {
        match f.try_lock() {
            Ok(()) => return Ok(HomeLock(f)),
            Err(std::fs::TryLockError::WouldBlock) => {}
            Err(std::fs::TryLockError::Error(e)) => {
                return Err(format!("cannot lock the mimo home {}: {e}", home.display()))
            }
        }
        if start.elapsed() >= wait {
            return Err(format!(
                "another mimo turn held the mimo home {} for {} s (two mimo processes on one home collide on its database); nothing was started",
                home.display(),
                start.elapsed().as_secs()
            ));
        }
        std::thread::sleep(delay);
        delay = (delay * 2).min(std::time::Duration::from_secs(1));
    }
}

/// Milliseconds since the Unix epoch (mimo's `time.created` / `timestamp` unit).
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// How much earlier than the spawn a turn's user message may be stamped and still be this turn's.
const TURN_CLOCK_SLACK_MS: i64 = 2_000;

/// A local `mimo` subcommand (`export`, `session list`) gets this long.
const MIMO_LOCAL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(90);

impl MimoEngine {
    fn inner(&self) -> SubprocessEngine {
        SubprocessEngine::new(EngineKind::Mimo)
    }

    fn files_for(&self, kind: TurnKind) -> &TurnFiles {
        match kind {
            TurnKind::Primary => &self.primary,
            _ => &self.secondary,
        }
    }

    fn run_argv(&self, turn: &TurnRequest) -> Result<Vec<String>, EngineError> {
        match self.plan(&turn.request)? {
            LaunchPlan::Subprocess(a) => Ok(a.args),
            LaunchPlan::Http(_) => Err(EngineError::MissingField("subprocess argv")),
        }
    }

    /// Auth login: no endpoint (the mimo CLI's own sign-in).
    fn login(&self) -> bool {
        self.endpoint.is_none()
    }

    fn expect_thread(turn: &TurnRequest) -> String {
        match &turn.request.mode {
            Mode::Resume { thread, .. } => thread.clone(),
            _ => String::new(),
        }
    }

    fn refuse(class: &str, message: String) -> MimoRun {
        MimoRun {
            outcome: AttemptOutcome::ProviderFailure {
                failure: c3_core::ledger::ProviderFailure {
                    class: class.into(),
                    code: String::new(),
                    message,
                    ..Default::default()
                },
                exit_code: None,
            },
            turn: MimoTurn::default(),
        }
    }

    /// Why this turn may not start (`None` = it may): the worktree, the route (auth login: its home
    /// and the login billing guard; auth endpoint: the endpoint and its billing guard) and the model
    /// - each checked before anything is spawned.
    fn launch_problem(&self, model: &str) -> Option<(String, String)> {
        if !is_throwaway_worktree(&self.cwd) {
            return Some((
                "capability".into(),
                format!(
                    "mimo runs only in a throwaway worktree, and {} is not one; refusing to launch",
                    self.cwd.display()
                ),
            ));
        }
        let Some(ep) = &self.endpoint else {
            // (a provider still to be discovered is checked once known, under the home lock)
            if !self.login_provider.is_empty() {
                let why = c3_core::mimo::login_billing_problem(
                    &self.login_provider,
                    self.api_billing_accepted,
                    self.endpoint_from_roster,
                );
                if !why.is_empty() {
                    return Some(("capability".into(), why));
                }
            }
            let why = c3_core::mimo::model_problem(model);
            if !why.is_empty() {
                return Some(("capability".into(), format!("the mimo model {why}")));
            }
            return None;
        };
        let why = c3_core::claude::endpoint_problem(Some(ep));
        if !why.is_empty() {
            return Some((
                "capability".into(),
                format!("the mimo endpoint is not usable: {why}"),
            ));
        }
        let why = c3_core::mimo::billing_problem(
            &ep.host_name,
            self.api_billing_accepted,
            self.endpoint_from_roster,
        );
        if !why.is_empty() {
            return Some(("capability".into(), why));
        }
        let why = c3_core::mimo::model_problem(model);
        if !why.is_empty() {
            return Some(("capability".into(), format!("the mimo model {why}")));
        }
        None
    }

    /// Run a local `mimo` subcommand (`export <id>`, `session list --format json`) in the turn's
    /// worktree with the turn's environment; its stdout, or `None` when it did not run cleanly.
    fn run_local(
        &self,
        args: &[&str],
        child_env: &[(String, String)],
        forced_env: &[(String, String)],
        home: &Path,
    ) -> Option<String> {
        run_mimo_local(
            &self.launcher,
            args,
            &self.cwd,
            child_env,
            forced_env,
            home,
            MIMO_LOCAL_TIMEOUT,
        )
        .ok()
    }

    /// Run one turn and return the outcome plus the parsed detail.
    pub fn run_detailed(&self, turn: &TurnRequest) -> Result<MimoRun, EngineError> {
        let mut args = self.run_argv(turn)?;
        if let Some((class, why)) = self.launch_problem(&turn.request.model) {
            return Ok(Self::refuse(&class, why));
        }
        // `home`: C3's private folder (the lock, the local commands' output files, the run's
        // MIMOCODE_HOME unless a login turn falls back to the operator's own home)
        let home = match mimo_home() {
            Ok(h) => h,
            Err(e) => return Ok(Self::refuse("capability", e)),
        };
        let timeout = std::time::Duration::from_secs_f64(turn.request.timeout_sec.max(0.0));
        // The lock lives in C3's private home whatever the run's home is: it serialises C3's own
        // mimo turns (two mimo processes on one home collide on its SQLite database), and on the
        // login fallback (the operator's own home) it must not write into the operator's data dir.
        // Declared BEFORE the sign-in link, so the link is always removed before it is released.
        let _lock = match lock_home(&home, timeout.max(std::time::Duration::from_secs(1))) {
            Ok(l) => l,
            Err(e) => return Ok(Self::refuse("transport", e)),
        };
        // a sign-in link a crashed run left: never reaches a turn of either mode
        let _ = remove_sign_in_link(&home);
        // Auth login: the sign-in shared for THIS process only (dropped right after it ended), the
        // provider (given, else discovered with the link in place) and its billing guard.
        let mut login_home: Option<LoginHome> = None;
        let mut login_provider = String::new();
        let mut notices: Vec<String> = Vec::new();
        if self.login() {
            let lh = prepare_login_home(&home);
            login_provider = if !self.login_provider.is_empty() {
                self.login_provider.clone()
            } else {
                let listed = match cached_discovery(&self.launcher) {
                    Some(ids) => Ok(ids),
                    None => discover_in(&self.launcher, &home, &lh).inspect(|ids| {
                        cache_discovery(&self.launcher, ids);
                    }),
                };
                let picked = listed
                    .map_err(|why| {
                        (
                            "unknown".to_string(),
                            format!("`mimo models` did not list the signed-in providers: {why}"),
                        )
                    })
                    .and_then(|ids| pick_login_provider("", &ids));
                match picked {
                    Ok(p) => p,
                    Err((class, why)) => {
                        if class == "auth" {
                            forget_discovery(&self.launcher);
                        }
                        return Ok(Self::refuse(&class, format!("{why}; nothing was started")));
                    }
                }
            };
            let why = c3_core::mimo::login_billing_problem(
                &login_provider,
                self.api_billing_accepted,
                self.endpoint_from_roster,
            );
            if !why.is_empty() {
                return Ok(Self::refuse("capability", why));
            }
            mimo_route_args(&mut args, Some(&login_provider));
            if let Some(n) = lh.notice() {
                println!("WARNING: {n}");
                notices.push(n);
            }
            login_home = Some(lh);
        }
        let run_home: Option<PathBuf> = match &login_home {
            Some(lh) => lh.run_home(&home),
            None => Some(home.clone()),
        };
        let agents = self.cwd.join("AGENTS.md");
        let agents_md = agents.is_file().then_some(agents.as_path());
        let (config, key_env) = match &self.endpoint {
            Some(ep) => (
                mimo_config_json(&ep.base_url, &ep.env_key, &turn.request.model, agents_md),
                ep.env_key.clone(),
            ),
            None => (
                mimo_login_config_json(&login_provider, &turn.request.model, agents_md),
                String::new(),
            ),
        };
        let child_env = mimo_child_env(&key_env);
        let forced_env = mimo_forced_env(run_home.as_deref(), &config);

        let files = self.files_for(turn.kind);
        let is_primary = matches!(turn.kind, TurnKind::Primary);
        let started_ms = now_ms();
        let spawn = SpawnRequest {
            launcher: &self.launcher,
            argv: &args,
            cwd: &self.cwd,
            prompt_delivery: self.inner().capabilities().prompt_delivery,
            stdin_text: &turn.request.prompt,
            events_path: &files.events,
            stderr_path: &files.stderr,
            timeout,
            stall_sec: if is_primary { self.stall_sec } else { 0 },
            kick_path: self.kick_path.as_deref(),
            // mimo reports a tool call only once it completed: nothing is ever in flight
            tool_flight: None,
            on_running: self
                .on_running
                .as_ref()
                .map(|a| a.as_ref() as &dyn Fn(u32, String)),
            on_kill: self.on_kill.as_ref().map(|a| {
                a.as_ref()
                    as &dyn Fn(super::subprocess::KillEvent<'_>) -> super::subprocess::KillRecord
            }),
            env: Some(child_env.as_slice()),
            crt_quote: true,
            extra_env: &forced_env,
            budget: None,
        };
        let result = run_turn(&spawn);
        // The sign-in link ends with the process: everything after the turn (`mimo export`,
        // `mimo session list`) reads the home's own database and runs without it.
        if let Some(n) = login_home.take().and_then(LoginHome::end) {
            println!("WARNING: {n}");
            notices.push(n);
        }

        if !result.started {
            return Ok(MimoRun {
                outcome: AttemptOutcome::LaunchFailed {
                    child_exists: false,
                    message: result
                        .error
                        .unwrap_or_else(|| "the mimo process did not start".into()),
                },
                turn: MimoTurn::default(),
            });
        }

        let events_text = read_text(&files.events);
        use super::subprocess::TurnStop;
        let killed = !matches!(result.stop, TurnStop::Exited);
        let mut events = read_mimo_events(&events_text, true);
        let expect_thread = Self::expect_thread(turn);

        if killed {
            let sid = [
                events.session.clone(),
                stderr_session(&result.stderr),
                expect_thread.clone(),
            ]
            .into_iter()
            .find(|s| is_mimo_session(s))
            .unwrap_or_default();
            let conversation = if sid.is_empty() {
                ConversationTrust::None
            } else {
                ConversationTrust::Candidate(ConversationId(sid))
            };
            let partial = mimo_salvage(&events_text);
            let survivors = result.survivors.clone();
            let kill = result.kill.clone();
            let wall_seconds = result.wall_seconds;
            let outcome = match result.stop {
                TurnStop::Stall => AttemptOutcome::Stopped {
                    kind: c3_core::engine::StopKind::Stall {
                        silent_seconds: result.silent_seconds,
                        tool_open_seconds: result.tool_open_seconds,
                        open_tools: result.open_tools.clone(),
                        last_event: result.last_event.clone(),
                    },
                    partial,
                    survivors,
                    conversation,
                    kill: kill.clone(),
                    wall_seconds,
                },
                TurnStop::Kick => AttemptOutcome::Stopped {
                    kind: c3_core::engine::StopKind::Kick,
                    partial,
                    survivors,
                    conversation,
                    kill: kill.clone(),
                    wall_seconds,
                },
                _ => AttemptOutcome::TimedOut {
                    partial,
                    survivors,
                    conversation,
                    kill: kill.clone(),
                    wall_seconds,
                },
            };
            return Ok(MimoRun {
                outcome,
                turn: MimoTurn {
                    warnings: notices,
                    ..MimoTurn::default()
                },
            });
        }

        // An incomplete stream without an error (measured: a resumed turn's stdout is often empty,
        // and a new turn's can be too) - the session's export is the record of the turn.
        let mut source = "stream";
        if !events.completed && events.error.is_none() {
            let mut sid = [
                events.session.clone(),
                stderr_session(&result.stderr),
                expect_thread.clone(),
            ]
            .into_iter()
            .find(|s| is_mimo_session(s))
            .unwrap_or_default();
            if sid.is_empty() {
                let title = c3_core::engine::mimo_title(&turn.request.prompt);
                if let Some(list) = self.run_local(
                    &["session", "list", "--format", "json"],
                    &child_env,
                    &forced_env,
                    &home,
                ) {
                    sid =
                        session_by_title(&list, &title, started_ms, &self.cwd).unwrap_or_default();
                }
            }
            if !sid.is_empty() {
                if let Some(raw) = self.run_local(&["export", &sid], &child_env, &forced_env, &home)
                {
                    if let Some(ex) = turn_from_export(&raw, started_ms) {
                        events = ex;
                        source = "export";
                    }
                }
            }
        }

        let exit_code = result.exit_code.unwrap_or(-1);
        let mut t = mimo_turn_outcome(&events, exit_code, &result.stderr, &expect_thread);
        add_resume_note(&mut t, &self.resume_note);
        if self.login() && !t.ok {
            let e = events
                .error
                .clone()
                .or_else(|| mimo_stderr_error(&result.stderr));
            if let Some(class) = e.as_ref().and_then(mimo_login_failure_class) {
                forget_discovery(&self.launcher);
                let hint = mimo_login_hint(&login_provider);
                t.class = class.to_string();
                t.outcome = format!("{} {hint}", t.outcome);
                if let Some(first) = t.texts.first_mut() {
                    *first = format!("{first} {hint}");
                }
            }
        }
        t.warnings.extend(notices);
        if source == "export" {
            t.warnings.push(
                "the mimo event stream came back incomplete; the turn was read from `mimo export`"
                    .to_string(),
            );
        }
        t.wall_seconds = result.wall_seconds;
        if is_primary && t.ok {
            if let Some((why, class)) = mimo_review_tool_guard(&self.purpose, events.tool_calls) {
                fail(&mut t, &why, &class, &[]);
                t.review_guard_fired = true;
            }
        }
        let outcome = to_outcome(
            &t,
            events.usage.clone(),
            files,
            result.wall_seconds,
            exit_code,
        );
        Ok(MimoRun { outcome, turn: t })
    }
}

/// One turn's outcome plus its parsed detail.
#[derive(Debug, Clone)]
pub struct MimoRun {
    pub outcome: AttemptOutcome,
    pub turn: MimoTurn,
}

fn to_outcome(
    t: &MimoTurn,
    usage: Option<Usage>,
    files: &TurnFiles,
    wall_seconds: f64,
    exit_code: i32,
) -> AttemptOutcome {
    if t.ok {
        let conversation = if t.thread.is_empty() {
            ConversationTrust::None
        } else {
            ConversationTrust::Verified(ConversationId(t.thread.clone()))
        };
        return AttemptOutcome::Completed(Reply {
            raw_text: t.reply.clone(),
            structured: parse_structured(&t.reply),
            events_path: files.events.clone(),
            usage,
            wall_seconds,
            conversation,
        });
    }
    let primary = t
        .texts
        .first()
        .cloned()
        .unwrap_or_else(|| t.outcome.clone());
    let (code, message) = convert_from_provider_error_text(&primary);
    let class = if !t.class.is_empty() {
        t.class.clone()
    } else {
        provider_failure_class(&message)
    };
    AttemptOutcome::ProviderFailure {
        failure: c3_core::ledger::ProviderFailure {
            class,
            code: if code.is_empty() {
                t.code.clone()
            } else {
                code
            },
            message,
            ..Default::default()
        },
        exit_code: Some(exit_code),
    }
}

impl Engine for MimoEngine {
    fn capabilities(&self) -> Capabilities {
        self.inner().capabilities()
    }

    fn plan(&self, request: &Request) -> Result<LaunchPlan, EngineError> {
        let mut plan = self.inner().plan(request)?;
        if let LaunchPlan::Subprocess(a) = &mut plan {
            mimo_route_args(
                &mut a.args,
                self.login().then_some(self.login_provider.as_str()),
            );
        }
        Ok(plan)
    }

    fn precheck(&self, _turn: &TurnRequest) -> Result<(), EngineError> {
        Ok(())
    }

    fn run(&self, turn: &TurnRequest) -> Result<AttemptOutcome, EngineError> {
        self.run_detailed(turn).map(|r| r.outcome)
    }

    fn continue_turn(&self, turn: &TurnRequest) -> Result<AttemptOutcome, EngineError> {
        self.run_detailed(turn).map(|r| r.outcome)
    }
}

// --------------------------------------------------------------------------- stream & export parsing

fn one_line(s: &str) -> String {
    c3_core::one_line(s)
}

/// A mimo session id: `ses_` and at least 20 letters or digits (measured: `ses_` + 26).
pub fn is_mimo_session(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("ses_") else {
        return false;
    };
    rest.len() >= 20 && rest.len() <= 64 && rest.chars().all(|c| c.is_ascii_alphanumeric())
}

/// A provider error of a mimo turn: the error's name (`APIError`, `UnknownError`,
/// `ProviderModelNotFoundError`, ...), its message and HTTP status (when it has one). Only these -
/// never the response headers, body or request the error object also carries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MimoError {
    pub name: String,
    pub message: String,
    pub status: Option<i64>,
}

impl MimoError {
    fn from_value(e: &Value) -> Option<MimoError> {
        if !e.is_object() {
            return None;
        }
        let data = e.get("data");
        let message = data
            .and_then(|d| d.get("message"))
            .and_then(|v| v.as_str())
            .or_else(|| e.get("message").and_then(|v| v.as_str()))
            .unwrap_or("")
            .to_string();
        let status = data
            .and_then(|d| d.get("statusCode"))
            .or_else(|| e.get("statusCode"))
            .and_then(|v| {
                v.as_i64()
                    .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
            });
        let name = e
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        Some(MimoError {
            name,
            message: one_line(&message),
            status,
        })
    }

    /// The failure text: `<message> (<name>, HTTP <status>)`.
    pub fn text(&self) -> String {
        let mut bits: Vec<String> = Vec::new();
        if !self.name.is_empty() {
            bits.push(self.name.clone());
        }
        if let Some(s) = self.status {
            bits.push(format!("HTTP {s}"));
        }
        let msg = if self.message.is_empty() {
            "an error without a message".to_string()
        } else {
            self.message.clone()
        };
        if bits.is_empty() {
            msg
        } else {
            format!("{msg} ({})", bits.join(", "))
        }
    }
}

/// The failure class of a mimo error: auth (401 / 403 / an invalid key), quota (429 / 402),
/// transport (5xx, an unreachable endpoint, a locked home database), capability (an unknown
/// model), unknown (a session that is missing or bound to another directory); `""` = decide from
/// the text ([`provider_failure_class`]). (429 is classified by its status code; no 429 was
/// observed while the engine was measured.)
pub fn mimo_failure_class(e: &MimoError) -> &'static str {
    let m = e.message.to_ascii_lowercase();
    match e.status {
        Some(401) | Some(403) => return "auth",
        Some(402) | Some(429) => return "quota",
        Some(s) if (500..600).contains(&s) => return "transport",
        _ => {}
    }
    if e.name == "ProviderModelNotFoundError" || m.starts_with("model not found") {
        return "capability";
    }
    if m.contains("invalid api key") || m.contains("unauthorized") {
        return "auth";
    }
    if e.name == "OwnershipError" || m.contains("session not found") {
        return "unknown";
    }
    if m.contains("database is locked") || e.name == "SQLiteError" {
        return "transport";
    }
    if m.contains("econnrefused")
        || m.contains("enotfound")
        || m.contains("econnreset")
        || m.contains("fetch failed")
        || m.contains("unable to connect")
        || m.contains("cannot connect")
        || m.contains("socket")
        || m.contains("getaddrinfo")
        || m.contains("connectionrefused")
    {
        return "transport";
    }
    ""
}

/// The normalized record of one mimo turn - from the `--format json` stream
/// ([`read_mimo_events`]) or from the session's export ([`turn_from_export`]).
#[derive(Debug, Clone, Default)]
pub struct MimoEvents {
    pub records: usize,
    pub malformed: String,
    pub session: String,
    /// Every text part of the turn, in order.
    pub text: String,
    /// The text parts after the last tool call's first sighting (the answer).
    pub final_text: String,
    /// Tool calls that COMPLETED (deduplicated by `callID`) - the zero-read guard's count.
    pub tool_calls: usize,
    /// Any tool call was seen (completed or not).
    pub saw_tool: bool,
    /// The tool names, one per call, in first-sighting order.
    pub tools: Vec<String>,
    /// The calls that failed or were denied: `<tool>: <error>`.
    pub denied: Vec<String>,
    /// The last step's finish reason (`stop`, `tool-calls`, ...); `""` when none.
    pub finish: String,
    /// The last step finished with `stop`.
    pub completed: bool,
    pub error: Option<MimoError>,
    pub usage: Option<Usage>,
}

fn add_tokens(acc: &mut Option<Usage>, t: &Value) {
    if !t.is_object() {
        return;
    }
    let n = |v: Option<&Value>| -> i64 {
        v.and_then(|x| {
            x.as_i64().or_else(|| {
                x.as_f64()
                    .filter(|f| f.is_finite() && *f >= 0.0)
                    .map(|f| f.round() as i64)
            })
        })
        .unwrap_or(0)
    };
    let input = n(t.get("input"));
    let output = n(t.get("output"));
    let reasoning = n(t.get("reasoning"));
    let cache_read = n(t.get("cache").and_then(|c| c.get("read")));
    let cache_write = n(t.get("cache").and_then(|c| c.get("write")));
    let total = t
        .get("total")
        .map(|v| n(Some(v)))
        .unwrap_or(input + output + reasoning + cache_read);
    let u = acc.get_or_insert_with(|| Usage {
        input_tokens: 0,
        cached_input_tokens: 0,
        output_tokens: 0,
        reasoning_output_tokens: 0,
        total_tokens: Some(0),
        extra: Default::default(),
    });
    // mimo's `input` excludes the cache: the ledger's input counts every input token
    u.input_tokens += input + cache_read + cache_write;
    u.cached_input_tokens += cache_read;
    u.output_tokens += output;
    u.reasoning_output_tokens += reasoning;
    u.total_tokens = Some(u.total_tokens.unwrap_or(0) + total);
}

/// The tool-call bookkeeping shared by the stream and the export readers.
#[derive(Default)]
struct ToolSeen {
    ids: HashSet<String>,
    completed: HashSet<String>,
    failed: HashSet<String>,
    anon: usize,
}

impl ToolSeen {
    /// Record one sighting of a tool part (`{callID, tool, state{status, error}}`); `true` when it
    /// is the call's first sighting (the answer restarts after it).
    fn see(&mut self, part: &Value, r: &mut MimoEvents) -> bool {
        let id = part
            .get("callID")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let tool = part
            .get("tool")
            .and_then(|v| v.as_str())
            .unwrap_or("tool")
            .to_string();
        let state = part.get("state");
        let status = state
            .and_then(|s| s.get("status"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let key = if id.is_empty() {
            self.anon += 1;
            format!("#anon{}", self.anon)
        } else {
            id
        };
        let first = self.ids.insert(key.clone());
        if first {
            r.tools.push(tool.clone());
        }
        r.saw_tool = true;
        if status == "completed" && self.completed.insert(key.clone()) {
            r.tool_calls += 1;
        }
        if status == "error" && self.failed.insert(key) {
            let err = state
                .and_then(|s| s.get("error"))
                .and_then(|v| v.as_str())
                .unwrap_or("failed");
            r.denied.push(format!("{tool}: {}", one_line(err)));
        }
        first
    }
}

/// Parse one mimo `--format json` stream. `allow_partial_last`: a cut last line is not malformed.
pub fn read_mimo_events(events_text: &str, allow_partial_last: bool) -> MimoEvents {
    let mut r = MimoEvents::default();
    let mut tools = ToolSeen::default();
    let lines: Vec<&str> = events_text.split(['\r', '\n']).collect();
    let last_idx = lines.iter().rposition(|l| !l.trim().is_empty());
    for (i, raw) in lines.iter().enumerate() {
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        let obj: Value = match serde_json::from_str::<Value>(t) {
            Ok(v) if v.is_object() => v,
            _ => {
                let is_last = Some(i) == last_idx;
                if (!is_last || !allow_partial_last) && r.malformed.is_empty() {
                    r.malformed = format!("line {} is not a JSON object", i + 1);
                }
                continue;
            }
        };
        r.records += 1;
        if let Some(sid) = obj.get("sessionID").and_then(|v| v.as_str()) {
            if r.session.is_empty() && is_mimo_session(sid) {
                r.session = sid.to_string();
            }
        }
        let part = obj.get("part").cloned().unwrap_or(Value::Null);
        match obj.get("type").and_then(|v| v.as_str()).unwrap_or("") {
            "text" => {
                if part.get("synthetic").and_then(|v| v.as_bool()) == Some(true) {
                    continue;
                }
                if let Some(s) = part.get("text").and_then(|v| v.as_str()) {
                    r.text.push_str(s);
                    r.final_text.push_str(s);
                }
            }
            "tool_use" => {
                if tools.see(&part, &mut r) {
                    r.final_text.clear();
                }
            }
            "step_finish" => {
                let reason = part
                    .get("reason")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                r.completed = reason == "stop";
                r.finish = reason;
                if let Some(tk) = part.get("tokens") {
                    add_tokens(&mut r.usage, tk);
                }
            }
            "error" if r.error.is_none() => {
                r.error = obj.get("error").and_then(MimoError::from_value);
            }
            _ => {}
        }
    }
    r
}

/// The turn of `mimo export <session>` output `raw` that started at or after `started_ms` (minus a
/// small clock slack): the first user message stamped then, and every assistant message after it.
/// `None` when the export does not parse or holds no such turn (the turn never reached the
/// session). The synthetic text parts mimo adds to a user message are never part of the answer.
pub fn turn_from_export(raw: &str, started_ms: i64) -> Option<MimoEvents> {
    let v: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let session = v
        .get("info")
        .and_then(|i| i.get("id"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let messages = v.get("messages")?.as_array()?;
    let created = |m: &Value| {
        m.get("info")
            .and_then(|i| i.get("time"))
            .and_then(|t| t.get("created"))
            .and_then(|x| x.as_i64())
            .unwrap_or(0)
    };
    let role = |m: &Value| {
        m.get("info")
            .and_then(|i| i.get("role"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string()
    };
    let start = messages
        .iter()
        .position(|m| role(m) == "user" && created(m) >= started_ms - TURN_CLOCK_SLACK_MS)?;
    let mut r = MimoEvents {
        session: if is_mimo_session(&session) {
            session
        } else {
            String::new()
        },
        ..Default::default()
    };
    let mut tools = ToolSeen::default();
    for m in &messages[start + 1..] {
        if role(m) != "assistant" {
            continue;
        }
        r.records += 1;
        let info = m.get("info").cloned().unwrap_or(Value::Null);
        if let Some(e) = info.get("error").and_then(MimoError::from_value) {
            r.error.get_or_insert(e);
        }
        if let Some(tk) = info.get("tokens") {
            add_tokens(&mut r.usage, tk);
        }
        let finish = info
            .get("finish")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        for p in m
            .get("parts")
            .and_then(|x| x.as_array())
            .map(|a| a.as_slice())
            .unwrap_or(&[])
        {
            match p.get("type").and_then(|x| x.as_str()).unwrap_or("") {
                "text" => {
                    if p.get("synthetic").and_then(|x| x.as_bool()) == Some(true) {
                        continue;
                    }
                    if let Some(s) = p.get("text").and_then(|x| x.as_str()) {
                        r.text.push_str(s);
                        r.final_text.push_str(s);
                    }
                }
                "tool" if tools.see(p, &mut r) => {
                    r.final_text.clear();
                }
                _ => {}
            }
        }
        r.completed = finish == "stop";
        r.finish = finish;
    }
    Some(r)
}

/// The id of the session `mimo session list --format json` output `raw` lists under `title`,
/// created at or after `started_ms` (minus the slack) in `cwd` (when the row names a directory);
/// the newest such one.
pub fn session_by_title(raw: &str, title: &str, started_ms: i64, cwd: &Path) -> Option<String> {
    let v: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let want_dir = normalize_dir(&cwd.to_string_lossy());
    v.as_array()?
        .iter()
        .filter(|s| s.get("title").and_then(|x| x.as_str()) == Some(title))
        .filter(|s| {
            s.get("created").and_then(|x| x.as_i64()).unwrap_or(0)
                >= started_ms - TURN_CLOCK_SLACK_MS
        })
        .filter(|s| {
            s.get("directory")
                .and_then(|x| x.as_str())
                .map(|d| normalize_dir(d) == want_dir)
                .unwrap_or(true)
        })
        .max_by_key(|s| s.get("created").and_then(|x| x.as_i64()).unwrap_or(0))
        .and_then(|s| s.get("id").and_then(|x| x.as_str()))
        .filter(|id| is_mimo_session(id))
        .map(str::to_string)
}

fn normalize_dir(d: &str) -> String {
    let s = d.replace('\\', "/");
    let s = s.trim_end_matches('/');
    if cfg!(windows) {
        s.to_ascii_lowercase()
    } else {
        s.to_string()
    }
}

/// The session id a `--print-logs` line on stderr names (`session.id=ses_...`), else `""`.
pub fn stderr_session(stderr_text: &str) -> String {
    for tok in stderr_text.split_whitespace() {
        if let Some(id) = tok.strip_prefix("session.id=") {
            if is_mimo_session(id) {
                return id.to_string();
            }
        }
    }
    String::new()
}

/// The provider error mimo's stderr reports, else `None`: an `ERROR` log line's first cause
/// (`causes=[{"name","message","statusCode"}]`), else its `error=` text; a thrown error's name and
/// message (`NotFoundError` + `message: "Session not found: ..."`, `OwnershipError: ...`,
/// `ProviderModelNotFoundError` + `providerID`/`modelID`, `SQLiteError: database is locked`). The
/// `WARN` lines (a model without `limit.context`, ...) are never an error.
pub fn mimo_stderr_error(stderr_text: &str) -> Option<MimoError> {
    let lines: Vec<&str> = stderr_text.lines().collect();
    for l in &lines {
        let t = l.trim();
        if !t.starts_with("ERROR") {
            continue;
        }
        if let Some(at) = t.find("causes=") {
            let rest = &t[at + "causes=".len()..];
            let mut it = serde_json::Deserializer::from_str(rest).into_iter::<Value>();
            if let Some(Ok(Value::Array(causes))) = it.next() {
                if let Some(e) = causes.first().and_then(MimoError::from_value) {
                    return Some(e);
                }
            }
        }
        if let Some(at) = t.find(" error=") {
            let msg = t[at + " error=".len()..]
                .split(" stack=")
                .next()
                .unwrap_or("")
                .trim();
            if !msg.is_empty() {
                return Some(MimoError {
                    name: String::new(),
                    message: one_line(msg),
                    status: None,
                });
            }
        }
    }
    let field = |key: &str| -> String {
        lines
            .iter()
            .find_map(|l| {
                l.trim()
                    .strip_prefix(&format!("{key}: \""))
                    .and_then(|s| s.strip_suffix("\",").or_else(|| s.strip_suffix('"')))
                    .map(str::to_string)
            })
            .unwrap_or_default()
    };
    for l in &lines {
        let t = l.trim();
        let Some((name, rest)) = t.split_once(": ") else {
            continue;
        };
        if !(name.ends_with("Error") && name.chars().all(|c| c.is_ascii_alphanumeric())) {
            continue;
        }
        let message = match name {
            "ProviderModelNotFoundError" => {
                let p = field("providerID");
                let m = field("modelID");
                format!("Model not found: {p}/{m}")
            }
            "NotFoundError" => {
                let m = field("message");
                if m.is_empty() {
                    rest.to_string()
                } else {
                    m
                }
            }
            _ => rest.to_string(),
        };
        return Some(MimoError {
            name: name.to_string(),
            message: one_line(&message),
            status: None,
        });
    }
    None
}

// --------------------------------------------------------------------------- outcome rules

/// The parsed verdict of one mimo turn.
#[derive(Debug, Clone, Default)]
pub struct MimoTurn {
    pub ok: bool,
    pub outcome: String,
    pub class: String,
    /// The provider failure's code (the HTTP status), `""` when none.
    pub code: String,
    pub texts: Vec<String>,
    pub thread: String,
    pub thread_candidate: String,
    pub reply: String,
    pub structured: bool,
    pub tool_calls: usize,
    pub review_guard_fired: bool,
    pub warnings: Vec<String>,
    pub wall_seconds: f64,
}

/// Consultation purposes where the reviewer must read at least one file.
pub const MIMO_TOOL_REQUIRED_PURPOSES: [&str; 4] =
    ["acceptance", "core-contract", "diff-review", "checkpoint"];

/// The zero-read guard: a reviewing purpose answered without one completed tool call (read,
/// glob or grep - the only tools the permission allows; deduplicated by `callID`).
pub fn mimo_review_tool_guard(purpose: &str, tool_calls: usize) -> Option<(String, String)> {
    if tool_calls == 0 && MIMO_TOOL_REQUIRED_PURPOSES.contains(&purpose) {
        Some((
            format!(
                "mimo answered without reading any file (0 completed tool calls) - a {purpose} review must read the code; ask again"
            ),
            "capability".into(),
        ))
    } else {
        None
    }
}

/// The words of mimo's refusal to resume a session from another directory than its own.
pub const MIMO_OTHER_DIRECTORY: &str = "is not owned by the current instance";

/// (0.2.5 D7) A failed turn whose failure is [`MIMO_OTHER_DIRECTORY`] gets `note` appended.
pub fn add_resume_note(t: &mut MimoTurn, note: &str) {
    if t.ok || note.is_empty() || !t.outcome.contains(MIMO_OTHER_DIRECTORY) {
        return;
    }
    t.outcome = format!("{} {note}", t.outcome);
    if let Some(first) = t.texts.first_mut() {
        *first = format!("{first} {note}");
    }
}

/// Judge one mimo turn from its record, exit code and stderr.
pub fn mimo_turn_outcome(
    events: &MimoEvents,
    exit_code: i32,
    stderr_text: &str,
    expect_thread: &str,
) -> MimoTurn {
    let mut o = MimoTurn {
        tool_calls: events.tool_calls,
        ..Default::default()
    };
    let session = events.session.trim().to_string();
    let has_session = is_mimo_session(&session);
    let candidate = |o: &mut MimoTurn| {
        if has_session {
            o.thread_candidate = session.clone();
        }
    };
    let error_fail = |o: &mut MimoTurn, e: &MimoError, prefix: &str| {
        let text = e.text();
        fail(
            o,
            &format!("{prefix} - {text}"),
            mimo_failure_class(e),
            std::slice::from_ref(&text),
        );
        o.code = e.status.map(|s| s.to_string()).unwrap_or_default();
    };

    if let Some(e) = &events.error {
        error_fail(&mut o, e, "mimo error");
        candidate(&mut o);
        return o;
    }
    if exit_code != 0 {
        match mimo_stderr_error(stderr_text) {
            Some(e) => error_fail(&mut o, &e, &format!("mimo exit {exit_code}")),
            None => fail(&mut o, &format!("mimo exit {exit_code}"), "", &[]),
        }
        candidate(&mut o);
        return o;
    }
    if !events.completed {
        if let Some(e) = mimo_stderr_error(stderr_text) {
            error_fail(&mut o, &e, "mimo error");
        } else if !events.denied.is_empty() && events.final_text.trim().is_empty() {
            let d = events.denied.join("; ");
            fail(
                &mut o,
                &format!("the mimo turn ended on a denied tool call without an answer ({d})"),
                "permission",
                &[],
            );
        } else if events.records == 0 {
            fail(
                &mut o,
                "the mimo turn left no event and no session record (exit 0)",
                "transport",
                &[],
            );
        } else {
            fail(
                &mut o,
                &format!(
                    "the mimo turn did not finish (its last step: {})",
                    if events.finish.is_empty() {
                        "none"
                    } else {
                        events.finish.as_str()
                    }
                ),
                "transport",
                &[],
            );
        }
        candidate(&mut o);
        return o;
    }
    if !events.malformed.is_empty() {
        fail(
            &mut o,
            &format!("malformed event stream: {}", events.malformed),
            "transport",
            &[],
        );
        candidate(&mut o);
        return o;
    }
    if !has_session {
        fail(
            &mut o,
            "the mimo output names no valid session id",
            "unknown",
            &[],
        );
        return o;
    }
    if !expect_thread.is_empty() && session != expect_thread {
        fail(
            &mut o,
            &format!("parent session {expect_thread} not found, mimo used {session}"),
            "unknown",
            &[],
        );
        o.thread_candidate = session;
        return o;
    }
    o.thread = session;
    if events.saw_tool && events.final_text.trim().is_empty() {
        fail(
            &mut o,
            "the mimo turn made tool calls but produced no answer after the last one",
            "",
            &[],
        );
        return o;
    }
    o.reply = if events.saw_tool {
        events.final_text.clone()
    } else {
        events.text.clone()
    };
    if o.reply.trim().is_empty() {
        fail(&mut o, "empty reply", "", &[]);
        return o;
    }
    if !events.denied.is_empty() {
        o.warnings.push(format!(
            "mimo was denied {} tool call(s): {}",
            events.denied.len(),
            events.denied.join("; ")
        ));
    }
    if o.reply.trim().starts_with('{') {
        o.structured = serde_json::from_str::<Value>(o.reply.trim())
            .map(|v| v.is_object())
            .unwrap_or(false);
    }
    o.ok = true;
    o.outcome = "usable reply".into();
    o
}

fn fail(o: &mut MimoTurn, why: &str, class: &str, texts: &[String]) {
    o.ok = false;
    o.outcome = format!("failed: {why}");
    o.class = class.to_string();
    let mut all: Vec<String> = texts.iter().filter(|t| !t.is_empty()).cloned().collect();
    all.push(why.to_string());
    o.texts = all;
}

// --------------------------------------------------------------------------- salvage

/// Salvage the answer a killed turn had written: the text parts after the last tool call (all of
/// them when it called none).
pub fn mimo_salvage(events_text: &str) -> Option<String> {
    let e = read_mimo_events(events_text, true);
    let chosen = if e.saw_tool { e.final_text } else { e.text };
    if chosen.trim().is_empty() {
        None
    } else {
        Some(chosen)
    }
}

/// Build the structured [`crate::consult::secondary::Salvage`] record for `turn_salvage`: every
/// text part as a message, every tool call once.
pub fn mimo_turn_salvage(events_text: &str) -> crate::consult::secondary::Salvage {
    use crate::consult::secondary::{Salvage, SalvageItem};
    let mut out = Salvage::default();
    for line in events_text.split(['\r', '\n']) {
        let t = line.trim();
        if !t.starts_with('{') {
            continue;
        }
        let Ok(obj) = serde_json::from_str::<Value>(t) else {
            continue;
        };
        if obj.get("type").and_then(|v| v.as_str()) == Some("text") {
            if let Some(s) = obj
                .get("part")
                .and_then(|p| p.get("text"))
                .and_then(|v| v.as_str())
            {
                if !s.trim().is_empty() {
                    out.items.push(SalvageItem {
                        kind: "message".into(),
                        text: s.to_string(),
                    });
                }
            }
        }
    }
    out.tools = read_mimo_events(events_text, true).tools;
    out
}

// --------------------------------------------------------------------------- helpers

fn parse_structured(raw_text: &str) -> Option<StructuredReply> {
    let trimmed = raw_text.trim();
    if !trimmed.starts_with('{') {
        return None;
    }
    let raw: RawReply = serde_json::from_str(trimmed).ok()?;
    StructuredReply::try_from(raw).ok()
}

fn read_text(path: &Path) -> String {
    std::fs::read(path)
        .map(|b| String::from_utf8_lossy(&b).to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = include_str!("fixtures/mimo_ok.events.jsonl");
    const TOOLS: &str = include_str!("fixtures/mimo_tools.events.jsonl");
    const AUTH: &str = include_str!("fixtures/mimo_auth_401.events.jsonl");
    const UNKNOWN_MODEL: &str = include_str!("fixtures/mimo_unknown_model.events.jsonl");
    const UNKNOWN_MODEL_ERR: &str = include_str!("fixtures/mimo_unknown_model.stderr.txt");
    const DENIED_READ: &str = include_str!("fixtures/mimo_denied_read.events.jsonl");
    const ASK_REJECT: &str = include_str!("fixtures/mimo_ask_autoreject.events.jsonl");
    const KILLED: &str = include_str!("fixtures/mimo_killed_partial.events.jsonl");
    const EXPORT: &str = include_str!("fixtures/mimo_export.json");
    const RESUME_401_ERR: &str = include_str!("fixtures/mimo_resume_401.stderr.txt");
    const NOT_FOUND_ERR: &str = include_str!("fixtures/mimo_session_not_found.stderr.txt");
    const OTHER_DIR_ERR: &str = include_str!("fixtures/mimo_resume_other_dir.stderr.txt");

    #[test]
    fn ok_stream_is_a_usable_reply_with_usage() {
        let e = read_mimo_events(OK, false);
        assert!(e.malformed.is_empty(), "{}", e.malformed);
        assert!(e.completed);
        assert_eq!(e.session, "ses_ffe5daa82d862ffeBSdHMey04f");
        assert_eq!(e.tool_calls, 0);
        let t = mimo_turn_outcome(&e, 0, "", "");
        assert!(t.ok, "{}", t.outcome);
        assert_eq!(t.reply, "AGENTS-MARKER-7731, CLAUDE-MARKER-5519");
        assert_eq!(t.thread, "ses_ffe5daa82d862ffeBSdHMey04f");
        let u = e.usage.unwrap();
        assert_eq!(u.input_tokens, 25914 + 2688);
        assert_eq!(u.cached_input_tokens, 2688);
        assert_eq!(u.output_tokens, 24);
        assert_eq!(u.reasoning_output_tokens, 135);
        assert_eq!(u.total_tokens, Some(28761));
    }

    #[test]
    fn tool_calls_are_deduplicated_by_call_id_and_the_answer_follows_the_last() {
        let e = read_mimo_events(TOOLS, false);
        assert!(e.malformed.is_empty(), "{}", e.malformed);
        // three tool_use events of one call
        assert_eq!(e.tool_calls, 1);
        assert_eq!(e.tools, vec!["read"]);
        assert!(e.completed);
        let t = mimo_turn_outcome(&e, 0, "", "");
        assert!(t.ok, "{}", t.outcome);
        assert_eq!(t.reply, "PELICAN-42 ЖУРАВЕЛЬ");
        let u = e.usage.unwrap();
        assert_eq!(u.output_tokens, 19 + 15);
        assert_eq!(u.total_tokens, Some(5300 + 5677));
    }

    #[test]
    fn the_zero_read_guard_counts_completed_calls_only() {
        assert!(mimo_review_tool_guard("diff-review", 0).is_some());
        assert!(mimo_review_tool_guard("diff-review", 1).is_none());
        assert!(mimo_review_tool_guard("framing", 0).is_none());
        // a denied call (here a read outside the worktree) is a sighting, never a read
        let e = read_mimo_events(DENIED_READ, false);
        assert_eq!(e.tool_calls, 0);
        assert!(e.saw_tool);
        assert_eq!(e.denied.len(), 1);
        assert!(e.denied[0].starts_with("read: "), "{:?}", e.denied);
        let t = mimo_turn_outcome(&e, 0, "", "");
        assert!(t.ok, "{}", t.outcome);
        assert!(
            t.warnings[0].contains("denied 1 tool call"),
            "{:?}",
            t.warnings
        );
        assert!(mimo_review_tool_guard("acceptance", e.tool_calls).is_some());
    }

    #[test]
    fn a_rejected_permission_without_an_answer_is_a_permission_failure() {
        let e = read_mimo_events(ASK_REJECT, false);
        assert!(!e.completed);
        let t = mimo_turn_outcome(
            &e,
            0,
            "! permission requested: edit (hello.txt); auto-rejecting\n",
            "",
        );
        assert!(!t.ok);
        assert_eq!(t.class, "permission");
        assert!(t.outcome.contains("denied tool call"), "{}", t.outcome);
        assert_eq!(t.thread_candidate, "ses_ffe5daa79e9fbffemJya8z2YpY");
    }

    #[test]
    fn a_401_is_auth_and_never_carries_the_response_headers() {
        let e = read_mimo_events(AUTH, false);
        let err = e.error.clone().unwrap();
        assert_eq!(err.status, Some(401));
        assert_eq!(mimo_failure_class(&err), "auth");
        let t = mimo_turn_outcome(&e, 0, "", "");
        assert!(!t.ok);
        assert_eq!(t.class, "auth");
        assert_eq!(t.code, "401");
        assert!(t.outcome.contains("Invalid API Key"), "{}", t.outcome);
        assert!(!t.outcome.contains("x-model-request-id") && !t.outcome.contains("MiFE"));
        let files = TurnFiles::default();
        match to_outcome(&t, None, &files, 1.0, 0) {
            AttemptOutcome::ProviderFailure { failure, .. } => {
                assert_eq!(failure.class, "auth");
                assert_eq!(failure.code, "401");
            }
            o => panic!("{o:?}"),
        }
    }

    #[test]
    fn an_unknown_model_is_capability() {
        let e = read_mimo_events(UNKNOWN_MODEL, false);
        let t = mimo_turn_outcome(&e, 0, UNKNOWN_MODEL_ERR, "");
        assert!(!t.ok);
        assert_eq!(t.class, "capability", "{}", t.outcome);
        let se = mimo_stderr_error(UNKNOWN_MODEL_ERR).unwrap();
        assert_eq!(se.name, "ProviderModelNotFoundError");
        assert!(
            se.message.starts_with("Model not found: "),
            "{}",
            se.message
        );
        assert_eq!(mimo_failure_class(&se), "capability");
    }

    #[test]
    fn statuses_and_texts_map_to_classes() {
        let e = |name: &str, msg: &str, st: Option<i64>| MimoError {
            name: name.into(),
            message: msg.into(),
            status: st,
        };
        assert_eq!(
            mimo_failure_class(&e("APIError", "Too Many Requests", Some(429))),
            "quota"
        );
        assert_eq!(mimo_failure_class(&e("APIError", "x", Some(402))), "quota");
        assert_eq!(mimo_failure_class(&e("APIError", "x", Some(403))), "auth");
        assert_eq!(
            mimo_failure_class(&e("APIError", "bad gateway", Some(502))),
            "transport"
        );
        assert_eq!(
            mimo_failure_class(&e(
                "",
                "Unable to connect. Is the computer able to access the url?",
                None
            )),
            "transport"
        );
        assert_eq!(
            mimo_failure_class(&e("", "fetch failed", None)),
            "transport"
        );
        // measured during a parallel big-prompt burn: the endpoint dropped the socket
        assert_eq!(
            mimo_failure_class(&e(
                "AI_APICallError",
                "Cannot connect to API: The socket connection was closed unexpectedly.",
                None
            )),
            "transport"
        );
        assert_eq!(
            mimo_failure_class(&e("SQLiteError", "database is locked", None)),
            "transport"
        );
        assert_eq!(mimo_failure_class(&e("", "something else", None)), "");
    }

    #[test]
    fn stderr_errors_are_read_from_the_log_and_the_thrown_errors() {
        let a = mimo_stderr_error(RESUME_401_ERR).unwrap();
        assert_eq!(a.name, "AI_APICallError");
        assert_eq!(a.message, "Invalid API Key");
        assert_eq!(a.status, Some(401));
        let b = mimo_stderr_error(NOT_FOUND_ERR).unwrap();
        assert_eq!(b.name, "NotFoundError");
        assert!(
            b.message.starts_with("Session not found: ses_"),
            "{}",
            b.message
        );
        assert_eq!(mimo_failure_class(&b), "unknown");
        let c = mimo_stderr_error(OTHER_DIR_ERR).unwrap();
        assert_eq!(c.name, "OwnershipError");
        assert!(c.message.contains(MIMO_OTHER_DIRECTORY), "{}", c.message);
        // WARN lines are never an error
        assert!(mimo_stderr_error(
            "WARN  2026-12-08 service=provider limit.context not configured\n"
        )
        .is_none());
        assert_eq!(
            stderr_session(RESUME_401_ERR),
            "ses_ffe5daa740525ffetC9mK4IsEq"
        );
    }

    #[test]
    fn a_resume_refused_for_another_directory_gets_the_note() {
        let e = MimoEvents::default();
        let mut t = mimo_turn_outcome(&e, 0, OTHER_DIR_ERR, "ses_ffe5daa7f626affeDYlv8rBVtf");
        assert!(!t.ok);
        add_resume_note(&mut t, "(the worktree path was not known)");
        assert!(
            t.outcome.ends_with("(the worktree path was not known)"),
            "{}",
            t.outcome
        );
    }

    #[test]
    fn the_export_gives_the_turn_after_the_spawn() {
        // the export of a session whose FIRST turn failed with a 401 and whose second (resumed)
        // turn read two files: the turn of the second spawn is the second user message's
        let second_user = 1796732812553;
        let t2 = turn_from_export(EXPORT, second_user + 1000).unwrap();
        assert_eq!(t2.session, "ses_ffe5daa61be59ffePW4hvQEsKF");
        assert!(t2.completed);
        assert!(t2.error.is_none());
        assert_eq!(t2.tool_calls, 2);
        assert_eq!(t2.final_text, "OSPREY-77; tracked.txt; Tracked");
        let o = mimo_turn_outcome(&t2, 0, "", "ses_ffe5daa61be59ffePW4hvQEsKF");
        assert!(o.ok, "{}", o.outcome);
        assert_eq!(o.reply, "OSPREY-77; tracked.txt; Tracked");
        // from before the first turn: the first turn (the 401) is the one read
        let t1 = turn_from_export(EXPORT, 1796732765985).unwrap();
        let e = t1.error.clone().unwrap();
        assert_eq!(e.status, Some(401));
        assert!(!e.message.contains("MiFE"));
        // a spawn after the last user message: the turn never reached the session
        assert!(turn_from_export(EXPORT, second_user + 60_000).is_none());
        assert!(turn_from_export("not json", 0).is_none());
    }

    #[test]
    fn the_session_list_finds_the_turn_by_title_time_and_directory() {
        let list = r#"[
          {"id":"ses_ffe5da9c7195dffesulVe5cBeZ","title":"c3-abc","updated":1796742917726,"created":1796742899364,"projectId":"global","directory":"C:\\w\\c3-kimi-wt-1"},
          {"id":"ses_ffe5da9c7194bffejlJWjVWFUR","title":"c3-abc","updated":1796742900782,"created":1796742000000,"projectId":"global","directory":"C:\\w\\c3-kimi-wt-1"},
          {"id":"ses_ffe5da9c7194bffejlJWjVWFUX","title":"c3-abc","updated":1796742900782,"created":1796742999999,"projectId":"global","directory":"C:\\w\\other"}
        ]"#;
        let cwd = if cfg!(windows) {
            PathBuf::from("C:\\w\\c3-kimi-wt-1")
        } else {
            PathBuf::from("C:/w/c3-kimi-wt-1")
        };
        let got = session_by_title(list, "c3-abc", 1796742899000, &cwd);
        if cfg!(windows) {
            assert_eq!(got.as_deref(), Some("ses_ffe5da9c7195dffesulVe5cBeZ"));
        }
        assert!(session_by_title(list, "c3-other", 0, &cwd).is_none());
        assert!(session_by_title(list, "c3-abc", 1796743999999, &cwd).is_none());
    }

    #[test]
    fn killed_streams_salvage_text_only() {
        assert!(mimo_salvage(KILLED).is_none());
        assert_eq!(mimo_salvage(TOOLS).as_deref(), Some("PELICAN-42 ЖУРАВЕЛЬ"));
        let s = mimo_turn_salvage(TOOLS);
        assert_eq!(s.tools, vec!["read"]);
        assert_eq!(s.items.len(), 1);
        let e = read_mimo_events(KILLED, true);
        assert!(!e.completed);
        assert_eq!(e.session, "ses_ffe5daa6c0f41ffe2hc8GEHxT6");
    }

    #[test]
    fn resume_mismatch_refuses_and_keeps_the_candidate() {
        let e = read_mimo_events(OK, false);
        let t = mimo_turn_outcome(&e, 0, "", "ses_00000000000000000000000000");
        assert!(!t.ok);
        assert!(t.outcome.contains("not found"));
        assert_eq!(t.thread_candidate, "ses_ffe5daa82d862ffeBSdHMey04f");
    }

    #[test]
    fn the_child_env_is_an_allow_list_with_the_key_by_name() {
        let vars: Vec<(String, String)> = [
            ("PATH", "p"),
            ("SystemRoot", "r"),
            ("USERPROFILE", "u"),
            ("MIMO_TP_KEY", "secret-value"),
            ("OPENAI_API_KEY", "other-vendor"),
            ("ANTHROPIC_API_KEY", "other-vendor"),
            ("MIMOCODE_HOME", "C:\\elsewhere"),
            ("mimocode_permission", "{\"*\":\"allow\"}"),
            ("GIT_ASKPASS", "x"),
            ("C3_CHILD", "0"),
            ("FAKE_MIMO_ARGV_LOG", "log"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let env = mimo_child_env_from(&vars, "MIMO_TP_KEY", "FAKE_MIMO_");
        let names: Vec<&str> = env.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "PATH",
                "SystemRoot",
                "USERPROFILE",
                "MIMO_TP_KEY",
                "FAKE_MIMO_ARGV_LOG",
                "C3_CHILD"
            ]
        );
        assert_eq!(env.last().unwrap().1, "1");
        // no pass prefix outside test mode
        let plain = mimo_child_env_from(&vars, "MIMO_TP_KEY", "");
        assert!(!plain.iter().any(|(k, _)| k.starts_with("FAKE_")));
    }

    // (C3) auth login: no key variable at all - not the MiMo ones (not even through a test pass
    // prefix), not the one an endpoint would name; the endpoint mode passes only the one it names.
    #[test]
    fn a_login_child_gets_no_key_variable() {
        let vars: Vec<(String, String)> = [
            ("PATH", "p"),
            ("MIMO_API_KEY", "secret-value"),
            ("XIAOMI_API_KEY", "secret-value"),
            ("xiaomi_api_key", "secret-value"),
            ("MIMO_TP_KEY", "secret-value"),
            ("MINIMAX_API_KEY", "other-vendor"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        for pass in ["", "MIMO_", "XIAOMI_"] {
            let login = mimo_child_env_from(&vars, "", pass);
            let names: Vec<&str> = login.iter().map(|(k, _)| k.as_str()).collect();
            assert!(
                !names
                    .iter()
                    .any(|n| n.to_ascii_uppercase().contains("API_KEY")),
                "{pass}: {names:?}"
            );
            // (a test pass prefix is test mode's own escape hatch: only it may pass MIMO_TP_KEY)
            assert_eq!(
                login.iter().any(|(_, v)| v.contains("secret")),
                pass == "MIMO_",
                "{pass}"
            );
        }
        let ep = mimo_child_env_from(&vars, "MIMO_API_KEY", "");
        let names: Vec<&str> = ep.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(names, vec!["PATH", "MIMO_API_KEY", "C3_CHILD"]);
    }

    // (C3) auth login: the signed-in CLI's provider, no provider of C3's, no key reference; the
    // planned `-m c3-mimo/<model>` is pointed at the login route; no home pins the default one.
    #[test]
    fn the_login_route_uses_the_signed_in_provider() {
        let cfg = mimo_login_config_json(
            "xiaomi-token-plan-sgp",
            "mimo-v2.6-pro",
            Some(Path::new("C:\\wt\\AGENTS.md")),
        );
        let v: Value = serde_json::from_str(&cfg).unwrap();
        assert!(v.get("provider").is_none());
        assert!(!cfg.contains("{env:"));
        assert_eq!(v["model"], "xiaomi-token-plan-sgp/mimo-v2.6-pro");
        assert_eq!(v["instructions"][0], "C:\\wt\\AGENTS.md");
        let mut args: Vec<String> = ["run", "-m", "c3-mimo/mimo-v2.6-pro", "-s", "ses_x"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        mimo_route_args(&mut args, None);
        assert_eq!(args[2], "c3-mimo/mimo-v2.6-pro");
        // a provider still unknown shows its shape; the resolved one replaces it
        mimo_route_args(&mut args, Some(""));
        assert_eq!(args[2], "xiaomi-token-plan-<region>/mimo-v2.6-pro");
        mimo_route_args(&mut args, Some("xiaomi-token-plan-cn"));
        assert_eq!(args[2], "xiaomi-token-plan-cn/mimo-v2.6-pro");
        assert_eq!(args[4], "ses_x");
        let forced = mimo_forced_env(None, &cfg);
        assert!(!forced.iter().any(|(k, _)| k == "MIMOCODE_HOME"));
        assert!(forced.iter().any(|(k, _)| k == "MIMOCODE_PERMISSION"));
        assert!(forced
            .iter()
            .any(|(k, v)| k == "MIMOCODE_DISABLE_PROVIDER_ENV" && v == "1"));
        // a missing sign-in is an auth failure; another error is not a sign-in one
        let no_login = MimoError {
            name: "APIError".into(),
            message: "Invalid API Key: Please provide valid API Key".into(),
            status: Some(401),
        };
        assert_eq!(mimo_login_failure_class(&no_login), Some("auth"));
        let balance = MimoError {
            name: "APIError".into(),
            message: "Insufficient account balance".into(),
            status: Some(402),
        };
        assert_eq!(mimo_login_failure_class(&balance), None);
        assert_eq!(mimo_failure_class(&balance), "quota");
        // the sign-in step names the provider only when one is known
        assert!(mimo_login_hint("").contains("`mimo providers login`"));
        assert!(!mimo_login_hint("").contains(" -p "));
        assert!(mimo_login_hint("xiaomi-token-plan-cn")
            .contains("`mimo providers login -p xiaomi-token-plan-cn`"));
        // no endpoint is the login mode, not a refusal for a missing endpoint
        let c = mimo_credential("C:\\mimo.exe", None, Some(5), MimoCheck::Probe);
        assert!(c.reason.contains("usable reply 5 min ago"), "{}", c.reason);
    }

    // (C3) the provider of a login turn: the roster key, else the ONE Token Plan provider the
    // listing names (measured shape: `<provider>/<model> - window ...`; the pay-as-you-go `xiaomi`
    // is listed without a sign-in too and never counts); several refuse naming the roster key,
    // none is the auth failure without a hard-coded provider.
    #[test]
    fn the_login_provider_is_the_roster_key_or_the_one_listed() {
        let listing = "xiaomi/mimo-v2.6-flash \u{2014} window 1.05M, compacts at 944K\n\
                       xiaomi/mimo-v2.6-pro \u{2014} window 1.05M, compacts at 944K\n\
                       xiaomi-token-plan-ams/mimo-v2.6-flash \u{2014} window 1.05M, compacts at 944K\n\
                       xiaomi-token-plan-ams/mimo-v2.6-pro \u{2014} window 1.05M, compacts at 944K\n";
        assert_eq!(
            parse_login_providers(listing),
            vec!["xiaomi-token-plan-ams"]
        );
        assert!(parse_login_providers("xiaomi/mimo-v2.6-pro \u{2014} window\n").is_empty());
        assert_eq!(
            parse_login_providers(
                "xiaomi-token-plan-sgp/mimo-v2.6-pro x\nxiaomi-token-plan-ams/mimo-v2.6-pro x\n"
            ),
            vec!["xiaomi-token-plan-ams", "xiaomi-token-plan-sgp"]
        );
        let one = vec!["xiaomi-token-plan-ams".to_string()];
        assert_eq!(
            pick_login_provider("", &one).unwrap(),
            "xiaomi-token-plan-ams"
        );
        assert_eq!(
            pick_login_provider("xiaomi-token-plan-cn", &one).unwrap(),
            "xiaomi-token-plan-cn"
        );
        let (class, why) = pick_login_provider("", &[]).unwrap_err();
        assert_eq!(class, "auth");
        assert!(
            why.contains("`mimo providers login`") && !why.contains(" -p "),
            "{why}"
        );
        let two = vec![
            "xiaomi-token-plan-ams".to_string(),
            "xiaomi-token-plan-sgp".to_string(),
        ];
        let (class, why) = pick_login_provider("", &two).unwrap_err();
        assert_eq!(class, "capability");
        assert!(why.contains("ext.c3.login_provider"), "{why}");
        assert!(pick_login_provider("xiaomi-token-plan-sgp", &two).is_ok());
        // the discovery is cached per launcher and dropped after an auth failure
        let launcher = format!("C:\\unit-{}\\mimo.exe", now_ms());
        assert_eq!(cached_discovery(&launcher), None);
        cache_discovery(&launcher, &one);
        assert_eq!(cached_discovery(&launcher), Some(one.clone()));
        forget_discovery(&launcher);
        assert_eq!(cached_discovery(&launcher), None);
    }

    // (0.2.17) the reach of the credential check: without a launcher it is `missing` whatever the
    // reach; `NotChecked` on the login route starts nothing and says so; on the endpoint route it
    // checks the key variable by NAME only (no `mimo --version`).
    #[test]
    fn a_not_checked_credential_starts_nothing() {
        use c3_core::credential::State;
        let none = mimo_credential("", None, None, MimoCheck::NotChecked);
        assert_eq!(none.state, State::Missing);
        let login = mimo_credential("C:\\no-such\\mimo.exe", None, None, MimoCheck::NotChecked);
        assert_eq!(login.state, State::Unknown, "{}", login.reason);
        assert!(login.reason.contains("not checked"), "{}", login.reason);
        let recent = mimo_credential(
            "C:\\no-such\\mimo.exe",
            None,
            Some(3),
            MimoCheck::NotChecked,
        );
        assert!(
            recent.reason.contains("usable reply 3 min ago"),
            "{}",
            recent.reason
        );
        let ep = c3_core::claude::endpoint_from_value(
            &serde_json::json!({
                "base_url": "https://token-plan-ams.xiaomimimo.com/v1",
                "env_key": "C3_UNIT_MIMO_NO_SUCH_KEY_VAR"
            }),
            "",
        )
        .unwrap();
        let keyless = mimo_credential(
            "C:\\no-such\\mimo.exe",
            Some(&ep),
            None,
            MimoCheck::NotChecked,
        );
        assert_eq!(keyless.state, State::Missing, "{}", keyless.reason);
        assert!(
            keyless.reason.contains("C3_UNIT_MIMO_NO_SUCH_KEY_VAR"),
            "{}",
            keyless.reason
        );
    }

    // (C3) auth login: the sign-in's home is named by the CLI's own resolution - `MIMOCODE_HOME`'s
    // `data` folder, else the XDG data directory - and only `auth.json` there is ever shared.
    #[test]
    fn the_user_auth_path_follows_the_cli_resolution() {
        use std::ffi::OsStr;
        let d = |h: Option<&OsStr>, x: Option<&OsStr>, u: Option<&OsStr>| user_data_dir(h, x, u);
        assert_eq!(
            d(
                Some(OsStr::new("C:\\home")),
                None,
                Some(OsStr::new("C:\\u"))
            ),
            Some(PathBuf::from("C:\\home").join("data"))
        );
        assert_eq!(
            d(
                Some(OsStr::new("relative\\home")),
                Some(OsStr::new("D:\\xdg")),
                Some(OsStr::new("C:\\u"))
            ),
            Some(PathBuf::from("D:\\xdg").join("mimocode"))
        );
        assert_eq!(
            d(None, Some(OsStr::new("D:\\xdg")), Some(OsStr::new("C:\\u"))),
            Some(PathBuf::from("D:\\xdg").join("mimocode"))
        );
        assert_eq!(
            d(None, None, Some(OsStr::new("C:\\u"))),
            Some(
                PathBuf::from("C:\\u")
                    .join(".local")
                    .join("share")
                    .join("mimocode")
            )
        );
        assert_eq!(d(None, None, Some(OsStr::new(""))), None);
        assert_eq!(d(None, None, None), None);
    }

    // (C3) auth login: the sign-in is shared by a link of the one file that lives exactly as long as
    // its guard - removed on drop, on an early return and while unwinding, a leftover removed by
    // the next start - and removing it never touches the operator's own file (still there, same
    // bytes). A link onto the operator's file itself is refused.
    #[test]
    fn the_sign_in_link_lives_only_as_long_as_its_guard() {
        let root =
            std::env::temp_dir().join(format!("c3-mimo-link-{}-{}", std::process::id(), now_ms()));
        let user_dir = root.join("user-data");
        let home = root.join("home");
        std::fs::create_dir_all(&user_dir).unwrap();
        let user_auth = user_dir.join("auth.json");
        let bytes = b"not-a-real-sign-in".to_vec();
        std::fs::write(&user_auth, &bytes).unwrap();
        let link = home.join("data").join("auth.json");
        let untouched = |why: &str| {
            assert!(user_auth.is_file(), "{why}: the operator's file is gone");
            assert_eq!(std::fs::read(&user_auth).unwrap(), bytes, "{why}: changed");
        };

        // made, then removed on drop
        let g = link_sign_in(&home, &user_auth).unwrap();
        assert_eq!(g.path(), link);
        assert!(link.is_file());
        drop(g);
        assert!(
            link.symlink_metadata().is_err(),
            "the link outlived its guard"
        );
        untouched("drop");

        // removed explicitly once the process ended (the run's path)
        let g = link_sign_in(&home, &user_auth).unwrap();
        assert_eq!(g.remove(), Ok(()));
        assert!(link.symlink_metadata().is_err(), "remove");
        untouched("remove");
        let ended = LoginHome::Private {
            link: Some(link_sign_in(&home, &user_auth).unwrap()),
        };
        assert_eq!(ended.end(), None);
        assert!(link.symlink_metadata().is_err(), "end");
        untouched("end");

        // an early return
        let early = || -> Result<(), String> {
            let _g = link_sign_in(&home, &user_auth)?;
            Err("refused".to_string())
        };
        assert!(early().is_err());
        assert!(link.symlink_metadata().is_err(), "early return");
        untouched("early return");

        // unwinding
        let r = std::panic::catch_unwind(|| {
            let _g = link_sign_in(&home, &user_auth).unwrap();
            panic!("a turn panicked");
        });
        assert!(r.is_err());
        assert!(link.symlink_metadata().is_err(), "unwinding");
        untouched("unwinding");

        // a leftover of a crashed run (the guard never dropped) is removed by the next start
        std::mem::forget(link_sign_in(&home, &user_auth).unwrap());
        assert!(link.is_file());
        assert_eq!(remove_sign_in_link(&home), Ok(true));
        assert!(link.symlink_metadata().is_err());
        assert_eq!(remove_sign_in_link(&home), Ok(false));
        untouched("leftover");

        // never a link onto the operator's file itself
        assert!(link_sign_in(&root, &root.join("data").join("auth.json"))
            .is_err_and(|e| e.contains("already is")));
        let _ = std::fs::remove_dir_all(&root);
    }

    // (C3) auth login: the local check without a launcher is `missing` and starts nothing (its
    // other cases run against the fake CLI in a test codex home: tests/mimo_engine.rs).
    #[test]
    fn the_sign_in_check_reads_no_secret() {
        let none = mimo_login_sign_in("", false);
        assert_eq!(none.state, c3_core::credential::State::Missing);
        assert!(!none.reason.contains("User ID"), "{}", none.reason);
    }

    #[test]
    fn the_config_names_the_key_variable_never_a_value() {
        let cfg = mimo_config_json(
            "https://token-plan-ams.xiaomimimo.com/v1",
            "MIMO_API_KEY",
            "mimo-v2.6-pro",
            Some(Path::new("C:\\wt\\AGENTS.md")),
        );
        let v: Value = serde_json::from_str(&cfg).unwrap();
        let p = &v["provider"]["c3-mimo"];
        assert_eq!(p["options"]["apiKey"], "{env:MIMO_API_KEY}");
        assert_eq!(
            p["options"]["baseURL"],
            "https://token-plan-ams.xiaomimimo.com/v1"
        );
        assert_eq!(p["npm"], "@ai-sdk/openai-compatible");
        let m = &p["models"]["mimo-v2.6-pro"];
        assert_eq!(m["variants"]["high"]["reasoningEffort"], "high");
        assert_eq!(m["variants"]["low"]["reasoningEffort"], "low");
        assert_eq!(v["model"], "c3-mimo/mimo-v2.6-pro");
        assert_eq!(v["instructions"][0], "C:\\wt\\AGENTS.md");
        assert_eq!(v["autoupdate"], false);
        assert_eq!(v["share"], "disabled");
        let none = mimo_config_json("https://h/v1", "K_EY", "m", None);
        let v: Value = serde_json::from_str(&none).unwrap();
        assert_eq!(v["instructions"], serde_json::json!([]));
        // the permission denies by default and allows only the read tools
        let perm: Value = serde_json::from_str(MIMO_PERMISSION).unwrap();
        assert_eq!(perm["*"], "deny");
        assert_eq!(perm["read"]["*.env"], "deny");
        assert_eq!(perm["glob"], "allow");
        assert_eq!(perm["grep"], "allow");
        assert!(perm.get("edit").is_none() && perm.get("bash").is_none());
        let forced = mimo_forced_env(Some(Path::new("C:\\h")), &cfg);
        let names: Vec<&str> = forced.iter().map(|(k, _)| k.as_str()).collect();
        assert!(names.contains(&"MIMOCODE_DISABLE_GIT"));
        assert!(names.contains(&"MIMOCODE_DISABLE_PROVIDER_ENV"));
        assert!(names.contains(&"MIMOCODE_DISABLE_PROJECT_CONFIG"));
        assert!(names.iter().all(|n| n.starts_with(MIMO_ENV_PREFIX)));
        assert!(forced
            .iter()
            .all(|(k, _)| super::super::subprocess::extra_env_allowed(k)));
    }

    #[test]
    fn session_ids_have_the_measured_shape() {
        assert!(is_mimo_session("ses_ffe5daa82d862ffeBSdHMey04f"));
        assert!(!is_mimo_session("ses_"));
        assert!(!is_mimo_session("ses_short"));
        assert!(!is_mimo_session("sess_ffe5daa82d862ffeBSdHMey04f"));
        assert!(!is_mimo_session("ses_ffe5daa82d862ffe BSdHMey04f"));
    }
}

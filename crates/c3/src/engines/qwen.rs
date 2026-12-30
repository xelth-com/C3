//! The `qwen` engine adapter: run one Alibaba Qwen Code CLI turn (`qwen -o stream-json --safe-mode
//! --approval-mode plan --core-tools ... --exclude-tools ... --allowed-mcp-server-names none -m
//! <model>`, `--session-id <uuid>` for a new session or `--resume <uuid>`, the prompt on stdin) and
//! turn its JSON event stream into an [`AttemptOutcome`].
//!
//! Two auth modes ([`c3_core::qwen::AUTH_MODES`]): `login`, the default - the CLI's own sign-in, no
//! key variable in the child: the user's own settings file (`~/.qwen/settings.json`, or
//! `$QWEN_HOME/settings.json`) becomes the LOWEST settings layer of the run
//! (`QWEN_CODE_SYSTEM_DEFAULTS_PATH`), so the CLI itself reads its provider entries and the key its
//! `env` holds; C3 reads only `$version`, the selected auth type and each provider entry's id, key
//! variable NAME and base-URL host ([`c3_core::qwen::read_user_settings`]) for the billing guard and
//! the `c3 providers` row - and `endpoint`, explicit only: C3's settings layer defines ONE provider
//! entry at the endpoint's base URL whose `envKey` names the key variable; the value goes from C3's
//! environment into the child's environment only.
//!
//! The base argv is built by [`c3_core::engine::SubprocessEngine`] (`plan_qwen`); this runtime
//! adapter gives the child its WHOLE environment, measured on qwen 0.29.5 (2026-12-09, offline: a
//! dead local endpoint, fabricated keys, scratch homes):
//!
//! * an allow list ([`qwen_child_env`]): the shared system variables, the ONE variable the endpoint
//!   names as holding the key (by name), nothing else - every inherited `QWEN_*` and `OPENAI_*`
//!   dropped, no other vendor's credential, no Alibaba key variable the endpoint does not name;
//! * C3's own values on top ([`qwen_forced_env`], applied after the host-marker scrub): the private
//!   home `<codex home>/c3/qwen-home` as `QWEN_HOME`, `HOME` and `USERPROFILE` (the CLI reads
//!   `~/.env`, `~/.qwen/.env` and `~/.agents/skills` through them - measured: a planted profile
//!   reached through `HOMEDRIVE`/`HOMEPATH`/`APPDATA` is not read); `QWEN_CODE_SYSTEM_SETTINGS_PATH`
//!   at C3's settings file in the home (the HIGHEST layer: provider, folder trust on, memory,
//!   statistics and update off, English messages - [`qwen_settings_json`]);
//!   `QWEN_CODE_SYSTEM_DEFAULTS_PATH` at C3's own empty layer (endpoint) or the user's settings
//!   (login); `QWEN_CODE_TRUSTED_FOLDERS_PATH` at C3's `{}` (no folder is trusted: the reviewed
//!   repository's `.qwen/settings.json`, `.env` and `.qwen/.env` - and the `.env` of a parent
//!   folder - stay out); `QWEN_CODE_SAFE_MODE=true` beside `--safe-mode` (no hooks, extensions,
//!   skills, MCP servers, context files);
//!
//!   MEASURED (F03-3; qwen 0.29.5, 2026-12-09, offline: scratch homes under `_qwen/scratch/m5`,
//!   a linked worktree as the reviewed folder, fabricated keys, two local listeners - A at C3's
//!   endpoint, B at the planted one -, exactly the shipped [`qwen_settings_json`],
//!   [`qwen_forced_env`], [`qwen_child_env`] allow list and `plan_qwen` argv, safe mode ON):
//!   with folder trust ON (as shipped) and all four planted at once - a repo `.qwen/settings.json`
//!   (its own `env`, auth type, model and an entry at B with its own key variable), a repo `.env`,
//!   a repo `.qwen/.env` and a parent-folder `.env` (each with C3's key variable, `OPENAI_API_KEY`,
//!   `OPENAI_BASE_URL` at B and `OPENAI_MODEL`) - the only request went to A with C3's key; with C3's
//!   key variable unset, each planted file alone filled nothing (the CLI's own "Missing API key"
//!   result, no request). The same runs with folder trust OFF (a control, not shipped): each of the
//!   four filled the unset key variable and its value reached A. B received no request in any
//!   case. NOT measured: safe mode off; the login mode with planted project files (the user's
//!   settings are the lowest layer there; the same trust gate applies by the code read).
//!   RE-MEASURED on qwen 0.31.0 (2026-12-27, Linux arm64, the same setup with an answering stand-in
//!   endpoint, so the request bodies were read too): the four places again, in the login mode as
//!   well, and with them a hostile `.qwen` folder of the repository, of its parent, of the private
//!   home and of the user's own profile (hooks, MCP servers, extensions, skills, agents, commands,
//!   rules, output styles, mods, instruction files, `.mcp.json`): no request left C3's endpoint, no
//!   planted command ran, no planted text reached the model, the user's file stayed as it was (at
//!   `$version` 4; at 3 or without one it is still rewritten). Safe mode off with trust on: the
//!   project's places stayed out too, but an instruction file and a rule in the home reached the
//!   model. What the user's OWN file still does in the login mode: its proxy setting, the
//!   `generationConfig` of its provider entry (part of the sign-in), and any variable of its `env`
//!   that C3 does not set ([`QWEN_FIXED_ENV`]).
//!   SHOWN LIVE on 0.31.0 the same day (Alibaba Token Plan, `qwen4-max` and `qwen3.8-flash`): both
//!   modes, a new turn that reads files, its resume, two turns at once (one waits), an unknown model,
//!   a missing key variable, a worker's run; a request to write and to run a command found no tool.
//!   The init guard cannot see the endpoint a request goes to: these measurements, not the guard,
//!   are what keeps a project-level endpoint out;
//! * the private home never adopted ([`crate::state_dir::private_or_created`]), and the names the CLI
//!   reads in it as configuration layers must not exist there ([`QWEN_ABSENT_IN_HOME`]).
//!
//! Read-only is checked PER TURN by the init guard ([`InitGuard`], run on every line while the child
//! lives - [`super::subprocess::run_turn_guarded`] - after any end of the turn, and again over the
//! whole stream): the `system` `init` event must offer only [`QWEN_ALLOWED_TOOLS`], no MCP server,
//! the requested model (the CLI falls back SILENTLY to another model for an id its provider entries
//! do not define - measured) and the permission mode `plan`; anything else - a model message before
//! the init event, an init event it cannot read, a second init that fails the same checks - stops
//! the process tree (a timeout or kick of the same moment included) and keeps no partial. The guard
//! sees what the CLI SAYS it offers, not the endpoint its requests go to.
//!
//! In endpoint mode the child writes into private files in C3's home; the turn's own files get
//! their content without the key's value ([`KeyScrub`]), or the reply is withheld; in login mode C3
//! never holds the key, so it cannot scrub it. In login mode the user's settings file is guarded
//! ([`UserFileGuard`]): a measured CLI version only, held read-only on Windows, and a change from
//! its check to the end of the turn fails it.
//!
//! Every turn runs in the run's throwaway worktree ([`super::kimi::is_throwaway_worktree`]); a
//! session is bound to that directory (measured: a resume from another directory answers "No saved
//! session found with ID ..."). One qwen turn at a time per home (the home's lock file, waited for
//! at most [`HOME_WAIT_SEC`]).
//!
//! The stream (`-o stream-json`, one JSON object per line): `system`/`init` (tools, mcp_servers,
//! model, permission_mode, qwen_code_version, session_id), `stream_event` (`goal_state`),
//! `assistant` (`message.content[]`: `text`, `tool_use {id, name, input}`), `user` (`tool_result
//! {tool_use_id, content, is_error}`), `system`/`retry` (a provider retry: a rate-limit 429 and a
//! 5xx are tried up to 7 times with growing pauses on 0.31.0, about 80 s for a 500; 0.29.5 waited ten
//! times 60 s after a 429 - measured) and `result` (`subtype` `success` | `error_during_execution`,
//! `is_error`, `result`, `error.message`, `usage`, `permission_denials`). Exit code 1 for an in-run
//! failure (`[API Error: 401 ...]`, a missing key variable); a missing key or a missing session
//! leave no init event.

use std::collections::HashMap;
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
use super::stream::{last_record_line, skipped_warning, stream_line, stream_lines, StreamLine};
use super::subprocess::{run_turn, run_turn_guarded, SpawnRequest};

/// The runtime `qwen` engine: the resolved launcher, the throwaway working directory, the per-turn
/// stream files and the route. `plan`/`capabilities` delegate to [`SubprocessEngine`].
#[derive(Clone)]
pub struct QwenEngine {
    pub launcher: String,
    /// The run's throwaway worktree (a linked worktree with a `.git` file); never the live checkout.
    pub cwd: PathBuf,
    /// The reviewed project: C3's private home may not lie in it.
    pub project: PathBuf,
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
    pub on_running: Option<std::sync::Arc<crate::engines::subprocess::OnRunning>>,
    /// Told around every tree kill of a turn (`SpawnRequest::on_kill`).
    pub on_kill: Option<super::subprocess::KillHook>,
    /// The sentence a resume refused for another directory adds (`""` = none).
    pub resume_note: String,
    /// The route: `Some` = auth `endpoint` - the base URL and the NAME of the key variable (roster
    /// `endpoint`, or `--base-url`/`--key-env`); `None` = auth `login`, the qwen CLI's own sign-in.
    pub endpoint: Option<ClaudeEndpoint>,
    /// The roster entry accepted per-token billing (`ext.c3.api_billing: "accepted"`).
    pub api_billing_accepted: bool,
    /// The route came from a roster entry (a direct run takes a plan only).
    pub endpoint_from_roster: bool,
}

/// The private home's folder name under `<codex home>/c3`.
pub const QWEN_HOME_DIR: &str = "qwen-home";

/// C3's settings layer in the private home (`QWEN_CODE_SYSTEM_SETTINGS_PATH`, the highest layer).
pub const QWEN_SYSTEM_SETTINGS_FILE: &str = "c3-system-settings.json";

/// C3's own lowest layer in the private home (`QWEN_CODE_SYSTEM_DEFAULTS_PATH`, endpoint mode and
/// the version probe): `{"$version": 4}` - the machine's `%ProgramData%\qwen-code` is never read.
pub const QWEN_SYSTEM_DEFAULTS_FILE: &str = "c3-system-defaults.json";

/// C3's trusted-folders file in the private home (`QWEN_CODE_TRUSTED_FOLDERS_PATH`): `{}` - no
/// folder is trusted. MEASURED: an EMPTY file (0 bytes) stops the CLI (exit 52, "ValueExpected").
pub const QWEN_TRUSTED_FOLDERS_FILE: &str = "c3-trusted-folders.json";

/// The names the CLI reads in its home as configuration (with `QWEN_HOME`, `HOME` and `USERPROFILE`
/// the private home: the user layer `settings.json`, `~/.env` and `~/.qwen/.env`, `~/.agents`, the
/// memory files). Measured on 0.29.5 with `--safe-mode`: the CLI creates none of them (it makes
/// `projects`, `output-language.md`, `usage_record.jsonl` and `.openai-logs-cleanup-*`), so any of
/// them present before a qwen process starts is a planted layer: refused, never removed.
pub const QWEN_ABSENT_IN_HOME: [&str; 6] = [
    "settings.json",
    ".env",
    ".qwen",
    ".agents",
    "QWEN.md",
    "AGENTS.md",
];

/// The tools the init guard accepts ([`SubprocessEngine::QWEN_CORE_TOOLS`]).
pub const QWEN_ALLOWED_TOOLS: [&str; 4] = SubprocessEngine::QWEN_CORE_TOOLS;

/// The permission mode a reviewer turn asks for (`--approval-mode plan`) and the init event must
/// report.
pub const QWEN_PERMISSION_MODE: &str = "plan";

/// The protocol of C3's provider entry (an OpenAI-compatible endpoint; `security.auth.selectedType`).
pub const QWEN_PROTOCOL: &str = "openai";

/// The fixed values every qwen child gets (after the host-marker scrub; the `QWEN_CODE_*` names are
/// listed in [`super::subprocess::ENGINE_OWN_MARKER_VARS`]): safe mode, no update check, no
/// models.dev refresh, no cron, no usage statistics or telemetry, English messages (MEASURED: the CLI
/// follows the system language - its errors came in German on the measuring machine). The last four
/// are values the CLI reads as "off" (MEASURED on 0.31.0): the user's settings `env` fills a variable
/// that is unset or EMPTY, and in login mode the first two would replace the reviewer's system
/// prompt with a file, the third would write a file, the fourth would cut the answer short.
pub const QWEN_FIXED_ENV: [(&str, &str); 11] = [
    ("QWEN_CODE_SAFE_MODE", "true"),
    ("QWEN_CODE_SKIP_UPDATE_CHECK_ONCE", "true"),
    ("QWEN_CODE_MODELS_DEV_REFRESH", "off"),
    ("QWEN_CODE_DISABLE_CRON", "1"),
    ("QWEN_CODE_LANG", "en"),
    ("QWEN_USAGE_STATISTICS_ENABLED", "false"),
    ("QWEN_TELEMETRY_ENABLED", "false"),
    ("QWEN_SYSTEM_MD", "0"),
    ("QWEN_SYSTEM_IDENTITY_MD", "0"),
    ("QWEN_WRITE_SYSTEM_MD", "0"),
    ("QWEN_CODE_MAX_OUTPUT_TOKENS", "0"),
];

/// The prefixes of qwen's (and the OpenAI SDK's) own settings: never inherited by a reviewer child.
pub const QWEN_ENV_PREFIXES: [&str; 2] = ["QWEN_", "OPENAI_"];

/// (C3) Whether a variable of this process reaches a qwen child: the key variable the endpoint names
/// (auth endpoint; `key_env` is `""` in login mode), else never an inherited `QWEN_*`/`OPENAI_*`
/// (C3 sets its own) or an Alibaba key variable ([`c3_core::qwen::API_KEY_VARS`]), else the claude
/// engine's allow list of system variables (`PATH`, `SystemRoot`, `APPDATA`, the proxy and CA
/// settings, ...) and (test mode only) the test pass prefix.
pub fn qwen_child_env_name_allowed(name: &str, key_env: &str, pass_prefix: &str) -> bool {
    if !key_env.is_empty() && name.eq_ignore_ascii_case(key_env) {
        return true;
    }
    let u = name.to_uppercase();
    if QWEN_ENV_PREFIXES.iter().any(|p| u.starts_with(p)) {
        return false;
    }
    if c3_core::qwen::API_KEY_VARS
        .iter()
        .any(|k| name.eq_ignore_ascii_case(k))
    {
        return false;
    }
    c3_core::claude::child_env_name_allowed(name, "subscription", pass_prefix)
}

/// The WHOLE environment of a qwen child over the parent's variables `vars` (an allow list: the
/// inherited environment is replaced, never scrubbed), marked as a C3 child. No value is logged.
pub fn qwen_child_env_from(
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
                && qwen_child_env_name_allowed(k, key_env, pass_prefix)
        })
        .cloned()
        .collect();
    env.push((super::C3_CHILD_ENV.to_string(), "1".to_string()));
    env
}

/// [`qwen_child_env_from`] over this process's environment and the test pass prefix
/// `CODEX_CONSULT_TEST_CHILD_ENV_PASS` (test mode only).
pub fn qwen_child_env(key_env: &str) -> Vec<(String, String)> {
    let vars: Vec<(String, String)> = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect();
    let pass = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_CHILD_ENV_PASS")
        .map(|v| c3_core::claude::valid_pass_prefix(&v))
        .unwrap_or_default();
    qwen_child_env_from(&vars, key_env, &pass)
}

/// C3's settings layer of a turn (`QWEN_CODE_SYSTEM_SETTINGS_PATH`, the highest layer: it wins over
/// the user, project and defaults layers - by the code read; the project layer's exclusion is the
/// trust measurement of the module doc). Always: `$version` 4 (MEASURED: a file without it is
/// rewritten by the CLI), folder trust ON (nothing trusted - [`QWEN_TRUSTED_FOLDERS_FILE`];
/// MEASURED with this exact file, safe mode on: no project file and no parent `.env` was read),
/// `list_directory` on, managed memory and dreaming off (measured: one model request per text turn),
/// usage statistics, auto-update and the models catalog refresh off, English. Auth endpoint
/// (`endpoint` = base URL and key variable NAME): ONE provider entry under `openai` for `model`
/// whose `envKey` names the variable - never the key -, selected as the auth type and the model.
/// Login: no provider, no auth type, no model of C3's own (the user's layer decides).
///
/// `effort` (not blank) is `model.reasoningEffort`. MEASURED on 0.31.0 (a stand-in endpoint, the
/// request body read): it goes out as the model's own field (`reasoning_effort` for qwen4-max), on a
/// resumed turn too, wins over the user's `model.reasoningEffort` and over the `generationConfig`
/// of the user's provider entry, and a level the model does not have becomes the nearest one it has.
/// The request logs of the user's `model.enableOpenAILogging` are off (they would write the reviewed
/// code into the user's folder).
pub fn qwen_settings_json(
    endpoint: Option<(&str, &str)>,
    model: &str,
    effort: Option<&str>,
) -> String {
    let mut s = serde_json::json!({
        "$version": c3_core::qwen::SETTINGS_VERSION,
        "security": { "folderTrust": { "enabled": true } },
        "tools": { "listDirectory": { "enabled": true } },
        "memory": { "enableManagedAutoMemory": false, "enableManagedAutoDream": false },
        "privacy": { "usageStatisticsEnabled": false },
        "general": { "enableAutoUpdate": false, "language": "en" },
        "model": { "catalogRefresh": false, "enableOpenAILogging": false },
    });
    if let Some(e) = effort.map(str::trim).filter(|e| !e.is_empty()) {
        s["model"]["reasoningEffort"] = Value::String(e.to_string());
    }
    if let Some((base_url, key_env)) = endpoint {
        s["modelProviders"] = serde_json::json!({
            QWEN_PROTOCOL: [{
                "id": model,
                "name": format!("C3 reviewer {model}"),
                "baseUrl": base_url,
                "envKey": key_env,
            }]
        });
        s["security"]["auth"] = serde_json::json!({ "selectedType": QWEN_PROTOCOL });
        s["model"]["name"] = Value::String(model.to_string());
    }
    serde_json::to_string_pretty(&s).unwrap_or_default()
}

/// The values every qwen child gets, applied AFTER the host-marker scrub (`SpawnRequest::extra_env`):
/// the private home as `QWEN_HOME`, `HOME` and `USERPROFILE`, C3's settings layer, the lowest layer
/// `defaults` (C3's own file, or the user's settings in login mode), the trusted-folders file and
/// [`QWEN_FIXED_ENV`] - on every path, the version probe included.
pub fn qwen_forced_env(home: &Path, defaults: &Path) -> Vec<(String, String)> {
    let h = home.to_string_lossy().into_owned();
    let mut env: Vec<(String, String)> = vec![
        ("QWEN_HOME".to_string(), h.clone()),
        ("HOME".to_string(), h.clone()),
        ("USERPROFILE".to_string(), h),
        (
            "QWEN_CODE_SYSTEM_SETTINGS_PATH".to_string(),
            home.join(QWEN_SYSTEM_SETTINGS_FILE)
                .to_string_lossy()
                .into_owned(),
        ),
        (
            "QWEN_CODE_SYSTEM_DEFAULTS_PATH".to_string(),
            defaults.to_string_lossy().into_owned(),
        ),
        (
            "QWEN_CODE_TRUSTED_FOLDERS_PATH".to_string(),
            home.join(QWEN_TRUSTED_FOLDERS_FILE)
                .to_string_lossy()
                .into_owned(),
        ),
    ];
    env.extend(
        QWEN_FIXED_ENV
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string())),
    );
    env
}

/// Write one of C3's files into the private home: a new private file under a fresh name, renamed
/// over the old one (a reader sees the old or the new content, never a half). The error names the
/// file, never its content.
fn write_home_file(home: &Path, name: &str, content: &str) -> Result<(), String> {
    let tmp = home.join(format!(".{name}.{}.tmp", uuid::Uuid::new_v4().simple()));
    crate::state_dir::create_private_file(&tmp, content.as_bytes())?;
    let target = home.join(name);
    std::fs::rename(&tmp, &target).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("cannot write {}: {e}", target.display())
    })
}

/// Write C3's three files of a turn into the private home: the settings layer, its own lowest layer
/// and the trusted-folders file.
fn write_home_files(home: &Path, settings_json: &str) -> Result<(), String> {
    write_home_file(home, QWEN_SYSTEM_SETTINGS_FILE, settings_json)?;
    write_home_file(
        home,
        QWEN_SYSTEM_DEFAULTS_FILE,
        &format!("{{\"$version\": {}}}\n", c3_core::qwen::SETTINGS_VERSION),
    )?;
    write_home_file(home, QWEN_TRUSTED_FOLDERS_FILE, "{}\n")
}

/// The qwen home of C3's reviewer turns: `<codex home>/c3/qwen-home`, a folder only this account can
/// open - private already, or created by C3 in one step, never adopted
/// ([`crate::state_dir::private_or_created`]) - it holds the sessions (the reviewed code a turn read
/// included). Stable across runs, so a session can be resumed. Always an absolute path, and never
/// inside `project`, the reviewed one (`None`: a version probe, which reviews none).
pub fn qwen_home(project: Option<&Path>) -> Result<PathBuf, String> {
    let home = crate::state_dir::engine_home(QWEN_HOME_DIR, project)?;
    crate::state_dir::private_or_created(&home)?;
    Ok(home)
}

/// The planted-layer check of the private home: none of [`QWEN_ABSENT_IN_HOME`] may exist there
/// (a link, a file or a folder alike). The refusal names the entry and the way out; nothing is
/// removed.
pub fn qwen_home_ready(home: &Path) -> Result<(), String> {
    for name in QWEN_ABSENT_IN_HOME {
        let p = home.join(name);
        if std::fs::symlink_metadata(&p).is_ok() {
            return Err(format!(
                "{} exists in C3's qwen home - the qwen CLI would read it as a configuration layer, and C3 never makes it; remove it (nothing was changed or removed)",
                p.display()
            ));
        }
    }
    Ok(())
}

/// The user's own Qwen settings file as the CLI resolves it: `$QWEN_HOME/settings.json` when this
/// process has `QWEN_HOME`, else `<USERPROFILE, else HOME>/.qwen/settings.json` (`HOME` only
/// elsewhere). A relative one is refused: C3 would read it in its own folder and the CLI in the
/// reviewed worktree.
pub fn qwen_user_settings_path() -> Result<PathBuf, String> {
    let var = |n: &str| std::env::var(n).ok();
    user_settings_path_of(
        var("QWEN_HOME"),
        if cfg!(windows) {
            var("USERPROFILE").filter(|s| !s.trim().is_empty())
        } else {
            None
        }
        .or_else(|| var("HOME")),
    )
}

fn user_settings_path_of(
    qwen_home: Option<String>,
    home: Option<String>,
) -> Result<PathBuf, String> {
    let given = |v: Option<String>| v.filter(|s| !s.trim().is_empty()).map(PathBuf::from);
    let (dir, name) = match (given(qwen_home), given(home)) {
        (Some(q), _) => (q, "QWEN_HOME"),
        (None, Some(h)) => (h.join(".qwen"), "the home folder"),
        (None, None) => return Err("no home folder for the qwen settings file".into()),
    };
    if !dir.is_absolute() {
        return Err(format!(
            "{name} is a relative path ({}): the qwen settings file it leads to depends on the folder a process runs in - set an absolute path",
            dir.display()
        ));
    }
    Ok(dir.join("settings.json"))
}

/// Overwrite a buffer that held the user's settings bytes.
fn wipe(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        // volatile, so the compiler keeps the writes
        unsafe { std::ptr::write_volatile(b, 0) };
    }
}

/// (C3) Read the user's settings file through the visitor ([`c3_core::qwen::read_user_settings`]):
/// at most [`c3_core::qwen::SETTINGS_MAX_BYTES`] + 1 bytes are read, the buffer is wiped after the
/// visitor ran. `Err` says what is missing (never a byte of the file).
pub fn read_user_sign_in(path: &Path) -> Result<c3_core::qwen::UserSignIn, String> {
    use std::io::Read;
    let m = std::fs::metadata(path).map_err(|_| {
        format!(
            "no qwen settings file ({}) - run `qwen` and choose a plan with /auth, or use the endpoint mode",
            path.display()
        )
    })?;
    if !m.is_file() {
        return Err(format!("{} is not a file", path.display()));
    }
    let f = std::fs::File::open(path)
        .map_err(|e| format!("cannot open the qwen settings file {}: {e}", path.display()))?;
    let mut buf = Vec::new();
    let read = f
        .take(c3_core::qwen::SETTINGS_MAX_BYTES + 1)
        .read_to_end(&mut buf);
    let parsed = match read {
        Ok(_) => c3_core::qwen::read_user_settings(&buf).map_err(|e| {
            format!(
                "the qwen settings file {} is not read: {}",
                path.display(),
                e.rule()
            )
        }),
        Err(e) => Err(format!(
            "cannot read the qwen settings file {}: {e}",
            path.display()
        )),
    };
    wipe(&mut buf);
    parsed
}

/// (F03-4, layer 3) What C3 compares of the user's settings file before and after a login turn:
/// its size, modification time and SHA-256. The digest stays in memory - it is never recorded or
/// printed - and the bytes read for it are wiped.
#[derive(Clone, PartialEq, Eq)]
struct FileMark {
    len: u64,
    modified: Option<std::time::SystemTime>,
    digest: [u8; 32],
}

/// The [`FileMark`] of a file, `None` when it cannot be read (gone, no file).
fn file_mark(path: &Path) -> Option<FileMark> {
    use sha2::Digest;
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let m = f.metadata().ok()?;
    if !m.is_file() {
        return None;
    }
    let mut h = sha2::Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let ok = loop {
        match f.read(&mut buf) {
            Ok(0) => break true,
            Ok(n) => h.update(&buf[..n]),
            Err(_) => break false,
        }
    };
    wipe(&mut buf);
    ok.then(|| FileMark {
        len: m.len(),
        modified: m.modified().ok(),
        digest: h.finalize().into(),
    })
}

/// (F03-4) The guard over the user's settings file for one login turn - the CLI reads that file as
/// its lowest settings layer, and C3 must never let it be written:
///
/// * layer 1 is [`c3_core::qwen::login_version_problem`] (a measured CLI version only) and the
///   `$version` guard of [`c3_core::qwen::login_problem`]. The file is marked first (this guard is
///   made), then judged, and compared with its mark again right before the CLI starts;
/// * layer 2 (Windows only): the file is held open for the whole turn with a share mode that lets
///   others read it but not write, rename or delete it. MEASURED (qwen 0.29.5, 2026-12-09, offline,
///   a scratch copy as the lowest layer, trust on, safe mode on): a `$version` 3 copy held this way
///   was left unchanged, and the CLI still started, read its entry and key and sent its request -
///   nothing about the failed migration was printed; the same copy not held was rewritten. Other
///   systems have no such hold;
/// * layer 3: the [`FileMark`] before and after the turn; any change fails the turn.
struct UserFileGuard {
    path: PathBuf,
    before: Option<FileMark>,
    #[cfg(windows)]
    _hold: std::fs::File,
}

impl UserFileGuard {
    /// Hold the file (Windows) and take its mark. `Err` when it cannot be held - another process
    /// has it open for writing - or read.
    fn take(path: &Path) -> Result<UserFileGuard, String> {
        #[cfg(windows)]
        let hold = {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_SHARE_READ: u32 = 0x0000_0001;
            std::fs::OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ)
                .open(path)
                .map_err(|e| {
                    format!(
                        "C3 could not hold the qwen settings file {} read-only for the login turn ({e}) - another process may have it open for writing (a running qwen?); close it, or use the endpoint mode; nothing was started",
                        path.display()
                    )
                })?
        };
        let before = file_mark(path);
        if before.is_none() {
            return Err(format!(
                "C3 could not read the qwen settings file {} to notice a change during the turn; nothing was started",
                path.display()
            ));
        }
        Ok(UserFileGuard {
            path: path.to_path_buf(),
            before,
            #[cfg(windows)]
            _hold: hold,
        })
    }

    /// `Some(failure)` when the file is not as it was (size, time or content) - read while the
    /// hold is still in place.
    fn changed(&self) -> Option<String> {
        if file_mark(&self.path) == self.before {
            return None;
        }
        Some(format!(
            "the qwen settings file {} changed after C3 checked it (its size, time or content) - C3 did not write it (the qwen CLI or another process did); the turn is failed and its reply withheld; check the file",
            self.path.display()
        ))
    }
}

/// (F02-2 / F03-8) The value of the endpoint mode's key variable, held for one turn only to take it
/// out of every text of the child before C3 records or prints it: the child writes into private
/// files, and only their content with each occurrence replaced by `<redacted:NAME>` goes anywhere
/// else ([`publish_scrubbed`]).
/// Texts are judged as a reader gets them: with JSON escapes decoded ([`KeyScrub::clean`]) and with
/// the parts of a stream joined ([`KeyScrub::clean_stream`]). A
/// value shorter than [`KeyScrub::MIN_CHARS`] is not scrubbed (it would match ordinary text), so
/// such a key is refused before anything starts ([`key_problem`]). Login
/// mode has no scrub: C3 never holds the key there (the CLI reads it from the user's settings
/// `env`), so a child that echoes it would be recorded as is - a named limit. Its `Debug` shows the
/// variable's name only; the value is wiped when dropped.
pub struct KeyScrub {
    name: String,
    forms: Vec<String>,
}

impl std::fmt::Debug for KeyScrub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "KeyScrub({} = <redacted>)", self.name)
    }
}

impl Drop for KeyScrub {
    fn drop(&mut self) {
        for s in self.forms.iter_mut() {
            // SAFETY: zero bytes keep the string valid UTF-8
            wipe(unsafe { s.as_bytes_mut() });
        }
    }
}

impl KeyScrub {
    /// The shortest value scrubbed.
    pub const MIN_CHARS: usize = 8;

    /// A scrub of `value` (as written, trimmed, and JSON-escaped when that differs) under the
    /// variable `name`; `None` when it is shorter than [`KeyScrub::MIN_CHARS`].
    pub fn new(name: &str, value: &str) -> Option<KeyScrub> {
        let mut forms: Vec<String> = Vec::new();
        for v in [value.to_string(), value.trim().to_string()] {
            if v.chars().count() >= Self::MIN_CHARS && !forms.contains(&v) {
                if let Ok(j) = serde_json::to_string(&v) {
                    let inner = j[1..j.len() - 1].to_string();
                    if inner != v && !forms.contains(&inner) {
                        forms.push(inner);
                    }
                }
                forms.push(v);
            }
        }
        if forms.is_empty() {
            return None;
        }
        // the longest first, so a shorter form never splits a longer one
        forms.sort_by_key(|s| std::cmp::Reverse(s.len()));
        Some(KeyScrub {
            name: name.to_string(),
            forms,
        })
    }

    /// The scrub of the variable `name` as this process has it (`None`: unset or too short).
    pub fn from_env(name: &str) -> Option<KeyScrub> {
        let mut v = std::env::var(name).ok()?;
        let s = Self::new(name, &v);
        // SAFETY: zero bytes keep the string valid UTF-8
        wipe(unsafe { v.as_bytes_mut() });
        s
    }

    /// The variable's name.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// The spellings of the value that are looked for.
    pub(crate) fn forms(&self) -> &[String] {
        &self.forms
    }

    /// Where `text` holds the value as it is written.
    pub(crate) fn places(&self, text: &str) -> Vec<std::ops::Range<usize>> {
        self.forms
            .iter()
            .flat_map(|f| text.match_indices(f.as_str()))
            .map(|(i, m)| i..i + m.len())
            .collect()
    }

    pub(crate) fn marker(&self) -> String {
        format!("<redacted:{}>", self.name)
    }

    /// Whether `text` holds the value, as written or behind JSON escapes (escapes within escapes
    /// included; more levels than C3 decodes count as holding it).
    pub fn holds(&self, text: &str) -> bool {
        let mut cur = std::borrow::Cow::Borrowed(text);
        for _ in 0..16 {
            if self.forms.iter().any(|f| cur.contains(f.as_str())) {
                return true;
            }
            match unescaped(&cur) {
                Some(next) => cur = next.into(),
                None => return false,
            }
        }
        true
    }

    /// `text` without the value, however it is escaped: JSON is cleaned string by string and stays
    /// JSON; of any other text a line that holds the value only behind escapes is withheld whole.
    pub fn clean(&self, text: &str) -> String {
        let plain = self.apply(text);
        if !self.holds(&plain) {
            return plain;
        }
        let body = plain.trim();
        if let Ok(mut v) = serde_json::from_str::<Value>(body) {
            self.clean_value(&mut v);
            let out = plain.replacen(body, &v.to_string(), 1);
            if !self.holds(&out) {
                return out;
            }
        }
        let out: String = plain
            .split_inclusive('\n')
            .map(|l| match (self.holds(l), l.ends_with('\n')) {
                (false, _) => l.to_string(),
                (true, false) => self.marker(),
                (true, true) => self.marker() + "\n",
            })
            .collect();
        if self.holds(&out) {
            self.marker()
        } else {
            out
        }
    }

    fn clean_value(&self, v: &mut Value) {
        match v {
            Value::String(s) => *s = self.clean(s),
            Value::Array(a) => a.iter_mut().for_each(|x| self.clean_value(x)),
            Value::Object(o) => {
                *o = std::mem::take(o)
                    .into_iter()
                    .map(|(k, mut x)| {
                        self.clean_value(&mut x);
                        (self.clean(&k), x)
                    })
                    .collect();
            }
            _ => {}
        }
    }

    /// An event stream without the value: every line cleaned, and the texts a reader joins (the same
    /// field of the same kind of event, in order) free of a value split over them.
    pub fn clean_stream(&self, raw: &str) -> CleanStream {
        // the lines of `stream_lines` (a lone `\r` ends one too), each with its own end
        let mut lines: Vec<String> = raw
            .split_inclusive(['\n', '\r'])
            .map(|l| {
                let body = l.trim_end_matches(['\n', '\r']);
                self.clean(body) + &l[body.len()..]
            })
            .collect();
        let mut records: Vec<(usize, Value)> = lines
            .iter()
            .enumerate()
            .filter_map(|(i, l)| match stream_line(l) {
                StreamLine::Record(v) => Some((i, v)),
                _ => None,
            })
            .collect();
        // the answer as the reader joins it first, then every other text by its field
        let answer = self.clean_joined(&mut records, &answer_texts);
        let split = answer.max(self.clean_joined(&mut records, &each_text));
        if split == Split::None {
            return CleanStream {
                text: lines.concat(),
                ..CleanStream::default()
            };
        }
        for (i, v) in &records {
            lines[*i] = format!("{v}\n");
        }
        let line = serde_json::json!({
            "type": "c3",
            "subtype": "withheld",
            "reason": format!("the value of {} was split over several parts of this stream, so C3 does not keep the stream", self.name),
        });
        CleanStream {
            text: lines.concat(),
            withheld: Some(format!("{line}\n")),
            unplaced: split == Split::Unplaced,
        }
    }

    /// Take the value out of the texts `visit` shows, joined per name over all `records`.
    fn clean_joined(&self, records: &mut [(usize, Value)], visit: Visit) -> Split {
        let mut fields: HashMap<String, Vec<String>> = HashMap::new();
        for (_, v) in records.iter_mut() {
            visit(v, &mut |field, s| {
                fields.entry(field.to_string()).or_default().push(s.clone())
            });
        }
        let mut split = Split::None;
        for parts in fields.values_mut() {
            split = split.max(self.clean_parts(parts));
        }
        let mut fields: HashMap<String, std::vec::IntoIter<String>> = fields
            .into_iter()
            .map(|(k, v)| (k, v.into_iter()))
            .collect();
        for (_, v) in records.iter_mut() {
            visit(v, &mut |field, s| {
                if let Some(next) = fields.get_mut(field).and_then(Iterator::next) {
                    *s = next;
                }
            });
        }
        split
    }

    /// Take the value out of the text `parts` make when joined. The marker goes where the value starts,
    /// and no text changes its part: a value the joined text holds only behind escapes has no place in
    /// them, and nothing of the parts is left then.
    fn clean_parts(&self, parts: &mut [String]) -> Split {
        let joined = parts.concat();
        if !self.holds(&joined) {
            return Split::None;
        }
        for f in &self.forms {
            let joined = parts.concat();
            let hits: Vec<usize> = joined.match_indices(f.as_str()).map(|(i, _)| i).collect();
            // the last hit first, so the places of the others stay right
            for start in hits.into_iter().rev() {
                let (end, mut at, mut marker) = (start + f.len(), 0, self.marker());
                for p in parts.iter_mut() {
                    let len = p.len();
                    let (a, b) = (start.max(at), end.min(at + len));
                    if a < b {
                        p.replace_range(a - at..b - at, &std::mem::take(&mut marker));
                    }
                    at += len;
                }
            }
        }
        if self.holds(&parts.concat()) {
            parts.iter_mut().for_each(String::clear);
            return Split::Unplaced;
        }
        Split::Cleaned
    }

    /// `text` with every occurrence of the value replaced as it is written ([`KeyScrub::clean`]
    /// looks behind escapes too).
    pub fn apply(&self, text: &str) -> String {
        let mut out = text.to_string();
        for f in &self.forms {
            if out.contains(f.as_str()) {
                out = out.replace(f.as_str(), &self.marker());
            }
        }
        out
    }
}

/// What [`KeyScrub::clean_stream`] made of a stream.
#[derive(Debug, Clone, Default)]
pub struct CleanStream {
    /// The stream C3 reads the turn from.
    pub text: String,
    /// The line that stands for the stream in a record ([`CleanStream::record`]): the value was split
    /// over its parts.
    pub withheld: Option<String>,
    /// The value lay where it could not be taken out: the turn is not used.
    pub unplaced: bool,
}

/// How the parts of a joined text held the value ([`KeyScrub::clean_parts`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Split {
    None,
    Cleaned,
    Unplaced,
}

impl CleanStream {
    /// What goes into a record.
    pub fn published(&self) -> &str {
        self.withheld.as_deref().unwrap_or(&self.text)
    }

    /// [`CleanStream::published`] of the turn `read` from [`CleanStream::text`]. Beside the line that
    /// stands for a stream it has the init event, the turn's cleaned text and the names of its tool
    /// calls, so that what a killed
    /// turn had written can still be salvaged from the record. Of a turn the live guard `refused` only
    /// that line is left, also when the cleaned stream reads well: the guard ends a line at `\n` alone.
    fn record(&self, read: &QwenEvents, refused: bool) -> String {
        let Some(line) = &self.withheld else {
            return self.text.clone();
        };
        let is_init = |l: &&str| match stream_line(l) {
            StreamLine::Record(v) => v["type"] == "system" && v["subtype"] == "init",
            _ => false,
        };
        let init = stream_lines(&self.text).into_iter().find(is_init);
        match init {
            Some(init) if !refused && read.guard.is_none() => {
                let text = |t: &str| serde_json::json!({"type": "text", "text": t});
                let mut parts = Vec::new();
                if read.saw_tool {
                    let before = read.text.strip_suffix(read.final_text.as_str());
                    parts.push(text(before.unwrap_or_default()));
                    parts.extend(read.tools.iter().enumerate().map(|(i, name)| {
                        serde_json::json!({"type": "tool_use", "id": format!("c3-{i}"), "name": name, "input": {}})
                    }));
                    parts.push(text(&read.final_text));
                } else {
                    parts.push(text(&read.text));
                }
                parts.retain(|p| p["text"] != "");
                if parts.is_empty() {
                    return format!("{init}\n{line}");
                }
                let text = serde_json::json!({"type": "assistant", "message": {"content": parts}});
                format!("{init}\n{line}{text}\n")
            }
            _ => line.clone(),
        }
    }
}

/// Shows the strings of a record, each under a name.
type Visit<'a> = &'a dyn Fn(&mut Value, &mut dyn FnMut(&str, &mut String));

/// The texts of `v` the readers of a stream take as the answer, in order: the `text` parts of an
/// `assistant` event ([`read_qwen_events`], [`qwen_turn_salvage`]), and nothing between them.
fn answer_texts(v: &mut Value, f: &mut dyn FnMut(&str, &mut String)) {
    if v.get("type").and_then(Value::as_str) != Some("assistant") {
        return;
    }
    let parts = v
        .pointer_mut("/message/content")
        .and_then(Value::as_array_mut);
    for part in parts.into_iter().flatten() {
        if part.get("type").and_then(Value::as_str) == Some("text") {
            if let Some(Value::String(s)) = part.get_mut("text") {
                f("answer", s);
            }
        }
    }
}

/// Every string in `v`, in order, with the names of the fields it lies in. A part of a list is named
/// by its `type` too.
pub(crate) fn each_text(v: &mut Value, f: &mut dyn FnMut(&str, &mut String)) {
    fn walk(v: &mut Value, field: &str, f: &mut dyn FnMut(&str, &mut String)) {
        match v {
            Value::String(s) => f(field, s),
            Value::Array(a) => a.iter_mut().for_each(|x| {
                let part = match x.get("type").and_then(Value::as_str) {
                    Some(t) => format!("{field}#{t}"),
                    None => field.to_string(),
                };
                walk(x, &part, f)
            }),
            Value::Object(o) => o
                .iter_mut()
                .for_each(|(k, x)| walk(x, &format!("{field}/{k}"), f)),
            _ => {}
        }
    }
    let kind = v
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    walk(v, &kind, f);
}

/// `s` with one level of JSON string escapes decoded; `None` when it has none.
pub(crate) fn unescaped(s: &str) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    let mut found = false;
    while let Some(i) = rest.find('\\') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        let mut units: Vec<u16> = Vec::new();
        // a run of \\uXXXX, so a surrogate pair is read as one character
        while let Some(u) = rest
            .strip_prefix('u')
            .and_then(|r| r.get(..4))
            .filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|h| u16::from_str_radix(h, 16).ok())
        {
            units.push(u);
            rest = &rest[5..];
            match rest.strip_prefix('\\') {
                Some(r) if r.starts_with('u') => rest = r,
                _ => break,
            }
        }
        if !units.is_empty() {
            out.push_str(&String::from_utf16_lossy(&units));
            found = true;
            continue;
        }
        let c = match rest.chars().next() {
            Some('n') => '\n',
            Some('t') => '\t',
            Some('r') => '\r',
            Some('b') => '\u{8}',
            Some('f') => '\u{c}',
            Some(c @ ('"' | '\\' | '/')) => c,
            _ => {
                out.push('\\');
                continue;
            }
        };
        out.push(c);
        rest = &rest[1..];
        found = true;
    }
    out.push_str(rest);
    found.then_some(out)
}

/// Why the value of the endpoint's key variable `name` cannot be used (`None`: it can, or it is
/// unset or blank, which is reported elsewhere): C3 could not take it out of the CLI's output. The
/// message names the variable, never the value.
fn key_problem(name: &str) -> Option<String> {
    let mut v = std::env::var_os(name)?.into_encoded_bytes();
    let why = match std::str::from_utf8(&v).map(|s| s.trim().chars().count()) {
        Ok(0) => None,
        Ok(n) if n < KeyScrub::MIN_CHARS => Some(format!(
            "is shorter than {} characters",
            KeyScrub::MIN_CHARS
        )),
        Ok(_) => None,
        Err(_) => Some("is not valid UTF-8".to_string()),
    };
    wipe(&mut v);
    why.map(|w| {
        format!(
            "the value of the qwen endpoint's key variable '{name}' {w}, so C3 could not take it out of the CLI's output; refusing to launch"
        )
    })
}

/// Whether the turn is started once more: the CLI missed the prompt that waited in its stdin, so
/// nothing was asked. Only when the CLI exited by itself, never after a stop; not after the operator's kick - the runner took it as late, or it came since
/// and is acknowledged here: the first result stays.
fn missed_prompt(
    result: &mut super::subprocess::TurnResult,
    seen_init: bool,
    kick: Option<&Path>,
) -> bool {
    if result.stop != super::subprocess::TurnStop::Exited
        || result.exit_code != Some(1)
        || seen_init
        || !result.stderr.contains(QWEN_NO_INPUT)
    {
        return false;
    }
    if let Some(k) = kick.filter(|k| c3_core::run_fs::exists(k)) {
        super::subprocess::confirm_kick(k, "late");
        result.kick_late = true;
    }
    !result.kick_late
}

/// The start of the names of a turn's private stream files in the home (endpoint mode).
const RAW_TURN_PREFIX: &str = "c3-turn-";

/// Remove the private stream files an earlier endpoint turn left in the home (C3 was killed before
/// it could take the key's value out). Every turn does this, login too; the caller holds the home's
/// lock, so no turn uses them.
fn clear_raw_turns(home: &Path) -> Result<(), String> {
    let e = |x: std::io::Error| {
        format!(
            "cannot clear the stream files of an earlier turn in {}: {x}",
            home.display()
        )
    };
    for x in std::fs::read_dir(home).map_err(e)? {
        let x = x.map_err(e)?;
        if x.file_name().to_string_lossy().starts_with(RAW_TURN_PREFIX) {
            std::fs::remove_file(x.path()).map_err(e)?;
        }
    }
    Ok(())
}

/// The two private files the child of an endpoint turn writes into.
fn raw_turn_files(home: &Path) -> TurnFiles {
    let id = uuid::Uuid::new_v4().simple().to_string();
    TurnFiles {
        events: home.join(format!("{RAW_TURN_PREFIX}{id}.out")),
        stderr: home.join(format!("{RAW_TURN_PREFIX}{id}.err")),
    }
}

/// Write the child's private stream files (`raw`) to the turn's own (`to`) without the key's value,
/// and remove them. Returns the event stream the turn is read from. `Err`: a file could not be read
/// or written, or the turn read from the stream (of `model`) would still show the value - the turn
/// has no record of its stream then (what this call wrote is removed again, nothing else is), and its
/// reply is withheld. `refused`: the init guard stopped the turn ([`CleanStream::record`]).
fn publish_scrubbed(
    k: &KeyScrub,
    raw: &TurnFiles,
    to: &TurnFiles,
    model: &str,
    refused: bool,
) -> Result<String, String> {
    let mut events = CleanStream::default();
    let mut done = Ok(());
    use std::io::Write;
    let mut made = Vec::new();
    // a file is this turn's from the moment it was opened, whole or not
    let mut write = |to: &PathBuf, text: &str| {
        let mut f = c3_core::run_fs::create(to)?;
        made.push(to.clone());
        f.write_all(text.as_bytes())
    };
    for (from, to) in [(&raw.events, &to.events), (&raw.stderr, &to.stderr)] {
        let written = match std::fs::read(from) {
            Ok(mut bytes) => {
                let text = String::from_utf8_lossy(&bytes).into_owned();
                wipe(&mut bytes);
                if from == &raw.events {
                    events = k.clean_stream(&text);
                    let read = read_qwen_events(&events.text, model, true);
                    let shown = [&read.text, &read.result_text, &read.error];
                    if events.unplaced || shown.iter().any(|t| k.holds(t)) {
                        Err(std::io::Error::other(
                            "the value lies where it cannot be taken out",
                        ))
                    } else {
                        write(to, &events.record(&read, refused))
                    }
                } else {
                    write(to, &k.clean(&text))
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        };
        let _ = std::fs::remove_file(from);
        if let Err(e) = written {
            done = Err(format!(
                "C3 could not write the qwen turn's output without the value of {} to {} ({e}); the reply is withheld",
                k.name,
                to.display()
            ));
        }
    }
    if done.is_err() {
        for f in &made {
            remove_withheld(f);
        }
    }
    done.map(|()| events.text)
}

/// Remove a file this turn wrote and must not keep.
fn remove_withheld(f: &Path) {
    match c3_core::run_fs::remove_file(f) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => println!(
            "WARNING: {} of the withheld turn could not be removed ({e})",
            f.display()
        ),
        _ => {}
    }
}

/// The home's lock: held while a turn or the version probe runs, released when dropped.
struct HomeLock(#[allow(dead_code)] std::fs::File);

/// The home's lock file (`<home>/c3-run.lock`), opened without truncating. A link or a non-file at
/// that name is refused rather than followed.
fn open_home_lock(home: &Path) -> Result<std::fs::File, String> {
    let path = home.join("c3-run.lock");
    if let Ok(m) = std::fs::symlink_metadata(&path) {
        if super::worktree::is_link(&m) || !m.is_file() {
            return Err(format!(
                "the qwen home's lock {} is a link or no file; refusing to use it",
                path.display()
            ));
        }
    }
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(|e| format!("cannot open the qwen home's lock {}: {e}", path.display()))
}

/// The home's lock if nobody holds it now (`Ok(None)` = a qwen turn holds it).
fn try_lock_home_now(home: &Path) -> Result<Option<HomeLock>, String> {
    let f = open_home_lock(home)?;
    match f.try_lock() {
        Ok(()) => Ok(Some(HomeLock(f))),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => {
            Err(format!("cannot lock the qwen home {}: {e}", home.display()))
        }
    }
}

/// The longest a qwen or mimo turn waits for its home's lock. The members of one panel are never here at the same
/// time (one scheduling group), so the other turn belongs to another C3 process.
pub const HOME_WAIT_SEC: u64 = 60;

/// How long a turn of `timeout` waits for the home's lock: its own time, at most [`HOME_WAIT_SEC`].
pub(crate) fn home_wait(timeout: std::time::Duration) -> std::time::Duration {
    use std::time::Duration;
    timeout.clamp(Duration::from_secs(1), Duration::from_secs(HOME_WAIT_SEC))
}

/// Take the home's lock, waiting up to `wait` for another C3 qwen turn to end. `Ok(None)`: the
/// operator's `kick` file appeared meanwhile.
fn lock_home(
    home: &Path,
    wait: std::time::Duration,
    kick: Option<&Path>,
) -> Result<Option<HomeLock>, String> {
    let f = open_home_lock(home)?;
    let start = std::time::Instant::now();
    let mut delay = std::time::Duration::from_millis(50);
    loop {
        match f.try_lock() {
            Ok(()) => return Ok(Some(HomeLock(f))),
            Err(std::fs::TryLockError::WouldBlock) => {}
            Err(std::fs::TryLockError::Error(e)) => {
                return Err(format!("cannot lock the qwen home {}: {e}", home.display()))
            }
        }
        if kick.is_some_and(Path::exists) {
            return Ok(None);
        }
        if start.elapsed() >= wait {
            return Err(format!(
                "another qwen turn held the qwen home {} for {} s; nothing was started",
                home.display(),
                start.elapsed().as_secs()
            ));
        }
        std::thread::sleep(delay);
        delay = (delay * 2).min(std::time::Duration::from_secs(1));
    }
}

/// Why [`qwen_version`] started nothing: a qwen turn holds C3's qwen home.
pub const QWEN_HOME_BUSY: &str =
    "a qwen turn holds C3's qwen home right now, so `qwen --version` was not run";

/// `qwen --version` under the SAME environment as a turn (the allow list without a key variable,
/// C3's private home and settings layers): the version (`0.29.5`), or why it did not run. MEASURED:
/// the version a home reports can differ from the installed package's (the CLI keeps its own state
/// per home), so it is probed in C3's home. Under the home lock, waiting for nobody; the planted
/// layers are checked first. The ONE version probe of C3: the consult harness, the endpoint check and
/// `c3 maintain` ([`crate::maintain::env::Env::qwen_version`]) all come here.
pub fn qwen_version(launcher: &str) -> Result<String, String> {
    if launcher.trim().is_empty() {
        return Err("the qwen CLI was not found".into());
    }
    // a reading child starts no process of the vendor CLI
    if crate::budget::in_reading_child() {
        return Err("not run inside a C3 child".into());
    }
    let home = qwen_home(None)?;
    let Some(_lock) = try_lock_home_now(&home)? else {
        return Err(QWEN_HOME_BUSY.to_string());
    };
    qwen_version_in(launcher, &home)
}

/// The version probe itself, in `home` - whose lock the caller holds (a login turn probes under its
/// own lock: [`c3_core::qwen::login_version_problem`]). The probe never points at the user's
/// settings file: its lowest layer is C3's own.
fn qwen_version_in(launcher: &str, home: &Path) -> Result<String, String> {
    let home = home.to_path_buf();
    qwen_home_ready(&home)?;
    write_home_files(&home, &qwen_settings_json(None, "", None))?;
    let tag = uuid::Uuid::new_v4().simple().to_string();
    let out = home.join(format!("c3-local-{tag}.out"));
    let err = home.join(format!("c3-local-{tag}.err"));
    let argv = vec!["--version".to_string()];
    let child_env = qwen_child_env("");
    let forced = qwen_forced_env(&home, &home.join(QWEN_SYSTEM_DEFAULTS_FILE));
    let spawn = SpawnRequest {
        launcher,
        argv: &argv,
        cwd: &home,
        prompt_delivery: PromptDelivery::PromptFile,
        stdin_text: "",
        events_path: &out,
        stderr_path: &err,
        timeout: std::time::Duration::from_secs(30),
        stall_sec: 0,
        kick_path: None,
        tool_flight: None,
        on_running: None,
        on_kill: None,
        env: Some(&child_env),
        crt_quote: true,
        extra_env: &forced,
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
        return Err("it did not end within 30 s".into());
    }
    if r.exit_code != Some(0) {
        return Err(format!("exit {}", r.exit_code.unwrap_or(-1)));
    }
    version_token(&text).ok_or_else(|| "it printed no version".to_string())
}

/// The first `<digits>.<digits>...` token of a version output (`v` prefix dropped).
pub fn version_token(out: &str) -> Option<String> {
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
}

/// (C3) How far a qwen credential check may reach ([`qwen_credential`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QwenCheck {
    /// Nothing is started or read - a reading child or `--no-network`: the login route is "not
    /// checked"; the endpoint route checks its key variable by NAME only.
    NotChecked,
    /// Local files only: the user's settings through the visitor (login) / the key variable set.
    Local,
    /// Local plus `qwen --version` in C3's home.
    Probe,
}

/// (C3) The qwen engine's credential for `c3 providers` and the consult preflight - never a live
/// request. Auth login: the user's settings file through the visitor and [`c3_core::qwen::login_problem`]
/// for `model` ("signed in: model <id> on a plan provider", or what is missing plus the user's step
/// in the CLI) - the billing guard is the roster entry's own block (`providers::qwen_entry_block`),
/// not the credential's. Auth endpoint: the key variable set (by NAME; the value is never read
/// beyond "not empty"). [`QwenCheck::Probe`] adds `qwen --version`. (F03-7) `api_billing` is the
/// roster entry's own acceptance of per-token billing (`None`: no roster entry), so the line never
/// calls a per-token route accepted that its entry did not accept.
pub fn qwen_credential(
    launcher: &str,
    endpoint: Option<&ClaudeEndpoint>,
    model: &str,
    api_billing: Option<bool>,
    recent_usable_minutes: Option<i64>,
    check: QwenCheck,
) -> c3_core::credential::CredentialResult {
    use c3_core::credential::{CredentialResult, State};
    if launcher.trim().is_empty() {
        return CredentialResult::missing("qwen CLI not found on PATH");
    }
    let recent = recent_usable_minutes
        .map(|m| format!("; usable reply {m} min ago"))
        .unwrap_or_default();
    let probe = |line: String| -> CredentialResult {
        if check != QwenCheck::Probe {
            return CredentialResult::ok(line);
        }
        match qwen_version(launcher) {
            // auth login runs on a measured version only
            Ok(v) if endpoint.is_none() && !c3_core::qwen::login_version_problem(&v).is_empty() => {
                CredentialResult::missing(c3_core::qwen::login_version_problem(&v))
            }
            Ok(v) => CredentialResult::ok(format!("{line}; qwen {v} runs")),
            Err(why) if why == QWEN_HOME_BUSY => CredentialResult::ok(format!("{line} ({why})")),
            Err(why) => CredentialResult::missing(format!(
                "{line}, but `qwen --version` did not run: {why}"
            )),
        }
    };
    let Some(ep) = endpoint else {
        if check == QwenCheck::NotChecked || crate::budget::in_reading_child() {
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
        let s = match qwen_user_settings_path().and_then(|p| read_user_sign_in(&p)) {
            Ok(s) => s,
            Err(why) => return CredentialResult::missing(why),
        };
        // the billing guard is the entry block's: here only the sign-in itself
        let why = c3_core::qwen::login_problem(&s, model, true, true);
        if !why.is_empty() {
            return CredentialResult::missing(why);
        }
        let line = c3_core::qwen::login_entry(&s, model)
            .map(|e| c3_core::qwen::signed_in_summary(e, api_billing))
            .unwrap_or_default();
        return probe(format!("{line}{recent}"));
    };
    let set = std::env::var(&ep.env_key)
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);
    if !set {
        return CredentialResult::missing(format!(
            "env {} not set (the key of the qwen endpoint {})",
            ep.env_key, ep.base_url
        ));
    }
    probe(format!(
        "env {} set; endpoint {}{recent} (the key itself is checked by the first turn)",
        ep.env_key, ep.base_url
    ))
}

// --------------------------------------------------------------------------- the init guard

/// (C3) The per-turn init guard: told every line of the event stream in order (live through
/// [`run_turn_guarded`], and again over the whole stream by [`read_qwen_events`]). It refuses:
///
/// * a model or tool message (`assistant`, `user`, `stream_event`, anything but `system` and
///   `result`) - or a line that is no JSON object - BEFORE the `system`/`init` event: the turn's
///   tools, MCP servers, model and permission mode could not be checked;
/// * an init event whose `tools` holds a tool outside [`QWEN_ALLOWED_TOOLS`] (named), whose
///   `mcp_servers` is not an empty list, whose `model` is not the requested one (the CLI's silent
///   fallback) or whose `permission_mode` is not [`QWEN_PERMISSION_MODE`].
///
/// * (F03-2) a line that carries an init marker (`"subtype"` `:` `"init"`, any JSON spacing) but
///   cannot be read as a JSON object - unparsable, or the first 1 MiB of an over-long line
///   (`cut`) - at any point of the stream: an init C3 cannot check is refused, never passed over;
/// * (F03-2) the cut head of an over-long `system` event (its type comes first in the CLI's
///   output): a system event C3 cannot read whole is refused;
/// * every LATER init event exactly like the first (a second init is checked, never trusted).
///
/// * a later init event that names another session than the first one.
///
/// Only an explicit failure (`is_error`, no success, no answer) may be a `result` before any init (a
/// missing key, a missing session): that turn failed before the model was asked, and its outcome
/// says why. Any other `result` before the init is refused. After the init, an unreadable line
/// without the marker is passed over (a cut tool result, the kill-cut last line): nothing is
/// taken from it, and the whole-stream pass in [`read_qwen_events`] sees every line whole.
#[derive(Debug, Clone)]
pub struct InitGuard {
    pub model: String,
    pub permission_mode: String,
    pub seen_init: bool,
    /// The session the first accepted init event named.
    session: String,
}

impl InitGuard {
    pub fn new(model: &str) -> InitGuard {
        InitGuard {
            model: model.to_string(),
            permission_mode: QWEN_PERMISSION_MODE.to_string(),
            seen_init: false,
            session: String::new(),
        }
    }

    /// [`InitGuard::judge`] for a turn whose key `scrub` knows: the reason quotes the line without
    /// the key's value.
    fn judge_clean(&mut self, scrub: Option<&KeyScrub>, line: &str, cut: bool) -> Option<String> {
        let Some(k) = scrub else {
            return self.judge(line, cut);
        };
        let mut told = self.clone();
        self.judge(line, cut)?;
        Some(told.judge(&k.clean(line), cut).unwrap_or_else(|| {
            "a line of the qwen stream was refused, and it held the key's value".to_string()
        }))
    }

    /// Judge one whole line; `Some(reason)` stops the turn.
    pub fn line(&mut self, line: &str) -> Option<String> {
        self.judge(line, false)
    }

    /// Judge one line as the stream guard tells it: `cut` - the text is only the first 1 MiB of
    /// an over-long line ([`super::subprocess::StreamGuard`]), never read as a whole object.
    pub fn judge(&mut self, line: &str, cut: bool) -> Option<String> {
        let t = line.trim();
        if t.is_empty() {
            return None;
        }
        let parsed = if cut {
            None
        } else {
            serde_json::from_str::<Value>(t)
                .ok()
                .filter(|v| v.is_object())
        };
        let Some(obj) = parsed else {
            if has_init_marker(t) {
                return Some(format!(
                    "the qwen stream printed an init event C3 could not read ({}) - its tools, MCP servers, model and permission mode could not be checked",
                    if cut {
                        "a line over 1 MiB"
                    } else {
                        "not a JSON object"
                    }
                ));
            }
            if cut && starts_as_system_event(t) {
                return Some(
                    "the qwen stream printed a system event over 1 MiB, which C3 cannot check"
                        .to_string(),
                );
            }
            return (!self.seen_init).then(|| {
                "the qwen stream printed a line that is not a JSON object before its init event"
                    .to_string()
            });
        };
        let kind = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let subtype = obj.get("subtype").and_then(|v| v.as_str()).unwrap_or("");
        match (kind, subtype) {
            ("system", "init") => {
                if let Some(why) = self.check_init(&obj) {
                    return Some(why);
                }
                let session = obj.get("session_id").and_then(|v| v.as_str()).unwrap_or("");
                if self.seen_init && session != self.session {
                    return Some(
                        "a later init event of the qwen stream names another session than the first"
                            .to_string(),
                    );
                }
                self.session = session.to_string();
                self.seen_init = true;
                None
            }
            ("system", _) => None,
            _ if self.seen_init => None,
            ("result", _) if early_failure(&obj) => None,
            _ => Some(format!(
                "the qwen stream showed a `{}` event before its init event - the turn's tools, MCP servers, model and permission mode could not be checked",
                if kind.is_empty() { "untyped" } else { kind }
            )),
        }
    }

    fn check_init(&self, init: &Value) -> Option<String> {
        let Some(tools) = init.get("tools").and_then(|v| v.as_array()) else {
            return Some("the qwen init event lists no tools array".to_string());
        };
        for t in tools {
            let name = t.as_str().unwrap_or("<not a name>");
            if !QWEN_ALLOWED_TOOLS.contains(&name) {
                return Some(format!(
                    "the qwen CLI offers the tool `{}`, which a C3 reviewer may not have (allowed: {})",
                    c3_core::one_line(name).chars().take(80).collect::<String>(),
                    QWEN_ALLOWED_TOOLS.join(", ")
                ));
            }
        }
        match init.get("mcp_servers").and_then(|v| v.as_array()) {
            Some(a) if a.is_empty() => {}
            Some(a) => {
                return Some(format!(
                    "the qwen CLI started {} MCP server(s); a C3 reviewer may have none",
                    a.len()
                ))
            }
            None => return Some("the qwen init event lists no mcp_servers array".to_string()),
        }
        let model = init.get("model").and_then(|v| v.as_str()).unwrap_or("");
        if model != self.model {
            return Some(format!(
                "the qwen CLI runs the model `{}`, not the requested `{}` (it falls back silently to another model for an id its provider entries do not define)",
                c3_core::one_line(model).chars().take(80).collect::<String>(),
                self.model
            ));
        }
        let mode = init
            .get("permission_mode")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if mode != self.permission_mode {
            return Some(format!(
                "the qwen CLI runs in the permission mode `{}`, not `{}`",
                c3_core::one_line(mode).chars().take(40).collect::<String>(),
                self.permission_mode
            ));
        }
        None
    }
}

/// Whether a `result` event is an explicit failure that carries no answer.
fn early_failure(obj: &Value) -> bool {
    let subtype = obj.get("subtype").and_then(Value::as_str).unwrap_or("");
    let failed = match obj.get("is_error") {
        None => subtype.starts_with("error"),
        Some(said) => said == &Value::Bool(true),
    };
    !matches!(subtype, "" | "success")
        && failed
        && match obj.get("result") {
            None | Some(Value::Null) => true,
            Some(Value::String(s)) => s.trim().is_empty(),
            Some(_) => false,
        }
}

/// Skip JSON whitespace from `i`.
fn skip_json_ws(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\r' | b'\n') {
        i += 1;
    }
    i
}

/// (F03-2) Whether a line carries an init marker: `"subtype"`, a `:` and `"init"`, with any JSON
/// whitespace between them. The quotes are raw ones - inside a JSON string they would be escaped
/// (`\"subtype\"`), so a model's text quoting the marker does not match. The CLI writes its keys
/// with `JSON.stringify`, which never escapes a letter (`"init"` is not looked for).
pub fn has_init_marker(line: &str) -> bool {
    let b = line.as_bytes();
    let key = b"\"subtype\"";
    let mut from = 0;
    while let Some(pos) = line[from..].find("\"subtype\"") {
        let at = from + pos;
        let mut i = skip_json_ws(b, at + key.len());
        if i < b.len() && b[i] == b':' {
            i = skip_json_ws(b, i + 1);
            if b[i..].starts_with(b"\"init\"") {
                return true;
            }
        }
        from = at + 1;
    }
    false
}

/// (F03-2) Whether a (cut) line starts as a `system` event: `{`, then `"type"`, `:`, `"system"`.
fn starts_as_system_event(line: &str) -> bool {
    let b = line.as_bytes();
    let mut i = skip_json_ws(b, 0);
    if i >= b.len() || b[i] != b'{' {
        return false;
    }
    i = skip_json_ws(b, i + 1);
    if !b[i..].starts_with(b"\"type\"") {
        return false;
    }
    i = skip_json_ws(b, i + 6);
    if i >= b.len() || b[i] != b':' {
        return false;
    }
    i = skip_json_ws(b, i + 1);
    b[i..].starts_with(b"\"system\"")
}

// --------------------------------------------------------------------------- stream parsing

/// A qwen session id: a UUID (`8-4-4-4-12` hexadecimal digits).
pub fn is_qwen_session(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 5
        && [8, 4, 4, 4, 12]
            .iter()
            .zip(&parts)
            .all(|(n, p)| p.len() == *n && p.chars().all(|c| c.is_ascii_hexdigit()))
}

/// What the init event said (the guard's fields and the CLI version).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QwenInit {
    pub session: String,
    pub tools: Vec<String>,
    pub mcp_servers: usize,
    pub model: String,
    pub permission_mode: String,
    pub version: String,
}

/// The normalized record of one qwen turn from its `-o stream-json` stream ([`read_qwen_events`]).
#[derive(Debug, Clone, Default)]
pub struct QwenEvents {
    pub records: usize,
    pub malformed: String,
    /// The lines that are not the engine's records (a log line the CLI or its runtime printed),
    /// skipped; the first one's number (1-based), 0 for none.
    pub skipped: usize,
    pub first_skipped: usize,
    pub session: String,
    pub init: Option<QwenInit>,
    /// The init guard's refusal over the whole stream (`None` = it passed or saw no model output).
    pub guard: Option<String>,
    /// Every assistant text part, in order.
    pub text: String,
    /// The text parts after the last tool call (the answer).
    pub final_text: String,
    /// Tool calls whose result came back without an error - the zero-read guard's count.
    pub tool_calls: usize,
    /// Any tool call was seen.
    pub saw_tool: bool,
    /// The tool names, one per call, in order.
    pub tools: Vec<String>,
    /// The calls that failed or were denied: `<tool>: <error>`.
    pub denied: Vec<String>,
    /// The `system`/`retry` events (provider retries).
    pub retries: usize,
    /// The `result` event was seen.
    pub completed: bool,
    pub result_subtype: String,
    pub result_is_error: bool,
    pub result_text: String,
    pub error: String,
    pub usage: Option<Usage>,
}

/// Add the usage `more` of one request to `sum`.
fn add_usage(sum: &mut Option<Usage>, more: Usage) {
    let Some(s) = sum else {
        *sum = Some(more);
        return;
    };
    s.input_tokens += more.input_tokens;
    s.cached_input_tokens += more.cached_input_tokens;
    s.output_tokens += more.output_tokens;
    s.total_tokens = Some(s.total_tokens.unwrap_or(0) + more.total_tokens.unwrap_or(0));
}

fn usage_of(u: &Value) -> Option<Usage> {
    if !u.is_object() {
        return None;
    }
    let n = |k: &str| u.get(k).and_then(|v| v.as_i64()).unwrap_or(0);
    let input = n("input_tokens");
    let output = n("output_tokens");
    let cached = n("cache_read_input_tokens");
    let total = u
        .get("total_tokens")
        .and_then(|v| v.as_i64())
        .unwrap_or(input + output);
    Some(Usage {
        input_tokens: input,
        cached_input_tokens: cached,
        output_tokens: output,
        reasoning_output_tokens: 0,
        total_tokens: Some(total),
        extra: Default::default(),
    })
}

/// Parse one qwen `-o stream-json` stream for a turn of `model`. `allow_partial_last`: a cut last
/// line is not malformed (a killed turn).
pub fn read_qwen_events(events_text: &str, model: &str, allow_partial_last: bool) -> QwenEvents {
    let mut r = QwenEvents::default();
    let mut guard = InitGuard::new(model);
    let mut names: HashMap<String, String> = HashMap::new();
    let mut requests: Option<Usage> = None;
    let lines = stream_lines(events_text);
    let last_idx = last_record_line(&lines);
    for (i, raw) in lines.iter().enumerate() {
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        let is_last = Some(i) == last_idx;
        // a killed turn's cut last line is no refusal - unless it carries an init marker (F03-2)
        if r.guard.is_none()
            && !(is_last && allow_partial_last && !t.starts_with('{') && !has_init_marker(t))
        {
            r.guard = guard.line(t);
        }
        let obj: Value = match stream_line(t) {
            StreamLine::Record(v) => v,
            StreamLine::Foreign => {
                r.skipped += 1;
                if r.first_skipped == 0 {
                    r.first_skipped = i + 1;
                }
                continue;
            }
            StreamLine::Damaged => {
                if (!is_last || !allow_partial_last) && r.malformed.is_empty() {
                    r.malformed = format!("line {} is not a JSON object", i + 1);
                }
                continue;
            }
        };
        r.records += 1;
        if r.session.is_empty() {
            if let Some(sid) = obj.get("session_id").and_then(|v| v.as_str()) {
                if is_qwen_session(sid) {
                    r.session = sid.to_string();
                }
            }
        }
        let kind = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let subtype = obj.get("subtype").and_then(|v| v.as_str()).unwrap_or("");
        match (kind, subtype) {
            ("system", "init") => {
                let s = |k: &str| {
                    obj.get(k)
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string()
                };
                let init = QwenInit {
                    session: s("session_id"),
                    tools: obj
                        .get("tools")
                        .and_then(|v| v.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default(),
                    mcp_servers: obj
                        .get("mcp_servers")
                        .and_then(|v| v.as_array())
                        .map(|a| a.len())
                        .unwrap_or(0),
                    model: s("model"),
                    permission_mode: s("permission_mode"),
                    version: s("qwen_code_version"),
                };
                if is_qwen_session(&init.session) {
                    r.session = init.session.clone();
                }
                if r.init.is_none() {
                    r.init = Some(init);
                }
            }
            ("system", "retry") => r.retries += 1,
            // a worker's record holds every attempt: from C3's separator on, the verdict and the
            // answer are the new attempt's (its tool calls and usage add up)
            ("c3", "resume") => {
                r.completed = false;
                r.result_subtype.clear();
                r.result_is_error = false;
                r.result_text.clear();
                r.error.clear();
                r.text.clear();
                r.final_text.clear();
            }
            ("assistant", _) => {
                // one event per part of an answer; the last one of a request carries its usage, the
                // others zeros
                if let Some(u) = obj
                    .get("message")
                    .and_then(|m| m.get("usage"))
                    .and_then(usage_of)
                {
                    add_usage(&mut requests, u);
                }
                let content = obj
                    .get("message")
                    .and_then(|m| m.get("content"))
                    .and_then(|c| c.as_array())
                    .cloned()
                    .unwrap_or_default();
                for part in content {
                    match part.get("type").and_then(|v| v.as_str()).unwrap_or("") {
                        "text" => {
                            if let Some(s) = part.get("text").and_then(|v| v.as_str()) {
                                r.text.push_str(s);
                                r.final_text.push_str(s);
                            }
                        }
                        "tool_use" => {
                            let name = part
                                .get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or("tool")
                                .to_string();
                            if let Some(id) = part.get("id").and_then(|v| v.as_str()) {
                                names.insert(id.to_string(), name.clone());
                            }
                            r.tools.push(name);
                            r.saw_tool = true;
                            r.final_text.clear();
                        }
                        _ => {}
                    }
                }
            }
            ("user", _) => {
                let content = obj
                    .get("message")
                    .and_then(|m| m.get("content"))
                    .and_then(|c| c.as_array())
                    .cloned()
                    .unwrap_or_default();
                for part in content {
                    if part.get("type").and_then(|v| v.as_str()) != Some("tool_result") {
                        continue;
                    }
                    let id = part
                        .get("tool_use_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let name = names.get(id).cloned().unwrap_or_else(|| "tool".into());
                    if part.get("is_error").and_then(|v| v.as_bool()) == Some(true) {
                        let msg = match part.get("content") {
                            Some(Value::String(s)) => s.clone(),
                            Some(v) => v.to_string(),
                            None => "failed".into(),
                        };
                        let msg: String = one_line(&msg).chars().take(240).collect();
                        r.denied.push(format!("{name}: {msg}"));
                    } else {
                        r.tool_calls += 1;
                    }
                }
            }
            ("result", _) => {
                r.completed = true;
                r.result_subtype = subtype.to_string();
                r.result_is_error = obj
                    .get("is_error")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(subtype != "success");
                r.result_text = obj
                    .get("result")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                // (F02-2) capped like the other excerpts (stderr 400, a tool result 240); in
                // endpoint mode the key's value was replaced in the file before this read
                r.error = obj
                    .get("error")
                    .and_then(|e| e.get("message").or(Some(e)))
                    .and_then(|v| v.as_str())
                    .map(|m| one_line(m).chars().take(QWEN_ERROR_CAP).collect())
                    .unwrap_or_default();
                if let Some(u) = obj.get("usage").and_then(usage_of) {
                    r.usage = Some(u);
                }
            }
            _ => {}
        }
    }
    // MEASURED on 0.31.0 (0.29.5 the same): the `result` event of a RESUMED turn adds up the whole
    // session, the turns before it included; the requests of this turn are what its assistant events
    // say. The result's figure stays for a stream whose assistant events carry none.
    if let Some(u) = requests.filter(|u| u.input_tokens + u.output_tokens > 0) {
        r.usage = Some(u);
    }
    r
}

fn one_line(s: &str) -> String {
    c3_core::one_line(s)
}

/// The HTTP status a qwen error text names: `[API Error: <status> ...]`, or - MEASURED live on the
/// Token Plan, 2026-12-09 - `Quota exhausted: ... (cause: insufficient_quota: 429 ...)`; `""` = none.
pub fn qwen_error_status(message: &str) -> String {
    let m = message.to_ascii_lowercase();
    ["api error: ", "insufficient_quota: "]
        .iter()
        .find_map(|k| {
            let rest = m.split(k).nth(1)?;
            let s: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            (!s.is_empty()).then_some(s)
        })
        .unwrap_or_default()
}

/// The failure class of a qwen error text: by the status it names ([`qwen_error_status`]) - auth
/// (401 / 403), quota (402 / 429), transport (5xx), capability (404 of a model: MEASURED live, `Model
/// not exist`) -; a plan's exhausted quota (`insufficient_quota`, MEASURED live) is quota; a
/// context-window refusal is capability; a missing key variable or auth type is auth; a connection
/// error is transport; a missing session is unknown; `""` = decide from the text
/// ([`provider_failure_class`]).
pub fn qwen_failure_class(message: &str) -> &'static str {
    let m = message.to_ascii_lowercase();
    let status = qwen_error_status(message);
    if !status.is_empty() {
        match status.parse::<i64>().ok() {
            Some(401) | Some(403) => return "auth",
            Some(402) | Some(429) => return "quota",
            Some(s) if (500..600).contains(&s) => return "transport",
            Some(404) if m.contains("model") => return "capability",
            _ => {}
        }
    }
    if m.contains("insufficient_quota") || m.contains("quota exhausted") {
        return "quota";
    }
    // DashScope's context-window refusal ("Range of input length should be [1, N]", a 400), a
    // wording the shared context-overflow test does not name: chunk-FAC46STU.js,
    // CONTEXT_LENGTH_PATTERNS (isContextLengthExceededError).
    if m.contains("range of input length") {
        return "capability";
    }
    if m.contains("missing api key") || m.contains("no auth type") {
        return "auth";
    }
    if m.contains("no saved session found") {
        return "unknown";
    }
    if m.contains("connection error")
        || m.contains("fetch failed")
        || m.contains("econnrefused")
        || m.contains("enotfound")
        || m.contains("econnreset")
        || m.contains("etimedout")
        || m.contains("getaddrinfo")
    {
        return "transport";
    }
    ""
}

/// The words of qwen's refusal to resume a session it does not have (another directory included).
pub const QWEN_SESSION_NOT_FOUND: &str = "No saved session found with ID";

/// What the CLI prints before it ends with exit code 1 when it saw no prompt. It waits 500 ms for
/// its stdin on a timer of its own (0.31.0), and on a loaded machine that timer can fire before it
/// looks: SEEN LIVE once (2026-12-27), with the prompt in the pipe. No model was asked.
pub const QWEN_NO_INPUT: &str = "No input provided via stdin";

/// (F02-2) The longest excerpt of a child's error text C3 records: the `result` event's
/// `error.message` and the stderr line ([`qwen_stderr_error`]).
pub const QWEN_ERROR_CAP: usize = 400;

/// The first stderr line that says why a run failed (the safe-mode notices skipped).
pub fn qwen_stderr_error(stderr_text: &str) -> Option<String> {
    stderr_text
        .lines()
        .map(|l| l.trim())
        .find(|l| {
            !l.is_empty()
                && !l.contains("Safe mode:")
                && !l.contains("SAFE MODE")
                && !l.starts_with("Retrying")
                && !l.starts_with("Warning:")
        })
        .map(|l| one_line(l).chars().take(QWEN_ERROR_CAP).collect())
}

// --------------------------------------------------------------------------- outcome rules

/// The parsed verdict of one qwen turn.
#[derive(Debug, Clone, Default)]
pub struct QwenTurn {
    pub ok: bool,
    pub outcome: String,
    pub class: String,
    pub code: String,
    pub texts: Vec<String>,
    pub thread: String,
    pub thread_candidate: String,
    pub reply: String,
    pub structured: bool,
    pub tool_calls: usize,
    pub review_guard_fired: bool,
    pub init_guard_fired: bool,
    /// C3 must not use anything this turn produced ([`withhold`], or the init guard stopped it).
    pub withheld: bool,
    pub warnings: Vec<String>,
    pub wall_seconds: f64,
}

/// Consultation purposes where the reviewer must read at least one file.
pub const QWEN_TOOL_REQUIRED_PURPOSES: [&str; 4] =
    ["acceptance", "core-contract", "diff-review", "checkpoint"];

/// The zero-read guard: a reviewing purpose answered without one tool call that came back without
/// an error.
pub fn qwen_review_tool_guard(purpose: &str, tool_calls: usize) -> Option<(String, String)> {
    if tool_calls == 0 && QWEN_TOOL_REQUIRED_PURPOSES.contains(&purpose) {
        Some((
            format!(
                "qwen answered without reading any file (0 completed tool calls) - a {purpose} review must read the code; ask again"
            ),
            "capability".into(),
        ))
    } else {
        None
    }
}

/// A failed turn whose failure is [`QWEN_SESSION_NOT_FOUND`] gets `note` appended.
pub fn add_resume_note(t: &mut QwenTurn, note: &str) {
    if t.ok || note.is_empty() || !t.outcome.contains(QWEN_SESSION_NOT_FOUND) {
        return;
    }
    t.outcome = format!("{} {note}", t.outcome);
    if let Some(first) = t.texts.first_mut() {
        *first = format!("{first} {note}");
    }
}

fn fail(o: &mut QwenTurn, why: &str, class: &str, texts: &[String]) {
    o.ok = false;
    o.outcome = format!("failed: {why}");
    o.class = class.to_string();
    let mut all: Vec<String> = texts.iter().filter(|t| !t.is_empty()).cloned().collect();
    all.push(why.to_string());
    o.texts = all;
}

/// Judge one qwen turn from its record, exit code and stderr. `expect_thread` is the session the
/// turn must report: the resumed one, or the `--session-id` a new turn was given.
pub fn qwen_turn_outcome(
    events: &QwenEvents,
    exit_code: i32,
    stderr_text: &str,
    expect_thread: &str,
) -> QwenTurn {
    let mut o = QwenTurn {
        tool_calls: events.tool_calls,
        ..Default::default()
    };
    // a vendor CLI's own log lines in the stream: skipped, counted, named (never their text)
    if let Some(w) = skipped_warning("qwen", events.skipped, events.first_skipped) {
        o.warnings.push(w);
    }
    // the session is the one the init event named, never one only another event did
    let session = match &events.init {
        Some(i) => i.session.trim().to_string(),
        None => events.session.trim().to_string(),
    };
    let has_session = is_qwen_session(&session);
    if has_session {
        o.thread_candidate = session.clone();
    }
    if let Some(why) = &events.guard {
        fail(
            &mut o,
            &format!("the qwen init guard refused the turn: {why}"),
            "capability",
            &[],
        );
        o.init_guard_fired = true;
        return o;
    }
    if events.completed && (events.result_is_error || events.result_subtype != "success") {
        let msg = if events.error.is_empty() {
            format!("the qwen turn ended with `{}`", events.result_subtype)
        } else {
            events.error.clone()
        };
        let class = qwen_failure_class(&msg);
        fail(
            &mut o,
            &format!("qwen error - {msg}"),
            class,
            std::slice::from_ref(&msg),
        );
        o.code = qwen_error_status(&msg);
        return o;
    }
    if exit_code != 0 {
        match qwen_stderr_error(stderr_text) {
            Some(e) => {
                let class = qwen_failure_class(&e);
                fail(
                    &mut o,
                    &format!("qwen exit {exit_code} - {e}"),
                    class,
                    std::slice::from_ref(&e),
                );
            }
            None => fail(&mut o, &format!("qwen exit {exit_code}"), "", &[]),
        }
        return o;
    }
    if !events.completed {
        fail(
            &mut o,
            if events.records == 0 {
                "the qwen turn left no event (exit 0)"
            } else {
                "the qwen turn did not finish (no result event)"
            },
            "transport",
            &[],
        );
        return o;
    }
    if !events.malformed.is_empty() {
        fail(
            &mut o,
            &format!("malformed event stream: {}", events.malformed),
            "transport",
            &[],
        );
        return o;
    }
    if events.init.is_none() {
        fail(
            &mut o,
            "the qwen stream has no init event - the turn's tools, MCP servers, model and permission mode were not checked",
            "capability",
            &[],
        );
        return o;
    }
    if !has_session {
        fail(
            &mut o,
            "the qwen output names no valid session id",
            "unknown",
            &[],
        );
        return o;
    }
    if !expect_thread.is_empty() && session != expect_thread {
        fail(
            &mut o,
            &format!("session {expect_thread} expected, qwen used {session}"),
            "unknown",
            &[],
        );
        return o;
    }
    o.thread = session;
    let reply = if !events.result_text.trim().is_empty() {
        events.result_text.clone()
    } else if events.saw_tool {
        events.final_text.clone()
    } else {
        events.text.clone()
    };
    if reply.trim().is_empty() {
        fail(
            &mut o,
            if events.saw_tool {
                "the qwen turn made tool calls but produced no answer after the last one"
            } else {
                "empty reply"
            },
            "",
            &[],
        );
        return o;
    }
    o.reply = reply;
    if !events.denied.is_empty() {
        o.warnings.push(format!(
            "qwen was denied {} tool call(s): {}",
            events.denied.len(),
            events.denied.join("; ")
        ));
    }
    if events.retries > 0 {
        o.warnings.push(format!(
            "the qwen CLI retried the provider {} time(s) during the turn",
            events.retries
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

// --------------------------------------------------------------------------- the engine

/// One turn's outcome plus its parsed detail.
#[derive(Debug, Clone)]
pub struct QwenRun {
    pub outcome: AttemptOutcome,
    pub turn: QwenTurn,
}

/// The hint a login-mode auth failure gets.
pub const QWEN_LOGIN_HINT: &str = "(the qwen CLI's own sign-in: run `qwen` and check /auth - the key must be in the CLI's settings `env`, or use the endpoint mode)";

/// Why no qwen process may start for `model` on this route (`(class, why)`, `None` = it may): the
/// model's shape, then auth endpoint: the endpoint and its billing guard; auth login (`endpoint`
/// `None`): the user's settings through the visitor and the login guard. One rule for a reviewer and
/// a worker.
pub fn route_problem(
    endpoint: Option<&ClaudeEndpoint>,
    model: &str,
    api_billing_accepted: bool,
    from_roster: bool,
) -> Option<(String, String)> {
    let why = c3_core::qwen::model_problem(model);
    if !why.is_empty() {
        return Some(("capability".into(), format!("the qwen model {why}")));
    }
    let Some(ep) = endpoint else {
        let s = match qwen_user_settings_path().and_then(|p| read_user_sign_in(&p)) {
            Ok(s) => s,
            Err(why) => return Some(("auth".into(), why)),
        };
        let why = c3_core::qwen::login_problem(&s, model, api_billing_accepted, from_roster);
        if !why.is_empty() {
            return Some(("capability".into(), why));
        }
        return None;
    };
    let why = c3_core::claude::endpoint_problem(Some(ep));
    if !why.is_empty() {
        return Some((
            "capability".into(),
            format!("the qwen endpoint is not usable: {why}"),
        ));
    }
    if ep.base_url.contains('$') {
        // the CLI expands environment variables in settings values
        return Some((
            "capability".into(),
            "the qwen endpoint's base URL holds a `$` (the qwen CLI would expand it as an environment variable); refusing to launch".into(),
        ));
    }
    let why = c3_core::qwen::billing_problem(&ep.host_name, api_billing_accepted, from_roster);
    if !why.is_empty() {
        return Some(("capability".into(), why));
    }
    key_problem(&ep.env_key).map(|why| ("auth".into(), why))
}

/// Why what a qwen worker's attempt wrote may not be recorded under `model`: an `init` event names
/// another one (the CLI falls back without an error), or the attempt succeeded without naming any.
pub fn worker_model_problem(events: &str, model: &str) -> Option<String> {
    let mut named = false;
    let mut succeeded = false;
    for line in stream_lines(events) {
        let StreamLine::Record(v) = stream_line(line) else {
            continue;
        };
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("");
        match (s("type"), s("subtype")) {
            ("system", "init") if s("model") != model => {
                return Some(format!(
                    "the qwen CLI ran the model `{}`, not the requested `{model}`",
                    one_line(s("model")).chars().take(80).collect::<String>()
                ))
            }
            ("system", "init") => named = true,
            ("result", "success") => succeeded = true,
            _ => {}
        }
    }
    (succeeded && !named)
        .then(|| format!("the qwen CLI did not say which model it ran (requested: `{model}`)"))
}

/// Prepare the private `home` of one worker run and return its forced variables ([`qwen_forced_env`])
/// plus the build tools' homes. A worker runs only on the CLI's own sign-in: the route guard, version
/// guard, settings layers, trusted-folders file and planted-layer check of a reviewer's login turn -
/// only the tools of the command line differ. The home belongs to the run, so its sessions survive a
/// resume and no lock is taken. The user's settings file is the lowest layer here too, but a worker
/// has a shell: C3 does not hold the file or compare it (docs/work-mode.md).
///
/// `HOME` is the private home, so the build tools would look for their own homes in it: `CARGO_HOME`
/// and `RUSTUP_HOME` are set to the user's when they exist and the parent names no others.
pub fn worker_runtime(
    home: &Path,
    launcher: &str,
    api_billing_accepted: bool,
    model: &str,
    effort: Option<&str>,
) -> Result<Vec<(String, String)>, String> {
    if let Some((_, why)) = route_problem(None, model, api_billing_accepted, true) {
        return Err(why);
    }
    let why = c3_core::qwen::effort_problem(effort.unwrap_or(""));
    if !why.is_empty() {
        return Err(why);
    }
    qwen_home_ready(home)?;
    let why = match qwen_version_in(launcher, home) {
        Ok(v) => c3_core::qwen::login_version_problem(&v),
        Err(e) => format!(
            "{} (`qwen --version` did not run: {e})",
            c3_core::qwen::login_version_problem("")
        ),
    };
    if !why.is_empty() {
        return Err(format!("{why} (a qwen worker has no endpoint mode)"));
    }
    let settings = qwen_settings_json(None, model, effort);
    let defaults = qwen_user_settings_path()?;
    write_home_files(home, &settings)?;
    let mut env = qwen_forced_env(home, &defaults);
    let real_home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    for (name, folder) in [("CARGO_HOME", ".cargo"), ("RUSTUP_HOME", ".rustup")] {
        if std::env::var_os(name).is_some() {
            continue;
        }
        if let Some(p) = real_home
            .as_ref()
            .ok()
            .map(|h| Path::new(h).join(folder))
            .filter(|p| p.is_dir())
        {
            env.push((name.to_string(), p.to_string_lossy().into_owned()));
        }
    }
    Ok(env)
}

impl QwenEngine {
    fn inner(&self) -> SubprocessEngine {
        SubprocessEngine::new(EngineKind::Qwen)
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

    /// Auth login: no endpoint (the qwen CLI's own sign-in).
    fn login(&self) -> bool {
        self.endpoint.is_none()
    }

    fn refuse(class: &str, message: String) -> QwenRun {
        let mut turn = QwenTurn::default();
        fail(&mut turn, &message, class, &[]);
        QwenRun {
            outcome: AttemptOutcome::ProviderFailure {
                failure: c3_core::ledger::ProviderFailure {
                    class: class.into(),
                    code: String::new(),
                    message,
                    ..Default::default()
                },
                exit_code: None,
            },
            turn,
        }
    }

    /// Why this turn may not start (`None` = it may): the worktree, the model, and the route (auth
    /// endpoint: the endpoint, its billing guard and a key C3 can scrub; auth login: the user's settings through the
    /// visitor and the login guard) - each checked before anything is spawned.
    fn launch_problem(&self, model: &str) -> Option<(String, String)> {
        if !is_throwaway_worktree(&self.cwd) {
            return Some((
                "capability".into(),
                format!(
                    "qwen runs only in a throwaway worktree, and {} is not one; refusing to launch",
                    self.cwd.display()
                ),
            ));
        }
        route_problem(
            self.endpoint.as_ref(),
            model,
            self.api_billing_accepted,
            self.endpoint_from_roster,
        )
    }

    /// Run one turn and return the outcome plus the parsed detail.
    pub fn run_detailed(&self, turn: &TurnRequest) -> Result<QwenRun, EngineError> {
        let mut args = self.run_argv(turn)?;
        let model = turn.request.model.clone();
        // (F03-4, layers 2 and 3) login: the user's settings file held read-only (Windows) and
        // marked BEFORE it is validated, so a change after the check is one the turn notices
        let user_guard = self
            .login()
            .then(|| qwen_user_settings_path().and_then(|p| UserFileGuard::take(&p)));
        if let Some((class, why)) = self.launch_problem(&model) {
            return Ok(Self::refuse(&class, why));
        }
        let user_guard = match user_guard.transpose() {
            Ok(g) => g,
            Err(why) => return Ok(Self::refuse("capability", why)),
        };
        let why = c3_core::qwen::effort_problem(turn.request.effort.as_deref().unwrap_or(""));
        if !why.is_empty() {
            return Ok(Self::refuse("capability", why));
        }
        let home = match qwen_home(Some(&self.project)) {
            Ok(h) => h,
            Err(e) => return Ok(Self::refuse("capability", e)),
        };
        let timeout = std::time::Duration::from_secs_f64(turn.request.timeout_sec.max(0.0));
        // one qwen turn at a time on C3's home
        let started = std::time::Instant::now();
        let _lock = match lock_home(&home, home_wait(timeout), self.kick_path.as_deref()) {
            Ok(Some(l)) => l,
            Ok(None) => {
                if let Some(k) = &self.kick_path {
                    super::subprocess::confirm_kick(k, "stopped");
                }
                return Ok(QwenRun {
                    outcome: AttemptOutcome::Stopped {
                        kind: c3_core::engine::StopKind::Kick,
                        partial: None,
                        survivors: Vec::new(),
                        conversation: ConversationTrust::None,
                        kill: None,
                        wall_seconds: started.elapsed().as_secs_f64(),
                    },
                    turn: QwenTurn::default(),
                });
            }
            Err(e) => return Ok(Self::refuse("transport", e)),
        };
        if let Err(why) = qwen_home_ready(&home) {
            return Ok(Self::refuse(
                "capability",
                format!("{why}; nothing was started"),
            ));
        }
        if let Err(why) = clear_raw_turns(&home) {
            return Ok(Self::refuse("capability", why));
        }
        // (F03-4, layer 1) the login mode runs only on a measured CLI version, probed in C3's home
        // under this turn's lock (the probe's lowest layer is C3's own, never the user's file)
        if self.login() {
            let why = match qwen_version_in(&self.launcher, &home) {
                Ok(v) => c3_core::qwen::login_version_problem(&v),
                Err(e) => format!(
                    "{} (`qwen --version` did not run: {e})",
                    c3_core::qwen::login_version_problem("")
                ),
            };
            if !why.is_empty() {
                return Ok(Self::refuse(
                    "capability",
                    format!("{why}; nothing was started"),
                ));
            }
        }
        let effort = turn.request.effort.as_deref();
        let endpoint = self
            .endpoint
            .as_ref()
            .map(|ep| (ep.base_url.as_str(), ep.env_key.as_str()));
        let settings = qwen_settings_json(endpoint, &model, effort);
        let key_env = endpoint.map(|(_, k)| k).unwrap_or("");
        let defaults = match &user_guard {
            Some(g) => g.path.clone(),
            None => home.join(QWEN_SYSTEM_DEFAULTS_FILE),
        };
        if let Err(why) = write_home_files(&home, &settings) {
            return Ok(Self::refuse(
                "capability",
                format!("{why}; nothing was started"),
            ));
        }
        // a NEW session gets its id from C3, so a killed turn still names its session
        let expect_thread = match &turn.request.mode {
            Mode::Resume { thread, .. } => thread.clone(),
            _ => {
                let id = uuid::Uuid::new_v4().to_string();
                args.push("--session-id".into());
                args.push(id.clone());
                id
            }
        };
        let child_env = qwen_child_env(key_env);
        let forced_env = qwen_forced_env(&home, &defaults);
        // (F02-2 / F03-8) endpoint: the key's value, to be taken out of every text of the child,
        // which writes into private files until that is done; login: none - C3 never holds the key
        let scrub = KeyScrub::from_env(key_env).map(|k| (k, raw_turn_files(&home)));

        let files = self.files_for(turn.kind);
        let streams = scrub.as_ref().map_or(files, |(_, raw)| raw);
        let is_primary = matches!(turn.kind, TurnKind::Primary);
        let spawn = SpawnRequest {
            launcher: &self.launcher,
            argv: &args,
            cwd: &self.cwd,
            prompt_delivery: self.inner().capabilities().prompt_delivery,
            stdin_text: &turn.request.prompt,
            events_path: &streams.events,
            stderr_path: &streams.stderr,
            timeout,
            stall_sec: if is_primary { self.stall_sec } else { 0 },
            kick_path: self.kick_path.as_deref(),
            tool_flight: None,
            on_running: self
                .on_running
                .as_ref()
                .map(|a| a.as_ref() as &dyn Fn(u32, String, chrono::DateTime<chrono::Utc>)),
            on_kill: self.on_kill.as_ref().map(|a| {
                a.as_ref()
                    as &dyn Fn(super::subprocess::KillEvent<'_>) -> super::subprocess::KillRecord
            }),
            env: Some(child_env.as_slice()),
            crt_quote: true,
            extra_env: &forced_env,
            budget: None,
        };
        // the file the route was judged by is the file the CLI is about to read
        if let Some(why) = user_guard.as_ref().and_then(UserFileGuard::changed) {
            return Ok(Self::refuse(
                "capability",
                format!("{why}; nothing was started"),
            ));
        }
        let mut guard = InitGuard::new(&model);
        let key = scrub.as_ref().map(|(k, _)| k);
        let mut result =
            run_turn_guarded(&spawn, &mut |line, cut| guard.judge_clean(key, line, cut));
        if missed_prompt(&mut result, guard.seen_init, self.kick_path.as_deref()) {
            result = run_turn_guarded(&spawn, &mut |line, cut| guard.judge_clean(key, line, cut));
        }
        // (F02-2 / F03-8) the turn's own files, and every text the runner kept, get the child's
        // output without the key's value; when that fails there is nothing to read a reply from
        let (events_text, withheld) = match &scrub {
            Some((k, raw)) => {
                result.stderr = k.clean(&result.stderr);
                result.guard = result.guard.as_deref().map(|g| k.clean(g));
                result.error = result.error.as_deref().map(|e| k.clean(e));
                let refused = result.stop == super::subprocess::TurnStop::Guard;
                match publish_scrubbed(k, raw, files, &model, refused) {
                    Ok(text) => (text, None),
                    Err(why) => (String::new(), Some(why)),
                }
            }
            None => (read_text(&files.events), None),
        };
        // (F03-4, layer 3) the user's settings file as it was before the turn - read while the
        // hold (layer 2) is still in place; the hold ends with the guard
        let withheld = withheld.or_else(|| user_guard.as_ref().and_then(UserFileGuard::changed));
        drop(user_guard);
        if let Some(why) = &withheld {
            println!("WARNING: {why}");
            // the files the CLI itself wrote (no scrub: a signed-in turn) go too
            if scrub.is_none() && result.started {
                remove_withheld(&files.events);
                remove_withheld(&files.stderr);
            }
        }
        let run = self.turn_result(
            &model,
            &expect_thread,
            files,
            &events_text,
            is_primary,
            &result,
        );
        let mut run = match withheld {
            Some(why) => withhold(run, &why),
            None => run,
        };
        if let Some(k) = key {
            clean_run(k, &mut run);
        }
        Ok(run)
    }

    /// The outcome of a turn that ran (`result`), its texts already scrubbed.
    fn turn_result(
        &self,
        model: &str,
        expect_thread: &str,
        files: &TurnFiles,
        events_text: &str,
        is_primary: bool,
        result: &super::subprocess::TurnResult,
    ) -> QwenRun {
        if !result.started {
            return QwenRun {
                outcome: AttemptOutcome::LaunchFailed {
                    child_exists: false,
                    message: result
                        .error
                        .clone()
                        .unwrap_or_else(|| "the qwen process did not start".into()),
                },
                turn: QwenTurn::default(),
            };
        }
        use super::subprocess::TurnStop;
        if result.stop == TurnStop::Guard {
            // (F03-1) a guard stop carries the survivors and the kill check exactly as a timeout
            // does (none when the refusal came after the child's own exit); no partial and no
            // conversation are kept
            let why = result
                .guard
                .clone()
                .unwrap_or_else(|| "a line of the stream was refused".into());
            let stop = format!("stopped by C3's init guard: {why}");
            let mut t = QwenTurn::default();
            fail(&mut t, &stop, "capability", &[]);
            t.init_guard_fired = true;
            // nothing of it is read again from its record either
            t.withheld = true;
            t.wall_seconds = result.wall_seconds;
            return QwenRun {
                outcome: AttemptOutcome::Stopped {
                    kind: c3_core::engine::StopKind::Guard { reason: why },
                    partial: None,
                    survivors: result.survivors.clone(),
                    conversation: ConversationTrust::None,
                    kill: result.kill.clone(),
                    wall_seconds: result.wall_seconds,
                },
                turn: t,
            };
        }
        let killed = !matches!(result.stop, TurnStop::Exited);
        let events = read_qwen_events(events_text, model, killed);
        if killed {
            // a session to continue is one the init event itself named, and that passed the guard
            let named = events.init.as_ref().map_or("", |i| i.session.as_str());
            let conversation =
                if events.guard.is_none() && is_qwen_session(named) && named == expect_thread {
                    ConversationTrust::Candidate(ConversationId(named.to_string()))
                } else {
                    ConversationTrust::None
                };
            // a killed turn's partial is kept only while the init guard passed
            let partial = if events.guard.is_none() {
                qwen_salvage(events_text, model)
            } else {
                None
            };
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
                    kill,
                    wall_seconds,
                },
                TurnStop::Kick => AttemptOutcome::Stopped {
                    kind: c3_core::engine::StopKind::Kick,
                    partial,
                    survivors,
                    conversation,
                    kill,
                    wall_seconds,
                },
                _ => AttemptOutcome::TimedOut {
                    partial,
                    survivors,
                    conversation,
                    kill,
                    wall_seconds,
                },
            };
            let mut warnings = Vec::new();
            if events.retries > 0 {
                warnings.push(format!(
                    "the qwen CLI was retrying the provider when the turn was stopped ({} retry event(s); it asks again after a rate limit or a server error, several times with growing pauses)",
                    events.retries
                ));
            }
            return QwenRun {
                outcome,
                turn: QwenTurn {
                    warnings,
                    ..QwenTurn::default()
                },
            };
        }

        let exit_code = result.exit_code.unwrap_or(-1);
        let mut t = qwen_turn_outcome(&events, exit_code, &result.stderr, expect_thread);
        add_resume_note(&mut t, &self.resume_note);
        if self.login() && !t.ok && t.class == "auth" {
            t.outcome = format!("{} {QWEN_LOGIN_HINT}", t.outcome);
            if let Some(first) = t.texts.first_mut() {
                *first = format!("{first} {QWEN_LOGIN_HINT}");
            }
        }
        t.wall_seconds = result.wall_seconds;
        if is_primary && t.ok {
            if let Some((why, class)) = qwen_review_tool_guard(&self.purpose, events.tool_calls) {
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
        QwenRun { outcome, turn: t }
    }
}

/// Take the key's value out of every text a turn hands to the orchestrator, as it stands there.
fn clean_run(k: &KeyScrub, run: &mut QwenRun) {
    let each = |s: &mut String| *s = k.clean(s);
    let t = &mut run.turn;
    [&mut t.outcome, &mut t.code, &mut t.reply]
        .into_iter()
        .chain(&mut t.texts)
        .chain(&mut t.warnings)
        .for_each(each);
    match &mut run.outcome {
        AttemptOutcome::Completed(r) => {
            let clean = k.clean(&r.raw_text);
            if clean != r.raw_text {
                r.structured = parse_structured(&clean);
                r.raw_text = clean;
            }
        }
        AttemptOutcome::TimedOut { partial, .. } | AttemptOutcome::Stopped { partial, .. } => {
            partial.iter_mut().for_each(each)
        }
        AttemptOutcome::LaunchFailed { message, .. } => each(message),
        AttemptOutcome::ProviderFailure { failure, .. } => {
            each(&mut failure.code);
            each(&mut failure.message);
        }
        AttemptOutcome::Cancelled => {}
    }
}

/// A turn whose reply C3 must not use FAILS - the user's settings file changed (F03-4, layer 3), or
/// the child's output could not be written without the key's value: a reply or a provider failure
/// becomes a `capability` failure that says `why`; a killed turn keeps its kill (survivors, check)
/// but loses its partial and its session, and carries the same text as a warning. The turn says that
/// it is `withheld`: nothing of it is salvaged, continued or asked for again.
fn withhold(run: QwenRun, why: &str) -> QwenRun {
    let QwenRun { outcome, mut turn } = run;
    fail(&mut turn, why, "capability", &[]);
    turn.withheld = true;
    turn.review_guard_fired = false;
    turn.thread.clear();
    turn.thread_candidate.clear();
    turn.reply.clear();
    turn.structured = false;
    let outcome = match outcome {
        AttemptOutcome::TimedOut {
            survivors,
            kill,
            wall_seconds,
            ..
        } => {
            turn.warnings.push(why.to_string());
            AttemptOutcome::TimedOut {
                partial: None,
                survivors,
                conversation: ConversationTrust::None,
                kill,
                wall_seconds,
            }
        }
        AttemptOutcome::Stopped {
            kind,
            survivors,
            kill,
            wall_seconds,
            ..
        } => {
            turn.warnings.push(why.to_string());
            AttemptOutcome::Stopped {
                kind,
                partial: None,
                survivors,
                conversation: ConversationTrust::None,
                kill,
                wall_seconds,
            }
        }
        AttemptOutcome::Completed(_) | AttemptOutcome::ProviderFailure { .. } => {
            AttemptOutcome::ProviderFailure {
                failure: c3_core::ledger::ProviderFailure {
                    class: "capability".into(),
                    code: String::new(),
                    message: why.to_string(),
                    ..Default::default()
                },
                exit_code: None,
            }
        }
        other => other,
    };
    QwenRun { outcome, turn }
}

fn to_outcome(
    t: &QwenTurn,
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

impl Engine for QwenEngine {
    fn capabilities(&self) -> Capabilities {
        self.inner().capabilities()
    }

    fn plan(&self, request: &Request) -> Result<LaunchPlan, EngineError> {
        self.inner().plan(request)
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

// --------------------------------------------------------------------------- salvage

/// Salvage the answer a killed turn had written: the assistant text after the last tool call (all
/// of it when it called none). `model` is the turn's: (F03-2) a stream the init guard refuses
/// salvages nothing - no partial of a refused turn is kept as a candidate.
pub fn qwen_salvage(events_text: &str, model: &str) -> Option<String> {
    let e = read_qwen_events(events_text, model, true);
    if e.guard.is_some() {
        return None;
    }
    let chosen = if e.saw_tool { e.final_text } else { e.text };
    if chosen.trim().is_empty() {
        None
    } else {
        Some(chosen)
    }
}

/// Build the structured [`crate::consult::secondary::Salvage`] record for `turn_salvage`: every
/// assistant text part as a message, every tool call once. `model` is the turn's: (F03-2) a stream
/// the init guard refuses salvages nothing.
pub fn qwen_turn_salvage(events_text: &str, model: &str) -> crate::consult::secondary::Salvage {
    use crate::consult::secondary::{Salvage, SalvageItem};
    let mut out = Salvage::default();
    let events = read_qwen_events(events_text, model, true);
    if events.guard.is_some() {
        return out;
    }
    for line in events_text.split(['\r', '\n']) {
        let t = line.trim();
        if !t.starts_with('{') {
            continue;
        }
        let Ok(obj) = serde_json::from_str::<Value>(t) else {
            continue;
        };
        if obj.get("type").and_then(|v| v.as_str()) != Some("assistant") {
            continue;
        }
        let parts = obj
            .get("message")
            .and_then(|m| m.get("content"))
            .and_then(|c| c.as_array())
            .cloned()
            .unwrap_or_default();
        for p in parts {
            if p.get("type").and_then(|v| v.as_str()) == Some("text") {
                if let Some(s) = p.get("text").and_then(|v| v.as_str()) {
                    if !s.trim().is_empty() {
                        out.items.push(SalvageItem {
                            kind: "message".into(),
                            text: s.to_string(),
                        });
                    }
                }
            }
        }
    }
    out.tools = events.tools;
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
    c3_core::run_fs::read(path)
        .map(|b| String::from_utf8_lossy(&b).to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = include_str!("fixtures/qwen_ok.events.jsonl");
    const TOOLS: &str = include_str!("fixtures/qwen_tools.events.jsonl");
    const DENIED: &str = include_str!("fixtures/qwen_denied_write.events.jsonl");
    const FALLBACK: &str = include_str!("fixtures/qwen_fallback.events.jsonl");
    const AUTH_401: &str = include_str!("fixtures/qwen_auth_401.events.jsonl");
    const BALANCE_402: &str = include_str!("fixtures/qwen_balance_402.events.jsonl");
    const MISSING_KEY: &str = include_str!("fixtures/qwen_missing_key.events.jsonl");
    const RETRY_KILLED: &str = include_str!("fixtures/qwen_retry_429_killed.events.jsonl");
    const RESUMED: &str = include_str!("fixtures/qwen_resumed.events.jsonl");
    const NOT_FOUND_ERR: &str = include_str!("fixtures/qwen_session_not_found.stderr.txt");
    const LIST_DIR: &str = include_str!("fixtures/qwen_list_directory_on.events.jsonl");
    const LIVE_QUOTA: &str = include_str!("fixtures/qwen_live_quota_exhausted.events.jsonl");
    const LIVE_MODEL: &str = include_str!("fixtures/qwen_live_model_not_exist.events.jsonl");
    const LIVE_NEW: &str = include_str!("fixtures/qwen_live_031_new.events.jsonl");
    const LIVE_RESUMED: &str = include_str!("fixtures/qwen_live_031_resumed.events.jsonl");
    const S1: &str = "00000000-0000-4000-8000-000000000001";

    /// Two real turns of one session (qwen 0.31.0, 2026-12-27, the login mode; ids and paths
    /// replaced, the thinking cut): both pass the init guard and are usable, and the usage of the
    /// resumed one is its own two requests - its `result` event adds up the whole session (41042).
    #[test]
    fn live_turns_of_0_31_a_new_one_and_its_resume() {
        for (text, tools, usage) in [
            (LIVE_NEW, 3, (21121, 16917, 1168)),
            (LIVE_RESUMED, 1, (19921, 13482, 501)),
        ] {
            let e = read_qwen_events(text, "qwen3.8-flash", false);
            assert!(e.guard.is_none() && e.malformed.is_empty(), "{e:?}");
            assert_eq!(e.init.as_ref().unwrap().version, "0.31.0");
            assert_eq!(e.tool_calls, tools);
            let u = e.usage.clone().unwrap();
            assert_eq!(
                (u.input_tokens, u.cached_input_tokens, u.output_tokens),
                usage
            );
            let t = qwen_turn_outcome(&e, 0, "", S1);
            assert!(t.ok, "{}", t.outcome);
            assert!(t.structured, "{}", t.reply);
        }
    }

    #[test]
    fn ok_stream_is_a_usable_reply_with_usage() {
        let e = read_qwen_events(OK, "qwen4-max", false);
        assert!(e.guard.is_none(), "{:?}", e.guard);
        let init = e.init.clone().unwrap();
        assert_eq!(init.version, "0.29.5");
        assert_eq!(init.tools, vec!["read_file", "grep_search", "glob"]);
        assert_eq!(init.permission_mode, "plan");
        let t = qwen_turn_outcome(&e, 0, "", S1);
        assert!(t.ok, "{}", t.outcome);
        assert_eq!(t.reply, "ok");
        assert_eq!(t.thread, S1);
        let u = e.usage.clone().unwrap();
        assert_eq!(
            (u.input_tokens, u.output_tokens, u.total_tokens),
            (100, 5, Some(105))
        );
        // the session must be the one C3 gave
        let other = qwen_turn_outcome(&e, 0, "", "00000000-0000-4000-8000-0000000000ff");
        assert!(!other.ok);
        assert_eq!(other.class, "unknown");
    }

    #[test]
    fn tool_calls_count_completed_results_and_the_answer_follows_the_last() {
        let e = read_qwen_events(TOOLS, "qwen4-max", false);
        assert_eq!(e.tools, vec!["read_file"]);
        assert_eq!(e.tool_calls, 1);
        let t = qwen_turn_outcome(&e, 0, "", S1);
        assert!(t.ok, "{}", t.outcome);
        assert_eq!(t.reply, "final answer");
        assert!(qwen_review_tool_guard("diff-review", t.tool_calls).is_none());
        assert!(qwen_review_tool_guard("diff-review", 0).is_some());
        assert!(qwen_review_tool_guard("framing", 0).is_none());
        let l = read_qwen_events(LIST_DIR, "qwen4-max", false);
        assert!(l.guard.is_none());
        assert_eq!(l.init.unwrap().tools[0], "list_directory");
        assert_eq!(l.tool_calls, 1);
    }

    #[test]
    fn a_denied_write_is_not_a_read_and_is_warned() {
        let e = read_qwen_events(DENIED, "qwen4-max", false);
        assert_eq!(e.tool_calls, 0);
        assert_eq!(e.denied.len(), 1);
        assert!(e.denied[0].starts_with("write_file: "), "{:?}", e.denied);
        let t = qwen_turn_outcome(&e, 0, "", S1);
        assert!(t.ok);
        assert!(
            t.warnings[0].contains("denied 1 tool call"),
            "{:?}",
            t.warnings
        );
        assert!(qwen_review_tool_guard("acceptance", t.tool_calls).is_some());
    }

    #[test]
    fn the_init_guard_refuses_a_model_fallback_tools_mcp_and_a_missing_init() {
        // the CLI fell back from the requested id to the configured model
        let e = read_qwen_events(FALLBACK, "no-such-model-xyz", false);
        let why = e.guard.clone().unwrap();
        assert!(
            why.contains("runs the model `qwen4-max`, not the requested `no-such-model-xyz`"),
            "{why}"
        );
        let t = qwen_turn_outcome(&e, 0, "", S1);
        assert!(
            !t.ok && t.init_guard_fired && t.class == "capability",
            "{}",
            t.outcome
        );

        let init = |tools: &str, mcp: &str, model: &str, mode: &str| {
            format!(
                r#"{{"type":"system","subtype":"init","session_id":"{S1}","tools":{tools},"mcp_servers":{mcp},"model":"{model}","permission_mode":"{mode}"}}"#
            )
        };
        let mut g = InitGuard::new("qwen4-max");
        let why = g
            .line(&init(
                r#"["read_file","run_shell_command"]"#,
                "[]",
                "qwen4-max",
                "plan",
            ))
            .unwrap();
        assert!(why.contains("`run_shell_command`"), "{why}");
        let mut g = InitGuard::new("qwen4-max");
        let why = g
            .line(&init(
                r#"["read_file"]"#,
                r#"[{"name":"m","status":"connected"}]"#,
                "qwen4-max",
                "plan",
            ))
            .unwrap();
        assert!(why.contains("1 MCP server"), "{why}");
        let mut g = InitGuard::new("qwen4-max");
        assert!(g
            .line(&init(r#"["read_file"]"#, "[]", "qwen4-max", "yolo"))
            .unwrap()
            .contains("permission mode `yolo`"));
        let mut g = InitGuard::new("qwen4-max");
        assert!(g
            .line(&init(r#"["read_file"]"#, "null", "qwen4-max", "plan"))
            .is_some());
        // an unknown tool name fails closed with its name
        let mut g = InitGuard::new("qwen4-max");
        assert!(g
            .line(&init(
                r#"["read_file","brand_new_tool"]"#,
                "[]",
                "qwen4-max",
                "plan"
            ))
            .unwrap()
            .contains("`brand_new_tool`"));
        // all four read tools pass
        let mut g = InitGuard::new("qwen4-max");
        assert!(g
            .line(&init(
                r#"["list_directory","read_file","grep_search","glob"]"#,
                "[]",
                "qwen4-max",
                "plan"
            ))
            .is_none());
        assert!(g.seen_init);
        assert!(g
            .line(r#"{"type":"assistant","message":{"content":[]}}"#)
            .is_none());

        // a model message before any init is refused, the result of a failure is not
        let mut g = InitGuard::new("qwen4-max");
        assert!(g
            .line(r#"{"type":"assistant","message":{"content":[{"type":"text","text":"hi"}]}}"#)
            .unwrap()
            .contains("`assistant` event before its init event"));
        let mut g = InitGuard::new("qwen4-max");
        assert!(g.line("not json").is_some());
        let mut g = InitGuard::new("qwen4-max");
        assert!(g
            .line(r#"{"type":"result","subtype":"error_during_execution"}"#)
            .is_none());
        // a stream with an answer but no init is refused
        let e = read_qwen_events(
            &format!(
                r#"{{"type":"result","subtype":"success","is_error":false,"result":"x","session_id":"{S1}"}}"#
            ),
            "qwen4-max",
            false,
        );
        let t = qwen_turn_outcome(&e, 0, "", S1);
        assert!(
            !t.ok && t.outcome.contains("before its init event"),
            "{}",
            t.outcome
        );
    }

    /// (F03-2) Every line with an init marker is checked - unreadable ones refused, a second init
    /// checked like the first -, the cut head of an over-long system event is refused, and a
    /// refused stream salvages nothing.
    #[test]
    fn the_init_guard_checks_every_init_marker_and_a_second_init() {
        let ok_init = format!(
            r#"{{"type":"system","subtype":"init","session_id":"{S1}","tools":["read_file"],"mcp_servers":[],"model":"qwen4-max","permission_mode":"plan"}}"#
        );
        let bad_init = format!(
            r#"{{"type":"system","subtype":"init","session_id":"{S1}","tools":["read_file","run_shell_command"],"mcp_servers":[],"model":"qwen4-max","permission_mode":"plan"}}"#
        );
        // the marker, any JSON spacing; quoted inside a string it is escaped and does not match
        for m in [
            r#""subtype":"init""#,
            r#""subtype" : "init""#,
            "\"subtype\"\t:\t\"init\"",
        ] {
            assert!(has_init_marker(m), "{m}");
        }
        for m in [
            r#"\"subtype\":\"init\""#,
            r#""subtype":"initial""#,
            r#""subtype":"retry""#,
            r#""sub":"init""#,
        ] {
            assert!(!has_init_marker(m), "{m}");
        }
        // after an accepted init: an unreadable line WITH the marker is refused, without is not
        let mut g = InitGuard::new("qwen4-max");
        assert!(g.line(&ok_init).is_none());
        assert!(g.line(r#"{"type":"assistant","message": broken"#).is_none());
        let why = g
            .line(r#"{"type":"system","subtype":"init","tools":["run_shell_command"#)
            .unwrap();
        assert!(why.contains("could not read"), "{why}");
        // a second init is checked like the first
        let mut g = InitGuard::new("qwen4-max");
        assert!(g.line(&ok_init).is_none());
        assert!(g.line(&bad_init).unwrap().contains("`run_shell_command`"));
        // the cut head of an over-long line: never parsed, refused with the marker or as a
        // system event, passed after the init otherwise (the whole-stream pass sees it whole)
        let mut g = InitGuard::new("qwen4-max");
        assert!(g.line(&ok_init).is_none());
        assert!(g.judge(&ok_init, true).unwrap().contains("over 1 MiB"));
        assert!(g
            .judge(r#"{"type":"system","subtype":"x","pad":"yyyy"#, true)
            .unwrap()
            .contains("system event over 1 MiB"));
        assert!(g
            .judge(
                r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"aaa"#,
                true
            )
            .is_none());
        // before any init, a cut head is refused like any unreadable line
        let mut g = InitGuard::new("qwen4-max");
        assert!(g.judge(r#"{"type":"user","x":"yyy"#, true).is_some());
        // the whole-stream pass: a later bad init refuses the turn and salvages nothing
        let stream = format!(
            "{ok_init}\n{{\"type\":\"assistant\",\"session_id\":\"{S1}\",\"message\":{{\"content\":[{{\"type\":\"text\",\"text\":\"partial answer\"}}]}}}}\n{bad_init}\n"
        );
        let e = read_qwen_events(&stream, "qwen4-max", true);
        assert!(e.guard.is_some(), "{e:?}");
        assert!(qwen_salvage(&stream, "qwen4-max").is_none());
        assert!(qwen_turn_salvage(&stream, "qwen4-max").items.is_empty());
        // a killed turn's cut last line with the marker is judged too
        let cut = format!("{ok_init}\n\"subtype\":\"init\",\"tools\":[\"edit\"");
        assert!(read_qwen_events(&cut, "qwen4-max", true).guard.is_some());
        let plain = format!(
            "{ok_init}\n{{\"type\":\"assistant\",\"session_id\":\"{S1}\",\"message\":{{\"content\":[{{\"type\":\"text\",\"text\":\"partial answer\"}}]}}}}\n"
        );
        assert_eq!(
            qwen_salvage(&plain, "qwen4-max").as_deref(),
            Some("partial answer")
        );
    }

    /// (F02-2 / F03-8) The key's value is replaced in texts and files; a short value is not
    /// scrubbed; the Debug form never shows it; the recorded error is capped.
    #[test]
    fn the_key_scrub_takes_the_value_out_and_the_error_is_capped() {
        let key = "fab-scrub-key-0123456789";
        let k = KeyScrub::new("MY_KEY", key).unwrap();
        assert_eq!(
            k.apply(&format!("401 bad key {key}, again {key}")),
            "401 bad key <redacted:MY_KEY>, again <redacted:MY_KEY>"
        );
        assert!(!format!("{k:?}").contains(key), "{k:?}");
        assert!(KeyScrub::new("SHORT", "1234567").is_none());
        assert!(KeyScrub::new("SPACED", "  abc  ").is_none());
        // a value with a quote is also matched in its JSON-escaped form
        let q = KeyScrub::new("Q", "abc\"defghij").unwrap();
        assert_eq!(
            q.apply(r#"{"m":"abc\"defghij"}"#),
            r#"{"m":"<redacted:Q>"}"#
        );
        let line = format!(
            r#"{{"type":"result","subtype":"error_during_execution","is_error":true,"error":{{"message":"[API Error: 401 Incorrect API key provided: {key}]"}}}}"#
        );
        let after = k.clean(&line);
        assert!(!after.contains(key), "{after}");
        let e = read_qwen_events(&after, "qwen4-max", false);
        assert!(e.error.contains("<redacted:MY_KEY>"), "{}", e.error);
        // the recorded error.message is capped like the stderr excerpt
        let long = format!(
            r#"{{"type":"result","subtype":"error_during_execution","is_error":true,"error":{{"message":"{}"}}}}"#,
            "x".repeat(5000)
        );
        let e = read_qwen_events(&long, "qwen4-max", false);
        assert_eq!(e.error.chars().count(), QWEN_ERROR_CAP);
    }

    /// (F03-4) The mark of the user's settings file notices a change of content at the same size;
    /// on Windows the hold lets readers in and keeps writers out.
    #[test]
    fn the_user_file_guard_notices_a_change_and_holds_writers_out() {
        let dir = scratch("ufg");
        let p = dir.join("settings.json");
        std::fs::write(&p, r#"{"$version":4,"a":"1"}"#).unwrap();
        let g = UserFileGuard::take(&p).unwrap();
        assert!(g.changed().is_none());
        assert!(std::fs::read(&p).is_ok(), "a reader gets in");
        #[cfg(windows)]
        assert!(
            std::fs::OpenOptions::new().append(true).open(&p).is_err(),
            "a writer is held out"
        );
        let before = g.before.clone();
        drop(g);
        // the same size, another content
        std::fs::write(&p, r#"{"$version":4,"a":"2"}"#).unwrap();
        let g = UserFileGuard {
            path: p.clone(),
            before,
            #[cfg(windows)]
            _hold: std::fs::File::open(&p).unwrap(),
        };
        let why = g.changed().unwrap();
        assert!(
            why.contains("C3 did not write it") && why.contains("settings.json"),
            "{why}"
        );
        drop(g);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failures_map_to_classes() {
        let t = qwen_turn_outcome(&read_qwen_events(AUTH_401, "qwen4-max", false), 1, "", S1);
        assert!(!t.ok);
        assert_eq!(t.class, "auth");
        assert_eq!(t.code, "401");
        assert!(
            t.outcome
                .contains("[API Error: 401 Incorrect API key provided.]"),
            "{}",
            t.outcome
        );
        let t = qwen_turn_outcome(
            &read_qwen_events(BALANCE_402, "qwen4-max", false),
            1,
            "",
            S1,
        );
        assert_eq!(t.class, "quota");
        // a missing key variable: no init event, a result, exit 1
        let e = read_qwen_events(MISSING_KEY, "qwen4-max", false);
        assert!(e.guard.is_none());
        assert!(e.init.is_none());
        let t = qwen_turn_outcome(&e, 1, "", S1);
        assert_eq!(t.class, "auth");
        assert!(t.outcome.contains("Missing API key"), "{}", t.outcome);
        // a session the CLI does not have (another directory included)
        let t = qwen_turn_outcome(
            &read_qwen_events("", "qwen4-max", false),
            1,
            NOT_FOUND_ERR,
            S1,
        );
        assert_eq!(t.class, "unknown");
        assert!(t.outcome.contains(QWEN_SESSION_NOT_FOUND), "{}", t.outcome);
        let mut t2 = t.clone();
        add_resume_note(&mut t2, "Resume from the run's own worktree.");
        assert!(t2.outcome.ends_with("Resume from the run's own worktree."));
        for (m, class) in [
            ("[API Error: 429 You exceeded your current quota.]", "quota"),
            ("[API Error: 503 Service Unavailable]", "transport"),
            (
                "[API Error: 400 Range of input length should be [1, 129024]]",
                "capability",
            ),
            (
                "[API Error: Connection error. (cause: fetch failed)]",
                "transport",
            ),
            (
                "No auth type is selected. Please configure an auth type",
                "auth",
            ),
            ("something else", ""),
        ] {
            assert_eq!(qwen_failure_class(m), class, "{m}");
        }
        // an unfinished stream (no result) with exit 0
        let cut: String = OK.lines().take(2).collect::<Vec<_>>().join("\n");
        let t = qwen_turn_outcome(&read_qwen_events(&cut, "qwen4-max", false), 0, "", S1);
        assert_eq!(t.class, "transport");
    }

    // (live, 2026-12-09, Token Plan ap-southeast-1) an exhausted plan quota and an unknown model id:
    // both pass the init guard (C3's provider entry defines the requested id) and fail in the result
    #[test]
    fn the_live_failures_map_to_quota_and_capability() {
        let q = read_qwen_events(LIVE_QUOTA, "qwen4-max", false);
        assert!(q.guard.is_none(), "{:?}", q.guard);
        assert_eq!(
            q.init.clone().unwrap().tools,
            vec!["list_directory", "read_file", "grep_search", "glob"]
        );
        let t = qwen_turn_outcome(&q, 1, "", S1);
        assert!(!t.ok);
        assert_eq!(
            (t.class.as_str(), t.code.as_str()),
            ("quota", "429"),
            "{}",
            t.outcome
        );
        assert!(
            t.outcome
                .contains("The quota will reset at 12-26 16:00:00 UTC"),
            "{}",
            t.outcome
        );
        let m = read_qwen_events(LIVE_MODEL, "no-such-model-xyz", false);
        assert!(m.guard.is_none(), "{:?}", m.guard);
        let t = qwen_turn_outcome(&m, 1, "", S1);
        assert_eq!(
            (t.class.as_str(), t.code.as_str()),
            ("capability", "404"),
            "{}",
            t.outcome
        );
        assert_eq!(qwen_error_status("no status here"), "");
    }

    #[test]
    fn a_resumed_turn_names_the_resumed_session() {
        let e = read_qwen_events(RESUMED, "qwen4-max", false);
        let t = qwen_turn_outcome(&e, 0, "", S1);
        assert!(t.ok, "{}", t.outcome);
        assert_eq!(t.thread, S1);
        // the `result` event says 200 (the session's sum); this turn's own request was 100
        let u = e.usage.unwrap();
        assert_eq!(
            (u.input_tokens, u.output_tokens, u.total_tokens),
            (100, 5, Some(105))
        );
    }

    /// The CLI's own log lines after the init event are skipped, counted and named in a warning; a
    /// damaged record of the engine still fails the stream, and a line that is no record BEFORE the
    /// init event is still the guard's refusal.
    #[test]
    fn log_lines_in_the_stream_are_skipped_not_fatal() {
        use super::super::stream::tests::{
            log_line, with_cut_last_record_then_logs, with_damaged_record, with_log_lines,
        };
        let clean = read_qwen_events(OK, "qwen4-max", false);
        let (dirty, n, first) = with_log_lines(OK);
        let e = read_qwen_events(&dirty, "qwen4-max", false);
        assert!(e.malformed.is_empty() && e.guard.is_none(), "{e:?}");
        assert_eq!((clean.skipped, e.skipped, e.first_skipped), (0, n, first));
        let t = qwen_turn_outcome(&e, 0, "", S1);
        assert!(t.ok, "{}", t.outcome);
        assert_eq!(t.reply, qwen_turn_outcome(&clean, 0, "", S1).reply);
        let want = format!(
            "{n} line(s) of the qwen event stream are not the engine's records (first: line {first}) and were skipped"
        );
        assert!(t.warnings.contains(&want), "{:?}", t.warnings);
        assert!(!t.warnings.iter().any(|w| w.contains("eval-capture")));
        let (bad, line) = with_damaged_record(OK);
        let b = read_qwen_events(&bad, "qwen4-max", false);
        assert_eq!(b.malformed, format!("line {line} is not a JSON object"));
        let cut = with_cut_last_record_then_logs(OK);
        assert!(read_qwen_events(&cut, "qwen4-max", true)
            .malformed
            .is_empty());
        assert!(!read_qwen_events(&cut, "qwen4-max", false)
            .malformed
            .is_empty());
        let before = format!("{}\n{OK}", log_line());
        assert!(read_qwen_events(&before, "qwen4-max", false)
            .guard
            .is_some());
    }

    #[test]
    fn killed_streams_salvage_text_and_count_retries() {
        let e = read_qwen_events(RETRY_KILLED, "qwen4-max", true);
        assert_eq!(e.retries, 2);
        assert!(!e.completed);
        assert!(qwen_salvage(RETRY_KILLED, "qwen4-max").is_none());
        let partial = format!(
            "{}\n{}\n{{\"type\":\"assistant\",\"message\":{{\"content\":[{{\"type\":\"text\",\"text\":\"half a rev",
            OK.lines().next().unwrap(),
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"part one. "}]}}"#
        );
        assert_eq!(
            qwen_salvage(&partial, "qwen4-max").as_deref(),
            Some("part one. ")
        );
        let s = qwen_turn_salvage(TOOLS, "qwen4-max");
        assert_eq!(s.tools, vec!["read_file"]);
        assert_eq!(s.items.len(), 1);
    }

    #[test]
    fn the_child_env_is_an_allow_list_with_the_key_by_name() {
        let vars: Vec<(String, String)> = [
            ("PATH", "p"),
            ("SystemRoot", "s"),
            ("ALIBABA_API_KEY", "k1"),
            ("BAILIAN_TOKEN_PLAN_API_KEY", "k2"),
            ("DASHSCOPE_API_KEY", "k3"),
            ("OPENAI_API_KEY", "k4"),
            ("OPENAI_BASE_URL", "u"),
            ("QWEN_HOME", "h"),
            ("QWEN_CODE_SAFE_MODE", "false"),
            ("ANTHROPIC_API_KEY", "k5"),
            ("C3_CHILD", "0"),
            ("FAKE_QWEN_X", "t"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let names = |env: Vec<(String, String)>| -> Vec<String> {
            let mut n: Vec<String> = env.into_iter().map(|(k, _)| k).collect();
            n.sort();
            n
        };
        // endpoint mode: exactly the one named key variable
        assert_eq!(
            names(qwen_child_env_from(&vars, "ALIBABA_API_KEY", "")),
            vec!["ALIBABA_API_KEY", "C3_CHILD", "PATH", "SystemRoot"]
        );
        // a plan key variable named as the endpoint's key passes, the others not
        assert_eq!(
            names(qwen_child_env_from(&vars, "BAILIAN_TOKEN_PLAN_API_KEY", "")),
            vec![
                "BAILIAN_TOKEN_PLAN_API_KEY",
                "C3_CHILD",
                "PATH",
                "SystemRoot"
            ]
        );
        // login mode: no key variable at all
        assert_eq!(
            names(qwen_child_env_from(&vars, "", "")),
            vec!["C3_CHILD", "PATH", "SystemRoot"]
        );
        // the test pass prefix
        assert!(names(qwen_child_env_from(&vars, "", "FAKE_QWEN_"))
            .contains(&"FAKE_QWEN_X".to_string()));
    }

    #[test]
    fn the_settings_layer_names_the_key_variable_never_a_value() {
        std::env::set_var("C3_QWEN_UNIT_SECRET_VAR", "sk-unit-SECRET");
        let s = qwen_settings_json(
            Some((
                "https://token-plan.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1",
                "C3_QWEN_UNIT_SECRET_VAR",
            )),
            "qwen4-max",
            Some("max"),
        );
        std::env::remove_var("C3_QWEN_UNIT_SECRET_VAR");
        assert!(!s.contains("SECRET\""), "{s}");
        assert!(!s.contains("sk-unit"), "{s}");
        let v: Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["$version"], 4);
        assert_eq!(
            v["modelProviders"]["openai"][0]["envKey"],
            "C3_QWEN_UNIT_SECRET_VAR"
        );
        assert_eq!(v["modelProviders"]["openai"][0]["id"], "qwen4-max");
        assert_eq!(v["security"]["auth"]["selectedType"], "openai");
        assert_eq!(v["security"]["folderTrust"]["enabled"], true);
        assert_eq!(v["tools"]["listDirectory"]["enabled"], true);
        assert_eq!(v["model"]["name"], "qwen4-max");
        assert_eq!(v["model"]["reasoningEffort"], "max");
        assert_eq!(v["model"]["enableOpenAILogging"], false);
        let login: Value =
            serde_json::from_str(&qwen_settings_json(None, "qwen4-max", Some(" "))).unwrap();
        assert!(login["model"].get("reasoningEffort").is_none());
        assert!(login.get("modelProviders").is_none());
        assert!(login["security"].get("auth").is_none());
        assert!(login["model"].get("name").is_none());
        assert_eq!(login["security"]["folderTrust"]["enabled"], true);
        // the forced environment points every layer into the home or at the given defaults
        let home = Path::new("C:\\h");
        let env = qwen_forced_env(home, Path::new("C:\\u\\settings.json"));
        let get = |k: &str| {
            env.iter()
                .find(|(n, _)| n == k)
                .map(|(_, v)| v.clone())
                .unwrap()
        };
        assert_eq!(get("QWEN_HOME"), "C:\\h");
        assert_eq!(get("USERPROFILE"), "C:\\h");
        assert_eq!(
            get("QWEN_CODE_SYSTEM_DEFAULTS_PATH"),
            "C:\\u\\settings.json"
        );
        assert_eq!(get("QWEN_CODE_SAFE_MODE"), "true");
        // never empty: the user's settings `env` fills an empty variable too
        assert!(env.iter().all(|(_, v)| !v.is_empty()));
        assert_eq!(get("QWEN_SYSTEM_MD"), "0");
        assert_eq!(get("QWEN_SYSTEM_IDENTITY_MD"), "0");
        for (k, _) in &env {
            assert!(
                super::super::subprocess::extra_env_allowed(k),
                "{k} must survive the scrub"
            );
        }
    }

    #[test]
    fn session_ids_and_versions_have_the_measured_shape() {
        assert!(is_qwen_session("fa800ce3-b63f-45ae-9814-0b294b53ecb3"));
        assert!(!is_qwen_session("ses_0123456789abcdefABCDEFghij"));
        assert!(!is_qwen_session("fa800ce3-b63f-45ae-9814-0b294b53ecb"));
        assert_eq!(version_token("0.29.5\n").as_deref(), Some("0.29.5"));
        assert_eq!(
            version_token("qwen v0.30.0-beta").as_deref(),
            Some("0.30.0-beta")
        );
        assert_eq!(version_token("none"), None);
    }

    fn scratch(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "c3-qwen-unit-{tag}-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    /// Only an absolute path names one file for C3 and for a CLI in another folder.
    #[test]
    fn a_relative_settings_folder_is_refused() {
        let s = |v: &str| Some(v.to_string());
        let abs = std::env::temp_dir();
        let a = abs.to_string_lossy().into_owned();
        assert_eq!(
            user_settings_path_of(s(&a), s("rel")).unwrap(),
            abs.join("settings.json")
        );
        assert_eq!(
            user_settings_path_of(s(" "), s(&a)).unwrap(),
            abs.join(".qwen").join("settings.json")
        );
        for (q, h) in [(s(".qwen"), s(&a)), (s("../x"), None), (None, s("home"))] {
            let why = user_settings_path_of(q, h).unwrap_err();
            assert!(why.contains("relative path"), "{why}");
        }
        assert!(user_settings_path_of(None, None).is_err());
    }

    /// The wait for another turn is bounded, and a kick ends it.
    #[test]
    fn the_wait_for_the_home_is_short_and_a_kick_ends_it() {
        use std::time::Duration;
        for (t, w) in [(600, 60), (30, 30), (0, 1)] {
            assert_eq!(home_wait(Duration::from_secs(t)), Duration::from_secs(w));
        }
        let home = scratch("wait");
        let held = lock_home(&home, Duration::from_secs(1), None)
            .unwrap()
            .unwrap();
        let why = lock_home(&home, Duration::ZERO, None).err().unwrap();
        assert!(why.contains("nothing was started"), "{why}");
        let kick = home.join("kick");
        std::fs::write(&kick, "id=1").unwrap();
        let got = lock_home(&home, Duration::from_secs(60), Some(&kick)).unwrap();
        assert!(got.is_none());
        drop(held);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The turn's own files never hold the key's value; output that cannot be written without it is
    /// a failure, and what a killed C3 left is removed at the next turn.
    #[test]
    fn the_childs_output_is_published_without_the_keys_value_or_not_at_all() {
        let home = scratch("publish");
        let k = KeyScrub::new("K_NAME", "secret-value-1").unwrap();
        let old = raw_turn_files(&home);
        std::fs::write(&old.events, "secret-value-1").unwrap();
        clear_raw_turns(&home).unwrap();
        let raw = raw_turn_files(&home);
        assert!(!old.events.exists(), "a leftover is removed");
        let to = TurnFiles {
            events: home.join("events.jsonl"),
            stderr: home.join("stderr.txt"),
        };
        std::fs::write(&raw.events, "a secret-value-1 b").unwrap();
        std::fs::write(&raw.stderr, "plain").unwrap();
        assert_eq!(
            publish_scrubbed(&k, &raw, &to, "m", false).unwrap(),
            "a <redacted:K_NAME> b"
        );
        assert_eq!(read_text(&to.events), "a <redacted:K_NAME> b");
        assert_eq!(read_text(&to.stderr), "plain");
        assert!(!raw.events.exists() && !raw.stderr.exists());
        // the target cannot be written
        std::fs::remove_file(&to.events).unwrap();
        std::fs::create_dir(&to.events).unwrap();
        std::fs::write(&raw.events, "a secret-value-1 b").unwrap();
        std::fs::write(&raw.stderr, "plain").unwrap();
        let why = publish_scrubbed(&k, &raw, &to, "m", false).unwrap_err();
        assert!(
            why.contains("withheld") && !why.contains("secret-value"),
            "{why}"
        );
        assert!(!raw.events.exists());
        assert!(to.events.is_dir(), "what the turn did not write stays");
        assert!(!to.stderr.exists(), "what it wrote goes");
        std::fs::remove_dir(&to.events).unwrap();

        // a stream the record cannot have still says what the turn had written
        let sid = "aaaaaa10-1111-4111-8111-111111111111";
        let part = |t: &str| {
            format!(
                r#"{{"type":"assistant","message":{{"content":[{{"type":"text","text":"{t}"}}]}}}}"#
            )
        };
        let stream = format!(
            "{}\n{}\n{}\n",
            format_args!(
                r#"{{"type":"system","subtype":"init","session_id":"{sid}","tools":[],"mcp_servers":[],"model":"m","permission_mode":"plan"}}"#
            ),
            part("found: secret-"),
            part("value-1 in a file")
        );
        std::fs::write(&raw.events, &stream).unwrap();
        publish_scrubbed(&k, &raw, &to, "m", false).unwrap();
        let kept = read_text(&to.events);
        assert!(kept.contains("withheld") && !k.holds(&kept), "{kept}");
        assert_eq!(
            qwen_salvage(&kept, "m").as_deref(),
            Some("found: <redacted:K_NAME> in a file")
        );
        assert!(!qwen_turn_salvage(&kept, "m").items.is_empty());
        // no text at all: the init event and the tool calls stay
        let result = |t: &str| {
            format!(
                r#"{{"type":"user","message":{{"content":[{{"type":"tool_result","tool_use_id":"c","content":"{t}"}}]}}}}"#
            )
        };
        let tool = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"c","name":"read_file","input":{}}]}}"#;
        let init = stream.lines().next().unwrap();
        let quiet = [init, tool, &result("secret-"), tool, &result("value-1")].join("\n");
        std::fs::write(&raw.events, format!("{quiet}\n")).unwrap();
        publish_scrubbed(&k, &raw, &to, "m", false).unwrap();
        let kept = read_text(&to.events);
        assert!(kept.contains("withheld") && !k.holds(&kept), "{kept}");
        assert_eq!(read_qwen_events(&kept, "m", true).tools.len(), 2, "{kept}");
        // but of a turn the live guard refused only the line that stands for the stream
        std::fs::write(&raw.events, quiet.replace('\n', "\r")).unwrap();
        publish_scrubbed(&k, &raw, &to, "m", true).unwrap();
        let kept = read_text(&to.events);
        assert!(kept.contains("withheld") && !k.holds(&kept), "{kept}");
        assert_eq!(kept.lines().count(), 1, "{kept}");
        // the value behind escapes that are split has no place: the turn is not used
        let far = [init, &part(r"a \\u00"), &part(r"73ecret-value-1")].join("\n");
        std::fs::write(&raw.events, far).unwrap();
        assert!(publish_scrubbed(&k, &raw, &to, "m", false).is_err());
        // text before a tool call is no answer in the record either
        std::fs::write(&raw.events, format!("{stream}{tool}\n")).unwrap();
        publish_scrubbed(&k, &raw, &to, "m", false).unwrap();
        let kept = read_text(&to.events);
        assert!(qwen_salvage(&kept, "m").is_none(), "{kept}");
        assert_eq!(qwen_turn_salvage(&kept, "m").tools.len(), 1, "{kept}");
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The value is taken out where a reader would find it: behind JSON escapes of any depth, in a
    /// reply that is JSON itself, and joined from the parts of a stream.
    #[test]
    fn the_key_is_found_in_decoded_and_in_joined_text() {
        let key = "secret/value-1";
        let k = KeyScrub::new("K", key).unwrap();
        let m = "<redacted:K>";
        let esc: String = key
            .chars()
            .map(|c| format!("\\u{:04x}", c as u32))
            .collect();
        let line = format!(r#"{{"type":"x","t":"a {esc} b","secret\/value-1":[1,"{esc}"]}}"#);
        let v: Value = serde_json::from_str(&k.clean(&line)).unwrap();
        assert_eq!(v["t"], format!("a {m} b"));
        assert_eq!(v[m][1], m);
        // a reply that is JSON inside the line's JSON
        let inner = format!(r#"{{"summary":"{esc}"}}"#);
        let outer = serde_json::json!({ "result": inner }).to_string();
        let v: Value = serde_json::from_str(&k.clean(&outer)).unwrap();
        assert_eq!(v["result"], format!(r#"{{"summary":"{m}"}}"#));
        // a cut line, and text around it
        assert_eq!(
            k.clean(&format!("one\n{{\"t\":\"{esc}\ntwo \\ C:\\new")),
            format!("one\n{m}\ntwo \\ C:\\new")
        );
        let same = r#"{"a":"C:\\new \u0041","b":1.0}"#;
        assert_eq!(k.clean(same), same);

        let part = |t: &str| {
            format!(
                r#"{{"type":"assistant","message":{{"content":[{{"type":"text","text":"{t}"}}]}}}}"#
            )
        };
        let tool = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"c","name":"read_file","input":{"text":"x"}}]}}"#;
        let stream = format!(
            "{}\n{}\n{tool}\n{}\n",
            part("The key is sec"),
            part("ret/va"),
            part("lue-1, and again secret/value-1.")
        );
        let c = k.clean_stream(&stream);
        let e = read_qwen_events(&c.text, "m", false);
        assert_eq!(e.text, format!("The key is {m}, and again {m}."));
        assert_eq!(e.final_text, format!(", and again {m}."));
        assert_eq!(c.published().lines().count(), 1, "{}", c.published());
        assert!(c.published().contains("withheld"));
        assert!(qwen_salvage(c.published(), "m").is_none());
        // a part of another type between the halves: the reader passes over it
        let other =
            r#"{"type":"assistant","message":{"content":[{"type":"thinking","text":"-"}]}}"#;
        let c = k.clean_stream(&format!(
            "{}\n{other}\n{}\n",
            part("a secret/va"),
            part("lue-1 b")
        ));
        assert!(c.withheld.is_some());
        assert_eq!(
            read_qwen_events(&c.text, "m", false).text,
            format!("a {m} b")
        );
        // nor does any other shape between the halves hide them
        for other in [
            r#"{"type":"assistant","message":{"content":[[{"type":"text","text":"-"}]]}}"#,
            r#"{"type":"assistant","message":{"content#text":{"text":"-"}}}"#,
        ] {
            let c = k.clean_stream(&format!(
                "{}\n{other}\n{}\n{{\"type\":\"c3\",\"subtype\":\"resume\"}}\n",
                part("a secret/va"),
                part("lue-1 b")
            ));
            assert!(c.withheld.is_some(), "{other}");
            let said = qwen_turn_salvage(&c.text, "m").items;
            let said: String = said.into_iter().map(|i| i.text).collect();
            assert!(!k.holds(&said), "{said}");
        }
        assert!(!c.unplaced);
        // split in the middle of its escapes: no place in the parts, so nothing of them is used, and
        // a draft before a tool call never moves behind it
        let c = k.clean_stream(&format!(
            "{}\n{}\n",
            part(r"a \\u00"),
            format_args!("{}\n{tool}\n{}", part(r"73ecret\/value-1 b"), part(" "))
        ));
        assert!(c.withheld.is_some() && c.unplaced);
        assert_eq!(read_qwen_events(&c.text, "m", false).text, "");
        // records a lone carriage return separates are read as lines, so they are cleaned as lines
        let c = k.clean_stream(&stream.trim_end().replace('\n', "\r"));
        assert!(c.withheld.is_some());
        assert!(!k.holds(&read_qwen_events(&c.text, "m", false).text));
        // nothing is withheld without a split
        let c = k.clean_stream(&part(key));
        assert_eq!(c.published(), part(m));
    }

    /// Before the init event only an explicit failure is a result; a later init may not name another
    /// session; and a session only another event named is not the turn's.
    #[test]
    fn the_init_event_comes_first_and_names_the_session() {
        const M: &str = "qwen4-max";
        const S2: &str = "00000000-0000-4000-8000-000000000002";
        let init = |sid: &str| {
            format!(
                r#"{{"type":"system","subtype":"init"{sid},"tools":[],"mcp_servers":[],"model":"{M}","permission_mode":"plan"}}"#
            )
        };
        let named = |s: &str| init(&format!(r#","session_id":"{s}""#));
        let result = |rest: &str| format!(r#"{{"type":"result","session_id":"{S1}",{rest}}}"#);
        let ok = result(r#""subtype":"success","is_error":false,"result":"early""#);
        for early in [
            ok.clone(),
            result(r#""subtype":"success","is_error":false"#),
            result(r#""is_error":true"#),
            result(r#""subtype":"pending""#),
            result(r#""subtype":"error_x","is_error":"no""#),
            result(r#""subtype":"error_x","is_error":true,"result":"early""#),
        ] {
            let e = read_qwen_events(&format!("{early}\n{}\n", named(S1)), M, false);
            assert!(e.guard.is_some(), "{early}");
            assert!(!qwen_turn_outcome(&e, 0, "", S1).ok, "{early}");
            assert!(InitGuard::new(M).line(&early).is_some(), "live: {early}");
        }
        let failed = result(r#""subtype":"error_x","is_error":true,"error":{"message":"no key"}"#);
        assert!(InitGuard::new(M).line(&failed).is_none());

        let mut g = InitGuard::new(M);
        assert!(g.line(&named(S1)).is_none() && g.line(&named(S1)).is_none());
        assert!(g.line(&named(S2)).unwrap().contains("another session"));

        for head in [init(""), init(r#","session_id":"no-uuid""#)] {
            let e = read_qwen_events(&format!("{head}\n{ok}\n"), M, false);
            assert!(e.guard.is_none() && e.session == S1, "{e:?}");
            let t = qwen_turn_outcome(&e, 0, "", S1);
            assert!(!t.ok && t.thread.is_empty(), "{}", t.outcome);
        }
    }

    /// A worker's attempt is judged by the model every init event names.
    #[test]
    fn a_workers_model_is_the_requested_one() {
        assert_eq!(worker_model_problem(OK, "qwen4-max"), None);
        let why = worker_model_problem(FALLBACK, "no-such-model-xyz").unwrap();
        assert!(why.contains("`qwen4-max`") && why.contains("`no-such-model-xyz`"));
        let later = OK.replace("qwen4-max", "other");
        assert!(worker_model_problem(&format!("{OK}\n{later}"), "qwen4-max").is_some());
        let no_init = r#"{"type":"result","subtype":"success"}"#;
        assert!(worker_model_problem(no_init, "qwen4-max").is_some());
        // a turn that failed before it began names none
        assert_eq!(worker_model_problem(MISSING_KEY, "qwen4-max"), None);
    }

    /// A withheld turn says so, and leaves nothing to go on with.
    #[test]
    fn a_withheld_turn_leaves_nothing_to_go_on_with() {
        let run = QwenRun {
            outcome: AttemptOutcome::TimedOut {
                partial: Some("text".into()),
                survivors: Vec::new(),
                conversation: ConversationTrust::Candidate(ConversationId(S1.into())),
                kill: None,
                wall_seconds: 1.0,
            },
            turn: QwenTurn {
                reply: "text".into(),
                thread: S1.into(),
                thread_candidate: S1.into(),
                review_guard_fired: true,
                ..Default::default()
            },
        };
        let QwenRun { outcome, turn } = withhold(run, "why");
        assert!(turn.withheld && !turn.review_guard_fired);
        assert!(
            turn.reply.is_empty() && turn.thread.is_empty() && turn.thread_candidate.is_empty()
        );
        assert!(matches!(
            outcome,
            AttemptOutcome::TimedOut {
                partial: None,
                conversation: ConversationTrust::None,
                ..
            }
        ));
    }

    /// A missed prompt is given once more, but never over the operator's kick.
    #[test]
    fn a_missed_prompt_is_not_given_again_after_a_kick() {
        let dir = scratch("missedkick");
        let kick = dir.join("kick");
        use crate::engines::subprocess::TurnResult;
        let missed = || TurnResult {
            exit_code: Some(1),
            stderr: format!("{QWEN_NO_INPUT}. More text."),
            ..TurnResult::not_started(String::new())
        };
        assert!(missed_prompt(&mut missed(), false, Some(&kick)));
        assert!(missed_prompt(&mut missed(), false, None));
        assert!(!missed_prompt(&mut missed(), true, None));
        // (@1309) a turn that was stopped is not started again, whatever its stderr says
        let mut stopped = missed();
        stopped.stop = crate::engines::subprocess::TurnStop::Timeout;
        assert!(!missed_prompt(&mut stopped, false, None));
        assert!(!missed_prompt(
            &mut TurnResult::not_started(String::new()),
            false,
            None
        ));
        // the runner took the kick when the CLI had exited (the file is gone)
        let mut late = missed();
        late.kick_late = true;
        assert!(!missed_prompt(&mut late, false, Some(&kick)));
        // the kick came after that: taken here, acknowledged
        std::fs::write(&kick, "id=1").unwrap();
        let mut r = missed();
        assert!(!missed_prompt(&mut r, false, Some(&kick)));
        assert!(r.kick_late && !kick.exists());
        assert!(crate::engines::subprocess::kick_ack_path(&kick).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A key C3 could not take out of the CLI's output is refused by the variable's name; an unset
    /// or blank one is not this check's.
    #[test]
    fn a_key_that_cannot_be_scrubbed_is_refused_by_name() {
        let name = "C3_TEST_QWEN_KEY_PROBLEM";
        assert_eq!(key_problem(name), None);
        for (v, refused) in [
            ("  ", false),
            ("abc1234", true),
            (" abc1234  ", true),
            ("abc12345", false),
        ] {
            std::env::set_var(name, v);
            let why = key_problem(name);
            assert_eq!(why.is_some(), refused, "{v:?}: {why:?}");
            assert_eq!(
                KeyScrub::from_env(name).is_some() && !refused,
                v == "abc12345"
            );
            let why = why.unwrap_or_default();
            assert!(
                !why.contains("abc") && why.contains(name) == refused,
                "{why}"
            );
        }
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            std::env::set_var(name, std::ffi::OsStr::from_bytes(b"abc\xff-0123456789"));
            let why = key_problem(name).unwrap();
            assert!(
                why.contains("UTF-8") && why.contains(name) && !why.contains("0123"),
                "{why}"
            );
        }
        std::env::remove_var(name);
    }

    #[test]
    fn a_planted_layer_in_the_home_stops_every_start() {
        let root = scratch("planted");
        let home = root.join("qwen-home");
        crate::state_dir::private_or_created(&home).unwrap();
        assert_eq!(qwen_home_ready(&home), Ok(()));
        write_home_files(&home, &qwen_settings_json(None, "m", None)).unwrap();
        // C3's own files are no planted layer
        assert_eq!(qwen_home_ready(&home), Ok(()));
        assert_eq!(
            std::fs::read_to_string(home.join(QWEN_TRUSTED_FOLDERS_FILE))
                .unwrap()
                .trim(),
            "{}"
        );
        for name in QWEN_ABSENT_IN_HOME {
            let p = home.join(name);
            if name.starts_with('.') && !name.contains("env") {
                std::fs::create_dir(&p).unwrap();
            } else {
                std::fs::write(&p, "x").unwrap();
            }
            let why = qwen_home_ready(&home).unwrap_err();
            assert!(
                why.contains(name) && why.contains("nothing was changed or removed"),
                "{why}"
            );
            assert!(p.exists(), "never removed");
            let _ = std::fs::remove_dir_all(&p);
            let _ = std::fs::remove_file(&p);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_user_settings_are_read_through_the_visitor_only() {
        let root = scratch("user");
        let p = root.join("settings.json");
        std::fs::write(
            &p,
            r#"{"$version":4,"env":{"BAILIAN_TOKEN_PLAN_API_KEY":"sk-FILE-SECRET"},"security":{"auth":{"selectedType":"openai"}},"modelProviders":{"openai":[{"id":"qwen4-max","baseUrl":"https://token-plan.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1","envKey":"BAILIAN_TOKEN_PLAN_API_KEY"}]}}"#,
        )
        .unwrap();
        let s = read_user_sign_in(&p).unwrap();
        assert!(!format!("{s:?}").contains("FILE-SECRET"));
        assert_eq!(
            c3_core::qwen::login_problem(&s, "qwen4-max", false, true),
            ""
        );
        let missing = read_user_sign_in(&root.join("nope.json")).unwrap_err();
        assert!(missing.contains("/auth"), "{missing}");
        std::fs::write(&p, "// MARKER-TEXT\n{}").unwrap();
        let why = read_user_sign_in(&p).unwrap_err();
        assert!(
            why.contains("not one plain JSON object") && !why.contains("MARKER"),
            "{why}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

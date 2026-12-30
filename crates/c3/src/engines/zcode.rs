//! The `zcode` engine adapter: run one ZCode GLM CLI turn
//! (`zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --output-format stream-json -p <pointer>`)
//! and turn its NDJSON stream into an [`AttemptOutcome`].
//!
//! Because ZCode on Windows is often installed as the Electron app's bundled `zcode.cjs`
//! (`%ProgramFiles%\ZCode\resources\glm\zcode.cjs`), [`resolve_zcode_command`] launches `.cjs`/`.js`
//! paths through `node`, while passing native binaries or `.cmd` test fakes directly. Model and
//! effort (`reasoningLevel`) travel through an ephemeral BOM-free `ZCODE_PERSONAL_PROVIDER_CONFIG_FILE`
//! injected via [`SpawnRequest::extra_env`] AFTER `scrub_host_markers` (because `ZCODE_` is a
//! host-marker prefix). (0.2.16) The file - it carries `ZAI_API_KEY` when one is set - is created
//! in `<codex home>/c3/zcode-prov`, a folder and a file only this account can open, never in the
//! shared temp folder. Every turn runs inside a throwaway git worktree
//! ([`super::kimi::is_throwaway_worktree`]).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use c3_core::engine::{
    AttemptOutcome, Capabilities, ConversationId, ConversationTrust, Engine, EngineError,
    EngineKind, LaunchPlan, Mode, RawReply, Reply, Request, StructuredReply, SubprocessEngine,
    TurnKind, TurnRequest,
};
use c3_core::health::{convert_from_provider_error_text, provider_failure_class};
use c3_core::ledger::Usage;
use serde_json::{json, Value};

use super::codex::TurnFiles;
use super::kimi::is_throwaway_worktree;
use super::stream::{last_record_line, skipped_warning, stream_line, stream_lines, StreamLine};
use super::subprocess::{run_turn, SpawnRequest, ToolFlight};

/// The runtime `zcode` engine: the resolved launcher, the throwaway working directory, and the
/// per-turn stream files. `plan`/`capabilities` delegate to [`SubprocessEngine`].
#[derive(Clone)]
pub struct ZcodeEngine {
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
    pub on_running: Option<std::sync::Arc<crate::engines::subprocess::OnRunning>>,
    /// Told around every tree kill of a turn (`SpawnRequest::on_kill`).
    pub on_kill: Option<super::subprocess::KillHook>,
}

/// Dispatch `.cjs` / `.js` launchers via `node`, while native binaries and `.cmd`/`.bat` shims run
/// directly.
pub fn resolve_zcode_command(launcher: &str, args: Vec<String>) -> (String, Vec<String>) {
    let lower = launcher.trim().to_ascii_lowercase();
    if lower.ends_with(".cjs") || lower.ends_with(".js") || lower.ends_with(".mjs") {
        let node = if cfg!(windows) {
            crate::providers::find_on_path("node.exe")
                .or_else(|| crate::providers::find_on_path("node"))
        } else {
            crate::providers::find_on_path("node")
        }
        .unwrap_or_else(|| "node".to_string());
        let mut full = Vec::with_capacity(args.len() + 1);
        full.push(launcher.to_string());
        full.extend(args);
        (node, full)
    } else {
        (launcher.to_string(), args)
    }
}

/// Locate `zcode-builtin.json` from `ZCODE_BUILTIN_PROVIDER_CONFIG_FILE` or relative to a bundled
/// `<dir>/glm/zcode.cjs` (`<dir>/../config/provider/zcode-builtin.json`).
pub fn resolve_zcode_builtin_config(launcher: &str) -> Option<PathBuf> {
    if let Ok(env_path) = std::env::var("ZCODE_BUILTIN_PROVIDER_CONFIG_FILE") {
        let trimmed = env_path.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    let p = Path::new(launcher);
    let cand = p
        .parent()?
        .parent()?
        .join("config")
        .join("provider")
        .join("zcode-builtin.json");
    if cand.is_file() {
        Some(cand)
    } else {
        None
    }
}

/// Render the ephemeral `ZCODE_PERSONAL_PROVIDER_CONFIG_FILE` JSON selecting `model` + `effort`
/// (`reasoningLevel`). Uses `zai-api` with `zhipu-coding-plan-api-key` when `zai_api_key` is
/// `Some(...)`; otherwise points `defaultModelSelection` at `account:zai-individual-coding-plan`
/// (the desktop/CLI OAuth login stored in `~/.zcode/v2/credentials.json`).
pub fn build_zcode_personal_config_json(
    model: &str,
    effort: Option<&str>,
    zai_api_key: Option<&str>,
) -> String {
    let mut sel = serde_json::Map::new();
    let provider_id = if zai_api_key.is_some() {
        "zai-api"
    } else {
        "account:zai-individual-coding-plan"
    };
    sel.insert("providerId".into(), Value::String(provider_id.into()));
    sel.insert("modelId".into(), Value::String(model.to_string()));
    if let Some(level) = effort.map(str::trim).filter(|s| !s.is_empty()) {
        sel.insert("options".into(), json!({ "reasoningLevel": level }));
    }

    let provider_rules = match zai_api_key {
        Some(key) => json!([{
            "providerId": "zai-api",
            "templateId": "zai-api",
            "providerName": "Z.ai Coding Plan",
            "enabled": true,
            "config": {
                "group": "standard-personal",
                "access": {
                    "type": "zhipu-coding-plan-api-key",
                    "apiKey": key
                }
            }
        }]),
        None => json!([]),
    };

    let doc = json!({
        "schemaVersion": 1,
        "config": {
            "providerConfigRules": {
                "providerRules": provider_rules
            },
            "modelConfigRules": {
                "providerModelRules": [],
                "manualProviderModelRules": []
            },
            "defaultModelSelection": Value::Object(sel)
        }
    });
    serde_json::to_string_pretty(&doc).unwrap_or_default()
}

/// The provider files' name prefix (`c3-zcode-prov-<uuid>.json`), which the leftover sweep matches.
const PROVIDER_FILE_PREFIX: &str = "c3-zcode-prov-";

/// A leftover provider file older than this is a killed run's and is removed.
const PROVIDER_LEFTOVER_AGE: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// (0.2.16) Where the provider file goes: `<codex home>/c3/zcode-prov`, a folder only this account
/// can open ([`crate::state_dir::ensure_private_dir`]). Up to 0.2.15 it went to the shared temp
/// folder, where on Windows it inherited the profile's grants to other local accounts (sandbox
/// groups among them). Z Code takes its key only from this file: its access schema is a strict
/// `{type, apiKey, apiKeyManagementUrl}` with no environment reference, and it polls the file, so
/// neither an environment variable nor a pipe can carry the key (`zcode 0.18.3`, read).
fn provider_config_dir() -> Option<PathBuf> {
    let home = crate::providers::get_codex_home();
    (!home.trim().is_empty()).then(|| Path::new(&home).join("c3").join("zcode-prov"))
}

/// (0.2.16) Remove provider files a killed run left behind - regular files named
/// `c3-zcode-prov-*.json` older than `max_age` (`now` minus their modification time) - from each of
/// `dirs`. A run's own file lives for one turn and its `Drop` removes it. Returns how many went.
fn sweep_provider_leftovers(
    dirs: &[&Path],
    max_age: std::time::Duration,
    now: std::time::SystemTime,
) -> usize {
    let mut removed = 0;
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if !name.starts_with(PROVIDER_FILE_PREFIX) || !name.ends_with(".json") {
                continue;
            }
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if !meta.is_file() || crate::setup::repo_models::is_link(&meta) {
                continue;
            }
            let old = meta
                .modified()
                .ok()
                .and_then(|m| now.duration_since(m).ok())
                .is_some_and(|age| age > max_age);
            if old && std::fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

/// [`sweep_provider_leftovers`] once per process, over the old place (the temp folder, up to
/// 0.2.15) and the private folder.
fn sweep_provider_leftovers_once(private_dir: Option<&Path>) {
    static SWEPT: std::sync::Once = std::sync::Once::new();
    SWEPT.call_once(|| {
        let tmp = std::env::temp_dir();
        let mut dirs: Vec<&Path> = vec![tmp.as_path()];
        dirs.extend(private_dir);
        sweep_provider_leftovers(&dirs, PROVIDER_LEFTOVER_AGE, std::time::SystemTime::now());
    });
}

pub(crate) struct TempZcodeProviderConfig(PathBuf);

impl TempZcodeProviderConfig {
    /// Write the turn's provider file into the private folder ([`provider_config_dir`]). With a
    /// key and no such folder (no codex home, `HOME` or `USERPROFILE`) it refuses rather than use
    /// the shared temp folder; without a key the file holds no secret and may go there (still
    /// readable by this account alone).
    pub(crate) fn create(
        model: &str,
        effort: Option<&str>,
        zai_api_key: Option<&str>,
    ) -> Result<Self, String> {
        let dir = provider_config_dir();
        sweep_provider_leftovers_once(dir.as_deref());
        match dir {
            Some(dir) => Self::create_in(&dir, model, effort, zai_api_key),
            None if zai_api_key.is_none() => {
                Self::write_new(&std::env::temp_dir(), model, effort, None)
            }
            None => Err(
                "no per-user folder for the file that carries ZAI_API_KEY (CODEX_HOME, HOME and USERPROFILE are unset); refusing to write it to the shared temp folder"
                    .into(),
            ),
        }
    }

    /// The provider file in `dir`, made a private folder first.
    fn create_in(
        dir: &Path,
        model: &str,
        effort: Option<&str>,
        zai_api_key: Option<&str>,
    ) -> Result<Self, String> {
        crate::state_dir::ensure_private_dir(dir)?;
        Self::write_new(dir, model, effort, zai_api_key)
    }

    fn write_new(
        dir: &Path,
        model: &str,
        effort: Option<&str>,
        zai_api_key: Option<&str>,
    ) -> Result<Self, String> {
        let path = dir.join(format!(
            "{PROVIDER_FILE_PREFIX}{}.json",
            uuid::Uuid::new_v4().simple()
        ));
        let json_text = build_zcode_personal_config_json(model, effort, zai_api_key);
        crate::state_dir::create_private_file(&path, json_text.as_bytes())?;
        Ok(Self(path))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempZcodeProviderConfig {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// (0.2.16, F02-2) Whether a `session.updated` payload is a hook-run record
/// (`hook_run_started|progress|completed|failed|blocked`). Z Code 0.18.3 streams those under the
/// default line type `session.updated` with the hook's own payload, in which `emitHookEvent`
/// always sets `hookRunId` and `hookInvocationId` (read in `zcode.cjs`) - that is the record type's
/// signature. `hookEventName` alone is not: another record may name the hook event beside real
/// content, and that content is the reviewer's and is kept.
fn is_hook_run_payload(p: &serde_json::Map<String, Value>) -> bool {
    p.contains_key("hookRunId")
        || p.contains_key("hookInvocationId")
        || p.get("type")
            .and_then(Value::as_str)
            .is_some_and(|t| t.starts_with("hook_run_"))
}

/// The assistant content of a `session.updated` payload: its `content`, unless the record is a
/// hook run's ([`is_hook_run_payload`]).
fn session_content(p: &serde_json::Map<String, Value>) -> Option<&str> {
    if is_hook_run_payload(p) {
        return None;
    }
    p.get("content").and_then(Value::as_str)
}

fn tool_updated_payload(obj: &Value) -> Option<&Value> {
    if obj.get("type").and_then(|v| v.as_str()) == Some("tool.updated") {
        obj.get("payload").or(Some(obj))
    } else if obj.get("type").and_then(|v| v.as_str()) == Some("session.updated")
        && obj
            .get("payload")
            .and_then(|p| p.get("type"))
            .and_then(|v| v.as_str())
            == Some("tool.updated")
    {
        obj.get("payload")
    } else {
        None
    }
}

/// One zcode `--output-format stream-json` NDJSON line's effect on tool calls in flight:
/// `tool.updated` with `kind == "started"` opens `zcode:<toolCallId>`; `tool.updated` with `result`
/// or `duration` closes it.
pub fn zcode_tool_flight(line: &str) -> ToolFlight {
    let v: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(_) => return ToolFlight::None,
    };
    let Some(p) = tool_updated_payload(&v) else {
        return ToolFlight::None;
    };
    let id = p.get("toolCallId").and_then(|s| s.as_str()).unwrap_or("");
    let kind = p.get("kind").and_then(|s| s.as_str()).unwrap_or("");
    if kind == "started" {
        let name = p.get("toolName").and_then(|s| s.as_str()).unwrap_or("tool");
        if id.is_empty() {
            ToolFlight::Open {
                key: format!("zcode:anon:{name}#"),
                label: format!("zcode {name}"),
            }
        } else {
            ToolFlight::Open {
                key: format!("zcode:{id}"),
                label: format!("zcode {name} {id}"),
            }
        }
    } else if p.get("result").is_some() || p.get("duration").is_some() {
        ToolFlight::Close {
            key: if id.is_empty() {
                String::new()
            } else {
                format!("zcode:{id}")
            },
            fallback_prefix: "zcode:".into(),
        }
    } else {
        ToolFlight::None
    }
}

impl ZcodeEngine {
    fn inner(&self) -> SubprocessEngine {
        SubprocessEngine::new(EngineKind::Zcode)
    }

    fn files_for(&self, kind: TurnKind) -> &TurnFiles {
        match kind {
            TurnKind::Primary => &self.primary,
            _ => &self.secondary,
        }
    }

    fn run_argv(&self, turn: &TurnRequest) -> Result<Vec<String>, EngineError> {
        match self.inner().plan(&turn.request)? {
            LaunchPlan::Subprocess(a) => Ok(a.args),
            LaunchPlan::Http(_) => Err(EngineError::MissingField("subprocess argv")),
        }
    }

    fn expect_thread(turn: &TurnRequest) -> String {
        match &turn.request.mode {
            Mode::Resume { thread, .. } => thread.clone(),
            _ => String::new(),
        }
    }

    /// Run one turn and return the outcome plus the parsed detail.
    pub fn run_detailed(&self, turn: &TurnRequest) -> Result<ZcodeRun, EngineError> {
        let mut args = self.run_argv(turn)?;
        if !is_throwaway_worktree(&self.cwd) {
            return Ok(ZcodeRun {
                outcome: AttemptOutcome::ProviderFailure {
                    failure: c3_core::ledger::ProviderFailure {
                        class: "capability".into(),
                        code: String::new(),
                        message: format!(
                            "zcode runs only in a throwaway worktree, and {} is not one; refusing to launch",
                            self.cwd.display()
                        ),
                        ..Default::default()
                    },
                    exit_code: None,
                },
                turn: ZcodeTurn::default(),
            });
        }
        let zai_key = std::env::var("ZAI_API_KEY")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let prov_cfg = TempZcodeProviderConfig::create(
            &turn.request.model,
            turn.request.effort.as_deref(),
            zai_key.as_deref(),
        )
        .map_err(|e| {
            EngineError::Precheck(format!("could not write the zcode provider config: {e}"))
        })?;

        args.insert(0, "--cwd".into());
        args.insert(1, self.cwd.to_string_lossy().into_owned());

        let mut extra_env: Vec<(String, String)> = vec![(
            "ZCODE_PERSONAL_PROVIDER_CONFIG_FILE".into(),
            prov_cfg.path().to_string_lossy().into_owned(),
        )];
        if let Some(builtin) = resolve_zcode_builtin_config(&self.launcher) {
            extra_env.push((
                "ZCODE_BUILTIN_PROVIDER_CONFIG_FILE".into(),
                builtin.to_string_lossy().into_owned(),
            ));
        }

        let (program, final_args) = resolve_zcode_command(&self.launcher, args);
        let files = self.files_for(turn.kind);
        let timeout = std::time::Duration::from_secs_f64(turn.request.timeout_sec.max(0.0));
        let is_primary = matches!(turn.kind, TurnKind::Primary);
        let td = |l: &str| zcode_tool_flight(l);
        let spawn = SpawnRequest {
            launcher: &program,
            argv: &final_args,
            cwd: &self.cwd,
            prompt_delivery: self.inner().capabilities().prompt_delivery,
            stdin_text: "",
            events_path: &files.events,
            stderr_path: &files.stderr,
            timeout,
            stall_sec: if is_primary { self.stall_sec } else { 0 },
            kick_path: self.kick_path.as_deref(),
            tool_flight: Some(&td),
            on_running: self
                .on_running
                .as_ref()
                .map(|a| a.as_ref() as &dyn Fn(u32, String, chrono::DateTime<chrono::Utc>)),
            on_kill: self.on_kill.as_ref().map(|a| {
                a.as_ref()
                    as &dyn Fn(super::subprocess::KillEvent<'_>) -> super::subprocess::KillRecord
            }),
            env: None,
            crt_quote: true,
            extra_env: &extra_env,
            budget: None,
        };
        let result = run_turn(&spawn);

        if !result.started {
            return Ok(ZcodeRun {
                outcome: AttemptOutcome::LaunchFailed {
                    child_exists: false,
                    message: result
                        .error
                        .unwrap_or_else(|| "the zcode process did not start".into()),
                },
                turn: ZcodeTurn::default(),
            });
        }

        let events_text = read_text(&files.events);
        use super::subprocess::TurnStop;
        let killed = !matches!(result.stop, TurnStop::Exited);
        let allow_partial = killed || result.exit_code != Some(0);
        let events = read_zcode_events(&events_text, allow_partial);

        if killed {
            let sid = events.session.clone();
            let conversation = if !sid.trim().is_empty() {
                ConversationTrust::Candidate(ConversationId(sid))
            } else {
                ConversationTrust::None
            };
            let partial = zcode_salvage(&events_text);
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
            return Ok(ZcodeRun {
                outcome,
                turn: ZcodeTurn::default(),
            });
        }

        let exit_code = result.exit_code.unwrap_or(-1);
        let expect_thread = Self::expect_thread(turn);
        let mut t = zcode_turn_outcome(&events, exit_code, &result.stderr, &expect_thread);
        t.wall_seconds = result.wall_seconds;
        if is_primary && t.ok {
            if let Some((why, class)) = zcode_review_tool_guard(&self.purpose, events.tool_calls) {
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
        Ok(ZcodeRun { outcome, turn: t })
    }
}

/// One turn's outcome plus its parsed detail.
#[derive(Debug, Clone)]
pub struct ZcodeRun {
    pub outcome: AttemptOutcome,
    pub turn: ZcodeTurn,
}

fn to_outcome(
    t: &ZcodeTurn,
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
            code,
            message,
            ..Default::default()
        },
        exit_code: Some(exit_code),
    }
}

impl Engine for ZcodeEngine {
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

// --------------------------------------------------------------------------- event parsing

fn one_line(s: &str) -> String {
    c3_core::one_line(s)
}

fn parse_zcode_usage(u: &Value) -> Option<Usage> {
    let uo = u.as_object()?;
    let opt_i64 = |v: &Value| -> Option<i64> {
        v.as_i64()
            .or_else(|| v.as_u64().and_then(|u| i64::try_from(u).ok()))
            .or_else(|| {
                v.as_f64()
                    .filter(|f| f.is_finite() && *f >= 0.0 && *f <= i64::MAX as f64)
                    .map(|f| f.round() as i64)
            })
    };
    let get = |k: &str| uo.get(k).and_then(opt_i64).unwrap_or(0);
    Some(Usage {
        input_tokens: get("inputTokens"),
        cached_input_tokens: get("cacheReadTokens"),
        output_tokens: get("outputTokens"),
        reasoning_output_tokens: get("reasoningTokens"),
        total_tokens: uo.get("totalTokens").and_then(opt_i64),
        extra: Default::default(),
    })
}

/// The normalized record of one `zcode --output-format stream-json` NDJSON stream.
#[derive(Debug, Clone, Default)]
pub struct ZcodeEvents {
    pub records: usize,
    pub tool_calls: usize,
    pub malformed: String,
    /// Lines of the stream that are not the engine's records (a log line the vendor CLI printed into
    /// it), skipped; the first one's number (1-based), 0 for none.
    pub skipped: usize,
    pub first_skipped: usize,
    pub text: String,
    pub final_text: String,
    pub result_response: Option<String>,
    pub turn_result_type: String,
    pub session: String,
    pub error: String,
    /// The class of `error` when the event's own code says it, else `""`.
    pub error_class: String,
    pub usage: Option<Usage>,
}

/// The failure class of a z.ai error code: 1308 is a used-up window, 1113 a spent balance; for the rest
/// the message decides (`""`).
fn zcode_error_class(code: &str, message: &str) -> String {
    let bracketed = |c: &str| message.contains(&format!("[{c}]"));
    if ["1308", "1113"].iter().any(|c| code == *c || bracketed(c)) {
        "quota".to_string()
    } else {
        String::new()
    }
}

/// Parse one zcode streaming NDJSON output.
pub fn read_zcode_events(events_text: &str, allow_partial_last: bool) -> ZcodeEvents {
    let mut r = ZcodeEvents::default();
    let mut seen_tools: HashSet<String> = HashSet::new();
    let lines = stream_lines(events_text);
    let last_idx = last_record_line(&lines);

    for (i, raw) in lines.iter().enumerate() {
        let t = raw.trim();
        if t.is_empty() {
            continue;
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
                let is_last = Some(i) == last_idx;
                if (!is_last || !allow_partial_last) && r.malformed.is_empty() {
                    r.malformed = format!("line {} is not a JSON object", i + 1);
                }
                continue;
            }
        };
        r.records += 1;
        if let Some(sid) = obj.get("sessionId").and_then(|v| v.as_str()) {
            if !sid.is_empty() && r.session.is_empty() {
                r.session = sid.to_string();
            }
        }
        if let Some(tp) = tool_updated_payload(&obj) {
            let id = tp.get("toolCallId").and_then(|v| v.as_str()).unwrap_or("");
            if !id.is_empty() {
                if seen_tools.insert(id.to_string()) {
                    r.tool_calls += 1;
                }
            } else if tp.get("kind").and_then(|v| v.as_str()) == Some("started") {
                r.tool_calls += 1;
            }
            r.final_text.clear();
            continue;
        }
        let ty = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
        match ty {
            "session.updated" => {
                if let Some(p) = obj.get("payload").and_then(|v| v.as_object()) {
                    // Only the assistant's content: hook-run records are skipped by their type.
                    if let Some(c) = session_content(p) {
                        if !c.is_empty() {
                            r.text.push_str(c);
                            r.final_text.push_str(c);
                        }
                    }
                }
            }
            "turn.completed" => {
                if let Some(p) = obj.get("payload").and_then(|v| v.as_object()) {
                    if let Some(rt) = p.get("resultType").and_then(|v| v.as_str()) {
                        r.turn_result_type = rt.to_string();
                    }
                    if r.usage.is_none() {
                        r.usage = p.get("usage").and_then(parse_zcode_usage);
                    }
                    if r.result_response.is_none() {
                        if let Some(resp) = p.get("response").and_then(|v| v.as_str()) {
                            if !resp.trim().is_empty() {
                                r.result_response = Some(resp.to_string());
                            }
                        }
                    }
                    if r.error.is_empty() {
                        if let Some(err) = p.get("error").and_then(|v| v.as_str()) {
                            r.error = err.to_string();
                        }
                    }
                }
            }
            // the turn ended on an error (the record before it, `model_request_failed`, may still be
            // retried and is not read)
            "turn.failed" => {
                let error = &obj["payload"]["error"];
                let message = error["message"].as_str().unwrap_or("").trim();
                if !message.is_empty() {
                    r.error = message.to_string();
                    let code = error["attribution"]["providerErrorCode"]
                        .as_str()
                        .or_else(|| error["code"].as_str())
                        .unwrap_or("");
                    r.error_class = zcode_error_class(code, message);
                }
            }
            "result" => {
                if let Some(sid) = obj.get("sessionId").and_then(|v| v.as_str()) {
                    if !sid.is_empty() {
                        r.session = sid.to_string();
                    }
                }
                if let Some(u) = obj.get("usage").and_then(parse_zcode_usage) {
                    r.usage = Some(u);
                }
                if let Some(resp) = obj.get("response").and_then(|v| v.as_str()) {
                    r.result_response = Some(resp.to_string());
                }
            }
            "error" if r.error.is_empty() => {
                r.error = obj
                    .get("message")
                    .or_else(|| obj.get("error"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
            }
            _ => {}
        }
    }
    r
}

/// Extract a meaningful error line from ZCode's stderr, skipping benign built-in refresh notices.
pub fn zcode_stderr_error(stderr_text: &str) -> String {
    let lines: Vec<&str> = stderr_text
        .split(['\r', '\n'])
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with("ZCode Built-in "))
        .collect();
    if let Some(l) = lines
        .iter()
        .find(|l| l.to_ascii_lowercase().starts_with("error:"))
    {
        return one_line(l.get(6..).unwrap_or(l).trim());
    }
    lines.last().map(|l| one_line(l)).unwrap_or_default()
}

// --------------------------------------------------------------------------- outcome rules

/// The parsed verdict of one zcode turn.
#[derive(Debug, Clone, Default)]
pub struct ZcodeTurn {
    pub ok: bool,
    pub outcome: String,
    pub class: String,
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

/// Consultation purposes where the reviewer must call at least one inspection tool.
pub const ZCODE_TOOL_REQUIRED_PURPOSES: [&str; 4] =
    ["acceptance", "core-contract", "diff-review", "checkpoint"];

/// Zero-tool-call review guard for `zcode`.
pub fn zcode_review_tool_guard(purpose: &str, tool_calls: usize) -> Option<(String, String)> {
    if tool_calls == 0 && ZCODE_TOOL_REQUIRED_PURPOSES.contains(&purpose) {
        Some((
            format!(
                "zcode answered without reading any file (0 tool calls) - a {purpose} review must read the code; ask again"
            ),
            "capability".into(),
        ))
    } else {
        None
    }
}

/// Judge one zcode turn from its stream events, exit code, and stderr.
pub fn zcode_turn_outcome(
    events: &ZcodeEvents,
    exit_code: i32,
    stderr_text: &str,
    expect_thread: &str,
) -> ZcodeTurn {
    let mut o = zcode_turn_verdict(events, exit_code, stderr_text, expect_thread);
    // a vendor CLI's own log lines in the stream: skipped, counted, named (never their text)
    if let Some(w) = skipped_warning("zcode", events.skipped, events.first_skipped) {
        o.warnings.push(w);
    }
    o
}

fn zcode_turn_verdict(
    events: &ZcodeEvents,
    exit_code: i32,
    stderr_text: &str,
    expect_thread: &str,
) -> ZcodeTurn {
    let mut o = ZcodeTurn {
        tool_calls: events.tool_calls,
        ..Default::default()
    };
    let session = events.session.trim().to_string();
    let has_session = !session.is_empty() && !session.chars().any(char::is_whitespace);

    if exit_code != 0 {
        let msg = if !events.error.is_empty() {
            one_line(&events.error)
        } else {
            let e = zcode_stderr_error(stderr_text);
            if e.is_empty() {
                format!("zcode exit {exit_code}")
            } else {
                e
            }
        };
        fail(
            &mut o,
            &format!("zcode failed - {msg}"),
            &events.error_class,
            std::slice::from_ref(&msg),
        );
        if has_session {
            o.thread_candidate = session;
        }
        return o;
    }

    if !events.error.is_empty()
        || (!events.turn_result_type.is_empty() && events.turn_result_type != "success")
    {
        let msg = if !events.error.is_empty() {
            one_line(&events.error)
        } else {
            format!("zcode resultType {}", events.turn_result_type)
        };
        fail(
            &mut o,
            &format!("zcode error - {msg}"),
            &events.error_class,
            std::slice::from_ref(&msg),
        );
        if has_session {
            o.thread_candidate = session;
        }
        return o;
    }

    if !events.malformed.is_empty() {
        fail(
            &mut o,
            &format!("malformed event stream: {}", events.malformed),
            "transport",
            &[],
        );
        if has_session {
            o.thread_candidate = session;
        }
        return o;
    }

    if !has_session {
        fail(
            &mut o,
            "the zcode output names no valid session id",
            "unknown",
            &[],
        );
        return o;
    }

    if !expect_thread.is_empty() && session != expect_thread {
        fail(
            &mut o,
            &format!("parent session {expect_thread} not found, zcode used {session}"),
            "unknown",
            &[],
        );
        o.thread_candidate = session;
        return o;
    }
    o.thread = session;

    let result_out = events
        .result_response
        .as_deref()
        .filter(|s| !s.trim().is_empty());

    if events.tool_calls > 0 && events.final_text.trim().is_empty() && result_out.is_none() {
        fail(
            &mut o,
            "the zcode turn made tool calls but produced no answer after the last one",
            "",
            &[],
        );
        return o;
    }

    o.reply = if let Some(out) = result_out {
        out.to_string()
    } else if events.tool_calls > 0 {
        events.final_text.clone()
    } else {
        events.text.clone()
    };

    if o.reply.trim().is_empty() {
        fail(&mut o, "empty reply", "", &[]);
        return o;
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

fn fail(o: &mut ZcodeTurn, why: &str, class: &str, texts: &[String]) {
    o.ok = false;
    o.outcome = format!("failed: {why}");
    o.class = class.to_string();
    let mut all: Vec<String> = texts.iter().filter(|t| !t.is_empty()).cloned().collect();
    all.push(why.to_string());
    o.texts = all;
}

// --------------------------------------------------------------------------- salvage

/// Salvage the final assistant answer after the last tool call from a killed turn.
pub fn zcode_salvage(events_text: &str) -> Option<String> {
    let mut all = String::new();
    let mut tail = String::new();
    let mut saw_tool = false;
    for line in events_text.split(['\r', '\n']) {
        let obj: Value = match stream_line(line) {
            StreamLine::Record(v) => v,
            _ => continue,
        };
        if tool_updated_payload(&obj).is_some() {
            saw_tool = true;
            tail.clear();
            continue;
        }
        let ty = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
        match ty {
            "session.updated" => {
                if let Some(p) = obj.get("payload").and_then(|v| v.as_object()) {
                    if let Some(c) = session_content(p) {
                        if !c.is_empty() {
                            all.push_str(c);
                            tail.push_str(c);
                        }
                    }
                }
            }
            "result" => {
                if let Some(resp) = obj.get("response").and_then(|v| v.as_str()) {
                    if !resp.trim().is_empty() {
                        return Some(resp.to_string());
                    }
                }
            }
            _ => {}
        }
    }
    let chosen = if saw_tool { tail } else { all };
    if chosen.trim().is_empty() {
        None
    } else {
        Some(chosen)
    }
}

/// Build the structured [`crate::consult::secondary::Salvage`] record for `turn_salvage`.
pub fn zcode_turn_salvage(events_text: &str) -> crate::consult::secondary::Salvage {
    use crate::consult::secondary::{Salvage, SalvageItem};
    let mut out = Salvage::default();
    let mut seen_ids: HashSet<String> = HashSet::new();

    for line in events_text.split(['\r', '\n']) {
        let obj: Value = match stream_line(line) {
            StreamLine::Record(v) => v,
            _ => continue,
        };
        if let Some(tp) = tool_updated_payload(&obj) {
            let id = tp.get("toolCallId").and_then(|v| v.as_str()).unwrap_or("");
            let name = tp
                .get("toolName")
                .and_then(|v| v.as_str())
                .unwrap_or("tool");
            if !id.is_empty() {
                if seen_ids.insert(id.to_string()) {
                    out.tools.push(name.to_string());
                }
            } else if tp.get("kind").and_then(|v| v.as_str()) == Some("started") {
                out.tools.push(name.to_string());
            }
            continue;
        }
        if obj.get("type").and_then(|v| v.as_str()) == Some("session.updated") {
            if let Some(p) = obj.get("payload").and_then(|v| v.as_object()) {
                if let Some(c) = session_content(p) {
                    if !c.trim().is_empty() {
                        out.items.push(SalvageItem {
                            kind: "message".into(),
                            text: c.to_string(),
                        });
                    }
                }
            }
        }
    }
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

    const OK: &str = include_str!("fixtures/zcode_ok.events.jsonl");
    const TOOLS: &str = include_str!("fixtures/zcode_tools.events.jsonl");

    // The last record of a real turn that met the 5-hour limit (ids shortened). Before it the stream
    // reports each failed request, which the CLI may still retry.
    #[test]
    fn a_failed_turn_names_the_vendors_error_and_1308_is_quota() {
        let stream = concat!(
            r#"{"type":"session.updated","sessionId":"sess_1","payload":{"type":"model_request_failed","reason":"rate_limited"}}"#,
            "\n",
            r#"{"type":"turn.failed","payload":{"error":{"type":"unknown_error","attribution":{"source":"provider","reason":"rate_limited","statusCode":429,"providerErrorCode":"1308"},"code":"1308","message":"[1308][Usage limit reached for 5 hour. Your limit will reset at 2026-12-20 23:18:39][abc]"},"turnPhase":"model"},"sessionId":"sess_1"}"#,
            "\n"
        );
        let e = read_zcode_events(stream, false);
        for (exit, stderr) in [(1, "Error: something went wrong"), (0, "")] {
            let t = zcode_turn_outcome(&e, exit, stderr, "");
            assert!(!t.ok);
            assert_eq!(t.class, "quota");
            assert!(
                t.outcome.contains("Your limit will reset at"),
                "{}",
                t.outcome
            );
            assert_eq!(t.thread_candidate, "sess_1");
        }
        // another error keeps its text; the message decides its class
        let other = stream
            .replace("1308", "9999")
            .replace("Usage limit reached", "boom");
        let t = zcode_turn_outcome(&read_zcode_events(&other, false), 1, "", "");
        assert_eq!(t.class, "");
        assert!(t.outcome.contains("boom"));
    }

    #[test]
    fn ok_stream_produces_usable_reply_and_usage() {
        let e = read_zcode_events(OK, false);
        assert!(e.malformed.is_empty(), "malformed: {}", e.malformed);
        assert_eq!(e.session, "sess_59079dbd-65b3-40f9-954b-a81341f842d4");
        assert_eq!(e.result_response.as_deref(), Some("OK"));
        let t = zcode_turn_outcome(&e, 0, "", "");
        assert!(t.ok, "outcome: {}", t.outcome);
        assert_eq!(t.thread, "sess_59079dbd-65b3-40f9-954b-a81341f842d4");
        let u = e.usage.unwrap();
        assert_eq!(u.input_tokens, 1200);
        assert_eq!(u.output_tokens, 17);
        assert_eq!(u.cached_input_tokens, 800);
        assert_eq!(u.total_tokens, Some(1217));
    }

    #[test]
    fn tools_stream_counts_tool_and_extracts_reasoning_usage() {
        let e = read_zcode_events(TOOLS, false);
        assert!(e.malformed.is_empty(), "{}", e.malformed);
        assert_eq!(e.tool_calls, 1);
        assert_eq!(e.final_text, "Found version 0.2.14.");
        let t = zcode_turn_outcome(&e, 0, "", "");
        assert!(t.ok, "{}", t.outcome);
        assert_eq!(t.reply, "Found version 0.2.14.");
        let u = e.usage.unwrap();
        assert_eq!(u.reasoning_output_tokens, 12);
        assert_eq!(u.cached_input_tokens, 205184);
    }

    #[test]
    fn tool_flight_opens_on_started_and_closes_on_result() {
        let open = r#"{"type":"session.updated","payload":{"type":"tool.updated","toolCallId":"call_1","toolName":"Grep","kind":"started"}}"#;
        let close = r#"{"type":"session.updated","payload":{"type":"tool.updated","toolCallId":"call_1","result":{"success":true},"duration":67}}"#;
        let msg = r#"{"type":"session.updated","payload":{"content":"hi"}}"#;
        assert_eq!(zcode_tool_flight(open).delta(), 1);
        assert_eq!(zcode_tool_flight(close).delta(), -1);
        assert_eq!(zcode_tool_flight(msg).delta(), 0);
    }

    #[test]
    fn resolve_zcode_command_wraps_cjs_with_node_only() {
        let (prog1, args1) = resolve_zcode_command(
            "C:\\Program Files\\ZCode\\resources\\glm\\zcode.cjs",
            vec!["--version".into()],
        );
        assert!(prog1.to_ascii_lowercase().contains("node"), "{prog1}");
        assert_eq!(
            args1,
            vec![
                "C:\\Program Files\\ZCode\\resources\\glm\\zcode.cjs",
                "--version"
            ]
        );

        let (prog2, args2) = resolve_zcode_command("fake-zcode.cmd", vec!["--version".into()]);
        assert_eq!(prog2, "fake-zcode.cmd");
        assert_eq!(args2, vec!["--version"]);
    }

    fn scratch(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let p = std::env::temp_dir().join(format!(
            "c3-zcode-unit-{tag}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn temp_provider_config_is_bom_free_json_and_removed_on_drop() {
        // (0.2.16) in the private folder it is given, never the shared temp folder
        let root = scratch("prov");
        let dir = root.join("c3").join("zcode-prov");
        let path;
        {
            let cfg = TempZcodeProviderConfig::create_in(
                &dir,
                "GLM-5.4",
                Some("high"),
                Some("dummy-zai"),
            )
            .unwrap();
            path = cfg.path().to_path_buf();
            assert_eq!(path.parent(), Some(dir.as_path()));
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            assert!(
                name.starts_with(PROVIDER_FILE_PREFIX) && name.ends_with(".json"),
                "{name}"
            );
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let dmode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
                assert_eq!(dmode, 0o700, "folder mode {dmode:o}");
                let fmode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
                assert_eq!(fmode & 0o077, 0, "file mode {fmode:o}");
            }
            let bytes = std::fs::read(&path).unwrap();
            assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]), "must be BOM-free");
            let v: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(v["schemaVersion"], 1);
            assert_eq!(
                v["config"]["defaultModelSelection"]["providerId"],
                "zai-api"
            );
            assert_eq!(v["config"]["defaultModelSelection"]["modelId"], "GLM-5.4");
            assert_eq!(
                v["config"]["defaultModelSelection"]["options"]["reasoningLevel"],
                "high"
            );
            assert_eq!(
                v["config"]["providerConfigRules"]["providerRules"][0]["config"]["access"]["type"],
                "zhipu-coding-plan-api-key"
            );
        }
        assert!(
            !path.exists(),
            "TempZcodeProviderConfig must delete on Drop"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn leftover_provider_files_older_than_a_day_are_swept_from_both_places() {
        let old_place = scratch("sweep-tmp");
        let new_place = scratch("sweep-private");
        let two_days_ago =
            std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 24 * 60 * 60);
        let put = |dir: &Path, name: &str, old: bool| -> PathBuf {
            let p = dir.join(name);
            std::fs::write(&p, "{}").unwrap();
            if old {
                std::fs::File::options()
                    .write(true)
                    .open(&p)
                    .unwrap()
                    .set_modified(two_days_ago)
                    .unwrap();
            }
            p
        };
        let stale_tmp = put(&old_place, "c3-zcode-prov-aaaa.json", true);
        let stale_private = put(&new_place, "c3-zcode-prov-bbbb.json", true);
        let live = put(&new_place, "c3-zcode-prov-cccc.json", false);
        let foreign = put(&old_place, "other-tool-prov.json", true);
        let other_ext = put(&old_place, "c3-zcode-prov-dddd.txt", true);
        let folder = new_place.join("c3-zcode-prov-eeee.json");
        std::fs::create_dir(&folder).unwrap();

        let removed = sweep_provider_leftovers(
            &[old_place.as_path(), new_place.as_path()],
            PROVIDER_LEFTOVER_AGE,
            std::time::SystemTime::now(),
        );
        assert_eq!(removed, 2);
        assert!(!stale_tmp.exists() && !stale_private.exists());
        assert!(live.exists(), "a running turn's file stays");
        assert!(
            foreign.exists() && other_ext.exists(),
            "only c3-zcode-prov-*.json"
        );
        assert!(folder.is_dir(), "only regular files");
        // a folder that does not exist is no error
        assert_eq!(
            sweep_provider_leftovers(
                &[old_place.join("missing").as_path()],
                PROVIDER_LEFTOVER_AGE,
                std::time::SystemTime::now()
            ),
            0
        );
        let _ = std::fs::remove_dir_all(&old_place);
        let _ = std::fs::remove_dir_all(&new_place);
    }

    /// (0.2.16, F02-2) hook-run records are skipped by their type; a record that only NAMES a
    /// hook event keeps its content.
    #[test]
    fn hook_run_records_are_skipped_by_type_and_content_beside_a_hook_name_is_kept() {
        let stream = [
            r#"{"type":"session.updated","sessionId":"sess_h","payload":{"agentName":"main","hookEventName":"Stop","hookIndex":0,"hookCount":1,"hookInvocationId":"hi_1","hookRunId":"hr_1","hookSource":"plugin","startedAt":1,"outcome":"success","stderrPreview":"hook noise","content":"HOOK-NOISE"}}"#,
            r#"{"type":"session.updated","sessionId":"sess_h","payload":{"type":"hook_run_progress","content":"HOOK-PROGRESS"}}"#,
            r#"{"type":"session.updated","sessionId":"sess_h","payload":{"hookEventName":"Stop","content":"Answer after the stop hook."}}"#,
        ]
        .join("\n");
        let e = read_zcode_events(&stream, false);
        assert_eq!(e.text, "Answer after the stop hook.");
        assert_eq!(e.final_text, "Answer after the stop hook.");
        assert_eq!(
            zcode_salvage(&stream).as_deref(),
            Some("Answer after the stop hook.")
        );
        let s = zcode_turn_salvage(&stream);
        assert_eq!(s.items.len(), 1, "{:?}", s.items.len());
        assert_eq!(s.items[0].text, "Answer after the stop hook.");
    }

    #[test]
    fn zcode_turn_salvage_extracts_messages_and_unique_tools() {
        let s = zcode_turn_salvage(TOOLS);
        assert_eq!(s.items.len(), 1);
        assert_eq!(s.items[0].text, "Found version 0.2.14.");
        assert_eq!(s.tools, vec!["Grep"]);
    }

    #[test]
    fn resume_mismatch_refuses_and_keeps_candidate() {
        let e = read_zcode_events(OK, false);
        let t = zcode_turn_outcome(&e, 0, "", "sess_other");
        assert!(!t.ok);
        assert!(t.outcome.contains("not found"));
        assert_eq!(
            t.thread_candidate,
            "sess_59079dbd-65b3-40f9-954b-a81341f842d4"
        );
    }

    /// A vendor CLI's own log lines in the event stream (mcode 0.8.8 printed them after a complete
    /// answer when its network was down) are skipped, counted and named in a warning; they never
    /// throw the reply away. A damaged record of the engine itself still fails the stream.
    #[test]
    fn log_lines_in_the_stream_are_skipped_not_fatal() {
        use super::super::stream::tests::{
            with_cut_last_record_then_logs, with_damaged_record, with_log_lines,
        };
        let ok_text: String = OK.to_string();
        let clean = read_zcode_events(&ok_text, false);
        let (dirty, n, first) = with_log_lines(&ok_text);
        let e = read_zcode_events(&dirty, false);
        assert!(e.malformed.is_empty(), "malformed: {}", e.malformed);
        assert_eq!(clean.skipped, 0);
        assert_eq!(e.skipped, n);
        assert_eq!(e.first_skipped, first);
        assert_eq!(e.session, clean.session);
        assert_eq!(format!("{:?}", e.usage), format!("{:?}", clean.usage));
        let t = zcode_turn_outcome(&e, 0, "", "");
        let tc = zcode_turn_outcome(&clean, 0, "", "");
        assert!(t.ok, "outcome: {}", t.outcome);
        assert_eq!(t.reply, tc.reply);
        assert_eq!(t.thread, tc.thread);
        let want = format!(
            "{n} line(s) of the zcode event stream are not the engine's records (first: line {first}) and were skipped"
        );
        assert!(t.warnings.contains(&want), "warnings: {:?}", t.warnings);
        assert_eq!(t.warnings.len(), tc.warnings.len() + 1);
        assert!(!t.warnings.iter().any(|w| w.contains("eval-capture")));
        // a failed turn carries the warning too
        let tf = zcode_turn_outcome(&e, 1, "", "");
        assert!(!tf.ok, "outcome: {}", tf.outcome);
        assert!(tf.warnings.contains(&want), "warnings: {:?}", tf.warnings);
        // a damaged record of the engine itself still fails the stream, as before
        let (bad, line) = with_damaged_record(&ok_text);
        let b = read_zcode_events(&bad, false);
        assert_eq!(b.malformed, format!("line {line} is not a JSON object"));
        assert_eq!(b.skipped, 0);
        // a cut last record followed by log lines is still the partial last record
        let cut = with_cut_last_record_then_logs(&ok_text);
        assert!(read_zcode_events(&cut, true).malformed.is_empty());
        assert!(!read_zcode_events(&cut, false).malformed.is_empty());
    }
}

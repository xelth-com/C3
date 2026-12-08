//! Host markers, the child-environment scrub, coordinator host detection and the
//! `CODEX_CONSULT_COORDINATOR` matcher (wave 27 / 27b). Mirrors `codex-consult-common.ps1`:
//! `$script:HostMarkerNames` / `$script:HostMarkerPrefixes`, `Test-HostMarkerName`,
//! `Get-HostMarkerNames`, `Get-CoordinatorHost`, `ConvertFrom-ReviewerMatcher` /
//! `Resolve-CoordinatorIdentity` and `Format-CoordinatorText`.
//!
//! A reviewer child must never inherit the coordinator's session identity or its messaging
//! socket and token, so these variables are removed from every child the bridge launches. The
//! ledger records only the NAMES removed, never a value.

use crate::ledger::Coordinator;
use crate::roster::RosterEntry;

/// This machine's name, as the records' `host` and the "elsewhere" checks use it
/// (`[Environment]::MachineName` in the plugin): `COMPUTERNAME`, else `HOSTNAME`, else (not on
/// Windows, where `COMPUTERNAME` is always set) the kernel's host name from `/etc/hostname`, since
/// a Linux shell rarely exports `HOSTNAME` and a blank host would make every record look local.
pub fn machine_name() -> String {
    let from_env = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default();
    if !from_env.trim().is_empty() {
        return from_env;
    }
    #[cfg(not(windows))]
    {
        if let Ok(name) = std::fs::read_to_string("/etc/hostname") {
            let name = name.trim();
            if !name.is_empty() {
                return name.to_string();
            }
        }
    }
    from_env
}

/// Coordinator session and runtime state, plus the two names a Z Code session exports under the
/// `CLAUDE_` spelling. Exact names keep operator settings such as `CODEX_HOME`, `KIMI_API_KEY`
/// and `CLAUDE_CODE_USE_BEDROCK` available to children.
pub const HOST_MARKER_NAMES: &[&str] = &[
    "CODEX_SESSION_ID",
    "CODEX_THREAD_ID",
    "CODEX_CI",
    "CODEX_TOOL_CALL_ID",
    "CODEX_SHELL",
    "CODEX_VERSION",
    "CODEX_PERMISSION_PROFILE",
    "CODEX_INTERNAL_ORIGINATOR_OVERRIDE",
    "CODEX_MANAGED_PACKAGE_ROOT",
    "CODEX_APP_TOOLS_PIPE_PATH",
    "CODEX_TASK_WORKSPACE_VERIFYING_IDENTITY",
    "NODE_REPL_TRUSTED_BROWSER_CLIENT_SHA256S",
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "AI_AGENT",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_BRIDGE_SESSION_ID",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_PID",
    "CLAUDE_EFFORT",
    "KIMI_CODE_SESSION_ID",
    "KIMI_CODE_WORKSPACE_ID",
    "QWEN_CODE",
    "MUSE_SESSION_ID",
    "MUSE_THREAD_ID",
    "MUSE_TOOL_USE_ID",
    // (grok host) Grok CLI session identity, plus the names a hook process is given.
    // Exact names only: there is no `GROK_` prefix scrub, so operator settings
    // (`GROK_HOME`, `GROK_PLUGIN_ROOT`, `GROK_PLUGIN_DATA`, `GROK_SANDBOX`,
    // `GROK_AUTH_PATH`, `GROK_AGENT_DASHBOARD`, skill toggles, `XAI_API_KEY`) survive.
    // No IPC environment variable was found; the leader socket is a file.
    "GROK_SESSION_ID",
    "GROK_AGENT",
    "GROK_WORKSPACE_ROOT",
    "GROK_HOOK_EVENT",
    "GROK_HOOK_NAME",
    // (zcode host) Z Code gives every command and hook it starts the same session id and workspace
    // root under the `CLAUDE_` spelling as under `ZCODE_` (a plugin's MCP server: the workspace
    // root only): its session id (`CLAUDE_CODE_SESSION_ID`, already above, and
    // `CLAUDE_SESSION_ID`) and the workspace root (`CLAUDE_PROJECT_DIR`). The `ZCODE_` half is
    // swept by the prefix below; these two are the non-`ZCODE_` markers, so a `claude` reviewer
    // never takes the coordinator's workspace for its own project directory. `CLAUDE_PLUGIN_ROOT`
    // / `CLAUDE_PLUGIN_DATA` stay the operator's.
    "CLAUDE_PROJECT_DIR",
    "CLAUDE_SESSION_ID",
    // (vibe host) A Vibe session sets `VIBE_SESSION=1` on every host command it runs (shell
    // tools, background processes, `!` commands - `VIBE_SESSION_ENV` in its shell helper), and
    // its CLI launcher exports the app-server invocation names to the whole session process
    // tree (read live in a `vibe 3.2.1` session on Windows; names only). Exact names only:
    // there is no `VIBE_` prefix scrub, so `VIBE_HOME`, `VIBE_TOKEN_STORE`, `VIBE_ACTIVE_MODEL`,
    // `VIBE_STRICT_CONFIG` and every other `VIBE_*` config override - and `MISTRAL_API_KEY`,
    // `LOG_LEVEL` - survive.
    "VIBE_SESSION",
    "VIBE_APP_SERVER_BIN",
    "VIBE_APP_SERVER_CMD",
    "VIBE_APP_SERVER_CWD",
    "VIBE_INVOCATION_BIN",
    "VIBE_SETUP_ENTRYPOINT",
    // (mcode host) A MiniMax Code (`mcode`) session exports its tool-broker identity to every
    // process it starts - shell-tool commands and stdio MCP servers alike (audited live in a
    // `mcode 0.8.5` session on Windows; names only): the `__MAVIS_MCODE_TOOLS_*` names its
    // `mcode-tools` launcher writes into the session process environment (plus
    // `__MAVIS_MCODE_TOOLS_EXTRA_HEADERS`, set only for a bedrock lane), the
    // `__MAVIS_RUNTIME_MANAGED` flag a managed child gets, and the `MCODE_*` names its agent
    // runtime derives from them (the broker endpoint and capability file are this host's
    // messaging endpoint and credential path). Exact names only: there is no `MCODE_` or
    // `MAVIS_` prefix scrub, so `MINIMAX_API_KEY`, `MINIMAX_DATA_DIR`, `MAVIS_DATA_DIR`,
    // `MAVIS_REGION`, `MAVIS_BUILD_ENV`, `MCODE_PROVIDER_API_KEY`, `MCODE_API_BASE_URL`,
    // `MCODE_AUTH_BASE_URL`, `MCODE_CLIENT_ID` and `MCODE_SCOPE` survive. A `mcode exec`
    // child runs without any of them (measured: a headless run with every name removed starts
    // its own broker and answers).
    "__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE",
    "__MAVIS_MCODE_TOOLS_BROKER_ENDPOINT",
    "__MAVIS_MCODE_TOOLS_BROKER_CAPABILITY_FILE",
    "__MAVIS_MCODE_TOOLS_CONFIG_DIR",
    "__MAVIS_MCODE_TOOLS_REGION",
    "__MAVIS_MCODE_TOOLS_EXTRA_HEADERS",
    "__MAVIS_RUNTIME_MANAGED",
    "MCODE_AUTH_PROVIDER",
    "MCODE_AUTH_BROKER_ENDPOINT",
    "MCODE_AUTH_BROKER_CAPABILITY_FILE",
    "MCODE_CONFIG_DIR",
    "MCODE_REGION",
    "MCODE_EXTRA_HEADERS",
];

/// The wildcard marker prefixes include Codex's sandbox and browser access context (executor,
/// pipe and identity) and the other hosts' session, language-server, and credential namespaces
/// (`ZCODE_`, `ANTIGRAVITY_`, and `QWEN_CODE_`). Other `AGY_*` names (such as `AGY_ACCOUNT`),
/// `CLAUDE_CODE_*` non-marker settings, and operator API keys (`ALIBABA_API_KEY`, `ZAI_API_KEY`,
/// ...) survive - and with `ZAI_API_KEY` the rest of the Z.ai provider's own configuration
/// (`ZAI_BUSINESS_BASE_URL`, `ZAI_OAUTH_*`): it is the operator's, not a session marker. Muse
/// session identity is scrubbed by the exact `MUSE_SESSION_ID` /
/// `MUSE_THREAD_ID` / `MUSE_TOOL_USE_ID` names above, never the whole `MUSE_` prefix, so
/// `MUSE_RELEASE_INFO`, `META_API_KEY` / `MODEL_API_KEY`, and other operator settings survive;
/// Kimi Code likewise by its two exact `KIMI_CODE_*` names. Grok CLI likewise by the exact
/// `GROK_SESSION_ID` / `GROK_AGENT` / `GROK_WORKSPACE_ROOT` / `GROK_HOOK_EVENT` /
/// `GROK_HOOK_NAME` names above, never a `GROK_` prefix, so `GROK_HOME`, the plugin roots,
/// `GROK_SANDBOX`, `GROK_AUTH_PATH` and `XAI_API_KEY` survive. Mistral Vibe likewise by the
/// exact `VIBE_SESSION` / `VIBE_APP_SERVER_BIN` / `VIBE_APP_SERVER_CMD` / `VIBE_APP_SERVER_CWD`
/// / `VIBE_INVOCATION_BIN` / `VIBE_SETUP_ENTRYPOINT` names above, never a `VIBE_` prefix, so
/// `VIBE_HOME`, `VIBE_TOKEN_STORE`, every `VIBE_*` config override, `MISTRAL_API_KEY` and
/// `LOG_LEVEL` survive. MiniMax Code likewise by the exact `__MAVIS_MCODE_TOOLS_*`,
/// `__MAVIS_RUNTIME_MANAGED` and `MCODE_AUTH_*` / `MCODE_CONFIG_DIR` / `MCODE_REGION` /
/// `MCODE_EXTRA_HEADERS` names above, never a `MCODE_` or `MAVIS_` prefix, so
/// `MINIMAX_API_KEY`, `MINIMAX_DATA_DIR`, `MAVIS_DATA_DIR` and `MCODE_PROVIDER_API_KEY`
/// survive.
pub const HOST_MARKER_PREFIXES: &[&str] = &[
    "CODEX_SANDBOX",
    // The CLI launcher sets one package-manager flag for its own installation.
    "CODEX_MANAGED_BY_",
    "BROWSER_USE_ACCESS_",
    "ZCODE_",
    "ANTIGRAVITY_",
    "QWEN_CODE_",
];

/// The variable C3 sets (to `1`) in the environment of every process it starts: reviewer and worker
/// CLIs (the claude engine's allow-listed environment included), launcher probes and its own
/// detached maintenance pass. A `c3` process that sees it runs INSIDE such a child and keeps its
/// hands off the repository (the SessionStart hook's model repair, `c3 doctor --fix`). C3 never
/// forwards the coordinator's value: it always writes `1`.
pub const C3_CHILD_ENV: &str = "C3_CHILD";

/// `Test-HostMarkerName`: on Windows env names are case-insensitive, so the plugin uppercases the
/// name before an ordinal exact/prefix compare against the (uppercase) lists.
pub fn is_host_marker(name: &str) -> bool {
    let up = if cfg!(windows) {
        name.to_uppercase()
    } else {
        name.to_string()
    };
    HOST_MARKER_NAMES.iter().any(|n| *n == up)
        || HOST_MARKER_PREFIXES.iter().any(|p| up.starts_with(p))
}

/// `Get-HostMarkerNames` over an explicit list of the parent env's variable names: keep the ones
/// that are markers, sort ordinal, dedupe. The result is the ledger `child_env_scrubbed` value —
/// the names present in the parent env, never a value.
pub fn host_marker_names_in(env_names: &[String]) -> Vec<String> {
    let mut hit: Vec<String> = env_names
        .iter()
        .filter(|n| is_host_marker(n))
        .cloned()
        .collect();
    hit.sort();
    hit.dedup();
    hit
}

/// `Get-HostMarkerNames` reading THIS process's environment.
pub fn host_marker_names() -> Vec<String> {
    let names: Vec<String> = std::env::vars_os()
        .filter_map(|(k, _)| k.into_string().ok())
        .collect();
    host_marker_names_in(&names)
}

/// The coordinator host, from an env accessor:
/// 1. `C3_HOST` env, if it is one of `claude-code|antigravity|kimi-code|codex|qwen-code|muse|zcode|grok|vibe|mcode|unknown`.
/// 2. A Z Code marker (`ZCODE_SESSION_ID` or `ZCODE_PROJECT_DIR` non-empty) -> `zcode`.
/// 3. A Grok CLI marker (`GROK_SESSION_ID` or `GROK_AGENT` non-empty) -> `grok`.
/// 4. A Vibe marker (`VIBE_SESSION` non-empty) -> `vibe` (every command a Vibe session runs gets
///    `VIBE_SESSION=1`; the launcher names `VIBE_APP_SERVER_*` / `VIBE_INVOCATION_BIN` are
///    scrubbed but are no hint).
/// 5. A MiniMax Code marker (`__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE` or
///    `__MAVIS_MCODE_TOOLS_BROKER_ENDPOINT` non-empty) -> `mcode` (every process a MiniMax Code
///    session starts - shell-tool commands and stdio MCP servers - carries them; the other
///    `__MAVIS_MCODE_TOOLS_*`, `__MAVIS_RUNTIME_MANAGED` and `MCODE_*` names are scrubbed but
///    are no hint).
/// 6. The Claude Code markers (`CLAUDECODE`, `CLAUDE_CODE_ENTRYPOINT`, or `AI_AGENT=claude-code*`) -> `claude-code`.
/// 7. `ANTIGRAVITY_AGENT` or `ANTIGRAVITY_CONVERSATION_ID` non-empty -> `antigravity`.
/// 8. `KIMI_CODE_SESSION_ID` or `KIMI_CODE_WORKSPACE_ID` non-empty -> `kimi-code`.
/// 9. `CODEX_SESSION_ID` or `CODEX_TOOL_CALL_ID` non-empty -> `codex`.
/// 10. `QWEN_CODE_SESSION_ID` or `QWEN_CODE` non-empty -> `qwen-code`.
/// 11. `MUSE_SESSION_ID` non-empty -> `muse` (the Muse session markers are `MUSE_SESSION_ID` /
///     `MUSE_THREAD_ID` / `MUSE_TOOL_USE_ID`; `MUSE_RELEASE_INFO` and the provider keys
///     `META_API_KEY` / `MODEL_API_KEY` are operator settings, never markers).
/// 12. Otherwise `unknown`.
///
/// A set-but-empty variable is not a hint (PowerShell truthiness).
pub fn coordinator_host_from(get: &dyn Fn(&str) -> Option<String>) -> &'static str {
    if let Some(explicit) = get("C3_HOST") {
        match explicit.as_str() {
            "claude-code" => return "claude-code",
            "antigravity" => return "antigravity",
            "kimi-code" => return "kimi-code",
            "codex" => return "codex",
            "qwen-code" => return "qwen-code",
            "muse" => return "muse",
            "zcode" => return "zcode",
            "grok" => return "grok",
            "vibe" => return "vibe",
            "mcode" => return "mcode",
            "unknown" => return "unknown",
            _ => {}
        }
    }
    let nonempty = |k: &str| get(k).map(|v| !v.is_empty()).unwrap_or(false);
    // (zcode host) Z Code's own markers come BEFORE the other hosts': only Z Code sets them, while
    // `CLAUDECODE` and the `ANTIGRAVITY_*` names can be inherited by a session that runs inside
    // Claude Code or Antigravity - there the innermost host is the coordinator. Two names, because
    // a Z Code plugin's MCP server is given the workspace root (`ZCODE_PROJECT_DIR`) but no session
    // id, while a command or a hook gets both; other `ZCODE_*` names are no hint (a user may set
    // one, such as `ZCODE_HTTP_PROXY`, outside any Z Code session).
    if nonempty("ZCODE_SESSION_ID") || nonempty("ZCODE_PROJECT_DIR") {
        return "zcode";
    }
    // (grok host) After Z Code, before every other host. A Grok session started inside Claude
    // Code, Codex, Kimi, Qwen or Muse inherits those markers; the innermost host is the
    // coordinator. A Grok session started inside Z Code is read as `zcode` unless `C3_HOST=grok`.
    // `GROK_WORKSPACE_ROOT` and the hook names are scrubbed but are not host hints (a hook child
    // is not the coordinator). `GROK_SANDBOX` alone is not a hint.
    if nonempty("GROK_SESSION_ID") || nonempty("GROK_AGENT") {
        return "grok";
    }
    // (vibe host) After Z Code and Grok, before every other host: a Vibe session started inside
    // another host inherits that host's markers, and the innermost host is the coordinator.
    // `VIBE_SESSION` is the one marker every command a Vibe session runs carries (shell tools,
    // background processes, `!` commands); the launcher's `VIBE_APP_SERVER_*` names are
    // scrubbed too but are no hint, and no `VIBE_` prefix exists.
    if nonempty("VIBE_SESSION") {
        return "vibe";
    }
    // (mcode host) After Z Code, Grok and Vibe, before every other host: a MiniMax Code session
    // started inside another host inherits that host's markers, and the innermost host is the
    // coordinator. `__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE` and
    // `__MAVIS_MCODE_TOOLS_BROKER_ENDPOINT` are the two names its `mcode-tools` launcher always
    // writes into the session process environment, so every process the session starts - shell-tool
    // commands and stdio MCP servers alike - carries them (measured live). The other
    // `__MAVIS_MCODE_TOOLS_*`, `__MAVIS_RUNTIME_MANAGED` and `MCODE_*` names are scrubbed but are
    // no hint, and no `MCODE_` / `MAVIS_` prefix exists.
    if nonempty("__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE")
        || nonempty("__MAVIS_MCODE_TOOLS_BROKER_ENDPOINT")
    {
        return "mcode";
    }
    let ai = get("AI_AGENT").unwrap_or_default();
    if nonempty("CLAUDECODE")
        || nonempty("CLAUDE_CODE_ENTRYPOINT")
        || ai.to_lowercase().starts_with("claude-code")
    {
        return "claude-code";
    }
    if nonempty("ANTIGRAVITY_AGENT") || nonempty("ANTIGRAVITY_CONVERSATION_ID") {
        return "antigravity";
    }
    if nonempty("KIMI_CODE_SESSION_ID") || nonempty("KIMI_CODE_WORKSPACE_ID") {
        return "kimi-code";
    }
    if nonempty("CODEX_SESSION_ID") || nonempty("CODEX_TOOL_CALL_ID") {
        return "codex";
    }
    if nonempty("QWEN_CODE_SESSION_ID") || nonempty("QWEN_CODE") {
        return "qwen-code";
    }
    if nonempty("MUSE_SESSION_ID") {
        return "muse";
    }
    "unknown"
}

/// `Get-CoordinatorHost` reading THIS process's environment.
pub fn coordinator_host() -> &'static str {
    coordinator_host_from(&|k| std::env::var(k).ok())
}

/// A parsed `CODEX_CONSULT_COORDINATOR` value (`ConvertFrom-ReviewerMatcher`): the provider, the
/// model (`None` = every model of the provider) and the engine (`None` = any engine).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CoordinatorMatch {
    pub provider: Option<String>,
    pub model: Option<String>,
    pub engine: Option<String>,
    /// (wave 27c, D11) `Some(true)` when the value resolves to a seated reviewer, `Some(false)`
    /// when it parses but no roster entry can match it (a coordinator outside the roster — said,
    /// not refused); `None` when there is no roster to check against.
    pub in_roster: Option<bool>,
    /// (wave 27c, D12) `Some("#n")` when the value is a roster position that names no seat here:
    /// not a refusal — the run goes on with a warning, the coordinator recorded `unresolved`.
    pub unresolved: Option<String>,
}

/// `Get-CodexConfigDefaults` (wave 27c, D9): the provider and the model the bridge would run with -
/// the Codex config's top-level `model_provider` (else `openai`) and its top-level `model` (`""`
/// when none). A model-less codex roster entry and a bare label of the default provider resolve to
/// them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodexDefaults {
    pub provider: String,
    pub model: String,
}

impl Default for CodexDefaults {
    fn default() -> Self {
        CodexDefaults {
            provider: "openai".to_string(),
            model: String::new(),
        }
    }
}

/// [`CodexDefaults`] of a read Codex config (`Read-CodexConfigSubset`): a setting counts only when
/// the file and its top level parsed and the value is a non-empty plain string.
pub fn codex_config_defaults(config: &crate::config::CodexConfig) -> CodexDefaults {
    let mut d = CodexDefaults::default();
    if !(config.exists && config.ok) {
        return d;
    }
    let Some(top) = config.top().filter(|t| t.ok) else {
        return d;
    };
    let p = crate::config::get_toml_string(Some(top), "model_provider");
    if p.present && p.reason.is_empty() && !p.value.is_empty() {
        d.provider = p.value;
    }
    let m = crate::config::get_toml_string(Some(top), "model");
    if m.present && m.reason.is_empty() && !m.value.is_empty() {
        d.model = m.value;
    }
    d
}

/// The resolution half of `Resolve-CoordinatorIdentity` for a `CODEX_CONSULT_COORDINATOR` value
/// (`ConvertFrom-ReviewerMatcher`'s grammar: a `#<n>` roster position, a `<provider> :: <model>`
/// lineage, or a bare provider label, either with an optional ` [<engine>]` suffix) - THE one
/// coordinator resolver of the consultation's ledger record and of a rating's actor (F09-6). A
/// RESOLVED triple, through the same rules as a seated reviewer:
///
/// - `#n`: that entry's provider, its model - else, for a codex entry, the model the bridge would
///   run (`defaults.model`) - and its engine; a position naming no seat here is no refusal
///   (`unresolved`);
/// - a lineage: the model as given (a Claude id's `[1m]` suffix stripped); without an engine, its
///   first roster entry's engine, else codex;
/// - a bare label: the model of its roster entries when they name ONE model (a model-less codex
///   entry counting as `defaults.model`) and one engine; several models (or an entry without one)
///   leave the model unnamed; a label no entry carries is - for the config's own provider
///   (`defaults.provider`, ordinal) with a configured model and no other engine - that model on
///   codex.
///
/// (F14-2) "Ordinal" is the plugin's `-ceq`: the provider - against a roster entry's and against
/// `defaults.provider` - and a named model compare CASE-SENSITIVELY (`OpenAI` is not `openai`, as
/// in the roster's `-Require` matcher, `crate::roster::resolve_reviewer_matcher`); an engine
/// compares case-insensitively (`-eq`).
///
/// `roster` is `None` when there is no reviewer roster (then `in_roster` stays unknown). `Err`
/// carries the plugin's exact `<why>` (the caller wraps it, [`coordinator_refusal`]).
pub fn resolve_coordinator_match(
    value: &str,
    roster: Option<&[RosterEntry]>,
    defaults: &CodexDefaults,
) -> Result<CoordinatorMatch, String> {
    let t = value.trim();
    if t.is_empty() {
        return Err("an empty value".to_string());
    }
    // (wave 27c, D10) the grammar of a reviewer matcher is parsed by ONE function that the roster
    // validator shares (`c3_core::roster::parse_reviewer_matcher_grammar`).
    let mut g = crate::roster::parse_reviewer_matcher_grammar(t)?;
    // (wave 29, item 9) a coordinator's Claude model id may carry the 1M-context suffix: stripped
    if let Some(m) = g.model.as_mut() {
        let lower = m.to_ascii_lowercase();
        if lower.starts_with("claude-") && lower.ends_with("[1m]") {
            m.truncate(m.len() - "[1m]".len());
        }
    }
    // (wave 27c, D10 / F30-9) only a value that cannot be PARSED is refused: the grammar above,
    // then the shared character rule (`Get-IdentityStringProblem`) on the provider and the model.
    if g.position.is_none() {
        let p = g.provider.clone().unwrap_or_default();
        if let Some(why) = crate::roster::identity_string_problem(&p) {
            return Err(format!("the provider '{p}' {why}"));
        }
        if let Some(m) = &g.model {
            if let Some(why) = crate::roster::identity_string_problem(m) {
                return Err(format!("the model '{m}' {why}"));
            }
        }
    }
    let model_of = |e: &RosterEntry| -> String {
        if !e.model.is_empty() {
            e.model.clone()
        } else if e.engine.is_empty() || e.engine.eq_ignore_ascii_case("codex") {
            defaults.model.clone()
        } else {
            String::new()
        }
    };
    let engine_of = |e: &RosterEntry| -> String {
        if e.engine.is_empty() {
            "codex".to_string()
        } else {
            e.engine.clone()
        }
    };
    if let Some(pos) = g.position {
        // (wave 27c, D12) naming no seat here is NOT a refusal
        return Ok(match roster {
            None => CoordinatorMatch {
                unresolved: Some(format!("#{pos}")),
                ..Default::default()
            },
            // (ext.c3.inactive) an inactive entry is invisible here too: a position naming one
            // resolves as "names no seat", not as the inactive reviewer.
            Some(entries) => match entries
                .iter()
                .find(|e| e.position as i64 == pos && !e.inactive)
            {
                Some(e) => {
                    let m = model_of(e);
                    CoordinatorMatch {
                        provider: Some(e.provider.clone()),
                        model: (!m.is_empty()).then_some(m),
                        engine: Some(engine_of(e)),
                        in_roster: Some(true),
                        unresolved: None,
                    }
                }
                None => CoordinatorMatch {
                    unresolved: Some(format!("#{pos}")),
                    in_roster: Some(false),
                    ..Default::default()
                },
            },
        });
    }
    let provider = g.provider.unwrap_or_default();
    // `Test-ReviewerMatch`: the provider and the model (when named) ordinal (`-ceq`, case-
    // sensitive), the engine when named (`-eq`, case-insensitive) - F14-2
    let hits: Vec<&RosterEntry> = roster
        .unwrap_or(&[])
        .iter()
        .filter(|e| {
            !e.inactive
                && e.provider == provider
                && g.model.as_ref().is_none_or(|m| &e.model == m)
                && g.engine
                    .as_ref()
                    .is_none_or(|en| engine_of(e).eq_ignore_ascii_case(en))
        })
        .collect();
    let mut model = g.model.clone();
    let mut engine = g.engine.clone();
    if g.model.is_some() {
        if engine.is_none() {
            engine = Some(
                hits.first()
                    .map(|e| engine_of(e))
                    .unwrap_or_else(|| "codex".to_string()),
            );
        }
    } else if !hits.is_empty() {
        let mut models: Vec<String> = Vec::new();
        let mut engines: Vec<String> = Vec::new();
        for e in &hits {
            let m = model_of(e);
            if !m.is_empty() && !models.contains(&m) {
                models.push(m);
            }
            let en = engine_of(e);
            if !engines.contains(&en) {
                engines.push(en);
            }
        }
        let every_entry_names_one = hits.iter().all(|e| !model_of(e).is_empty());
        if models.len() == 1 && engines.len() == 1 && every_entry_names_one {
            model = models.pop();
            engine = engines.pop();
        }
    } else if provider == defaults.provider
        && !defaults.model.is_empty()
        && engine
            .as_deref()
            .is_none_or(|e| e.eq_ignore_ascii_case("codex"))
    {
        model = Some(defaults.model.clone());
        engine = Some("codex".to_string());
    }
    // (wave 27c, D11) a coordinator no roster entry matches is SAID (`in_roster: false`), not
    // refused; a run with no roster leaves `in_roster` unknown.
    Ok(CoordinatorMatch {
        provider: Some(provider),
        model,
        engine,
        in_roster: roster.map(|_| !hits.is_empty()),
        unresolved: None,
    })
}

/// `Resolve-CoordinatorIdentity`: the ledger `coordinator` record of a `CODEX_CONSULT_COORDINATOR`
/// value (empty: the host hint alone - [`build_coordinator`] with no identity) resolved by
/// [`resolve_coordinator_match`]; `Err` the full refusal ([`coordinator_refusal`]) of a value that
/// does not parse. The consultation's coordinator and a rating's actor both come from here.
pub fn resolve_coordinator_identity(
    value: &str,
    roster: Option<&[RosterEntry]>,
    defaults: &CodexDefaults,
    host: &str,
) -> Result<Coordinator, String> {
    let t = value.trim();
    if t.is_empty() {
        return Ok(build_coordinator(host, None));
    }
    let m = resolve_coordinator_match(t, roster, defaults)
        .map_err(|why| coordinator_refusal(t, &why))?;
    Ok(build_coordinator(host, Some(&m)))
}

/// Wrap a `resolve_coordinator_match` `<why>` into the plugin's full refusal (`Stop-WithError`
/// text, exit 1). `value` is the trimmed `CODEX_CONSULT_COORDINATOR` value.
pub fn coordinator_refusal(value: &str, why: &str) -> String {
    format!(
        "CODEX_CONSULT_COORDINATOR='{value}' cannot be used: {why} - give '<provider> :: <model>' (optionally ' [<engine>]'), a roster position '#<n>' or a provider label; nothing was started."
    )
}

/// Build the ledger `coordinator` record (`Resolve-CoordinatorIdentity`). `matched` is `Some` when
/// `CODEX_CONSULT_COORDINATOR` was set and parsed (source `explicit`); `None` means no value —
/// then `source` is `inferred` when the host is known, else `none`.
pub fn build_coordinator(host: &str, matched: Option<&CoordinatorMatch>) -> Coordinator {
    // (wave 6) `host_by` (`Get-CoordinatorHostHint`'s By): C3 infers its host from the markers
    // only (no install-path hint), so `markers` for a known host, else `none`.
    let host_by = Some(if host == "unknown" { "none" } else { "markers" }.to_string());
    match matched {
        Some(m) => Coordinator {
            provider: m.provider.clone(),
            model: m.model.clone(),
            engine: m.engine.clone(),
            host: host.to_string(),
            host_by,
            source: "explicit".to_string(),
            // (wave 27c, D11/D12) recorded after `source`: `in_roster: false` for a coordinator no
            // reviewer can match, `unresolved: "#n"` for a position naming no seat here.
            in_roster: m.in_roster,
            unresolved: m.unresolved.clone(),
            extra: Default::default(),
        },
        None => Coordinator {
            provider: None,
            model: None,
            engine: None,
            host: host.to_string(),
            host_by,
            source: if host == "unknown" {
                "none"
            } else {
                "inferred"
            }
            .to_string(),
            in_roster: None,
            unresolved: None,
            extra: Default::default(),
        },
    }
}

/// The coordinator's identity as `Format-CoordinatorText` shows it: `<provider> :: <model>` (+
/// ` [<engine>]` when the engine is not codex), `<provider> (model not named)`, a `#n` that names
/// no seat here (`#n (names no roster position here)`), or the no-identity note.
fn coordinator_lineage(c: &Coordinator) -> String {
    if let Some(un) = c.unresolved.as_deref().filter(|u| !u.is_empty()) {
        return format!("{un} (names no roster position here)");
    }
    match &c.provider {
        None => "(no identity given - CODEX_CONSULT_COORDINATOR is not set)".to_string(),
        Some(p) => {
            let mut s = match &c.model {
                Some(m) => format!("{p} :: {m}"),
                None => format!("{p} (model not named)"),
            };
            if let Some(e) = c
                .engine
                .as_deref()
                .filter(|e| !e.eq_ignore_ascii_case("codex"))
            {
                s.push_str(&format!(" [{e}]"));
            }
            s
        }
    }
}

/// `Format-CoordinatorId`: the coordinator's identity alone, as the console line of D11 names it -
/// `<provider> :: <model>` or `<provider>`, ` [<engine>]` when the engine is not codex.
pub fn format_coordinator_id(c: &Coordinator) -> String {
    let p = c.provider.clone().unwrap_or_default();
    let mut who = match c.model.as_deref().filter(|m| !m.is_empty()) {
        Some(m) => format!("{p} :: {m}"),
        None => p,
    };
    if let Some(e) = c
        .engine
        .as_deref()
        .filter(|e| !e.eq_ignore_ascii_case("codex"))
    {
        who.push_str(&format!(" [{e}]"));
    }
    who
}

/// `Format-CoordinatorText`: the dry-run `coordinator :` value -
/// `<identity>; host <host> (inferred, a hint); source <source>`, and (wave 27c, D11) ` (not in
/// the roster - no reviewer can match it)` for a coordinator no reviewer can match.
pub fn format_coordinator_text(c: &Coordinator) -> String {
    let mut text = format!(
        "{}; host {} ({}); source {}",
        coordinator_lineage(c),
        c.host,
        if c.host_by.as_deref() == Some("path") {
            "inferred from the install path, a hint"
        } else {
            "inferred, a hint"
        },
        c.source
    );
    if c.in_roster == Some(false) && c.unresolved.as_deref().is_none_or(|u| u.is_empty()) {
        text.push_str(" (not in the roster - no reviewer can match it)");
    }
    text
}

/// [`coordinator_reviewer_warning`] with the reviewer's roster `auth` (0.6.0, wave 29, item 9): a
/// reviewer of the claude engine (auth subscription or api-key) - the ENGINE fixes the vendor: the
/// coordinator's provider is compared with `anthropic` (any case) whatever the roster's label, its
/// engine may be unnamed / codex or claude, and the models after normalising
/// ([`crate::claude::model_match`]: `[1m]` stripped, an alias equal to any id of its family).
/// (wave 29b, E5) An endpoint entry is compared as a codex entry is (its label and its model).
pub fn coordinator_reviewer_warning_auth(
    c: &Coordinator,
    reviewer_provider: &str,
    reviewer_model: &str,
    reviewer_engine: &str,
    reviewer_lineage: &str,
    auth: &str,
) -> Option<String> {
    if reviewer_engine == "claude" && auth != "endpoint" {
        if c.source != "explicit" {
            return None;
        }
        let p = c.provider.as_deref()?;
        if !p.eq_ignore_ascii_case("anthropic") {
            return None;
        }
        if let Some(e) = &c.engine {
            if !e.is_empty()
                && !e.eq_ignore_ascii_case("codex")
                && !e.eq_ignore_ascii_case("claude")
            {
                return None;
            }
        }
        return match &c.model {
            Some(m) if crate::claude::model_match(m, reviewer_model, false) => Some(format!(
                "coordinator: {reviewer_lineage} is the coordinator's own model (CODEX_CONSULT_COORDINATOR) - a second opinion from the coordinator's own model, not an independent one"
            )),
            Some(_) => None,
            None => Some(format!(
                "coordinator: {reviewer_lineage} is a reviewer from the coordinator's own provider (model not named) (CODEX_CONSULT_COORDINATOR) - CODEX_CONSULT_COORDINATOR named the provider but not the model"
            )),
        };
    }
    coordinator_reviewer_warning(
        c,
        reviewer_provider,
        reviewer_model,
        reviewer_engine,
        reviewer_lineage,
    )
}

/// `Get-CoordinatorMatch` (the kind only): `own`, `provider` or `""` for a seated reviewer with
/// its roster `auth` - the claude rule of [`coordinator_reviewer_warning_auth`], else the generic
/// rule of [`coordinator_reviewer_warning`].
pub fn coordinator_match_kind_auth(
    c: &Coordinator,
    reviewer_provider: &str,
    reviewer_model: &str,
    reviewer_engine: &str,
    auth: &str,
) -> &'static str {
    match coordinator_reviewer_warning_auth(
        c,
        reviewer_provider,
        reviewer_model,
        reviewer_engine,
        "",
        auth,
    ) {
        Some(w) if w.contains("is the coordinator's own model") => "own",
        Some(_) => "provider",
        None => "",
    }
}

/// `Format-CoordinatorWarning`: the "the reviewer is the coordinator's own model" warning body
/// (without the `coordinator: ` prefix conventions of the caller), or `None` when the coordinator
/// is not an explicit reviewer identity that matches the reviewer being consulted.
pub fn coordinator_reviewer_warning(
    c: &Coordinator,
    reviewer_provider: &str,
    reviewer_model: &str,
    reviewer_engine: &str,
    reviewer_lineage: &str,
) -> Option<String> {
    if c.source != "explicit" {
        return None;
    }
    let p = c.provider.as_deref()?;
    if p != reviewer_provider {
        return None;
    }
    if let Some(e) = &c.engine {
        if e != reviewer_engine {
            return None;
        }
    }
    // (wave 27c, D9) "own model" is said only when provider, model AND engine are equal. A bare
    // provider label without a resolvable model gives the WEAKER warning — the reviewer comes from
    // the coordinator's own provider, but which model the coordinator ran was not named.
    match &c.model {
        Some(m) if m == reviewer_model => Some(format!(
            "coordinator: {reviewer_lineage} is the coordinator's own model (CODEX_CONSULT_COORDINATOR) - a second opinion from the coordinator's own model, not an independent one"
        )),
        Some(_) => None,
        None => Some(format!(
            "coordinator: {reviewer_lineage} is a reviewer from the coordinator's own provider (model not named) (CODEX_CONSULT_COORDINATOR) - CODEX_CONSULT_COORDINATOR named the provider but not the model"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The resolver with the bare defaults (`openai`, no configured model).
    fn parse(value: &str, roster: Option<&[RosterEntry]>) -> Result<CoordinatorMatch, String> {
        resolve_coordinator_match(value, roster, &CodexDefaults::default())
    }

    #[test]
    fn host_detection_order() {
        // 1. Explicit C3_HOST override, even if markers disagree.
        for h in [
            "claude-code",
            "antigravity",
            "kimi-code",
            "codex",
            "qwen-code",
            "muse",
            "zcode",
            "grok",
            "vibe",
            "mcode",
            "unknown",
        ] {
            let env = |k: &str| match k {
                "C3_HOST" => Some(h.to_string()),
                "CLAUDECODE" => Some("1".to_string()),
                _ => None,
            };
            assert_eq!(coordinator_host_from(&env), h);
        }
        // Invalid or empty C3_HOST falls through to markers.
        let invalid_override = |k: &str| match k {
            "C3_HOST" => Some("bogus".to_string()),
            "KIMI_CODE_SESSION_ID" => Some("session-1".to_string()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&invalid_override), "kimi-code");
        let empty_override = |k: &str| match k {
            "C3_HOST" => Some(String::new()),
            "KIMI_CODE_WORKSPACE_ID" => Some("workspace-1".to_string()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&empty_override), "kimi-code");
        // `C3_HOST` is matched as written: another case or spelling is no override.
        let cased = |k: &str| (k == "C3_HOST").then(|| "ZCode".to_string());
        assert_eq!(coordinator_host_from(&cased), "unknown");

        // 2. (zcode host) A Z Code marker: the session id, or the workspace root alone (what a
        // Z Code plugin's MCP server is given) -> zcode.
        let zcode_id = |k: &str| (k == "ZCODE_SESSION_ID").then(|| "z".to_string());
        assert_eq!(coordinator_host_from(&zcode_id), "zcode");
        let zcode_dir = |k: &str| (k == "ZCODE_PROJECT_DIR").then(|| "C:\\w".to_string());
        assert_eq!(coordinator_host_from(&zcode_dir), "zcode");
        // Empty Z Code markers do not match; another `ZCODE_` name alone is no hint (a user may
        // set one outside any Z Code session), nor is the `CLAUDE_` spelling alone.
        let empty_zcode = |k: &str| match k {
            "ZCODE_SESSION_ID" | "ZCODE_PROJECT_DIR" => Some(String::new()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&empty_zcode), "unknown");
        let other_zcode = |k: &str| (k == "ZCODE_HTTP_PROXY").then(|| "h:1".to_string());
        assert_eq!(coordinator_host_from(&other_zcode), "unknown");
        let claude_spelling = |k: &str| match k {
            "CLAUDE_PROJECT_DIR" | "CLAUDE_SESSION_ID" | "CLAUDE_CODE_SESSION_ID" => {
                Some("x".to_string())
            }
            _ => None,
        };
        assert_eq!(coordinator_host_from(&claude_spelling), "unknown");
        // Z Code wins over every other host's markers: those can be inherited by a session
        // running inside them, and the innermost host is the coordinator.
        let inherited = |k: &str| match k {
            "CLAUDECODE"
            | "ANTIGRAVITY_AGENT"
            | "KIMI_CODE_SESSION_ID"
            | "CODEX_SESSION_ID"
            | "QWEN_CODE_SESSION_ID"
            | "MUSE_SESSION_ID"
            | "GROK_SESSION_ID" => Some("1".to_string()),
            "ZCODE_SESSION_ID" => Some("z".to_string()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&inherited), "zcode");
        // (vibe host) the same inherited set (minus Z Code's and Grok's, which win) plus
        // `VIBE_SESSION` -> vibe: a Vibe session started inside another host is read as vibe
        // (the innermost host is the coordinator).
        let inherited_vibe = |k: &str| match k {
            "CLAUDECODE"
            | "ANTIGRAVITY_AGENT"
            | "KIMI_CODE_SESSION_ID"
            | "CODEX_SESSION_ID"
            | "QWEN_CODE_SESSION_ID"
            | "MUSE_SESSION_ID"
            | "VIBE_SESSION" => Some("1".to_string()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&inherited_vibe), "vibe");
        // ... and `C3_HOST` still wins over a Z Code marker, both ways.
        let host_unknown = |k: &str| match k {
            "C3_HOST" => Some("unknown".to_string()),
            "ZCODE_SESSION_ID" => Some("z".to_string()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&host_unknown), "unknown");
        let host_zcode = |k: &str| (k == "C3_HOST").then(|| "zcode".to_string());
        assert_eq!(coordinator_host_from(&host_zcode), "zcode");

        // 3. Grok markers win over every later host. Empty values, the hook/workspace names
        // and operator settings are not hints.
        let grok_id = |k: &str| (k == "GROK_SESSION_ID").then(|| "g".to_string());
        assert_eq!(coordinator_host_from(&grok_id), "grok");
        let grok_agent = |k: &str| (k == "GROK_AGENT").then(|| "1".to_string());
        assert_eq!(coordinator_host_from(&grok_agent), "grok");
        let grok_over = |k: &str| match k {
            "CLAUDECODE"
            | "ANTIGRAVITY_AGENT"
            | "KIMI_CODE_SESSION_ID"
            | "CODEX_SESSION_ID"
            | "QWEN_CODE_SESSION_ID"
            | "MUSE_SESSION_ID"
            | "GROK_SESSION_ID" => Some("1".to_string()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&grok_over), "grok");
        let empty_grok = |k: &str| match k {
            "GROK_SESSION_ID" | "GROK_AGENT" => Some(String::new()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&empty_grok), "unknown");
        let not_hints = |k: &str| match k {
            "GROK_WORKSPACE_ROOT"
            | "GROK_HOOK_EVENT"
            | "GROK_HOOK_NAME"
            | "GROK_SANDBOX"
            | "GROK_PLUGIN_ROOT"
            | "GROK_HOME"
            | "XAI_API_KEY" => Some("x".to_string()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&not_hints), "unknown");

        // 3b. (vibe host) `VIBE_SESSION` non-empty -> vibe, after Z Code and Grok, before every
        // later host. Empty values, the launcher's `VIBE_APP_SERVER_*` names, and the operator's
        // `VIBE_*` config names are not hints.
        let vibe_session = |k: &str| (k == "VIBE_SESSION").then(|| "1".to_string());
        assert_eq!(coordinator_host_from(&vibe_session), "vibe");
        let vibe_over = |k: &str| match k {
            "CLAUDECODE"
            | "ANTIGRAVITY_AGENT"
            | "KIMI_CODE_SESSION_ID"
            | "CODEX_SESSION_ID"
            | "QWEN_CODE_SESSION_ID"
            | "MUSE_SESSION_ID"
            | "VIBE_SESSION" => Some("1".to_string()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&vibe_over), "vibe");
        // Z Code and Grok markers still win over Vibe's (they are checked first).
        let vibe_behind_zcode = |k: &str| match k {
            "ZCODE_SESSION_ID" => Some("z".to_string()),
            "VIBE_SESSION" => Some("1".to_string()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&vibe_behind_zcode), "zcode");
        let vibe_behind_grok = |k: &str| match k {
            "GROK_SESSION_ID" => Some("g".to_string()),
            "VIBE_SESSION" => Some("1".to_string()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&vibe_behind_grok), "grok");
        let empty_vibe = |k: &str| (k == "VIBE_SESSION").then(String::new);
        assert_eq!(coordinator_host_from(&empty_vibe), "unknown");
        let vibe_not_hints = |k: &str| match k {
            "VIBE_APP_SERVER_BIN"
            | "VIBE_APP_SERVER_CMD"
            | "VIBE_APP_SERVER_CWD"
            | "VIBE_INVOCATION_BIN"
            | "VIBE_SETUP_ENTRYPOINT"
            | "VIBE_HOME"
            | "VIBE_TOKEN_STORE"
            | "VIBE_ACTIVE_MODEL"
            | "MISTRAL_API_KEY" => Some("x".to_string()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&vibe_not_hints), "unknown");

        // 3c. (mcode host) a MiniMax Code tool-broker marker -> mcode, after Z Code, Grok and
        // Vibe, before every later host. Empty values, the other broker names and the operator's
        // `MCODE_*` / `MAVIS_*` settings are not hints.
        let mcode_runtime = |k: &str| {
            (k == "__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE").then(|| "node.exe".to_string())
        };
        assert_eq!(coordinator_host_from(&mcode_runtime), "mcode");
        let mcode_broker = |k: &str| {
            (k == "__MAVIS_MCODE_TOOLS_BROKER_ENDPOINT").then(|| "http://127.0.0.1:1".to_string())
        };
        assert_eq!(coordinator_host_from(&mcode_broker), "mcode");
        let mcode_over = |k: &str| match k {
            "CLAUDECODE"
            | "ANTIGRAVITY_AGENT"
            | "KIMI_CODE_SESSION_ID"
            | "CODEX_SESSION_ID"
            | "QWEN_CODE_SESSION_ID"
            | "MUSE_SESSION_ID"
            | "__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE" => Some("1".to_string()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&mcode_over), "mcode");
        // Z Code, Grok and Vibe markers still win over MiniMax Code's (they are checked first).
        let mcode_behind_zcode = |k: &str| match k {
            "ZCODE_SESSION_ID" => Some("z".to_string()),
            "__MAVIS_MCODE_TOOLS_BROKER_ENDPOINT" => Some("e".to_string()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&mcode_behind_zcode), "zcode");
        let mcode_behind_grok = |k: &str| match k {
            "GROK_SESSION_ID" => Some("g".to_string()),
            "__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE" => Some("e".to_string()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&mcode_behind_grok), "grok");
        let mcode_behind_vibe = |k: &str| match k {
            "VIBE_SESSION" => Some("1".to_string()),
            "__MAVIS_MCODE_TOOLS_BROKER_ENDPOINT" => Some("e".to_string()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&mcode_behind_vibe), "vibe");
        let empty_mcode = |k: &str| {
            matches!(
                k,
                "__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE" | "__MAVIS_MCODE_TOOLS_BROKER_ENDPOINT"
            )
            .then(String::new)
        };
        assert_eq!(coordinator_host_from(&empty_mcode), "unknown");
        let mcode_not_hints = |k: &str| match k {
            "__MAVIS_MCODE_TOOLS_CONFIG_DIR"
            | "__MAVIS_MCODE_TOOLS_REGION"
            | "__MAVIS_MCODE_TOOLS_BROKER_CAPABILITY_FILE"
            | "__MAVIS_MCODE_TOOLS_EXTRA_HEADERS"
            | "__MAVIS_RUNTIME_MANAGED"
            | "MCODE_AUTH_PROVIDER"
            | "MCODE_AUTH_BROKER_ENDPOINT"
            | "MCODE_CONFIG_DIR"
            | "MCODE_REGION"
            | "MCODE_PROVIDER_API_KEY"
            | "MINIMAX_API_KEY"
            | "MINIMAX_DATA_DIR"
            | "MAVIS_DATA_DIR"
            | "MAVIS_REGION" => Some("x".to_string()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&mcode_not_hints), "unknown");

        // 4. Claude Code markers (win over every later host's markers).
        let cc1 = |k: &str| match k {
            "CLAUDECODE" | "ANTIGRAVITY_AGENT" | "KIMI_CODE_SESSION_ID" | "CODEX_SESSION_ID" => {
                Some("1".to_string())
            }
            _ => None,
        };
        assert_eq!(coordinator_host_from(&cc1), "claude-code");
        let cc2 = |k: &str| (k == "AI_AGENT").then(|| "claude-code/1".to_string());
        assert_eq!(coordinator_host_from(&cc2), "claude-code");
        let cc3 = |k: &str| (k == "CLAUDE_CODE_ENTRYPOINT").then(|| "cli".to_string());
        assert_eq!(coordinator_host_from(&cc3), "claude-code");

        // 4. Antigravity markers (win over Kimi Code and Codex markers).
        let agy1 = |k: &str| match k {
            "ANTIGRAVITY_AGENT" | "KIMI_CODE_SESSION_ID" | "CODEX_SESSION_ID" => {
                Some("1".to_string())
            }
            _ => None,
        };
        assert_eq!(coordinator_host_from(&agy1), "antigravity");
        let agy2 = |k: &str| (k == "ANTIGRAVITY_CONVERSATION_ID").then(|| "conv-1".to_string());
        assert_eq!(coordinator_host_from(&agy2), "antigravity");
        // Empty Antigravity markers do not match.
        let empty_agy = |k: &str| (k == "ANTIGRAVITY_AGENT").then(String::new);
        assert_eq!(coordinator_host_from(&empty_agy), "unknown");

        // 5. Either Kimi Code marker is sufficient; Kimi Code wins over Codex.
        let kimi_session = |k: &str| match k {
            "KIMI_CODE_SESSION_ID" | "CODEX_SESSION_ID" => Some("session-1".to_string()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&kimi_session), "kimi-code");
        let kimi_workspace =
            |k: &str| (k == "KIMI_CODE_WORKSPACE_ID").then(|| "workspace-1".to_string());
        assert_eq!(coordinator_host_from(&kimi_workspace), "kimi-code");
        let empty_kimi = |k: &str| {
            matches!(k, "KIMI_CODE_SESSION_ID" | "KIMI_CODE_WORKSPACE_ID").then(String::new)
        };
        assert_eq!(coordinator_host_from(&empty_kimi), "unknown");

        // 6. A Codex session or tool call identifies the host. A thread id alone stays unknown.
        let codex = |k: &str| (k == "CODEX_SESSION_ID").then(|| "s1".to_string());
        assert_eq!(coordinator_host_from(&codex), "codex");
        let call = |k: &str| (k == "CODEX_TOOL_CALL_ID").then(|| "call-1".to_string());
        assert_eq!(coordinator_host_from(&call), "codex");
        let empty_call = |k: &str| (k == "CODEX_TOOL_CALL_ID").then(String::new);
        assert_eq!(coordinator_host_from(&empty_call), "unknown");
        let codex_thread = |k: &str| (k == "CODEX_THREAD_ID").then(|| "t".to_string());
        assert_eq!(coordinator_host_from(&codex_thread), "unknown");
        // 7. Qwen Code markers (the live session sets both); the earlier hosts win over them.
        let qwen1 = |k: &str| (k == "QWEN_CODE_SESSION_ID").then(|| "s1".to_string());
        assert_eq!(coordinator_host_from(&qwen1), "qwen-code");
        let qwen2 = |k: &str| (k == "QWEN_CODE").then(|| "1".to_string());
        assert_eq!(coordinator_host_from(&qwen2), "qwen-code");
        let qwen_behind_codex = |k: &str| match k {
            "CODEX_SESSION_ID" | "QWEN_CODE_SESSION_ID" => Some("1".to_string()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&qwen_behind_codex), "codex");
        let qwen_behind_claude = |k: &str| match k {
            "CLAUDECODE" | "QWEN_CODE" => Some("1".to_string()),
            _ => None,
        };
        assert_eq!(coordinator_host_from(&qwen_behind_claude), "claude-code");
        // Empty Qwen markers do not match.
        let empty_qwen = |k: &str| (k == "QWEN_CODE_SESSION_ID").then(String::new);
        assert_eq!(coordinator_host_from(&empty_qwen), "unknown");
        // 8. MUSE_SESSION_ID non-empty -> muse; thread/tool ids alone and empty values stay unknown.
        let muse = |k: &str| (k == "MUSE_SESSION_ID").then(|| "m1".to_string());
        assert_eq!(coordinator_host_from(&muse), "muse");
        let muse_thread = |k: &str| (k == "MUSE_THREAD_ID").then(|| "t".to_string());
        assert_eq!(coordinator_host_from(&muse_thread), "unknown");
        let empty_muse = |k: &str| (k == "MUSE_SESSION_ID").then(String::new);
        assert_eq!(coordinator_host_from(&empty_muse), "unknown");
        let none = |_: &str| None;
        assert_eq!(coordinator_host_from(&none), "unknown");
        // every host this module can name is recorded as a known host (`host_by: markers`), never
        // the way `unknown` is
        for h in [
            "claude-code",
            "antigravity",
            "kimi-code",
            "codex",
            "qwen-code",
            "muse",
            "zcode",
            "grok",
            "vibe",
            "mcode",
        ] {
            assert_eq!(
                build_coordinator(h, None).host_by.as_deref(),
                Some("markers"),
                "{h}"
            );
            assert_eq!(build_coordinator(h, None).source, "inferred", "{h}");
        }
        assert_eq!(
            build_coordinator("unknown", None).host_by.as_deref(),
            Some("none")
        );
    }

    #[test]
    fn markers_and_kept() {
        assert!(is_host_marker("CODEX_SESSION_ID"));
        assert!(is_host_marker("CLAUDE_CODE_MESSAGING_TOKEN"));
        assert!(is_host_marker("CODEX_SANDBOX_NETWORK"));
        for marker in [
            "CODEX_TOOL_CALL_ID",
            "CODEX_MANAGED_BY_NPM",
            "CODEX_MANAGED_PACKAGE_ROOT",
            "CODEX_APP_TOOLS_PIPE_PATH",
            "CODEX_TASK_WORKSPACE_VERIFYING_IDENTITY",
            "NODE_REPL_TRUSTED_BROWSER_CLIENT_SHA256S",
            "BROWSER_USE_ACCESS_EXECUTOR_ID",
            "BROWSER_USE_ACCESS_PIPE_PATH",
            "BROWSER_USE_ACCESS_VERIFYING_IDENTITY",
        ] {
            assert!(is_host_marker(marker), "{marker}");
        }
        assert!(is_host_marker("ZCODE_PLUGIN_DATA"));
        // (wave 27c, D21) the whole ZCODE_ prefix is a marker: the former exact names, the plugin
        // roots, and the provider-config / build / process names read live in a Z Code session.
        assert!(is_host_marker("ZCODE_SESSION_ID"));
        assert!(is_host_marker("ZCODE_PROJECT_DIR"));
        assert!(is_host_marker("ZCODE_APP_VERSION"));
        assert!(is_host_marker("ZCODE_BASE_URL"));
        assert!(is_host_marker("ZCODE_PERSONAL_PROVIDER_CONFIG_FILE"));
        assert!(is_host_marker("ZCODE_ANYTHING_A_LATER_BUILD_ADDS"));
        // The whole ANTIGRAVITY_ prefix is a marker, while AGY_* (e.g. AGY_ACCOUNT) is kept.
        assert!(is_host_marker("ANTIGRAVITY_CSRF_TOKEN"));
        assert!(is_host_marker("ANTIGRAVITY_LS_ADDRESS"));
        assert!(is_host_marker("ANTIGRAVITY_AGENT"));
        assert!(is_host_marker("ANTIGRAVITY_CONVERSATION_ID"));
        assert!(!is_host_marker("AGY_ACCOUNT"));
        assert!(!is_host_marker("CODEX_CONSULT_AGY_EXE"));
        // Muse session identity is exact-name only: operator settings survive.
        assert!(is_host_marker("MUSE_SESSION_ID"));
        assert!(is_host_marker("MUSE_THREAD_ID"));
        assert!(is_host_marker("MUSE_TOOL_USE_ID"));
        assert!(!is_host_marker("MUSE_RELEASE_INFO"));
        assert!(!is_host_marker("META_API_KEY"));
        assert!(!is_host_marker("MODEL_API_KEY"));
        // Kimi Code's two session markers are exact; credentials and operator settings survive.
        assert!(is_host_marker("KIMI_CODE_SESSION_ID"));
        assert!(is_host_marker("KIMI_CODE_WORKSPACE_ID"));
        for kept in [
            "KIMI_API_KEY",
            "KIMI_CODE_HOME",
            "KIMI_PLUGIN_ROOT",
            "KIMI_CODE_TRUST_WORKSPACE",
            "KIMI_VERSION",
        ] {
            assert!(!is_host_marker(kept), "{kept} must survive the scrub");
        }
        // The CLAUDE_CODE_ names stay EXACT — a future claude engine's settings survive.
        assert!(!is_host_marker("CLAUDE_CODE_USE_BEDROCK"));
        assert!(!is_host_marker("CLAUDE_PLUGIN_ROOT"));
        assert!(!is_host_marker("CODEX_HOME"));
        assert!(!is_host_marker("CODEX_API_KEY"));
        assert!(!is_host_marker("OPENAI_API_KEY"));
        assert!(!is_host_marker("CODEX_MCP_NODE_PATH"));
        // A different prefix is never swept by ZCODE_.
        assert!(!is_host_marker("ZCODEX_SOMETHING"));
        // The bare QWEN_CODE flag is an exact marker; the WHOLE QWEN_CODE_ prefix is scrubbed
        // (the session/agent/prompt ids, launcher pid, project dir, model identity and
        // managed-npm pins read live in a Qwen Code session, and any name a later build adds).
        assert!(is_host_marker("QWEN_CODE"));
        assert!(is_host_marker("QWEN_CODE_SESSION_ID"));
        assert!(is_host_marker("QWEN_CODE_AGENT_ID"));
        assert!(is_host_marker("QWEN_CODE_PROMPT_ID"));
        assert!(is_host_marker("QWEN_CODE_LAUNCHER_PID"));
        assert!(is_host_marker("QWEN_CODE_PROJECT_DIR"));
        assert!(is_host_marker("QWEN_CODE_MODEL_IDENTITY"));
        assert!(is_host_marker("QWEN_CODE_MANAGED_NPM_ROOT"));
        assert!(is_host_marker("QWEN_CODE_PRIVATE_RELAUNCH_ENV_PROVENANCE"));
        assert!(is_host_marker("QWEN_CODE_ANYTHING_A_LATER_BUILD_ADDS"));
        // The operator's API keys and settings survive (no QWEN_CODE_ prefix).
        assert!(!is_host_marker("ALIBABA_API_KEY"));
        assert!(!is_host_marker("BAILIAN_CODING_PLAN_API_KEY"));
        assert!(!is_host_marker("QWEN_HOME"));
        // A different prefix is never swept by QWEN_CODE_.
        assert!(!is_host_marker("QWEN_CODEX_SOMETHING"));
        // (zcode host) Z Code spells two of its session markers the Claude Code way: exact names, so
        // a claude engine's own settings and the plugin roots above survive.
        assert!(is_host_marker("CLAUDE_PROJECT_DIR"));
        assert!(is_host_marker("CLAUDE_SESSION_ID"));
        assert!(!is_host_marker("CLAUDE_PLUGIN_DATA"));
        // The Z.ai provider's settings are the operator's, not session markers.
        assert!(!is_host_marker("ZAI_API_KEY"));
        assert!(!is_host_marker("ZAI_BUSINESS_BASE_URL"));
        // (grok host) session and hook identity are exact names. Operator settings, the
        // plugin roots and the API key survive: there is no GROK_ prefix scrub.
        for marker in [
            "GROK_SESSION_ID",
            "GROK_AGENT",
            "GROK_WORKSPACE_ROOT",
            "GROK_HOOK_EVENT",
            "GROK_HOOK_NAME",
        ] {
            assert!(is_host_marker(marker), "{marker}");
        }
        for kept in [
            "GROK_HOME",
            "GROK_PLUGIN_ROOT",
            "GROK_PLUGIN_DATA",
            "GROK_SANDBOX",
            "GROK_AUTH_PATH",
            "GROK_AGENT_DASHBOARD",
            "GROK_FOLDER_TRUST",
            "XAI_API_KEY",
            "GROK_CODE_XAI_API_KEY",
        ] {
            assert!(!is_host_marker(kept), "{kept} must survive the scrub");
        }
        // (vibe host) the session marker and the launcher's invocation names are exact markers.
        for marker in [
            "VIBE_SESSION",
            "VIBE_APP_SERVER_BIN",
            "VIBE_APP_SERVER_CMD",
            "VIBE_APP_SERVER_CWD",
            "VIBE_INVOCATION_BIN",
            "VIBE_SETUP_ENTRYPOINT",
        ] {
            assert!(is_host_marker(marker), "{marker}");
        }
        // ... but there is NO `VIBE_` prefix scrub: the operator's home, token store and every
        // `VIBE_*` config override survive, and so do the credential and the log settings.
        for kept in [
            "VIBE_HOME",
            "VIBE_TOKEN_STORE",
            "VIBE_ACTIVE_MODEL",
            "VIBE_STRICT_CONFIG",
            "VIBE_CUSTOM_CONSOLE_URL",
            "VIBE_CLIENT_CERT",
            "MISTRAL_API_KEY",
            "LOG_LEVEL",
            "LOG_MAX_BYTES",
            "DEBUG_MODE",
        ] {
            assert!(!is_host_marker(kept), "{kept} must survive the scrub");
        }
        // A different prefix is never swept by an exact `VIBE_SESSION` name.
        assert!(!is_host_marker("VIBES_SESSION"));
        assert!(!is_host_marker("MY_VIBE_SESSION"));
        // (mcode host) the tool-broker identity MiniMax Code exports to every process it starts,
        // and the `MCODE_*` names its agent runtime derives from it, are exact markers.
        for marker in [
            "__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE",
            "__MAVIS_MCODE_TOOLS_BROKER_ENDPOINT",
            "__MAVIS_MCODE_TOOLS_BROKER_CAPABILITY_FILE",
            "__MAVIS_MCODE_TOOLS_CONFIG_DIR",
            "__MAVIS_MCODE_TOOLS_REGION",
            "__MAVIS_MCODE_TOOLS_EXTRA_HEADERS",
            "__MAVIS_RUNTIME_MANAGED",
            "MCODE_AUTH_PROVIDER",
            "MCODE_AUTH_BROKER_ENDPOINT",
            "MCODE_AUTH_BROKER_CAPABILITY_FILE",
            "MCODE_CONFIG_DIR",
            "MCODE_REGION",
            "MCODE_EXTRA_HEADERS",
        ] {
            assert!(is_host_marker(marker), "{marker}");
        }
        // ... but there is NO `MCODE_` or `MAVIS_` prefix scrub: the operator's credentials,
        // data directory and region survive.
        for kept in [
            "MINIMAX_API_KEY",
            "MINIMAX_DATA_DIR",
            "MAVIS_DATA_DIR",
            "MAVIS_REGION",
            "MAVIS_BUILD_ENV",
            "MCODE_PROVIDER_API_KEY",
            "MCODE_API_BASE_URL",
            "MCODE_AUTH_BASE_URL",
            "MCODE_CLIENT_ID",
            "MCODE_SCOPE",
            "IS_SANDBOX",
            "TBH_CREDENTIAL_BACKEND",
        ] {
            assert!(!is_host_marker(kept), "{kept} must survive the scrub");
        }
        // A different prefix is never swept by an exact name.
        assert!(!is_host_marker("__MAVIS_MCODE_TOOLS"));
        assert!(!is_host_marker("MY___MAVIS_MCODE_TOOLS_BROKER_ENDPOINT"));
    }

    #[test]
    fn zcode_session_names_are_scrubbed_as_read_live() {
        // (zcode host) every `ZCODE_` variable name a live Z Code session exported - the union of
        // what its tool shell, a plugin's hook and a plugin's MCP server were given - names only.
        // What a session is given must not reach a reviewer child; what the operator configured
        // must.
        let zcode = [
            "ZCODE_APP_VERSION",
            "ZCODE_BASE_URL",
            "ZCODE_BUILD_COMMIT_ID",
            "ZCODE_BUILTIN_PROVIDER_CONFIG_FILE",
            "ZCODE_CLIENT_LANGUAGE",
            "ZCODE_CUA_WIN_HELPER_RECIPE",
            "ZCODE_DESKTOP_CONTEXT_PROMPT_ENABLED",
            "ZCODE_ENV",
            "ZCODE_GEN_UI_OUTPUT_ROOT",
            "ZCODE_OFFICIAL_ENDPOINT",
            "ZCODE_OFFICIAL_ENDPOINT_TOKEN",
            "ZCODE_PERSONAL_PROVIDER_CONFIG_FILE",
            "ZCODE_PLUGIN_DATA",
            "ZCODE_PLUGIN_ID",
            "ZCODE_PLUGIN_NAME",
            "ZCODE_PLUGIN_ROOT",
            "ZCODE_PREINSTALLED_TOOLS_AVAILABLE",
            "ZCODE_PROCESS_LABEL",
            "ZCODE_PROJECT_DIR",
            "ZCODE_RG_BINARY",
            "ZCODE_RUNTIME_ENV",
            "ZCODE_SESSION_ID",
            "ZCODE_UGREP_BINARY",
            "ZCODE_WINDOWS_APP_INSTALL_DIR",
        ];
        // the same session id and workspace root under the other spelling
        let claude_spelled = [
            "CLAUDE_CODE_SESSION_ID",
            "CLAUDE_PROJECT_DIR",
            "CLAUDE_SESSION_ID",
        ];
        // the operator's and the Z.ai provider's own: never a marker
        let kept = [
            "ZAI_API_KEY",
            "ZAI_BUSINESS_BASE_URL",
            "ZAI_OAUTH_CLIENT_ID",
            "ZAI_OAUTH_ORIGIN",
            "CLAUDE_PLUGIN_ROOT",
            "CLAUDE_PLUGIN_DATA",
            "PATH",
        ];
        let names: Vec<String> = zcode
            .iter()
            .copied()
            .chain(claude_spelled)
            .chain(kept)
            .map(str::to_string)
            .collect();
        let scrubbed = host_marker_names_in(&names);
        for name in zcode.iter().copied().chain(claude_spelled) {
            assert!(
                scrubbed.iter().any(|s| s == name),
                "{name} of a Z Code session must be scrubbed"
            );
        }
        for name in kept {
            assert!(
                !scrubbed.iter().any(|s| s == name),
                "{name} is the operator's or the provider's, not a session marker"
            );
        }
        assert_eq!(
            scrubbed.len(),
            zcode.len() + claude_spelled.len(),
            "every session marker, each once: {scrubbed:?}"
        );
        // the ledger never carries a value: the result is built from names alone
        assert!(scrubbed.iter().all(|s| !s.contains('=')));
    }

    #[test]
    fn vibe_session_names_are_scrubbed_as_read_live() {
        // (vibe host) every `VIBE_` variable name a live `vibe 3.2.1` session on Windows
        // exported to the commands it runs - the session marker its shell helper injects and the
        // CLI launcher's app-server names (names only) - is scrubbed; the operator's config
        // overrides and credentials survive.
        let vibe = [
            "VIBE_SESSION",
            "VIBE_APP_SERVER_BIN",
            "VIBE_APP_SERVER_CMD",
            "VIBE_APP_SERVER_CWD",
            "VIBE_INVOCATION_BIN",
            "VIBE_SETUP_ENTRYPOINT",
        ];
        // the operator's: any `VIBE_*` name is a config override, the rest are credentials and
        // logging - never a marker
        let kept = [
            "VIBE_HOME",
            "VIBE_TOKEN_STORE",
            "VIBE_ACTIVE_MODEL",
            "VIBE_STRICT_CONFIG",
            "VIBE_SESSION_LOGGING__ENABLED",
            "MISTRAL_API_KEY",
            "LOG_LEVEL",
            "PATH",
        ];
        let names: Vec<String> = vibe
            .iter()
            .copied()
            .chain(kept)
            .map(str::to_string)
            .collect();
        let scrubbed = host_marker_names_in(&names);
        for name in vibe {
            assert!(
                scrubbed.iter().any(|s| s == name),
                "{name} of a Vibe session must be scrubbed"
            );
        }
        for name in kept {
            assert!(
                !scrubbed.iter().any(|s| s == name),
                "{name} is the operator's, not a session marker"
            );
        }
        assert_eq!(
            scrubbed.len(),
            vibe.len(),
            "every session marker, each once: {scrubbed:?}"
        );
        // the ledger never carries a value: the result is built from names alone
        assert!(scrubbed.iter().all(|s| !s.contains('=')));
    }

    #[test]
    fn mcode_session_names_are_scrubbed_as_read_live() {
        // (mcode host) every variable name a live `mcode 0.8.5` session on Windows exported to the
        // processes it starts - the tool-broker identity a shell-tool command gets, and the same
        // names plus `__MAVIS_RUNTIME_MANAGED` a stdio MCP server gets (names only) - is scrubbed;
        // the operator's data directory, region and provider credentials survive.
        let mcode = [
            "__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE",
            "__MAVIS_MCODE_TOOLS_BROKER_ENDPOINT",
            "__MAVIS_MCODE_TOOLS_BROKER_CAPABILITY_FILE",
            "__MAVIS_MCODE_TOOLS_CONFIG_DIR",
            "__MAVIS_MCODE_TOOLS_REGION",
            "__MAVIS_MCODE_TOOLS_EXTRA_HEADERS",
            "__MAVIS_RUNTIME_MANAGED",
            "MCODE_AUTH_PROVIDER",
            "MCODE_AUTH_BROKER_ENDPOINT",
            "MCODE_AUTH_BROKER_CAPABILITY_FILE",
            "MCODE_CONFIG_DIR",
            "MCODE_REGION",
            "MCODE_EXTRA_HEADERS",
        ];
        let kept = [
            "MINIMAX_API_KEY",
            "MINIMAX_DATA_DIR",
            "MAVIS_DATA_DIR",
            "MAVIS_REGION",
            "MAVIS_BUILD_ENV",
            "MCODE_PROVIDER_API_KEY",
            "MCODE_API_BASE_URL",
            "MCODE_AUTH_BASE_URL",
            "MCODE_CLIENT_ID",
            "MCODE_SCOPE",
            "IS_SANDBOX",
            "TBH_CREDENTIAL_BACKEND",
            "PATH",
        ];
        let names: Vec<String> = mcode
            .iter()
            .copied()
            .chain(kept)
            .map(str::to_string)
            .collect();
        let scrubbed = host_marker_names_in(&names);
        for name in mcode {
            assert!(
                scrubbed.iter().any(|s| s == name),
                "{name} of a MiniMax Code session must be scrubbed"
            );
        }
        for name in kept {
            assert!(
                !scrubbed.iter().any(|s| s == name),
                "{name} is the operator's, not a session marker"
            );
        }
        assert_eq!(
            scrubbed.len(),
            mcode.len(),
            "every session marker, each once: {scrubbed:?}"
        );
        // the ledger never carries a value: the result is built from names alone
        assert!(scrubbed.iter().all(|s| !s.contains('=')));
    }

    #[test]
    fn matcher_refusals() {
        // (wave 5, harness-host REFUSE D3) the plugin's character rule: the matcher's and the
        // seed's delimiters are refused; interior blanks are not
        assert_eq!(
            parse("open::ai", None).unwrap_err(),
            "the provider 'open::ai' must not contain '::'"
        );
        assert_eq!(
            parse("openai :: gpt|5", None).unwrap_err(),
            "the model 'gpt|5' must not contain '|'"
        );
        assert_eq!(
            parse("open,ai :: gpt-5", None).unwrap_err(),
            "the provider 'open,ai' must not contain ','"
        );
        assert_eq!(
            parse("openai :: gpt#5", None).unwrap_err(),
            "the model 'gpt#5' must not contain '#'"
        );
        let blank = parse("open ai :: gpt 5", None).unwrap();
        assert_eq!(blank.provider.as_deref(), Some("open ai"));
        assert_eq!(blank.model.as_deref(), Some("gpt 5"));
        assert_eq!(
            parse("openai :: gpt-5.1 [bad]", None).unwrap_err(),
            "'openai :: gpt-5.1 [bad]' names the engine 'bad' (known: codex, agy, muse, claude, grok, kimi, vibe, mcode, zcode)"
        );
        let ok = parse("openai :: gpt-5.1", None).unwrap();
        assert_eq!(ok.provider.as_deref(), Some("openai"));
        assert_eq!(ok.model.as_deref(), Some("gpt-5.1"));
    }

    #[test]
    fn coordinator_position_and_roster_membership() {
        use crate::roster::RosterEntry;
        let roster = [RosterEntry {
            position: 1,
            provider: "openai".into(),
            model: "gpt-5.1".into(),
            engine: "codex".into(),
            ..Default::default()
        }];
        // (D12) `#n` that names no seat here is NOT a refusal: recorded unresolved, run goes on.
        let m = parse("#5", Some(&roster)).unwrap();
        assert_eq!(m.unresolved.as_deref(), Some("#5"));
        assert_eq!(m.in_roster, Some(false));
        // `#n` with no roster at all is also unresolved (not a refusal).
        let m = parse("#1", None).unwrap();
        assert_eq!(m.unresolved.as_deref(), Some("#1"));
        // (D12) `#n` naming a seat resolves through the seated reviewer's lineage.
        let m = parse("#1", Some(&roster)).unwrap();
        assert_eq!(m.provider.as_deref(), Some("openai"));
        assert_eq!(m.model.as_deref(), Some("gpt-5.1"));
        assert_eq!(m.in_roster, Some(true));
        assert!(m.unresolved.is_none());
        // (D11) a coordinator no reviewer can match is said, not refused.
        let m = parse("anthropic :: opus", Some(&roster)).unwrap();
        assert_eq!(m.in_roster, Some(false));
        assert!(m.unresolved.is_none());
        // (F09-6) A bare provider label that the roster seats with ONE model: in_roster true, the
        // model of that entry and its engine (`Resolve-CoordinatorIdentity`).
        let m = parse("openai", Some(&roster)).unwrap();
        assert_eq!(m.in_roster, Some(true));
        assert_eq!(m.model.as_deref(), Some("gpt-5.1"));
        assert_eq!(m.engine.as_deref(), Some("codex"));
    }

    /// (F09-6) The plugin's resolution rules: a bare label takes its roster entries' one model (a
    /// model-less codex entry counting as the configured model), several models leave it unnamed, a
    /// label outside the roster takes the configured model only for the configured provider, `#n`
    /// of a model-less entry the configured model, a lineage without an engine its entry's engine
    /// (else codex), a Claude id's `[1m]` is stripped.
    #[test]
    fn coordinator_resolution_infers_models_like_the_plugin() {
        use crate::roster::RosterEntry;
        let e = |pos: usize, p: &str, m: &str, en: &str| RosterEntry {
            position: pos,
            provider: p.into(),
            model: m.into(),
            engine: en.into(),
            ..Default::default()
        };
        let roster = [
            e(1, "JudgeLabel-Kimi", "k3", "codex"),
            e(2, "ZAI", "glm-5.3", "codex"),
            e(3, "ZAI", "glm-5.1", "codex"),
            e(4, "openai", "", "codex"),
            e(5, "gem", "gemini-3-pro", "agy"),
        ];
        let d = CodexDefaults {
            provider: "openai".into(),
            model: "gpt-5.1".into(),
        };
        let r = |v: &str| resolve_coordinator_match(v, Some(&roster), &d).unwrap();
        // the bare label of a sole entry: its model and engine
        let m = r("JudgeLabel-Kimi");
        assert_eq!(
            (m.model.as_deref(), m.engine.as_deref(), m.in_roster),
            (Some("k3"), Some("codex"), Some(true))
        );
        // ambiguous: two models of one label - the model is not named, the engine not inferred
        let m = r("ZAI");
        assert_eq!((m.model.as_deref(), m.engine.as_deref()), (None, None));
        // a model-less codex entry: the configured model
        let m = r("openai");
        assert_eq!(m.model.as_deref(), Some("gpt-5.1"));
        let m = r("#4");
        assert_eq!(
            (
                m.provider.as_deref(),
                m.model.as_deref(),
                m.engine.as_deref()
            ),
            (Some("openai"), Some("gpt-5.1"), Some("codex"))
        );
        // another engine's entry keeps its own engine; the label's engine suffix filters
        let m = r("gem");
        assert_eq!(
            (m.model.as_deref(), m.engine.as_deref()),
            (Some("gemini-3-pro"), Some("agy"))
        );
        assert_eq!(r("gem [codex]").in_roster, Some(false));
        // a lineage without an engine: its roster entry's, else codex
        assert_eq!(r("gem :: gemini-3-pro").engine.as_deref(), Some("agy"));
        let m = r("anthropic :: claude-opus-5-5[1m]");
        assert_eq!(
            (m.model.as_deref(), m.engine.as_deref(), m.in_roster),
            (Some("claude-opus-5-5"), Some("codex"), Some(false))
        );
        // a label outside the roster: the configured model only for the configured provider
        let none = resolve_coordinator_match("openai", None, &d).unwrap();
        assert_eq!(
            (
                none.model.as_deref(),
                none.engine.as_deref(),
                none.in_roster
            ),
            (Some("gpt-5.1"), Some("codex"), None)
        );
        let other = resolve_coordinator_match("anthropic", None, &d).unwrap();
        assert_eq!(
            (other.model.as_deref(), other.engine.as_deref()),
            (None, None)
        );
        let agy = resolve_coordinator_match("openai [agy]", None, &d).unwrap();
        assert!(agy.model.is_none());
        let no_model =
            resolve_coordinator_match("openai", None, &CodexDefaults::default()).unwrap();
        assert!(no_model.model.is_none());
        // the full record: an empty value is the host hint alone, a bad one the plugin's refusal
        let rec = resolve_coordinator_identity("JudgeLabel-Kimi", Some(&roster), &d, "claude-code")
            .unwrap();
        assert_eq!(
            (
                rec.provider.as_deref(),
                rec.model.as_deref(),
                rec.source.as_str()
            ),
            (Some("JudgeLabel-Kimi"), Some("k3"), "explicit")
        );
        assert_eq!(
            resolve_coordinator_identity("  ", Some(&roster), &d, "unknown")
                .unwrap()
                .source,
            "none"
        );
        let bad = resolve_coordinator_identity("open::ai", None, &d, "unknown").unwrap_err();
        assert_eq!(
            bad,
            "CODEX_CONSULT_COORDINATOR='open::ai' cannot be used: the provider 'open::ai' must not contain '::' - give '<provider> :: <model>' (optionally ' [<engine>]'), a roster position '#<n>' or a provider label; nothing was started."
        );
    }

    /// (F14-2) The plugin's comparisons (`Test-ReviewerMatch`, `Resolve-CoordinatorIdentity`): the
    /// provider `-ceq` - a label whose case differs from the config's provider or a roster entry's
    /// is ANOTHER provider (no model inferred, not in the roster) -, the engine `-eq`.
    #[test]
    fn coordinator_provider_is_case_sensitive_the_engine_is_not() {
        use crate::roster::RosterEntry;
        let d = CodexDefaults {
            provider: "openai".into(),
            model: "gpt-6-astra".into(),
        };
        let m = resolve_coordinator_match("OpenAI", None, &d).unwrap();
        assert_eq!(
            (
                m.provider.as_deref(),
                m.model.as_deref(),
                m.engine.as_deref()
            ),
            (Some("OpenAI"), None, None)
        );
        let m = resolve_coordinator_match("openai", None, &d).unwrap();
        assert_eq!(
            (m.model.as_deref(), m.engine.as_deref()),
            (Some("gpt-6-astra"), Some("codex"))
        );
        // a roster entry: the label's case is the entry's or it is another provider; its engine
        // (written in another case) still matches a `[codex]` suffix and counts as codex
        let roster = [RosterEntry {
            position: 1,
            provider: "kimi".into(),
            model: String::new(),
            engine: "Codex".into(),
            ..Default::default()
        }];
        let m = resolve_coordinator_match("Kimi", Some(&roster), &d).unwrap();
        assert_eq!((m.model.as_deref(), m.in_roster), (None, Some(false)));
        let m = resolve_coordinator_match("kimi [codex]", Some(&roster), &d).unwrap();
        assert_eq!(
            (m.model.as_deref(), m.in_roster),
            (Some("gpt-6-astra"), Some(true))
        );
    }

    /// `Get-CodexConfigDefaults`: the top-level `model_provider` (else openai) and `model`.
    #[test]
    fn codex_defaults_from_the_config() {
        let c = crate::config::scan_config_text(
            "config.toml",
            "model = \"gpt-6\"\nmodel_provider = \"ZAI\"\n\n[model_providers.ZAI]\nbase_url = \"https://api.z.ai/api/v1\"\n",
        );
        assert_eq!(
            codex_config_defaults(&c),
            CodexDefaults {
                provider: "ZAI".into(),
                model: "gpt-6".into()
            }
        );
        let empty = crate::config::scan_config_text("config.toml", "");
        assert_eq!(codex_config_defaults(&empty), CodexDefaults::default());
        assert_eq!(
            codex_config_defaults(&crate::config::config_not_found("x")),
            CodexDefaults::default()
        );
    }

    #[test]
    fn coordinator_own_model_vs_own_provider_warning() {
        // Own model: provider + model equal → the strong warning.
        let full = build_coordinator(
            "claude-code",
            Some(&parse("openai :: gpt-5.1", None).unwrap()),
        );
        let w =
            coordinator_reviewer_warning(&full, "openai", "gpt-5.1", "codex", "openai :: gpt-5.1")
                .unwrap();
        assert!(w.contains("the coordinator's own model"));
        // Bare provider label → the weaker "own provider (model not named)" warning.
        let bare = build_coordinator("claude-code", Some(&parse("openai", None).unwrap()));
        let w =
            coordinator_reviewer_warning(&bare, "openai", "gpt-5.1", "codex", "openai :: gpt-5.1")
                .unwrap();
        assert!(w.contains("the coordinator's own provider (model not named)"));
        // A named-but-different model does not warn at all.
        assert!(
            coordinator_reviewer_warning(&full, "openai", "gpt-6", "codex", "openai :: gpt-6")
                .is_none()
        );
    }

    #[test]
    fn coordinator_text() {
        let c = build_coordinator(
            "codex",
            Some(&CoordinatorMatch {
                provider: Some("openai".into()),
                model: Some("gpt-5.1".into()),
                engine: None,
                ..Default::default()
            }),
        );
        assert_eq!(
            format_coordinator_text(&c),
            "openai :: gpt-5.1; host codex (inferred, a hint); source explicit"
        );
        let inferred = build_coordinator("zcode", None);
        assert_eq!(
            format_coordinator_text(&inferred),
            "(no identity given - CODEX_CONSULT_COORDINATOR is not set); host zcode (inferred, a hint); source inferred"
        );
        let none = build_coordinator("unknown", None);
        assert_eq!(none.source, "none");
        // (wave 5) the plugin's text: the engine only when it is not codex, a model-less label,
        // an unresolved `#n`, a coordinator no reviewer can match
        let codex = build_coordinator(
            "unknown",
            Some(&CoordinatorMatch {
                provider: Some("openai".into()),
                model: Some("gpt-5.1".into()),
                engine: Some("codex".into()),
                in_roster: Some(true),
                ..Default::default()
            }),
        );
        assert_eq!(
            format_coordinator_text(&codex),
            "openai :: gpt-5.1; host unknown (inferred, a hint); source explicit"
        );
        let agy = build_coordinator(
            "claude-code",
            Some(&CoordinatorMatch {
                provider: Some("google".into()),
                model: None,
                engine: Some("agy".into()),
                in_roster: Some(false),
                ..Default::default()
            }),
        );
        assert_eq!(
            format_coordinator_text(&agy),
            "google (model not named) [agy]; host claude-code (inferred, a hint); source explicit (not in the roster - no reviewer can match it)"
        );
        let un = build_coordinator(
            "unknown",
            Some(&CoordinatorMatch {
                unresolved: Some("#5".into()),
                in_roster: Some(false),
                ..Default::default()
            }),
        );
        assert_eq!(
            format_coordinator_text(&un),
            "#5 (names no roster position here); host unknown (inferred, a hint); source explicit"
        );
        assert_eq!(format_coordinator_id(&codex), "openai :: gpt-5.1");
        assert_eq!(format_coordinator_id(&agy), "google [agy]");
    }
}

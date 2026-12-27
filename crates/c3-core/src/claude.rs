//! The `claude` engine's pure tables and rules (plugin 0.6.0, wave 29 / 29b): Claude Code headless
//! (`claude -p`) as a reviewer engine for the Claude subscription, an API key or a third-party
//! Anthropic-compatible endpoint (`auth: "endpoint"`).
//!
//! Ported from `codex-consult-common.ps1` at v0.6.1: `$script:ClaudeModels` and the model rules
//! (`ConvertTo-ClaudeModelBase`, `Get-ClaudeModelFamily`, `Test-ClaudeModelAlias`,
//! `Test-ClaudeModelMatch`, `Get-ClaudeModelProblem`), the endpoint object
//! (`ConvertFrom-ClaudeEndpointValue`, `Get-ClaudeEndpointProblem`), the ALLOW-listed child
//! environment (`Test-ClaudeChildEnvName`, `Get-ClaudeChildEnvironment` - pure over a variable list
//! here; the runtime passes its own environment), the argv (`Get-ClaudeArgs`,
//! `Get-ClaudeSchemaText`, `ConvertTo-CrtArg`) and `Format-Argv`. Nothing here reads the
//! environment, spawns a process or touches a file except [`schema_text_of_file`].

use serde_json::Value;

/// The aliases of the table (`$script:ClaudeModelAliases`): each floats - a thread is pinned to the
/// id its init event resolves.
pub const CLAUDE_MODEL_ALIASES: &[&str] = &["opus", "sonnet", "haiku", "fable"];

/// The closed model table (`$script:ClaudeModels`, 0.6.0 with `claude-haiku-5-5` of 2026-10-07): a
/// roster entry or `-Model` of auth subscription / api-key names one of them, optionally ending
/// with the 1M-context suffix `[1m]`. The telemetry class `anthropic`'s closed list IS this table.
/// C3 adds `claude-fable-5-2`, `claude-opus-5-6` and `claude-sonnet-5-6`: three ids more than the
/// frozen plugin's `$script:ClaudeModels` (0.6.1).
pub const CLAUDE_MODELS: &[&str] = &[
    "opus",
    "sonnet",
    "haiku",
    "fable",
    "claude-fable-5-2",
    "claude-fable-5-1",
    "claude-fable-5",
    "claude-opus-5-6",
    "claude-opus-5-5",
    "claude-opus-5",
    "claude-opus-4-8",
    "claude-opus-4-7",
    "claude-opus-4-6",
    "claude-sonnet-5-6",
    "claude-sonnet-5-5",
    "claude-sonnet-5",
    "claude-sonnet-4-6",
    "claude-haiku-5-5",
    "claude-haiku-4-5",
];

/// The roster's `auth` of the engine (`$script:ClaudeAuthModes`); the first is the default.
pub const CLAUDE_AUTH_MODES: &[&str] = &["subscription", "api-key", "endpoint"];

/// (wave 29b, E2) The model id of an endpoint entry (`$script:ClaudeEndpointModelRe`).
pub const ENDPOINT_MODEL_RE: &str = r"^[A-Za-z0-9][A-Za-z0-9._-]{0,63}(\[1m\])?$";
/// (E1) The keys of the `endpoint` object (`$script:ClaudeEndpointKeys`).
pub const ENDPOINT_KEYS: &[&str] = &["base_url", "env_key", "timeout_ms"];
/// (E1) The NAME of the variable that holds the endpoint's token (`$script:ClaudeEndpointEnvKeyRe`).
pub const ENDPOINT_ENV_KEY_RE: &str = r"^[A-Z][A-Z0-9_]{2,}$";
/// (E1) `API_TIMEOUT_MS` of an endpoint: the default and the bounds.
pub const ENDPOINT_TIMEOUT_DEFAULT: i64 = 3_000_000;
pub const ENDPOINT_TIMEOUT_MIN: i64 = 60_000;
pub const ENDPOINT_TIMEOUT_MAX: i64 = 7_200_000;

/// (item 4) The tools a claude turn may have (`$script:ClaudeTools`) - proven by every init event.
pub const CLAUDE_TOOLS: &[&str] = &["Read", "Grep", "Glob", "StructuredOutput"];
/// The `--tools` argument (`$script:ClaudeToolsArg`).
pub const CLAUDE_TOOLS_ARG: &str = "Read,Grep,Glob";
/// The `--permission-mode` (`$script:ClaudePermissionMode`).
pub const CLAUDE_PERMISSION_MODE: &str = "dontAsk";
/// (R22) What a reviewer child runs without (`$script:ClaudeSwitchedOff`, ledger
/// `engine_run.switched_off`).
pub const CLAUDE_SWITCHED_OFF: &[&str] = &[
    "user-settings",
    "project-settings",
    "local-settings",
    "instruction-files",
    "mcp-servers",
    "skills",
    "slash-commands",
    "code-tools",
    "web-tools",
    "write-tools",
    "autoupdater",
];
/// (D9) The largest prompt the engine is given on stdin (the row's `MaxPromptBytes`, 1 MiB).
pub const MAX_PROMPT_BYTES: u64 = 1_048_576;

fn re(pat: &str) -> regex::Regex {
    regex::Regex::new(pat).expect("a valid built-in regex")
}

/// Strip a trailing `[1m]` (any case) - the PowerShell `-replace '\[1m\]$', ''`.
fn strip_1m(model: &str) -> String {
    re(r"(?i)\[1m\]$").replace(model, "").to_string()
}

/// `ConvertTo-ClaudeModelBase`: a claude model name without its 1M-context suffix `[1m]`, trimmed
/// and lower-cased.
pub fn model_base(model: &str) -> String {
    strip_1m(model.trim()).to_lowercase()
}

/// `Get-ClaudeModelFamily`: `opus` | `sonnet` | `haiku` | `fable`, `""` when it names none.
pub fn model_family(model: &str) -> String {
    let b = model_base(model);
    if CLAUDE_MODEL_ALIASES.contains(&b.as_str()) {
        return b;
    }
    if let Some(c) = re(r"^claude-(opus|sonnet|haiku|fable)-").captures(&b) {
        return c[1].to_string();
    }
    String::new()
}

/// `Test-ClaudeModelAlias`: the name is an alias of the table (it floats).
pub fn is_alias(model: &str) -> bool {
    CLAUDE_MODEL_ALIASES.contains(&model_base(model).as_str())
}

/// `Test-ClaudeModelMatch`: `served` is the model `pinned` asks for - equal after the `[1m]` strip,
/// or `pinned` an alias and `served` an id of its family (`claude-<alias>-...`), or the other way
/// round. `exact` (auth endpoint): equality after the strip only - no alias family.
pub fn model_match(pinned: &str, served: &str, exact: bool) -> bool {
    let p = model_base(pinned);
    let s = model_base(served);
    if p.is_empty() || s.is_empty() {
        return false;
    }
    if p == s {
        return true;
    }
    if exact {
        return false;
    }
    if CLAUDE_MODEL_ALIASES.contains(&p.as_str()) {
        return s.starts_with(&format!("claude-{p}-"));
    }
    if CLAUDE_MODEL_ALIASES.contains(&s.as_str()) {
        return p.starts_with(&format!("claude-{s}-"));
    }
    false
}

/// `Get-ClaudeModelProblem`: `""` when a roster or `-Model` value names a model of the table (a
/// trailing `[1m]` allowed), else why not. (E2) auth `endpoint`: the open id pattern instead of
/// the table, and (E11) never an Anthropic id - the billing proof.
///
/// Case (wave 4f, F25-3 - the plugin's rule, kept): the table lookup is CASE-SENSITIVE
/// (`$script:ClaudeModels -cnotcontains $b`), so `OPUS` or `CLAUDE-HAIKU-5-5` is refused although
/// [`model_base`], [`model_family`] and [`model_match`] lower-case (they compare what the CLI
/// SERVED, which a roster never spells); only the `[1m]` strip ignores case (PowerShell's
/// `-replace`), so `opus[1M]` passes. The endpoint pattern is case-sensitive (`-cnotmatch`, which
/// its classes make moot except for `[1m]`) and the E11 Anthropic-id refusal lower-cases first.
pub fn model_problem(model: &str, auth: &str) -> String {
    if model.trim().is_empty() {
        return "is empty".to_string();
    }
    if auth == "endpoint" {
        if !re(ENDPOINT_MODEL_RE).is_match(model) {
            return "is not a model id the endpoint route takes (the id as the provider publishes it: letters, digits, \".\", \"_\", \"-\", at most 64 characters, optionally ending with [1m])".to_string();
        }
        let eb = strip_1m(model).to_lowercase();
        if CLAUDE_MODELS.contains(&eb.as_str()) || eb.starts_with("claude-") {
            return "is an Anthropic model id, which the endpoint route cannot carry: the init event's apiKeySource is 'none' on this route as on the subscription, so only a model the subscription cannot serve proves the billing - name the provider's own model id".to_string();
        }
        return String::new();
    }
    let b = strip_1m(model);
    if !CLAUDE_MODELS.contains(&b.as_str()) && !is_published_claude_shape(&b) {
        return format!(
            "is not in the claude engine's model table, nor of the published Claude shape claude-(fable|opus|sonnet|haiku)-<digits>[-<digits>] ({}; each may end with [1m])",
            CLAUDE_MODELS.join(", ")
        );
    }
    String::new()
}

/// Whether `id` matches the published shape of a Claude model id -
/// `claude-(fable|opus|sonnet|haiku)-<digits>[-<digits>]`, case-sensitive like the table lookup (a
/// trailing `[1m]` is stripped before the test). This is the open door that lets a NEW Claude model
/// of a known family be named in a roster / `-Model` without a C3 release, while the closed
/// [`CLAUDE_MODELS`] table still documents the known ids and keeps plugin parity. `CLAUDE-OPUS-5-5`
/// (upper case), `opus-5-5` (no `claude-` prefix), `claude-opus` (no version) and
/// `claude-nonexistent-9` (unknown family) do not match.
pub fn is_published_claude_shape(id: &str) -> bool {
    re(r"^claude-(fable|opus|sonnet|haiku)-[0-9]+(-[0-9]+)?$").is_match(id)
}

/// (wave 29b, E1) The endpoint of a roster entry with auth `endpoint` (`ConvertFrom-ClaudeEndpointValue`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClaudeEndpoint {
    /// As written - what `ANTHROPIC_BASE_URL` gets.
    pub base_url: String,
    /// Lower-case scheme and host, the explicit port, the path without a trailing slash - the
    /// route fingerprint's part.
    pub canonical: String,
    /// (F02-1) The host C3 guards, records and shows: the host `url::Url` reads from `base_url` -
    /// the one the reviewer CLI connects to - lower-case, without the port; `canonical` names the
    /// same host (an endpoint on which the two readings differ is refused).
    pub host_name: String,
    /// The NAME of the variable that holds the token - never its value.
    pub env_key: String,
    /// `API_TIMEOUT_MS`.
    pub timeout_ms: i64,
    /// The entry's plan slug, `""` without one (provider_config only).
    pub plan: String,
}

/// The base-URL refusal (the value is never echoed: it could hold a pasted credential).
pub const ENDPOINT_URL_WHY: &str = "endpoint.base_url must be an absolute https URL without credentials, query or fragment, in plain URL characters (an ASCII host name without a trailing dot or an [IPv6] literal, an optional port, a path of RFC 3986 characters - no backslash, blank, control character or %-escape outside the path) (e.g. \"https://api.z.ai/api/anthropic\"; the value is not shown)";
/// (F02-1 of the qwen engine's diff review) The one shape of an endpoint base URL that both
/// readings take alike - `url::Url` (WHATWG: how the reviewer CLIs read `base_url`) and
/// [`crate::config::canonical_base_url`] (the hand-written reading of the lineage identity):
/// `https://` in any case; a host of ASCII letters, digits, `_`, `-` and `.` that does not start
/// with `-` or `.` (a punycode `xn--` label is such a name; 0.2.17 took an `_` and both readings
/// agree on it), or a bracketed IPv6 literal; an optional `:port` of 1-5 digits; and an optional
/// path of the characters RFC 3986 allows in one (`A-Z a-z 0-9 - . _ ~ ! $ & ' ( ) * + , ; = : @ /`,
/// and `%` followed by two hex digits). Everything else is refused before either parser runs: a
/// backslash (WHATWG reads it as `/`, the hand-written reading as part of the authority),
/// whitespace and control characters (WHATWG drops a tab or a newline anywhere), userinfo or a
/// second `@`, `%` in the host, a non-ASCII character, an empty port, a query and a fragment.
const ENDPOINT_URL_RE: &str = r"^(?i:https)://(?:[A-Za-z0-9_][A-Za-z0-9_.-]*|\[[0-9A-Fa-f:.]+\])(?::[0-9]{1,5})?(?:/(?:[A-Za-z0-9._~!$&'()*+,;=:@/-]|%[0-9A-Fa-f]{2})*)?$";
/// The env_key refusal.
pub const ENDPOINT_KEY_WHY: &str = "endpoint.env_key must be the NAME of the environment variable that holds the token (capital letters, digits and _, at least 3 characters, starting with a letter - e.g. \"ZAI_API_KEY\"), never the token itself (the value is not shown)";

fn compact(v: &Value) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

fn is_json_integer(v: &Value) -> bool {
    if v.is_i64() || v.is_u64() {
        return true;
    }
    v.as_f64()
        .map(|f| f.is_finite() && f.fract() == 0.0)
        .unwrap_or(false)
}

/// (F02-1) The validation of an endpoint base URL (it replaces `base_url_ok`, whose prefix test and
/// `url::Url` parse accepted a string whose host the lineage reading took from elsewhere) and its
/// host - the host C3 guards (the billing guard, the plan of budget routing, the key a usage read
/// sends), records and shows: the host of the same `url::Url` parse that validated the string,
/// lower-case, without the port (`[...]` for an IPv6 literal).
/// `None` - the URL is refused - when `bu` is not of [`ENDPOINT_URL_RE`]'s shape, when `url::Url`
/// does not read it as an https URL with a host and without userinfo, query or fragment, when
/// [`crate::config::agreed_host`] finds that [`crate::config::canonical_base_url`] reads another
/// host from it (a non-canonical IPv6 or IPv4 spelling such as `0x7f.1`), or when the host ends
/// with a dot: the string goes to the reviewer CLI as written, so the host C3 names must be the one
/// that CLI connects to, spelled the way the exact comparisons expect, and the canonical URL of
/// every accepted base URL - a part of the lineage identity - stays what it was.
pub(crate) fn endpoint_url_host(bu: &str) -> Option<String> {
    if !re(ENDPOINT_URL_RE).is_match(bu) {
        return None;
    }
    let u = url::Url::parse(bu).ok()?;
    if u.scheme() != "https"
        || !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
    {
        return None;
    }
    // a host that ends with a dot is the same DNS name, but the billing guard, the budget plan and
    // the usage reads compare hosts exactly, and no documented endpoint is written that way
    crate::config::agreed_host(bu).filter(|host| !host.ends_with('.'))
}

/// `ConvertFrom-ClaudeEndpointValue`: the endpoint object of a roster entry, or the refusal (without
/// the entry prefix). Neither a URL nor an env_key value is ever echoed.
pub fn endpoint_from_value(value: &Value, plan: &str) -> Result<ClaudeEndpoint, String> {
    let obj = match value.as_object() {
        Some(o) => o,
        None => return Err("endpoint must be an object {\"base_url\": \"https://...\", \"env_key\": \"<VARIABLE NAME>\", \"timeout_ms\": <milliseconds, optional>}".to_string()),
    };
    for k in obj.keys() {
        if !ENDPOINT_KEYS.contains(&k.as_str()) {
            return Err(format!(
                "endpoint has an unknown key '{k}' (allowed: {})",
                ENDPOINT_KEYS.join(", ")
            ));
        }
    }
    // (F02-1) one reading decides: the host that is guarded, recorded and shown is the host of the
    // parse that accepted the URL
    let (bu, host_name) = match obj.get("base_url").and_then(|v| v.as_str()) {
        Some(s) => match endpoint_url_host(s) {
            Some(host) => (s.to_string(), host),
            None => return Err(ENDPOINT_URL_WHY.to_string()),
        },
        None => return Err(ENDPOINT_URL_WHY.to_string()),
    };
    let ek = match obj.get("env_key").and_then(|v| v.as_str()) {
        Some(s) if re(ENDPOINT_ENV_KEY_RE).is_match(s) => s.to_string(),
        _ => return Err(ENDPOINT_KEY_WHY.to_string()),
    };
    let mut tm = ENDPOINT_TIMEOUT_DEFAULT;
    if let Some(tv) = obj.get("timeout_ms") {
        let f = tv.as_f64().unwrap_or(f64::NAN);
        if !is_json_integer(tv)
            || f < ENDPOINT_TIMEOUT_MIN as f64
            || f > ENDPOINT_TIMEOUT_MAX as f64
        {
            return Err(format!(
                "endpoint.timeout_ms must be an integer from {ENDPOINT_TIMEOUT_MIN} to {ENDPOINT_TIMEOUT_MAX} (milliseconds - API_TIMEOUT_MS; default {ENDPOINT_TIMEOUT_DEFAULT}; got {})",
                compact(tv)
            ));
        }
        tm = f as i64;
    }
    let (canonical, _) = crate::config::canonical_base_url(&bu);
    Ok(ClaudeEndpoint {
        base_url: bu,
        canonical,
        host_name,
        env_key: ek,
        timeout_ms: tm,
        plan: plan.to_string(),
    })
}

/// `Get-ClaudeEndpointProblem`: `""` when an endpoint is usable for a launch, else why not.
pub fn endpoint_problem(ep: Option<&ClaudeEndpoint>) -> String {
    let ep = match ep {
        Some(e) => e,
        None => {
            return "auth endpoint names no endpoint (the roster entry's \"endpoint\" object)"
                .to_string()
        }
    };
    let ok = url::Url::parse(&ep.base_url)
        .map(|u| u.scheme() == "https" && u.host_str().map(|h| !h.is_empty()).unwrap_or(false))
        .unwrap_or(false);
    if ep.base_url.is_empty() || !ok {
        return "endpoint.base_url does not parse as an absolute https URL".to_string();
    }
    // (F02-1, F04-5) the rule `endpoint_from_value` applies, and the host the endpoint carries must
    // be the one it yields - so an endpoint built on any other path cannot launch with a host C3
    // did not agree on (neither value is shown)
    match endpoint_url_host(&ep.base_url) {
        None => return ENDPOINT_URL_WHY.to_string(),
        Some(host) if host != ep.host_name => {
            return "endpoint.host_name is not the host of endpoint.base_url (the values are not shown)"
                .to_string()
        }
        Some(_) => {}
    }
    if !re(ENDPOINT_ENV_KEY_RE).is_match(&ep.env_key) {
        return "endpoint.env_key is not a variable name".to_string();
    }
    String::new()
}

// ------------------------------------------------------------------------- the child environment

/// (D2) The variables a claude child may inherit (`$script:ClaudeChildEnvNames`).
pub const CHILD_ENV_NAMES: &[&str] = &[
    "SystemRoot",
    "windir",
    "SystemDrive",
    "ComSpec",
    "PATH",
    "PATHEXT",
    "TEMP",
    "TMP",
    "TMPDIR",
    "USERPROFILE",
    "HOME",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "ProgramData",
    "ALLUSERSPROFILE",
    "PUBLIC",
    "PSModulePath",
    "USERNAME",
    "USERDOMAIN",
    "COMPUTERNAME",
    "USER",
    "LOGNAME",
    "SHELL",
    "TERM",
    "PROCESSOR_ARCHITECTURE",
    "PROCESSOR_IDENTIFIER",
    "PROCESSOR_LEVEL",
    "PROCESSOR_REVISION",
    "NUMBER_OF_PROCESSORS",
    "OS",
    "LANG",
    "LANGUAGE",
    "TZ",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
    "XDG_STATE_HOME",
    "XDG_RUNTIME_DIR",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "ALL_PROXY",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "REQUESTS_CA_BUNDLE",
    "CURL_CA_BUNDLE",
    "NODE_EXTRA_CA_CERTS",
    "CLAUDE_CONFIG_DIR",
];
/// The prefixes that pass too (`$script:ClaudeChildEnvPrefixes`).
pub const CHILD_ENV_PREFIXES: &[&str] = &[
    "ProgramFiles",
    "CommonProgramFiles",
    "ProgramW6432",
    "CommonProgramW6432",
    "LC_",
];
/// (wave 29b, E4) The variables auth endpoint SETS in the child (never inherited).
pub const ENDPOINT_ENV_NAMES: &[&str] = &[
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "API_TIMEOUT_MS",
];

/// `Test-ClaudeChildEnvName`: whether a variable of the parent reaches a claude child.
pub fn child_env_name_allowed(name: &str, auth: &str, pass_prefix: &str) -> bool {
    let u = name.to_uppercase();
    if CHILD_ENV_NAMES.iter().any(|n| n.to_uppercase() == u) {
        return true;
    }
    if CHILD_ENV_PREFIXES
        .iter()
        .any(|p| u.starts_with(&p.to_uppercase()))
    {
        return true;
    }
    if auth == "api-key" && u == "ANTHROPIC_API_KEY" {
        return true;
    }
    !pass_prefix.is_empty() && u.starts_with(&pass_prefix.to_uppercase())
}

/// (test hook) `CODEX_CONSULT_TEST_CHILD_ENV_PASS`'s value as the plugin accepts it: a prefix of 4+
/// characters, never one of ANTHROPIC, CLAUDE or CODEX_CONSULT; `""` otherwise.
pub fn valid_pass_prefix(value: &str) -> String {
    let p = value.trim();
    if p.is_empty()
        || !re(r"^[A-Za-z][A-Za-z0-9_]{3,}$").is_match(p)
        || re(r"^(ANTHROPIC|CLAUDE|CODEX_CONSULT)").is_match(&p.to_uppercase())
    {
        return String::new();
    }
    p.to_string()
}

/// THE child environment of a claude process (`Get-ClaudeChildEnvironment`). Its `Debug` prints
/// the variable names only - every value `<redacted>` (wave 4f, F25-4: with auth endpoint `env`
/// holds `ANTHROPIC_AUTH_TOKEN`'s value, which no log, panic or error text may carry).
#[derive(Clone, Default)]
pub struct ChildEnv {
    pub auth: String,
    /// name -> value, every allowed variable plus the set ones (`DISABLE_AUTOUPDATER=1`,
    /// `C3_CHILD=1`; with auth endpoint the route's three variables). Holds a token with auth
    /// endpoint: never log it.
    pub env: Vec<(String, String)>,
    /// The names, sorted ordinally - the ledger's `engine_run.child_env_allowed` (never a value).
    pub names: Vec<String>,
    /// The names of the parent's variables the child does not get, sorted ordinally.
    pub removed: Vec<String>,
    /// `""` or why no child may start with it (auth endpoint without a usable endpoint or token).
    pub problem: String,
}

impl std::fmt::Debug for ChildEnv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        /// The variables as `name: <redacted>` - never a value.
        struct Redacted<'a>(&'a [(String, String)]);
        impl std::fmt::Debug for Redacted<'_> {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_map()
                    .entries(self.0.iter().map(|(k, _)| (k, format_args!("<redacted>"))))
                    .finish()
            }
        }
        f.debug_struct("ChildEnv")
            .field("auth", &self.auth)
            .field("env", &Redacted(&self.env))
            .field("names", &self.names)
            .field("removed", &self.removed)
            .field("problem", &self.problem)
            .finish()
    }
}

/// `Get-ClaudeChildEnvironment` over the parent's variables `vars` (name, value), for `auth`
/// (`subscription` when not one of [`CLAUDE_AUTH_MODES`]) and - auth endpoint - `endpoint`, with
/// the (already validated) test pass prefix. `case_insensitive`: Windows variable names. `token`:
/// the endpoint's token, read by the caller from the variable `endpoint.env_key` names at the
/// moment the environment is built (`""` when unset or blank). C3 adds one variable the plugin's
/// function does not set: [`crate::host::C3_CHILD_ENV`] `=1`, the mark of a child C3 started (so
/// [`probe_environment`], built from this, carries it too).
pub fn child_environment(
    vars: &[(String, String)],
    auth: &str,
    endpoint: Option<&ClaudeEndpoint>,
    pass_prefix: &str,
    case_insensitive: bool,
    token: &str,
) -> ChildEnv {
    let auth = if CLAUDE_AUTH_MODES.contains(&auth) {
        auth
    } else {
        "subscription"
    };
    let key_of = |n: &str| -> String {
        if case_insensitive {
            n.to_uppercase()
        } else {
            n.to_string()
        }
    };
    let mut env: Vec<(String, String)> = Vec::new();
    let mut removed: Vec<String> = Vec::new();
    let has =
        |env: &Vec<(String, String)>, n: &str| env.iter().any(|(k, _)| key_of(k) == key_of(n));
    for (n, v) in vars {
        if n.is_empty() || n.contains('=') || has(&env, n) {
            continue;
        }
        if child_env_name_allowed(n, auth, pass_prefix) {
            env.push((n.clone(), v.clone()));
        } else if !n.eq_ignore_ascii_case("DISABLE_AUTOUPDATER")
            && !n.eq_ignore_ascii_case(crate::host::C3_CHILD_ENV)
            && !(auth == "endpoint" && ENDPOINT_ENV_NAMES.contains(&n.to_uppercase().as_str()))
            && !removed.contains(n)
        {
            removed.push(n.clone());
        }
    }
    let set = |env: &mut Vec<(String, String)>, k: &str, v: String| {
        env.retain(|(x, _)| key_of(x) != key_of(k));
        env.push((k.to_string(), v));
    };
    set(&mut env, "DISABLE_AUTOUPDATER", "1".to_string());
    // (0.2.5, F03-1) the child is MARKED as one C3 started (`C3_CHILD=1`, never the parent's value):
    // a reviewer or worker on the claude engine runs the SessionStart hook in the repository, and
    // the hook's repair must see the mark to keep its hands off the tree.
    set(&mut env, crate::host::C3_CHILD_ENV, "1".to_string());
    let mut problem = String::new();
    if auth == "endpoint" {
        problem = endpoint_problem(endpoint);
        if problem.is_empty() {
            let ep = endpoint.expect("checked by endpoint_problem");
            set(&mut env, "ANTHROPIC_BASE_URL", ep.base_url.clone());
            set(&mut env, "API_TIMEOUT_MS", ep.timeout_ms.to_string());
            if !token.trim().is_empty() {
                set(&mut env, "ANTHROPIC_AUTH_TOKEN", token.to_string());
            } else {
                problem = format!("env {} not set (the token of auth endpoint)", ep.env_key);
            }
        }
    }
    env.sort_by(|a, b| a.0.cmp(&b.0));
    let mut names: Vec<String> = env.iter().map(|(k, _)| k.clone()).collect();
    names.sort();
    removed.sort();
    ChildEnv {
        auth: auth.to_string(),
        env,
        names,
        removed,
        problem,
    }
}

/// (wave 4g, F32-1) The environment of a launcher probe (`<launcher> --version`) for an entry of
/// `auth`, over the same inputs as [`child_environment`]. Auth endpoint: the endpoint TURN's
/// environment without its token - the allow list, `DISABLE_AUTOUPDATER=1`, `ANTHROPIC_BASE_URL`
/// (the roster's) and `API_TIMEOUT_MS` exactly as the turn gets them, and NO
/// `ANTHROPIC_AUTH_TOKEN` (a probe never carries a credential, so the token variable is not read
/// at all); `problem` is only an unusable endpoint, never the absent token. Every other auth: auth
/// subscription's environment, as the plugin's harness probe (`Invoke-ClaudeProbe` defaults to
/// it) - so no `ANTHROPIC_API_KEY` either.
pub fn probe_environment(
    vars: &[(String, String)],
    auth: &str,
    endpoint: Option<&ClaudeEndpoint>,
    pass_prefix: &str,
    case_insensitive: bool,
) -> ChildEnv {
    if auth != "endpoint" {
        return child_environment(
            vars,
            "subscription",
            None,
            pass_prefix,
            case_insensitive,
            "",
        );
    }
    let mut e = child_environment(
        vars,
        "endpoint",
        endpoint,
        pass_prefix,
        case_insensitive,
        "",
    );
    e.problem = endpoint_problem(endpoint);
    e
}

// ------------------------------------------------------------------------- the argv

/// `ConvertTo-CrtArg`: one argument of a CLI that parses its command line by the C runtime rules -
/// a bare token when safe, else double-quoted with every quote as `\"` and the backslashes before
/// a quote (and at the end) doubled.
pub fn crt_arg(value: &str) -> String {
    if !value.is_empty() && re(r"^[A-Za-z0-9_.\-:\\/=]+$").is_match(value) {
        return value.to_string();
    }
    let mut out = String::from("\"");
    let mut bs = 0usize;
    for ch in value.chars() {
        if ch == '\\' {
            bs += 1;
            continue;
        }
        if ch == '"' {
            out.push_str(&"\\".repeat(2 * bs + 1));
            out.push('"');
            bs = 0;
            continue;
        }
        if bs > 0 {
            out.push_str(&"\\".repeat(bs));
            bs = 0;
        }
        out.push(ch);
    }
    if bs > 0 {
        out.push_str(&"\\".repeat(2 * bs));
    }
    out.push('"');
    out
}

/// `Format-Argv`: the human-readable argv of the record - an argument with white space in double
/// quotes, every other one as it is.
pub fn format_argv(argv: &[String]) -> String {
    argv.iter()
        .map(|a| {
            if a.chars().any(|c| c.is_whitespace()) {
                format!("\"{a}\"")
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `Get-ClaudeSchemaText` on a schema's TEXT: whitespace outside strings removed (one line; the
/// strings keep theirs), a BOM dropped.
pub fn schema_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_str = false;
    let mut esc = false;
    for ch in text.chars() {
        if in_str {
            out.push(ch);
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        if ch == '"' {
            in_str = true;
            out.push(ch);
            continue;
        }
        if ch.is_whitespace() || ch == '\u{FEFF}' {
            continue;
        }
        out.push(ch);
    }
    out
}

/// `Get-ClaudeSchemaText` on a file: `""` when it cannot be read.
pub fn schema_text_of_file(path: &std::path::Path) -> String {
    match std::fs::read(path) {
        Ok(b) => schema_text(&String::from_utf8_lossy(&b)),
        Err(_) => String::new(),
    }
}

/// The options of one claude turn (`New-EngineTurnOptions` as `Get-ClaudeArgs` reads it).
#[derive(Debug, Clone, Default)]
pub struct ClaudeArgs {
    /// The model: the roster's on a new thread, the RESOLVED id on every later turn (D4).
    pub model: String,
    /// The effort to send (`--effort`), when one is sent.
    pub effort: Option<String>,
    /// The schema TEXT (`--json-schema`), when the transport is native.
    pub schema_text: Option<String>,
    /// `--max-turns` (`-MaxModelSteps`; 0 = not sent).
    pub max_turns: u32,
    /// `--add-dir` directories (outside the repository).
    pub add_dirs: Vec<String>,
    /// The thread to continue (`--resume`); `""` for a new one.
    pub thread: String,
    /// A fork of `thread` (`--fork-session`).
    pub fork: bool,
    /// The minted id of a new thread (`--session-id`).
    pub new_thread: String,
}

/// `Get-ClaudeArgs`: the argv of one claude turn after the launcher. The prompt travels on stdin.
pub fn claude_args(t: &ClaudeArgs) -> Vec<String> {
    let mut a: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--restricted",
        "--strict-mcp-config",
        "--disable-slash-commands",
        "--tools",
        CLAUDE_TOOLS_ARG,
        "--permission-mode",
        CLAUDE_PERMISSION_MODE,
        "--model",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    a.push(t.model.clone());
    if let Some(e) = t.effort.as_ref().filter(|e| !e.trim().is_empty()) {
        a.push("--effort".into());
        a.push(e.clone());
    }
    if let Some(s) = &t.schema_text {
        a.push("--json-schema".into());
        a.push(s.clone());
    }
    if t.max_turns > 0 {
        a.push("--max-turns".into());
        a.push(t.max_turns.to_string());
    }
    for d in t.add_dirs.iter().filter(|d| !d.is_empty()) {
        a.push("--add-dir".into());
        a.push(d.clone());
    }
    if !t.thread.is_empty() {
        a.push("--resume".into());
        a.push(t.thread.clone());
        if t.fork {
            a.push("--fork-session".into());
        }
    } else if !t.new_thread.is_empty() {
        a.push("--session-id".into());
        a.push(t.new_thread.clone());
    }
    a
}

// ------------------------------------------------------------------------- the work argv (work mode, design v1)

/// (work mode, `docs/work-mode.md`) The tools a WORKER child runs with: the reviewer's read
/// tools plus the write tools and Bash - a worker edits the repository; a reviewer never does.
pub const WORK_TOOLS_ARG: &str = "Read,Edit,Write,Grep,Glob,Bash";
/// (work mode) A worker runs under `acceptEdits`: its edits land, every other action follows
/// the allow list.
pub const WORK_PERMISSION_MODE: &str = "acceptEdits";
/// (work mode) The default `--allowedTools` of a work run (`--allow` replaces the list; a
/// pattern naming git is refused on the command line - a worker never commits).
pub const WORK_DEFAULT_ALLOWS: &[&str] = &[
    "Bash(cargo test:*)",
    "Bash(cargo check:*)",
    "Bash(cargo clippy:*)",
    "Bash(cargo fmt:*)",
];
/// (work mode) `--max-turns` of a work run (the CLI's default).
pub const WORK_MAX_TURNS_DEFAULT: u32 = 80;
/// (work mode) The fixed preamble of every work run's prompt - a contract with the worker,
/// tested verbatim.
pub const WORK_PREAMBLE: &str = "You are a coding worker inside this repository. Do only what the brief asks, touch only the files it names or clearly implies, never run git, never leave the repository, and never commit. Finish with a final report: what you changed (file list), the exact test commands you ran and their result counts, any deviation from the brief and why, and what you could not do.";

/// The options of one worker run (the work-mode counterpart of [`ClaudeArgs`]).
#[derive(Debug, Clone, Default)]
pub struct ClaudeWorkArgs {
    /// The model id (the roster entry's, or the `--model` override).
    pub model: String,
    /// The effort to send (`--effort`), when one is sent.
    pub effort: Option<String>,
    /// `--max-turns`.
    pub max_turns: u32,
    /// The `--allowedTools` patterns, joined by ','.
    pub allowed_tools: Vec<String>,
    /// The minted session id (`--session-id`), or the session to continue when `resume`.
    pub session_id: String,
    /// (work mode, quota resume) Continue `session_id` with `--resume` instead of minting it
    /// with `--session-id` - the same tools and flags, the same child session.
    pub resume: bool,
}

/// The argv of one worker run after the launcher: the review argv WITHOUT `--restricted` (it
/// would remove the write tools), with [`WORK_PERMISSION_MODE`], the worker tool set and the
/// allow list. The prompt travels on stdin.
pub fn work_args(t: &ClaudeWorkArgs) -> Vec<String> {
    let mut a: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--strict-mcp-config",
        "--disable-slash-commands",
        "--permission-mode",
        WORK_PERMISSION_MODE,
        "--tools",
        WORK_TOOLS_ARG,
        "--allowedTools",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    a.push(t.allowed_tools.join(","));
    a.push("--model".into());
    a.push(t.model.clone());
    if let Some(e) = t.effort.as_ref().filter(|e| !e.trim().is_empty()) {
        a.push("--effort".into());
        a.push(e.clone());
    }
    a.push("--max-turns".into());
    a.push(t.max_turns.to_string());
    if t.resume {
        a.push("--resume".into());
    } else {
        a.push("--session-id".into());
    }
    a.push(t.session_id.clone());
    a
}

/// `ConvertTo-ClaudeToken`: a short identifier as the CLI reported it (authMethod, apiProvider,
/// apiKeySource, a permission mode), `""` when absent, `unrecognized` for anything else.
pub fn token(value: Option<&Value>) -> String {
    match value.and_then(|v| v.as_str()) {
        Some(s) if !s.trim().is_empty() => {
            if re(r"^[A-Za-z][A-Za-z0-9_.-]{0,39}$").is_match(s) {
                s.to_string()
            } else {
                "unrecognized".to_string()
            }
        }
        _ => String::new(),
    }
}

/// The lab of an endpoint entry by its base URL's host (`Get-EntryLab` through
/// `Get-TelemetryVendorByHost`, wave 29b E5): the vendor table's `Lab` of the class whose host the
/// URL's host equals or ends with (`.` + it) - openai.com / chatgpt.com openai, z.ai / bigmodel.cn
/// zhipu, xiaomimimo.com xiaomi, kimi.ai / moonshot.ai moonshot, api.minimax.io / .cn minimax;
/// `""` for another host (or a class without a lab: byteplus, alibaba).
pub fn lab_of_host(host: &str) -> &'static str {
    let h = host.to_lowercase();
    let is = |d: &str| h == d || h.ends_with(&format!(".{d}"));
    if is("openai.com") || is("chatgpt.com") {
        "openai"
    } else if is("z.ai") || is("bigmodel.cn") {
        "zhipu"
    } else if is("xiaomimimo.com") {
        "xiaomi"
    } else if is("kimi.ai") || is("moonshot.ai") {
        "moonshot"
    } else if is("api.minimax.io") || is("api.minimax.cn") {
        "minimax"
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_model_table_and_the_family_rule() {
        assert!(model_problem("claude-opus-5-5[1m]", "subscription").is_empty());
        assert!(model_problem("claude-haiku-5-5", "api-key").is_empty());
        assert!(model_problem("sonnet", "").is_empty());
        // The current Fable is in the table.
        assert!(model_problem("claude-fable-5-2", "subscription").is_empty());
        assert!(model_problem("claude-fable-5-2[1m]", "api-key").is_empty());
        assert_eq!(model_family("claude-fable-5-2"), "fable");
        assert_eq!(
            model_problem("gpt-5.1", "subscription"),
            "is not in the claude engine's model table, nor of the published Claude shape claude-(fable|opus|sonnet|haiku)-<digits>[-<digits>] (opus, sonnet, haiku, fable, claude-fable-5-2, claude-fable-5-1, claude-fable-5, claude-opus-5-6, claude-opus-5-5, claude-opus-5, claude-opus-4-8, claude-opus-4-7, claude-opus-4-6, claude-sonnet-5-6, claude-sonnet-5-5, claude-sonnet-5, claude-sonnet-4-6, claude-haiku-5-5, claude-haiku-4-5; each may end with [1m])"
        );
        // An id of an unknown family is still refused.
        assert!(!model_problem("claude-nonexistent-9", "subscription").is_empty());
        // (Part B) a NEW id of a known family is accepted by the published shape without a release.
        assert!(model_problem("claude-opus-6-1", "subscription").is_empty());
        assert!(model_problem("claude-sonnet-7", "api-key").is_empty());
        assert!(model_problem("claude-opus-6-1[1m]", "subscription").is_empty());
        assert!(is_published_claude_shape("claude-opus-6-1"));
        assert!(is_published_claude_shape("claude-sonnet-7"));
        assert!(!is_published_claude_shape("claude-nonexistent-9"));
        assert!(!is_published_claude_shape("claude-opus"));
        assert!(!is_published_claude_shape("CLAUDE-OPUS-5-5"));
        assert!(!is_published_claude_shape("opus-5-5"));
        assert_eq!(model_family("claude-opus-5-5[1m]"), "opus");
        assert_eq!(model_family("Sonnet"), "sonnet");
        assert_eq!(model_family("glm-5.3"), "");
        assert!(is_alias("haiku[1m]"));
        assert!(!is_alias("claude-haiku-5-5"));
        assert!(model_match("sonnet", "claude-sonnet-5-5", false));
        assert!(model_match("claude-sonnet-5-5", "sonnet", false));
        assert!(model_match("claude-opus-5-5[1m]", "claude-opus-5-5", true));
        assert!(!model_match("sonnet", "claude-sonnet-5-5", true));
        assert!(!model_match("sonnet", "claude-opus-5-5", false));
    }

    /// (wave 4f, F25-3) The plugin's case rule: the table lookup is case-sensitive
    /// (`-cnotcontains`), the `[1m]` strip is not; the endpoint's E11 refusal lower-cases.
    #[test]
    fn the_model_table_is_case_sensitive_as_the_plugins() {
        let refused = "is not in the claude engine's model table";
        for m in [
            "OPUS",
            "Opus",
            "CLAUDE-HAIKU-5-5",
            "Claude-Sonnet-5-5[1m]",
            " opus",
        ] {
            for auth in ["subscription", "api-key", ""] {
                assert!(model_problem(m, auth).starts_with(refused), "{m} {auth}");
            }
        }
        for m in ["opus[1M]", "claude-haiku-5-5[1M]", "opus"] {
            assert!(model_problem(m, "subscription").is_empty(), "{m}");
        }
        // the normalisation that compares a SERVED model stays case-insensitive
        assert_eq!(model_base("CLAUDE-HAIKU-5-5[1M]"), "claude-haiku-5-5");
        assert!(model_match("OPUS", "claude-opus-5-5", false));
        // endpoint: a provider's id in capitals is taken; an Anthropic id in any case is not
        assert!(model_problem("GLM-5.3", "endpoint").is_empty());
        assert!(
            model_problem("CLAUDE-HAIKU-5-5", "endpoint").starts_with("is an Anthropic model id")
        );
        assert!(model_problem("glm-5.3[1M]", "endpoint").starts_with("is not a model id"));
    }

    #[test]
    fn the_endpoint_route_takes_the_providers_own_ids_only() {
        assert!(model_problem("glm-5.3", "endpoint").is_empty());
        assert!(model_problem("mimo-v2.6-pro[1m]", "endpoint").is_empty());
        assert!(model_problem("glm 5.3", "endpoint").starts_with("is not a model id"));
        for m in [
            "claude-sonnet-5-5",
            "sonnet",
            "Claude-Opus-5-5[1m]",
            "claude-haiku-9",
            "FABLE",
        ] {
            assert!(
                model_problem(m, "endpoint").starts_with("is an Anthropic model id"),
                "{m}"
            );
        }
    }

    #[test]
    fn the_endpoint_object() {
        let ep = endpoint_from_value(
            &json!({"base_url": "https://API.Z.AI/api/anthropic/", "env_key": "ZAI_KEY"}),
            "zai",
        )
        .unwrap();
        assert_eq!(ep.canonical, "https://api.z.ai/api/anthropic");
        assert_eq!(ep.host_name, "api.z.ai");
        assert_eq!(ep.timeout_ms, 3_000_000);
        assert_eq!(ep.plan, "zai");
        let bad = |v: Value| endpoint_from_value(&v, "").unwrap_err();
        assert_eq!(bad(json!("https://x")), "endpoint must be an object {\"base_url\": \"https://...\", \"env_key\": \"<VARIABLE NAME>\", \"timeout_ms\": <milliseconds, optional>}");
        assert_eq!(
            bad(json!({"base_url":"https://a.example/v","env_key":"ABC","model":"x"})),
            "endpoint has an unknown key 'model' (allowed: base_url, env_key, timeout_ms)"
        );
        for u in [
            "http://api.z.ai/api/anthropic",
            "https://user:SECRET@api.z.ai/x",
            "https://api.z.ai/x?key=SECRET",
            "/api/anthropic",
        ] {
            assert_eq!(
                bad(json!({"base_url": u, "env_key": "ABC"})),
                ENDPOINT_URL_WHY
            );
        }
        assert_eq!(
            bad(json!({"base_url":"https://a.example/v","env_key":"sk-SECRET"})),
            ENDPOINT_KEY_WHY
        );
        assert_eq!(
            bad(json!({"base_url":"https://a.example/v","env_key":"ABC","timeout_ms":5})),
            "endpoint.timeout_ms must be an integer from 60000 to 7200000 (milliseconds - API_TIMEOUT_MS; default 3000000; got 5)"
        );
        assert_eq!(
            endpoint_problem(None),
            "auth endpoint names no endpoint (the roster entry's \"endpoint\" object)"
        );
    }

    /// (F02-1 of the qwen engine's diff review) One reading decides an endpoint's host: a base URL
    /// is either accepted - and then the host `url::Url` reads (what the reviewer CLI connects to),
    /// the recorded `host_name` and `canonical_base_url`'s host are one string - or refused with the
    /// message that never echoes it.
    #[test]
    fn the_endpoint_host_is_the_host_the_url_parser_reads() {
        // the defect's shape: WHATWG reads the backslash as `/` (host evil.example), the
        // hand-written reading takes what follows the last `@` (host plan.example)
        let two = "https://evil.example\\@plan.example/v1";
        assert_eq!(
            url::Url::parse(two).unwrap().host_str(),
            Some("evil.example")
        );
        assert_eq!(crate::config::canonical_base_url(two).1, "plan.example");
        let ep = |u: &str| endpoint_from_value(&json!({"base_url": u, "env_key": "ABC"}), "");
        let accepted = [
            ("https://api.z.ai/api/anthropic", "api.z.ai"),
            ("HTTPS://API.Z.AI/api/anthropic/", "api.z.ai"),
            ("https://plan.example", "plan.example"),
            ("https://plan.example:8443/v1", "plan.example"),
            ("https://plan.example:443/v1", "plan.example"),
            ("https://my_plan.example/v1", "my_plan.example"),
            ("https://_plan.example/v1", "_plan.example"),
            ("https://[::1]:8443/v1", "[::1]"),
            ("https://[::ABCD]/v1", "[::abcd]"),
            ("https://127.0.0.1:9/seat/anthropic", "127.0.0.1"),
            ("https://xn--bcher-kva.example/v1", "xn--bcher-kva.example"),
            ("https://plan.example/v1@evil.example:443/x", "plan.example"),
            ("https://plan.example/a%2Fb%5Cc%40d", "plan.example"),
            ("https://api.kimi.ai/coding/", "api.kimi.ai"),
            (
                "https://token-plan-ams.xiaomimimo.com/v1",
                "token-plan-ams.xiaomimimo.com",
            ),
        ];
        for (u, host) in accepted {
            let e = ep(u).unwrap_or_else(|why| panic!("{u:?}: {why}"));
            assert_eq!(e.host_name, host, "{u:?}");
            assert_eq!(url::Url::parse(u).unwrap().host_str(), Some(host), "{u:?}");
            assert_eq!(crate::config::canonical_base_url(u).1, host, "{u:?}");
            assert_eq!(e.base_url, u, "the URL is kept as written");
        }
        let refused = [
            // a backslash: before an `@`, doubled, before the path, in place of the slashes
            "https://evil.example\\@plan.example/v1",
            "https://evil.example\\\\plan.example/v1",
            "https://plan.example\\v1",
            "https://plan.example/v1\\",
            "https:\\\\evil.example/v1",
            // userinfo, a second `@`
            "https://user@plan.example/v1",
            "https://user:pw@plan.example/v1",
            "https://@plan.example/v1",
            "https://a@b@plan.example/v1",
            // a %-escape in the authority
            "https://evil.example%40plan.example/v1",
            "https://evil.example%2Fplan.example/v1",
            "https://evil.example%5Cplan.example/v1",
            "https://plan%2Eexample/v1",
            // a tab, a CR, an LF, a blank (WHATWG drops the first three anywhere)
            "https://evil.exa\tmple/v1",
            "https://evil.example\r@plan.example/v1",
            "https://evil.example\n@plan.example/v1",
            "https://plan.example/v1\n",
            "https://plan.example/v 1",
            " https://plan.example/v1",
            "https://plan.example/v1 ",
            // non-ASCII in the host: a full-width dot, a Unicode name
            "https://evil\u{FF0E}example/v1",
            "https://b\u{fc}cher.example/v1",
            // an empty host
            "https://",
            "https:///v1",
            "https:///evil.example/v1",
            "https://:443/v1",
            // spellings the two readings normalise differently
            "https://[0:0:0:0:0:0:0:1]/v1",
            "https://0x7f.1/v1",
            "https://2130706433/v1",
            // a host that ends with a dot (the exact host comparisons would miss it)
            "https://plan.example./v1",
            "https://token-plan-ams.xiaomimimo.com./v1",
            "https://api.z.ai.",
            // the rest of the old rules
            "http://plan.example/v1",
            "https://plan.example/v1?",
            "https://plan.example/v1?x=1",
            "https://plan.example/v1#f",
            "https://plan.example:99999/v1",
            "https://plan.example:/v1",
            "https://plan.example/%zz",
            "https://xn--a.example/v1",
            "/api/anthropic",
        ];
        for u in refused {
            assert_eq!(ep(u).unwrap_err(), ENDPOINT_URL_WHY, "{u:?}");
        }
        assert!(!ENDPOINT_URL_WHY.contains("evil"));
    }

    /// (F02-1, F04-1) The property behind the table: for strings over a small alphabet of the
    /// characters the readings treat differently - a backslash, a tab, `@`, `%`, `?`, `#`, `[`,
    /// `]`, `x` (hex IPv4 numbers), an upper-case letter and a non-ASCII full-width dot - whenever
    /// an endpoint is accepted, its `host_name` is the LITERAL authority (between `://` and the first
    /// `/`, without the port, lower-cased; read here by hand, not through `canonical_base_url` or
    /// `agreed_host`) and the host `url::Url` reads; a string with a backslash, a tab or a non-ASCII
    /// character is never accepted. Many generated strings have a backslash before an `@` (the
    /// defect's two-host shape) and every one of them is refused.
    #[test]
    fn whenever_an_endpoint_is_accepted_the_url_parser_reads_its_host() {
        const ALPHABET: &[char] = &[
            'a', 'A', 'x', '.', '@', '\\', '/', ':', '%', '?', '#', '[', ']', '\t', '\u{FF0E}',
            '0', '1', '2', '3', '4', '5', '6', '7', '8', '9',
        ];
        // the literal authority's host, read by hand: up to the first `/`, without `:port` (an
        // IPv6 literal keeps its brackets), lower-cased
        fn literal_host(bu: &str) -> String {
            let rest = &bu[bu.find("://").expect("a scheme") + 3..];
            let authority = rest.split('/').next().unwrap_or("");
            let host = if authority.starts_with('[') {
                match authority.find(']') {
                    Some(close) => &authority[..=close],
                    None => authority,
                }
            } else {
                match authority.rfind(':') {
                    Some(colon) => &authority[..colon],
                    None => authority,
                }
            };
            host.to_ascii_lowercase()
        }
        let mut state: u64 = 0x2545_F491_4F6C_DD1D;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let (mut accepted, mut refused, mut two_host) = (0, 0, 0);
        for i in 0..3000 {
            let len = 1 + (next() % 14) as usize;
            let tail: String = (0..len)
                .map(|_| ALPHABET[(next() % ALPHABET.len() as u64) as usize])
                .collect();
            // a third of the strings start with a host letter, a third with an upper-case scheme
            let bu = match i % 3 {
                0 => format!("https://{tail}"),
                1 => format!("https://a{tail}"),
                _ => format!("HTTPS://A{tail}"),
            };
            if bu.find('\\').is_some_and(|b| bu[b..].contains('@')) {
                two_host += 1;
            }
            match endpoint_from_value(&json!({"base_url": bu, "env_key": "ABC"}), "") {
                Ok(ep) => {
                    accepted += 1;
                    assert!(
                        !bu.contains('\\') && !bu.contains('\t') && bu.is_ascii(),
                        "{bu:?}"
                    );
                    let literal = literal_host(&bu);
                    assert_eq!(ep.host_name, literal, "{bu:?}");
                    let parsed = url::Url::parse(&bu).unwrap();
                    assert_eq!(parsed.host_str(), Some(literal.as_str()), "{bu:?}");
                }
                Err(why) => {
                    refused += 1;
                    assert_eq!(why, ENDPOINT_URL_WHY, "{bu:?}");
                }
            }
        }
        assert!(
            accepted >= 100 && refused >= 100 && two_host >= 100,
            "{accepted} accepted, {refused} refused, {two_host} of the two-host shape: the property is not exercised"
        );
    }

    /// (F02-1) The cross-check with Node (the runtime of the reviewer CLIs): of 5.7 million strings
    /// the endpoint pattern takes, `new URL()` of Node 26 names another host than the literal
    /// authority only for IPv4 number forms and non-normalised IPv6 literals - the 2011 distinct
    /// hosts of the fixture (`host<TAB>host Node names`). Every one of them is refused as an
    /// endpoint host, and `agreed_host` vouches for none of them.
    #[test]
    fn every_host_node_normalises_is_refused() {
        let rows = include_str!("../tests/fixtures/endpoint_hosts_node_normalises.tsv");
        let (mut n, mut accepted, mut vouched) = (0, Vec::new(), Vec::new());
        for line in rows.lines() {
            let line = line.strip_suffix('\r').unwrap_or(line);
            if line.is_empty() {
                continue;
            }
            let (host, _node) = line
                .split_once('\t')
                .unwrap_or_else(|| panic!("not host<TAB>host: {line:?}"));
            n += 1;
            let bu = format!("https://{host}/v1");
            if endpoint_from_value(&json!({"base_url": bu, "env_key": "ABC"}), "").is_ok() {
                accepted.push(line.to_string());
            }
            if crate::config::agreed_host(&bu).is_some() {
                vouched.push(line.to_string());
            }
        }
        assert_eq!(n, 2011, "the fixture's rows");
        assert!(accepted.is_empty(), "accepted: {accepted:?}");
        assert!(vouched.is_empty(), "agreed_host vouched for: {vouched:?}");
    }

    /// (F04-5) `endpoint_problem` applies the rule `endpoint_from_value` applies and requires the
    /// endpoint's `host_name` to be the host it yields: a hand-built endpoint whose host disagrees
    /// with its base URL cannot launch; the cases that existed before keep their messages.
    #[test]
    fn endpoint_problem_requires_the_agreed_host() {
        let good = endpoint_from_value(
            &json!({"base_url": "https://plan.example/v1", "env_key": "ABC"}),
            "",
        )
        .unwrap();
        assert_eq!(endpoint_problem(Some(&good)), "");
        let with = |base_url: &str, host_name: &str| ClaudeEndpoint {
            base_url: base_url.to_string(),
            host_name: host_name.to_string(),
            ..good.clone()
        };
        let mismatch =
            "endpoint.host_name is not the host of endpoint.base_url (the values are not shown)";
        // the host it carries is not its base URL's host
        assert_eq!(
            endpoint_problem(Some(&with("https://plan.example/v1", "evil.example"))),
            mismatch
        );
        assert_eq!(
            endpoint_problem(Some(&with("https://evil.example/v1", "plan.example"))),
            mismatch
        );
        assert_eq!(
            endpoint_problem(Some(&with("https://PLAN.example:8443/v1", "plan.example"))),
            ""
        );
        // a base URL the endpoint rule refuses, though it parses as https with a host
        for bu in [
            "https://evil.example\\@plan.example/v1",
            "https://plan.example./v1",
            "https://user@plan.example/v1",
            "https://0x7f.1/v1",
        ] {
            assert_eq!(
                endpoint_problem(Some(&with(bu, "plan.example"))),
                ENDPOINT_URL_WHY,
                "{bu:?}"
            );
        }
        // the cases that existed before: the same messages
        for bu in ["", "http://plan.example/v1", "/v1"] {
            assert_eq!(
                endpoint_problem(Some(&with(bu, "plan.example"))),
                "endpoint.base_url does not parse as an absolute https URL",
                "{bu:?}"
            );
        }
        let bad_key = ClaudeEndpoint {
            env_key: "sk-1".to_string(),
            ..good.clone()
        };
        assert_eq!(
            endpoint_problem(Some(&bad_key)),
            "endpoint.env_key is not a variable name"
        );
    }

    #[test]
    fn the_child_environment_is_an_allow_list() {
        let vars: Vec<(String, String)> = [
            ("Path", "C:\\x"),
            ("USERPROFILE", "C:\\u"),
            ("CLAUDE_CONFIG_DIR", "C:\\c"),
            ("ANTHROPIC_BASE_URL", "http://127.0.0.1:9/"),
            ("ANTHROPIC_API_KEY", "k"),
            ("CLAUDE_CODE_EFFORT_LEVEL", "max"),
            ("W29_OPERATOR_VAR", "x"),
            ("CODEX_CONSULT_TEST_MODE", "1"),
            ("FAKE_CLAUDE_REPLY", "r"),
        ]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        let s = child_environment(&vars, "subscription", None, "FAKE_CLAUDE_", true, "");
        assert!(s.names.contains(&"Path".to_string()));
        assert!(s.names.contains(&"CLAUDE_CONFIG_DIR".to_string()));
        assert!(s.names.contains(&"FAKE_CLAUDE_REPLY".to_string()));
        assert!(s.names.contains(&"DISABLE_AUTOUPDATER".to_string()));
        for absent in [
            "ANTHROPIC_BASE_URL",
            "ANTHROPIC_API_KEY",
            "CLAUDE_CODE_EFFORT_LEVEL",
            "W29_OPERATOR_VAR",
            "CODEX_CONSULT_TEST_MODE",
        ] {
            assert!(!s.names.iter().any(|n| n == absent), "{absent}");
        }
        assert!(s.removed.contains(&"W29_OPERATOR_VAR".to_string()));
        let a = child_environment(&vars, "api-key", None, "", true, "");
        assert!(a.names.contains(&"ANTHROPIC_API_KEY".to_string()));
        assert!(!a.names.iter().any(|n| n == "ANTHROPIC_BASE_URL"));
        assert_eq!(valid_pass_prefix("ANTHROPIC_"), "");
        assert_eq!(valid_pass_prefix("FAKE_CLAUDE_"), "FAKE_CLAUDE_");
        let ep = endpoint_from_value(
            &json!({"base_url":"https://api.z.ai/api/anthropic","env_key":"W29B_TOKEN"}),
            "zai",
        )
        .unwrap();
        let e = child_environment(&vars, "endpoint", Some(&ep), "", true, "tok");
        let pref: Vec<&String> = e
            .names
            .iter()
            .filter(|n| {
                n.starts_with("ANTHROPIC_") || n.starts_with("API_") || n.starts_with("CLAUDE")
            })
            .collect();
        assert_eq!(
            pref,
            vec![
                "ANTHROPIC_AUTH_TOKEN",
                "ANTHROPIC_BASE_URL",
                "API_TIMEOUT_MS",
                "CLAUDE_CONFIG_DIR"
            ]
        );
        assert!(e.problem.is_empty());
        let n = child_environment(&vars, "endpoint", Some(&ep), "", true, "");
        assert_eq!(
            n.problem,
            "env W29B_TOKEN not set (the token of auth endpoint)"
        );
        assert!(!n.names.iter().any(|x| x == "ANTHROPIC_AUTH_TOKEN"));
    }

    /// (0.2.5, F03-1) Every claude child - a turn of each auth and the launcher probe - is marked
    /// `C3_CHILD=1`, whatever the parent had (unset, `0`, a lower-case name); the mark is listed with
    /// the allowed names and the parent's own spelling is never in `removed`.
    #[test]
    fn every_claude_child_environment_is_marked_c3_child() {
        let value = |e: &ChildEnv, n: &str| {
            e.env
                .iter()
                .filter(|(k, _)| k.eq_ignore_ascii_case(n))
                .map(|(_, v)| v.clone())
                .collect::<Vec<_>>()
        };
        let ep = endpoint_from_value(
            &json!({"base_url":"https://api.z.ai/api/anthropic","env_key":"W25_TOKEN"}),
            "zai",
        )
        .unwrap();
        for parent in [None, Some(("C3_CHILD", "0")), Some(("c3_child", "x"))] {
            let mut vars: Vec<(String, String)> = vec![("Path".into(), "C:\\x".into())];
            if let Some((k, v)) = parent {
                vars.push((k.to_string(), v.to_string()));
            }
            for (case_insensitive, auth) in [
                (true, "subscription"),
                (true, "api-key"),
                (true, "endpoint"),
                (false, "subscription"),
            ] {
                let e = child_environment(&vars, auth, Some(&ep), "", case_insensitive, "tok");
                assert_eq!(value(&e, "C3_CHILD"), vec!["1"], "{auth} {parent:?}");
                assert!(e.names.contains(&"C3_CHILD".to_string()), "{auth}");
                assert!(
                    !e.removed.iter().any(|n| n.eq_ignore_ascii_case("C3_CHILD")),
                    "{auth} {parent:?}: {:?}",
                    e.removed
                );
            }
            let p = probe_environment(&vars, "endpoint", Some(&ep), "", true);
            assert_eq!(value(&p, "C3_CHILD"), vec!["1"], "probe {parent:?}");
            let p = probe_environment(&vars, "subscription", None, "", true);
            assert_eq!(value(&p, "C3_CHILD"), vec!["1"], "probe {parent:?}");
        }
    }

    /// (wave 4g, F32-1) The probe environment of auth endpoint is the turn's without its token:
    /// the roster's `ANTHROPIC_BASE_URL` and `API_TIMEOUT_MS` (not the parent's), no
    /// `ANTHROPIC_AUTH_TOKEN` (neither the parent's nor a token), no `ANTHROPIC_API_KEY`, no
    /// problem for the absent token; every other auth probes in auth subscription's environment.
    #[test]
    fn the_probe_environment_is_the_endpoint_turns_without_its_token() {
        let vars: Vec<(String, String)> = [
            ("Path", "C:\\x"),
            ("USERPROFILE", "C:\\u"),
            ("CLAUDE_CONFIG_DIR", "C:\\c"),
            ("ANTHROPIC_BASE_URL", "http://127.0.0.1:9/"),
            ("ANTHROPIC_AUTH_TOKEN", "parent-token-f32-1"),
            ("API_TIMEOUT_MS", "1"),
            ("ANTHROPIC_API_KEY", "k"),
            ("W32_TOKEN", "tok-f32-1"),
        ]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        let ep = endpoint_from_value(
            &json!({"base_url":"https://api.z.ai/api/anthropic","env_key":"W32_TOKEN"}),
            "zai",
        )
        .unwrap();
        let p = probe_environment(&vars, "endpoint", Some(&ep), "", true);
        let turn = child_environment(&vars, "endpoint", Some(&ep), "", true, "tok-f32-1");
        let value =
            |e: &ChildEnv, n: &str| e.env.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone());
        assert_eq!(
            value(&p, "ANTHROPIC_BASE_URL").as_deref(),
            Some("https://api.z.ai/api/anthropic")
        );
        assert_eq!(value(&p, "API_TIMEOUT_MS").as_deref(), Some("3000000"));
        assert_eq!(value(&p, "DISABLE_AUTOUPDATER").as_deref(), Some("1"));
        for absent in ["ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_API_KEY", "W32_TOKEN"] {
            assert!(!p.names.iter().any(|n| n == absent), "{absent}");
        }
        assert!(!p
            .env
            .iter()
            .any(|(_, v)| v.contains("tok-f32-1") || v.contains("parent-token-f32-1")));
        assert!(p.problem.is_empty(), "{}", p.problem);
        // the same shape as the turn's: every name of the turn but the token
        let mut want = turn.names.clone();
        want.retain(|n| n != "ANTHROPIC_AUTH_TOKEN");
        assert_eq!(p.names, want);
        // an unusable endpoint stays a problem
        assert!(!probe_environment(&vars, "endpoint", None, "", true)
            .problem
            .is_empty());
        // subscription and api-key: auth subscription's environment, no endpoint variables
        for auth in ["subscription", "api-key"] {
            let s = probe_environment(&vars, auth, None, "", true);
            assert_eq!(s.auth, "subscription");
            for absent in [
                "ANTHROPIC_AUTH_TOKEN",
                "ANTHROPIC_API_KEY",
                "ANTHROPIC_BASE_URL",
            ] {
                assert!(!s.names.iter().any(|n| n == absent), "{auth}: {absent}");
            }
        }
    }

    /// (wave 4f, F25-4) `{:?}` / `{:#?}` of the endpoint child environment name the variables and
    /// never print a value - the token least of all.
    #[test]
    fn the_child_environment_debug_never_prints_a_value() {
        let token = "tok-F25-4-0a1b2c3d4e5f";
        let vars: Vec<(String, String)> = [
            ("Path", "C:\\f25-4-path"),
            ("CLAUDE_CONFIG_DIR", "C:\\f25-4-config"),
            ("ANTHROPIC_AUTH_TOKEN", "parent-token-f25-4"),
        ]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        let ep = endpoint_from_value(
            &json!({"base_url":"https://api.z.ai/api/anthropic","env_key":"W29B_TOKEN"}),
            "zai",
        )
        .unwrap();
        let e = child_environment(&vars, "endpoint", Some(&ep), "", true, token);
        assert!(e
            .env
            .iter()
            .any(|(k, v)| k == "ANTHROPIC_AUTH_TOKEN" && v == token));
        for text in [format!("{e:?}"), format!("{e:#?}")] {
            assert!(!text.contains(token), "{text}");
            assert!(!text.contains("parent-token-f25-4"), "{text}");
            assert!(
                !text.contains("f25-4-path") && !text.contains("f25-4-config"),
                "{text}"
            );
            assert!(!text.contains("api.z.ai"), "{text}");
            assert!(text.contains("ANTHROPIC_AUTH_TOKEN"), "{text}");
            assert!(text.contains("<redacted>"), "{text}");
            assert!(text.contains("auth") && text.contains("endpoint"), "{text}");
        }
    }

    #[test]
    fn the_route_identities() {
        // (D7) engine + auth + model family; (E5) an endpoint ROUTE: the canonical base URL and the
        // token variable's NAME - the label, the model and the plan are no part of it
        let cfg = crate::config::config_not_found("C:/x/config.toml");
        let id = |model: &str, auth: &str, ep: Option<&ClaudeEndpoint>| {
            crate::lineage::resolve_reviewer_identity_auth(&crate::lineage::ReviewerIdentityQuery {
                config: &cfg,
                provider: "",
                model,
                openai_base_url: "",
                engine: "claude",
                launcher: "C:/x/claude.exe",
                auth,
                endpoint: ep,
            })
        };
        let opus = id("opus", "", None);
        assert_eq!(opus.compat_string, "cc-engine-v1|claude|subscription|opus");
        assert_eq!(opus.provider, "anthropic");
        assert_eq!(
            opus.fingerprint,
            id("claude-opus-5-5[1m]", "subscription", None).fingerprint
        );
        assert_eq!(
            id("sonnet", "api-key", None).compat_string,
            "cc-engine-v1|claude|api-key|sonnet"
        );
        assert_eq!(
            opus.provider_config["credential_mechanism"],
            serde_json::json!("subscription")
        );
        let ep = endpoint_from_value(
            &json!({"base_url":"https://API.Z.AI/api/anthropic/","env_key":"ZAI_KEY"}),
            "zai",
        )
        .unwrap();
        let r = id("glm-5.3", "endpoint", Some(&ep));
        assert_eq!(
            r.compat_string,
            "cc-engine-v1|claude|endpoint|https://api.z.ai/api/anthropic|ZAI_KEY"
        );
        let keys: Vec<&String> = r.provider_config.as_object().unwrap().keys().collect();
        assert_eq!(
            keys,
            vec![
                "engine",
                "launcher",
                "credential_mechanism",
                "base_url",
                "env_key",
                "plan"
            ]
        );
        assert!(id("glm-5.3", "endpoint", None)
            .error
            .contains("auth endpoint is not usable: auth endpoint names no endpoint"));
        assert!(id("", "", None)
            .error
            .starts_with("the claude engine needs a model"));
    }

    #[test]
    fn the_argv_and_its_quoting() {
        let a = claude_args(&ClaudeArgs {
            model: "sonnet".into(),
            effort: Some("high".into()),
            schema_text: Some("{\"a\":1}".into()),
            max_turns: 12,
            add_dirs: vec!["D:\\outside dir".into()],
            new_thread: "u".into(),
            ..Default::default()
        });
        assert_eq!(
            a.join(" "),
            "-p --output-format stream-json --verbose --restricted --strict-mcp-config --disable-slash-commands --tools Read,Grep,Glob --permission-mode dontAsk --model sonnet --effort high --json-schema {\"a\":1} --max-turns 12 --add-dir D:\\outside dir --session-id u"
        );
        let f = claude_args(&ClaudeArgs {
            model: "m".into(),
            thread: "t".into(),
            fork: true,
            new_thread: "ignored".into(),
            ..Default::default()
        });
        assert!(f.join(" ").ends_with("--resume t --fork-session"));
        assert_eq!(crt_arg("C:\\a b\\"), "\"C:\\a b\\\\\"");
        assert_eq!(crt_arg(""), "\"\"");
        assert_eq!(crt_arg("{\"a\":\"b\"}"), "\"{\\\"a\\\":\\\"b\\\"}\"");
        assert_eq!(schema_text("{\n  \"a\": \"x y\"\n}"), "{\"a\":\"x y\"}");
        assert_eq!(format_argv(&["a".into(), "b c".into()]), "a \"b c\"");
    }

    /// (work mode, design v1) The worker argv: the review flags minus `--restricted`, with
    /// `acceptEdits`, the worker tool set, the allow list joined by ',', the effort when sent
    /// and the default max turns of 80 - and the preamble verbatim (a contract with the worker).
    #[test]
    fn the_work_argv_and_the_preamble() {
        let allows: Vec<String> = WORK_DEFAULT_ALLOWS.iter().map(|s| s.to_string()).collect();
        let a = work_args(&ClaudeWorkArgs {
            model: "glm-5.3".into(),
            effort: Some("high".into()),
            max_turns: WORK_MAX_TURNS_DEFAULT,
            allowed_tools: allows,
            session_id: "u".into(),
            resume: false,
        });
        assert_eq!(
            a.join(" "),
            "-p --output-format stream-json --verbose --strict-mcp-config --disable-slash-commands --permission-mode acceptEdits --tools Read,Edit,Write,Grep,Glob,Bash --allowedTools Bash(cargo test:*),Bash(cargo check:*),Bash(cargo clippy:*),Bash(cargo fmt:*) --model glm-5.3 --effort high --max-turns 80 --session-id u"
        );
        // no effort sent -> no --effort; a custom allow list and max turns pass as given
        let b = work_args(&ClaudeWorkArgs {
            model: "m".into(),
            effort: None,
            max_turns: 12,
            allowed_tools: vec!["Bash(cargo test:*)".into()],
            session_id: "v".into(),
            resume: false,
        });
        assert_eq!(
            b.join(" "),
            "-p --output-format stream-json --verbose --strict-mcp-config --disable-slash-commands --permission-mode acceptEdits --tools Read,Edit,Write,Grep,Glob,Bash --allowedTools Bash(cargo test:*) --model m --max-turns 12 --session-id v"
        );
        // `--restricted` (which would remove the write tools) is never on a worker's argv
        assert!(!a.iter().any(|x| x == "--restricted"));
        assert!(!b.iter().any(|x| x == "--restricted"));
        // resume: the same argv but `--resume <session>` instead of `--session-id <session>`
        let r = work_args(&ClaudeWorkArgs {
            model: "m".into(),
            effort: None,
            max_turns: 12,
            allowed_tools: vec!["Bash(cargo test:*)".into()],
            session_id: "sess-1".into(),
            resume: true,
        });
        assert!(
            r.join(" ").ends_with("--max-turns 12 --resume sess-1"),
            "{r:?}"
        );
        assert!(!r.iter().any(|x| x == "--session-id"));
        // the preamble is a contract: it is tested verbatim
        assert_eq!(
            WORK_PREAMBLE,
            "You are a coding worker inside this repository. Do only what the brief asks, touch only the files it names or clearly implies, never run git, never leave the repository, and never commit. Finish with a final report: what you changed (file list), the exact test commands you ran and their result counts, any deviation from the brief and why, and what you could not do."
        );
        assert_eq!(WORK_MAX_TURNS_DEFAULT, 80);
        assert_eq!(WORK_DEFAULT_ALLOWS.len(), 4);
    }
}

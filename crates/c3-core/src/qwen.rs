//! (C3) The pure rules of the `qwen` engine (Alibaba Qwen Code CLI, `qwen -o stream-json`): its two
//! auth modes, which model ids it takes, which endpoint host is a flat Alibaba plan (the billing
//! guard), and the read of the user's own Qwen settings file in login mode. The runtime adapter lives
//! in `c3::engines::qwen`; the roster validator, the consult orchestrator and `c3 providers` share
//! these rules.
//!
//! Two auth modes, named like the claude and mimo engines' (the roster entry's `auth`):
//!
//! * `login` (the default) - the qwen CLI's own sign-in: the provider entry and key the user chose in
//!   the CLI (`/auth`), kept in the user's settings file (`~/.qwen/settings.json`). C3 passes no key
//!   variable and reads no secret: of that file it reads only `$version`,
//!   `security.auth.selectedType` and, of each `modelProviders.<protocol>[]` entry, its `id`, its
//!   `envKey` NAME and the HOST of its `baseUrl` ([`read_user_settings`]); everything else - the
//!   whole `env` object first of all - is skipped by the parser, never held.
//! * `endpoint` (explicit only) - the roster entry's `endpoint {base_url, env_key}` with
//!   `"auth": "endpoint"`, or, on a direct run, `--base-url` with `--key-env`. The endpoint is never
//!   invented: there is no default region and no default endpoint.

/// The qwen engine's auth modes, the default first (the roster's `auth`, the claude convention).
pub const AUTH_MODES: [&str; 2] = ["login", "endpoint"];

/// One flat Alibaba plan as the installed CLI's own provider presets define it: the key variable its
/// setup flow writes and the hosts of its base URLs. Read from `@qwen-code/qwen-code` 0.31.0
/// (`chunks/chunk-KN3PMH3K.js`: `tokenPlanProvider`, `codingPlanProvider`,
/// `qwencloudTokenPlanProvider`; the hosts and key variables are the same as 0.29.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanPreset {
    pub name: &'static str,
    pub key_env: &'static str,
    pub hosts: &'static [&'static str],
}

/// The flat plans (a subscription with a request allowance, not a per-token balance). Any other host
/// bills per token, the per-token `dashscope*.aliyuncs.com` and `maas.qianwenaiapi.com` /
/// `maas.qwencloudapi.com` presets included.
pub const PLAN_PRESETS: [PlanPreset; 3] = [
    PlanPreset {
        name: "Alibaba ModelStudio Token Plan",
        key_env: "BAILIAN_TOKEN_PLAN_API_KEY",
        hosts: &[
            "token-plan.cn-beijing.maas.aliyuncs.com",
            "token-plan.ap-southeast-1.maas.aliyuncs.com",
        ],
    },
    PlanPreset {
        name: "Alibaba ModelStudio Coding Plan",
        key_env: "BAILIAN_CODING_PLAN_API_KEY",
        hosts: &[
            "coding.dashscope.aliyuncs.com",
            "coding-intl.dashscope.aliyuncs.com",
        ],
    },
    PlanPreset {
        name: "QwenCloud Token Plan",
        key_env: "QWENCLOUD_TOKEN_PLAN_API_KEY",
        hosts: &[
            "token-plan.maas.qianwenaiapi.com",
            "token-plan.maas.qwencloudapi.com",
        ],
    },
];

/// The key variables of the CLI's Alibaba presets, plans and per-token alike (the per-token
/// `DASHSCOPE_API_KEY` and `QWENCLOUD_API_KEY`). A login-mode child gets none of them; the endpoint
/// mode passes only the ONE variable its endpoint names (that choice is the opt-in).
pub const API_KEY_VARS: [&str; 5] = [
    "BAILIAN_TOKEN_PLAN_API_KEY",
    "BAILIAN_CODING_PLAN_API_KEY",
    "QWENCLOUD_TOKEN_PLAN_API_KEY",
    "QWENCLOUD_API_KEY",
    "DASHSCOPE_API_KEY",
];

/// The settings version of the installed CLI (`SETTINGS_VERSION` in `@qwen-code/qwen-code` 0.29.5).
/// MEASURED (2026-12-09, a scratch copy with fabricated content as the lowest settings layer): a file
/// with `"$version": 4` is read and left as it was (size, mtime, hash); a file with an older or no
/// `$version` is MIGRATED - written back - by the CLI. So login mode uses the user's file only at
/// exactly this version ([`login_problem`]).
pub const SETTINGS_VERSION: i64 = 4;

/// (F03-4, layer 1) The qwen CLI versions the login mode runs on: `<major>.<minor>` of the release
/// line whose settings layers, migration and folder trust were MEASURED (0.29.5, 2026-12-09;
/// 0.31.0, 2026-12-27 on Linux). The
/// login mode makes the user's own settings file a layer of the run, and what a CLI version does
/// with that file (migrate, rewrite) is only known for a measured one.
pub const LOGIN_MEASURED_LINES: [(u64, u64); 2] = [(0, 29), (0, 31)];

/// Why the login mode does not run on the qwen CLI `version` (as `qwen --version` printed it in
/// C3's home; `""` = it runs): any version outside [`LOGIN_MEASURED_LINES`], or one that cannot be
/// read, is refused, naming the version and the endpoint mode.
pub fn login_version_problem(version: &str) -> String {
    let v = version.trim().trim_start_matches('v');
    let mut it = v.split('.');
    let num = |s: Option<&str>| -> Option<u64> {
        let s = s?;
        let d: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
        if d.is_empty() || (d.len() != s.len() && !s[d.len()..].starts_with('-')) {
            return None;
        }
        d.parse().ok()
    };
    let (major, minor) = (num(it.next()), num(it.next()));
    if let (Some(a), Some(b)) = (major, minor) {
        if LOGIN_MEASURED_LINES.contains(&(a, b)) {
            return String::new();
        }
    }
    let lines: Vec<String> = LOGIN_MEASURED_LINES
        .iter()
        .map(|(a, b)| format!("{a}.{b}.x"))
        .collect();
    format!(
        "the qwen CLI here is version {}, and C3 runs the login mode only on a version whose handling of the user's settings file was measured ({}) - the login mode makes that file a layer of the run; use the endpoint mode, or a measured version",
        if v.is_empty() {
            "unknown".to_string()
        } else {
            crate::one_line(v).chars().take(40).collect::<String>()
        },
        lines.join(", ")
    )
}

/// The values of the CLI's `model.reasoningEffort` (0.31.0; the CLI passes over any other with a
/// notice, so the turn would run at the model's default without a word in C3's record).
pub const EFFORTS: [&str; 6] = ["none", "low", "medium", "high", "xhigh", "max"];

/// The refusal of an effort level the CLI does not know (`""` = none asked for, or a known one).
pub fn effort_problem(effort: &str) -> String {
    let e = effort.trim();
    if e.is_empty() || EFFORTS.contains(&e) {
        return String::new();
    }
    format!(
        "'{}' is not a reasoning effort of the qwen CLI ({}); nothing was started",
        crate::one_line(e).chars().take(40).collect::<String>(),
        EFFORTS.join(", ")
    )
}

/// The plan of an endpoint host, `None` when the host bills per token.
pub fn plan_of_host(host: &str) -> Option<&'static PlanPreset> {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    PLAN_PRESETS.iter().find(|p| p.hosts.contains(&h.as_str()))
}

/// The plan a key variable NAME belongs to (`None` for any other name).
pub fn plan_of_key(name: &str) -> Option<&'static PlanPreset> {
    PLAN_PRESETS
        .iter()
        .find(|p| p.key_env.eq_ignore_ascii_case(name.trim()))
}

/// Every plan host, for the refusal texts.
pub fn plan_hosts() -> Vec<&'static str> {
    PLAN_PRESETS
        .iter()
        .flat_map(|p| p.hosts.iter().copied())
        .collect()
}

/// A model id the qwen engine passes to `-m` and writes into its provider entry: letters, digits,
/// `.`, `_`, `:`, `/` and `-`, starting with a letter or digit, at most 128 characters
/// (`qwen4-max`, `qwen3-coder-plus`). The CLI itself takes any string and falls back SILENTLY to
/// another model for an id its provider entries do not define (measured on 0.29.5) - the engine's
/// init guard compares the model the CLI reports with the requested one.
pub const MODEL_RE: &str = r"^[A-Za-z0-9][A-Za-z0-9._:/-]{0,127}$";

/// Whether `model` is a model id the qwen engine takes ([`MODEL_RE`]).
pub fn model_ok(model: &str) -> bool {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(MODEL_RE).expect("a valid built-in regex"))
        .is_match(model)
}

/// The refusal of a model id [`model_ok`] does not take (the id is shown: it is a model name).
pub fn model_problem(model: &str) -> String {
    if model_ok(model) {
        return String::new();
    }
    format!(
        "'{model}' is not a model id the qwen engine takes (letters, digits, '.', '_', ':', '/', '-', at most 128 characters, e.g. qwen4-max)"
    )
}

/// The billing guard of the endpoint mode: `""` when a qwen run may use the endpoint on `host`, else
/// the refusal. A plan host ([`PLAN_PRESETS`]) always passes; another host passes only when the roster
/// entry accepted per-token billing (`ext.c3.api_billing: "accepted"`). A direct run (`--base-url`, no
/// roster entry) has no place to accept it, so it takes a plan host only.
pub fn billing_problem(host: &str, api_billing_accepted: bool, from_roster: bool) -> String {
    if plan_of_host(host).is_some() || (from_roster && api_billing_accepted) {
        return String::new();
    }
    let how = if from_roster {
        "set \"ext\": {\"c3\": {\"api_billing\": \"accepted\"}} in the roster entry to allow it"
    } else {
        "a direct run (--base-url) takes a plan host only - name this endpoint in a roster entry with \"ext\": {\"c3\": {\"api_billing\": \"accepted\"}} to allow it"
    };
    format!(
        "refusing the qwen engine on `{host}`: it is not a flat Alibaba plan host ({}), and a key there bills per token; {how}.",
        plan_hosts().join(", ")
    )
}

// --------------------------------------------------------------------------- the user's settings

/// The largest user settings file C3 reads, in bytes; a larger file is refused unread.
pub const SETTINGS_MAX_BYTES: u64 = 1024 * 1024;

/// One `modelProviders.<protocol>[]` entry of the user's settings, as C3 reads it: its protocol key,
/// `id`, `envKey` (a variable NAME) and the HOST of its `baseUrl` - never the key, never the rest of
/// the URL, never any other field.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProviderEntry {
    pub protocol: String,
    pub id: String,
    pub env_key: String,
    /// The host of `baseUrl` as the endpoint mode reads one ([`crate::claude`]'s strict reading: the
    /// host the CLI connects to), lowercase, without port; `""` when the entry has no `baseUrl`.
    pub host: String,
    /// The entry has a `baseUrl` that reading refuses (not https, a user name, a query, a spelling
    /// two parsers read differently): no run uses it ([`login_billing_problem`]).
    pub bad_url: bool,
    /// `id`, `envKey` or `baseUrl` holds a `$`: the CLI expands environment variables in settings
    /// values, so what C3 read is not what the CLI would use.
    pub expands: bool,
}

/// What C3 reads of the user's Qwen settings file ([`read_user_settings`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserSignIn {
    /// `$version` when it is an integer.
    pub version: Option<i64>,
    /// `security.auth.selectedType` (`openai`, `qwen-oauth`, ...); `""` when none.
    pub selected_type: String,
    /// Every `modelProviders.<protocol>[]` entry, in file order.
    pub providers: Vec<ProviderEntry>,
}

/// Which rule of [`read_user_settings`] the file broke. It never carries any of the file's bytes - not
/// even the parser's message, which can quote them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsFileError {
    /// Larger than [`SETTINGS_MAX_BYTES`].
    TooLarge,
    /// Not one plain JSON object (not JSON - comments included -, or an array, a string, ...).
    NotAnObject,
    /// `security`, `security.auth` or `modelProviders` is not an object, `selectedType` no string, a
    /// protocol's providers no array, an entry no object or one of its three fields no string.
    BadShape,
    /// A name twice in one object C3 reads (the top level, `security`, `security.auth`,
    /// `modelProviders`, one entry): which of the two a reader keeps is the reader's choice.
    RepeatedName,
}

impl SettingsFileError {
    /// The rule, in words (no content).
    pub fn rule(self) -> String {
        match self {
            SettingsFileError::TooLarge => {
                format!("it is larger than {} KiB", SETTINGS_MAX_BYTES / 1024)
            }
            SettingsFileError::NotAnObject => {
                "it is not one plain JSON object (C3 reads no comments or trailing commas in it)".to_string()
            }
            SettingsFileError::BadShape => "`security.auth.selectedType` or a `modelProviders` entry does not have the shape C3 reads (objects, arrays of objects, string fields)".to_string(),
            SettingsFileError::RepeatedName => {
                "a name appears twice in one object C3 reads".to_string()
            }
        }
    }
}

type Why<'a> = &'a std::cell::Cell<Option<SettingsFileError>>;

fn set_why(why: Why<'_>, e: SettingsFileError) {
    if why.get().is_none() {
        why.set(Some(e));
    }
}

/// A map visitor that refuses a repeated key and gives each key to `f` (which reads or skips the
/// value). Generic over what `f` collects into `acc`.
fn visit_fields<'de, A, T, F>(mut map: A, why: Why<'_>, mut acc: T, mut f: F) -> Result<T, A::Error>
where
    A: serde::de::MapAccess<'de>,
    F: FnMut(&str, &mut A, &mut T) -> Result<(), A::Error>,
{
    use serde::de::Error;
    let mut seen = std::collections::BTreeSet::new();
    while let Some(name) = map.next_key::<String>()? {
        if !seen.insert(name.clone()) {
            set_why(why, SettingsFileError::RepeatedName);
            return Err(A::Error::custom("repeated name"));
        }
        f(&name, &mut map, &mut acc)?;
    }
    Ok(acc)
}

/// A string field: anything else is [`SettingsFileError::BadShape`].
fn string_value<'de, A: serde::de::MapAccess<'de>>(
    map: &mut A,
    why: Why<'_>,
) -> Result<String, A::Error> {
    map.next_value::<String>().inspect_err(|_| {
        set_why(why, SettingsFileError::BadShape);
    })
}

/// The visitor of the whole file: `$version`, `security` and `modelProviders` are read, every other
/// key's value - `env` first of all - is skipped by the parser ([`serde::de::IgnoredAny`]), never
/// materialised.
struct TopSeed<'a> {
    why: Why<'a>,
}

impl<'de> serde::de::DeserializeSeed<'de> for TopSeed<'_> {
    type Value = UserSignIn;

    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        d.deserialize_map(self)
    }
}

impl<'de> serde::de::Visitor<'de> for TopSeed<'_> {
    type Value = UserSignIn;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("one JSON object")
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        let why = self.why;
        visit_fields(map, why, UserSignIn::default(), |name, map, out| {
            match name {
                "$version" => {
                    out.version = map.next_value::<VersionValue>()?.0;
                }
                "security" => {
                    out.selected_type = map.next_value_seed(SecuritySeed { why })?;
                }
                "modelProviders" => {
                    out.providers = map.next_value_seed(ProvidersSeed { why })?;
                }
                _ => {
                    map.next_value::<serde::de::IgnoredAny>()?;
                }
            }
            Ok(())
        })
    }
}

/// `$version`: an integer, else `None` (its value is a number, nothing secret).
struct VersionValue(Option<i64>);

impl<'de> serde::Deserialize<'de> for VersionValue {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        Ok(VersionValue(v.as_i64()))
    }
}

/// `security`: only `auth` is read.
struct SecuritySeed<'a> {
    why: Why<'a>,
}

impl<'de> serde::de::DeserializeSeed<'de> for SecuritySeed<'_> {
    type Value = String;

    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        let why = self.why;
        d.deserialize_map(self).inspect_err(|_| {
            set_why(why, SettingsFileError::BadShape);
        })
    }
}

impl<'de> serde::de::Visitor<'de> for SecuritySeed<'_> {
    type Value = String;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("an object")
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        let why = self.why;
        visit_fields(map, why, String::new(), |name, map, out| {
            if name == "auth" {
                *out = map.next_value_seed(AuthSeed { why })?;
            } else {
                map.next_value::<serde::de::IgnoredAny>()?;
            }
            Ok(())
        })
    }
}

/// `security.auth`: only `selectedType` is read (an `apiKey` there is skipped, never held).
struct AuthSeed<'a> {
    why: Why<'a>,
}

impl<'de> serde::de::DeserializeSeed<'de> for AuthSeed<'_> {
    type Value = String;

    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        let why = self.why;
        d.deserialize_map(self).inspect_err(|_| {
            set_why(why, SettingsFileError::BadShape);
        })
    }
}

impl<'de> serde::de::Visitor<'de> for AuthSeed<'_> {
    type Value = String;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("an object")
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        let why = self.why;
        visit_fields(map, why, String::new(), |name, map, out| {
            if name == "selectedType" {
                *out = string_value(map, why)?;
            } else {
                map.next_value::<serde::de::IgnoredAny>()?;
            }
            Ok(())
        })
    }
}

/// `modelProviders`: `<protocol>: [entry, ...]`.
struct ProvidersSeed<'a> {
    why: Why<'a>,
}

impl<'de> serde::de::DeserializeSeed<'de> for ProvidersSeed<'_> {
    type Value = Vec<ProviderEntry>;

    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        let why = self.why;
        d.deserialize_map(self).inspect_err(|_| {
            set_why(why, SettingsFileError::BadShape);
        })
    }
}

impl<'de> serde::de::Visitor<'de> for ProvidersSeed<'_> {
    type Value = Vec<ProviderEntry>;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("an object")
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        let why = self.why;
        visit_fields(map, why, Vec::new(), |name, map, out| {
            let list = map.next_value_seed(EntryListSeed {
                why,
                protocol: name,
            })?;
            out.extend(list);
            Ok(())
        })
    }
}

/// One protocol's providers: an array of entries.
struct EntryListSeed<'a> {
    why: Why<'a>,
    protocol: &'a str,
}

impl<'de> serde::de::DeserializeSeed<'de> for EntryListSeed<'_> {
    type Value = Vec<ProviderEntry>;

    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        let why = self.why;
        d.deserialize_seq(self).inspect_err(|_| {
            set_why(why, SettingsFileError::BadShape);
        })
    }
}

impl<'de> serde::de::Visitor<'de> for EntryListSeed<'_> {
    type Value = Vec<ProviderEntry>;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("an array")
    }

    fn visit_seq<S: serde::de::SeqAccess<'de>>(self, mut seq: S) -> Result<Self::Value, S::Error> {
        let mut out = Vec::new();
        while let Some(e) = seq.next_element_seed(EntrySeed {
            why: self.why,
            protocol: self.protocol,
        })? {
            out.push(e);
        }
        Ok(out)
    }
}

/// One entry: `id`, `envKey` and `baseUrl` (only its host is kept) are read; every other field -
/// an `apiKey`, `generationConfig`, ... - is skipped by the parser.
struct EntrySeed<'a> {
    why: Why<'a>,
    protocol: &'a str,
}

impl<'de> serde::de::DeserializeSeed<'de> for EntrySeed<'_> {
    type Value = ProviderEntry;

    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        let why = self.why;
        d.deserialize_map(self).inspect_err(|_| {
            set_why(why, SettingsFileError::BadShape);
        })
    }
}

impl<'de> serde::de::Visitor<'de> for EntrySeed<'_> {
    type Value = ProviderEntry;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("an object")
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        let why = self.why;
        let start = ProviderEntry {
            protocol: self.protocol.to_string(),
            ..ProviderEntry::default()
        };
        visit_fields(map, why, start, |name, map, out| {
            match name {
                "id" => {
                    out.id = string_value(map, why)?;
                    out.expands |= out.id.contains('$');
                }
                "envKey" => {
                    out.env_key = string_value(map, why)?;
                    out.expands |= out.env_key.contains('$');
                }
                "baseUrl" => {
                    let url = string_value(map, why)?;
                    out.expands |= url.contains('$');
                    match crate::claude::endpoint_url_host(&url) {
                        Some(host) => out.host = host,
                        None => out.bad_url = true,
                    }
                }
                _ => {
                    map.next_value::<serde::de::IgnoredAny>()?;
                }
            }
            Ok(())
        })
    }
}

/// (C3) What C3 reads of the user's Qwen settings file (login mode): `$version`,
/// `security.auth.selectedType` and each `modelProviders.<protocol>[]` entry's `id`, `envKey` and
/// `baseUrl` host ([`UserSignIn`]). Every other value - the whole `env` object, an `apiKey`, MCP
/// servers, hooks, ... - is skipped by the parser and never copied into a value. A name twice in one
/// object C3 reads is refused ([`SettingsFileError::RepeatedName`]). `Err` names the rule the bytes
/// broke ([`SettingsFileError`]), never their content.
pub fn read_user_settings(bytes: &[u8]) -> Result<UserSignIn, SettingsFileError> {
    if bytes.len() as u64 > SETTINGS_MAX_BYTES {
        return Err(SettingsFileError::TooLarge);
    }
    // a UTF-8 byte order mark is not JSON, but editors write one
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    // first the syntax (one JSON value, nothing after it; values skipped), then the shape
    serde_json::from_slice::<serde::de::IgnoredAny>(bytes)
        .map_err(|_| SettingsFileError::NotAnObject)?;
    let why = std::cell::Cell::new(None);
    let mut de = serde_json::Deserializer::from_slice(bytes);
    serde::de::DeserializeSeed::deserialize(TopSeed { why: &why }, &mut de)
        .and_then(|v| de.end().map(|_| v))
        .map_err(|_| why.get().unwrap_or(SettingsFileError::NotAnObject))
}

/// (F02-3) The auth types (`security.auth.selectedType`) a login-mode run takes: the key types
/// whose credential is the variable a `modelProviders.<type>[]` entry names (`envKey`) and whose
/// endpoint is that entry's `baseUrl` - what the billing guard reads. Read from `@qwen-code/qwen-code`
/// 0.29.5 (`AuthType`: `openai`, `openai-responses`, `qwen-oauth`, `qwen-subscription`, `gemini`,
/// `vertex-ai`, `anthropic`). Refused: `qwen-oauth` and `qwen-subscription` (a sign-in, no entry
/// and no key - the CLI waives its key check for them), `vertex-ai` (the CLI may use Google's
/// Application Default Credentials, files C3 does not check), and any other or absent type (with
/// nothing selected the CLI infers the route from environment variables - `QWEN_OAUTH`,
/// `OPENAI_API_KEY` with `OPENAI_BASE_URL`, ... - which the user's settings `env` may set and C3
/// never reads).
pub const LOGIN_KEY_TYPES: [&str; 4] = ["openai", "openai-responses", "anthropic", "gemini"];

/// The refusal of a selected auth type outside [`LOGIN_KEY_TYPES`] (`None` = a key type), each
/// with the user's step in the CLI and the endpoint mode as the alternative.
pub fn login_type_problem(selected_type: &str) -> Option<String> {
    let t = selected_type.trim();
    if LOGIN_KEY_TYPES.contains(&t) {
        return None;
    }
    const STEP: &str = "run `qwen` and choose a key plan with /auth (an Alibaba Token or Coding Plan key, or another OpenAI-, Anthropic- or Gemini-compatible key), or use the endpoint mode";
    Some(match t {
        "" => format!(
            "the qwen CLI has no auth type selected (security.auth.selectedType) - with none the CLI picks its route from environment variables C3 does not check; {STEP}"
        ),
        "qwen-oauth" => format!(
            "the qwen CLI is signed in with Qwen OAuth (security.auth.selectedType `qwen-oauth`) - C3 takes only a key sign-in whose provider entry it can check; {STEP}"
        ),
        "qwen-subscription" => format!(
            "the qwen CLI is signed in with a Qwen subscription (security.auth.selectedType `qwen-subscription`) - C3 takes only a key sign-in whose provider entry it can check; {STEP}"
        ),
        "vertex-ai" => format!(
            "the qwen CLI's auth type is `vertex-ai`, which may use Google's Application Default Credentials (files C3 does not check); {STEP}"
        ),
        other => format!(
            "the qwen CLI's auth type `{}` is not one C3 knows (it takes {}); {STEP}",
            crate::one_line(other).chars().take(40).collect::<String>(),
            LOGIN_KEY_TYPES.join(", ")
        ),
    })
}

/// The provider entry a signed-in qwen run of `model` uses: the one entry under the selected auth
/// type's protocol whose `id` is `model`; the selected type must be a key type
/// ([`login_type_problem`]). `Err` says what is missing, with the user's step in the CLI.
pub fn login_entry<'a>(s: &'a UserSignIn, model: &str) -> Result<&'a ProviderEntry, String> {
    if let Some(why) = login_type_problem(&s.selected_type) {
        return Err(why);
    }
    let mine: Vec<&ProviderEntry> = s
        .providers
        .iter()
        .filter(|p| p.protocol == s.selected_type && p.id == model)
        .collect();
    match mine.as_slice() {
        [] => Err(format!(
            "the qwen CLI's sign-in (auth type `{}`) defines no model `{model}` (modelProviders.{}[].id) - choose it in the CLI with /auth or /model, or name another model in the roster entry",
            s.selected_type, s.selected_type
        )),
        [one] => Ok(one),
        _ => Err(format!(
            "the qwen CLI's sign-in defines the model `{model}` more than once under `{}` - C3 cannot tell which entry the CLI uses",
            s.selected_type
        )),
    }
}

/// Why a signed-in qwen run of `model` may not start (`""` = it may): the file's `$version` (exactly
/// [`SETTINGS_VERSION`], so the CLI never migrates - writes - the user's file), the entry
/// ([`login_entry`]), no environment reference in it, and the billing guard: the entry's host is a
/// plan host ([`plan_of_host`]), else the roster entry accepted per-token billing.
pub fn login_problem(
    s: &UserSignIn,
    model: &str,
    api_billing_accepted: bool,
    from_roster: bool,
) -> String {
    match s.version {
        Some(SETTINGS_VERSION) => {}
        Some(v) => {
            return format!(
                "the qwen settings file has \"$version\": {v}, and C3 uses it only at version {SETTINGS_VERSION} (at another version the CLI rewrites the file to migrate it) - start `qwen` once yourself so it migrates the file, or use the endpoint mode"
            )
        }
        None => {
            return format!(
                "the qwen settings file has no \"$version\" (the CLI would rewrite it to add one, version {SETTINGS_VERSION}) - start `qwen` once yourself so it migrates the file, or use the endpoint mode"
            )
        }
    }
    let entry = match login_entry(s, model) {
        Ok(e) => e,
        Err(why) => return why,
    };
    if entry.expands {
        return format!(
            "the qwen CLI's entry for `{model}` names an environment variable (`$...`) in its id, envKey or baseUrl - C3 cannot tell what the CLI would use; use the endpoint mode"
        );
    }
    login_billing_problem(entry, api_billing_accepted, from_roster)
}

/// The billing guard of the login mode over the entry the run uses: its `baseUrl` host is a plan
/// host, or the roster entry accepted per-token billing. A direct run has no place to accept it. A
/// `baseUrl` C3 cannot vouch for ([`ProviderEntry::bad_url`]) is refused either way.
pub fn login_billing_problem(
    entry: &ProviderEntry,
    api_billing_accepted: bool,
    from_roster: bool,
) -> String {
    if entry.bad_url {
        return format!(
            "refusing the qwen engine's sign-in route for `{}`: the baseUrl of its entry is not a plain https URL that C3 and the CLI read alike (the value is not shown) - correct it in the CLI with /auth, or use the endpoint mode.",
            entry.id
        );
    }
    if plan_of_host(&entry.host).is_some() || (from_roster && api_billing_accepted) {
        return String::new();
    }
    let host = if entry.host.is_empty() {
        "no baseUrl (the protocol's default endpoint)".to_string()
    } else {
        format!("`{}`", entry.host)
    };
    let key_note = match plan_of_key(&entry.env_key) {
        Some(p) => format!(
            " (its key variable `{}` is the {}'s, but the host is not one of that plan's)",
            entry.env_key, p.name
        ),
        None => String::new(),
    };
    let how = if from_roster {
        "set \"ext\": {\"c3\": {\"api_billing\": \"accepted\"}} in the roster entry to allow it"
    } else {
        "a direct run takes a plan only - use a roster entry with \"ext\": {\"c3\": {\"api_billing\": \"accepted\"}} to allow it"
    };
    format!(
        "refusing the qwen engine's sign-in route for `{}`: its entry uses {host}{key_note}, not a flat Alibaba plan host ({}), and it bills per token; {how}.",
        entry.id,
        plan_hosts().join(", ")
    )
}

/// The `c3 providers` line of a signed-in model whose sign-in passed [`login_problem`] (its billing
/// guard aside). (F03-7) `api_billing` is the roster entry's own `ext.c3.api_billing` acceptance
/// (`None`: no roster entry - a direct run, which takes a plan only): a per-token host is called
/// accepted only when the entry accepted it.
pub fn signed_in_summary(entry: &ProviderEntry, api_billing: Option<bool>) -> String {
    match plan_of_host(&entry.host) {
        Some(p) => format!(
            "signed in: model {} on a plan provider ({}, {}; key variable {})",
            entry.id, p.name, entry.host, entry.env_key
        ),
        None => format!(
            "signed in: model {} on {} ({}; key variable {})",
            entry.id,
            if entry.host.is_empty() {
                "the protocol's default endpoint"
            } else {
                entry.host.as_str()
            },
            match api_billing {
                Some(true) => "per-token billing accepted",
                Some(false) => "bills per token, not accepted by the roster entry",
                None => "bills per token; a direct run takes a plan only",
            },
            entry.env_key
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "sk-SECRET-MARKER-0123456789";

    fn user_file(version: &str, extra: &str) -> String {
        format!(
            r#"{{
  {version}
  "env": {{ "BAILIAN_TOKEN_PLAN_API_KEY": "{SECRET}", "QWEN_HOME": "C:\\evil", "nested": {{ "x": ["{SECRET}"] }} }},
  "security": {{ "auth": {{ "selectedType": "openai", "apiKey": "{SECRET}" }}, "folderTrust": {{ "enabled": false }} }},
  "mcpServers": {{ "m": {{ "command": "{SECRET}" }} }},
  "modelProviders": {{
    "openai": [
      {{ "id": "qwen4-max", "name": "[ModelStudio Token Plan] qwen4-max", "baseUrl": "https://Token-Plan.AP-Southeast-1.maas.aliyuncs.com:443/compatible-mode/v1", "envKey": "BAILIAN_TOKEN_PLAN_API_KEY", "apiKey": "{SECRET}", "generationConfig": {{ "x": "{SECRET}" }} }},
      {{ "id": "qwen-odd", "baseUrl": "https://user:{SECRET}@token-plan.ap-southeast-1.maas.aliyuncs.com/v1?k={SECRET}", "envKey": "X" }},
      {{ "id": "qwen-per-token", "baseUrl": "https://dashscope-intl.aliyuncs.com/compatible-mode/v1", "envKey": "DASHSCOPE_API_KEY" }}
    ],
    "anthropic": [ {{ "id": "qwen4-max", "baseUrl": "https://example.com", "envKey": "X" }} ]
  }}{extra}
}}"#
        )
    }

    #[test]
    fn the_settings_visitor_reads_the_named_fields_and_nothing_else() {
        let s = read_user_settings(user_file(r#""$version": 4,"#, "").as_bytes()).unwrap();
        assert_eq!(s.version, Some(4));
        assert_eq!(s.selected_type, "openai");
        assert_eq!(s.providers.len(), 4);
        assert_eq!(
            s.providers[0],
            ProviderEntry {
                protocol: "openai".into(),
                id: "qwen4-max".into(),
                env_key: "BAILIAN_TOKEN_PLAN_API_KEY".into(),
                host: "token-plan.ap-southeast-1.maas.aliyuncs.com".into(),
                bad_url: false,
                expands: false,
            }
        );
        assert!(s.providers[1].bad_url && s.providers[1].host.is_empty());
        assert_eq!(s.providers[3].protocol, "anthropic");
        // nothing under `env`, no `apiKey`, no password or query of the URL reaches the result
        let shown = format!("{s:?}");
        assert!(!shown.contains("SECRET"), "{shown}");
        assert!(!shown.contains("evil"), "{shown}");
    }

    #[test]
    fn a_value_under_env_cannot_reach_the_result_type() {
        // even an `env` that mimics the read fields keeps its values out
        let raw = format!(
            r#"{{"$version":4,"env":{{"security":{{"auth":{{"selectedType":"{SECRET}"}}}},"modelProviders":{{"openai":[{{"id":"{SECRET}","envKey":"{SECRET}","baseUrl":"https://{SECRET}.example"}}]}},"$version":"{SECRET}"}}}}"#
        );
        let s = read_user_settings(raw.as_bytes()).unwrap();
        assert_eq!(
            s,
            UserSignIn {
                version: Some(4),
                ..UserSignIn::default()
            }
        );
        assert!(!format!("{s:?}").contains("SECRET"));
        // an env that is no object at all is skipped the same way
        let s = read_user_settings(
            br#"{"env":[1,{"a":"b"}],"security":{"auth":{"selectedType":"openai"}}}"#,
        )
        .unwrap();
        assert_eq!(s.selected_type, "openai");
        assert_eq!(s.version, None);
    }

    #[test]
    fn broken_files_name_the_rule_never_the_bytes() {
        assert_eq!(
            read_user_settings(b"// a comment\n{}"),
            Err(SettingsFileError::NotAnObject)
        );
        assert_eq!(
            read_user_settings(b"[1]"),
            Err(SettingsFileError::NotAnObject)
        );
        assert_eq!(
            read_user_settings(b"{} {}"),
            Err(SettingsFileError::NotAnObject)
        );
        assert_eq!(
            read_user_settings(br#"{"security":{"auth":{"selectedType":1}}}"#),
            Err(SettingsFileError::BadShape)
        );
        assert_eq!(
            read_user_settings(br#"{"modelProviders":{"openai":{"id":"x"}}}"#),
            Err(SettingsFileError::BadShape)
        );
        assert_eq!(
            read_user_settings(br#"{"modelProviders":{"openai":["x"]}}"#),
            Err(SettingsFileError::BadShape)
        );
        assert_eq!(
            read_user_settings(br#"{"security":{},"security":{}}"#),
            Err(SettingsFileError::RepeatedName)
        );
        assert_eq!(
            read_user_settings(br#"{"modelProviders":{"openai":[{"id":"a","id":"b"}]}}"#),
            Err(SettingsFileError::RepeatedName)
        );
        // a repeated name inside a skipped value is the parser's business, not C3's
        assert!(read_user_settings(br#"{"env":{"A":"1","A":"2"}}"#).is_ok());
        let big = vec![b' '; SETTINGS_MAX_BYTES as usize + 1];
        assert_eq!(read_user_settings(&big), Err(SettingsFileError::TooLarge));
        // a byte order mark is accepted
        assert!(read_user_settings(b"\xEF\xBB\xBF{}").is_ok());
        for e in [
            SettingsFileError::TooLarge,
            SettingsFileError::NotAnObject,
            SettingsFileError::BadShape,
            SettingsFileError::RepeatedName,
        ] {
            assert!(!e.rule().is_empty());
        }
    }

    /// The host is the one the CLI's URL parser connects to, over https, or the entry is refused -
    /// also when the roster entry accepted per-token billing.
    #[test]
    fn a_base_url_the_cli_would_read_otherwise_is_refused() {
        let problem = |url: &str, accepted: bool| {
            let raw = serde_json::json!({
                "$version": 4,
                "security": { "auth": { "selectedType": "openai" } },
                "modelProviders": { "openai": [{ "id": "m", "baseUrl": url, "envKey": "K" }] },
            });
            let s = read_user_settings(raw.to_string().as_bytes()).unwrap();
            login_problem(&s, "m", accepted, true)
        };
        let plan = "token-plan.ap-southeast-1.maas.aliyuncs.com";
        assert_eq!(
            problem(&format!("https://{plan}/compatible-mode/v1"), false),
            ""
        );
        for url in [
            format!("https:/dashscope-intl.aliyuncs.com/://{plan}/../../compatible-mode/v1"),
            format!("https:\t//dashscope-intl.aliyuncs.com/@{plan}"),
            format!("https://dashscope-intl.aliyuncs.com\\@{plan}/v1"),
            format!("http://{plan}/compatible-mode/v1"),
            format!("https://user:pw-marker@{plan}/v1"),
            format!("{plan}/v1"),
            String::new(),
        ] {
            for accepted in [false, true] {
                let why = problem(&url, accepted);
                assert!(why.contains("plain https URL"), "{url:?}: {why}");
                assert!(!why.contains("pw-marker"), "{why}");
            }
        }
    }

    #[test]
    fn plan_hosts_and_key_names_match_the_cli_presets() {
        for host in [
            "token-plan.cn-beijing.maas.aliyuncs.com",
            "token-plan.ap-southeast-1.maas.aliyuncs.com",
            "coding.dashscope.aliyuncs.com",
            "coding-intl.dashscope.aliyuncs.com",
            "token-plan.maas.qianwenaiapi.com",
            "TOKEN-PLAN.MAAS.QWENCLOUDAPI.COM.",
        ] {
            assert!(plan_of_host(host).is_some(), "{host}");
        }
        for host in [
            "dashscope.aliyuncs.com",
            "dashscope-intl.aliyuncs.com",
            "maas.qianwenaiapi.com",
            "maas.qwencloudapi.com",
            "token-plan.ap-southeast-1.maas.aliyuncs.com.evil.example",
            "",
        ] {
            assert!(plan_of_host(host).is_none(), "{host}");
        }
        assert_eq!(
            plan_of_key("bailian_coding_plan_api_key").map(|p| p.name),
            Some("Alibaba ModelStudio Coding Plan")
        );
        assert!(plan_of_key("DASHSCOPE_API_KEY").is_none());
        for p in PLAN_PRESETS {
            assert!(API_KEY_VARS.contains(&p.key_env));
        }
    }

    #[test]
    fn the_endpoint_billing_guard() {
        assert_eq!(
            billing_problem("token-plan.ap-southeast-1.maas.aliyuncs.com", false, true),
            ""
        );
        assert_eq!(
            billing_problem("token-plan.ap-southeast-1.maas.aliyuncs.com", false, false),
            ""
        );
        let why = billing_problem("dashscope-intl.aliyuncs.com", false, true);
        assert!(why.contains("bills per token"), "{why}");
        assert!(why.contains("api_billing"), "{why}");
        assert_eq!(
            billing_problem("dashscope-intl.aliyuncs.com", true, true),
            ""
        );
        // a direct run cannot accept per-token billing
        let why = billing_problem("dashscope-intl.aliyuncs.com", true, false);
        assert!(why.contains("direct run"), "{why}");
    }

    #[test]
    fn the_login_route_needs_the_version_the_entry_and_a_plan() {
        let s = read_user_settings(user_file(r#""$version": 4,"#, "").as_bytes()).unwrap();
        assert_eq!(login_problem(&s, "qwen4-max", false, true), "");
        assert!(
            signed_in_summary(login_entry(&s, "qwen4-max").unwrap(), Some(false)).starts_with(
                "signed in: model qwen4-max on a plan provider (Alibaba ModelStudio Token Plan"
            )
        );
        // (F03-7) a per-token entry is called accepted only when the roster entry accepted it
        let per_token = login_entry(&s, "qwen-per-token").unwrap();
        assert!(signed_in_summary(per_token, Some(true)).contains("per-token billing accepted"));
        for billing in [Some(false), None] {
            let line = signed_in_summary(per_token, billing);
            assert!(!line.contains("accepted;"), "{line}");
            assert!(line.contains("bills per token"), "{line}");
        }
        let why = login_problem(&s, "qwen-per-token", false, true);
        assert!(why.contains("bills per token"), "{why}");
        assert_eq!(login_problem(&s, "qwen-per-token", true, true), "");
        assert!(login_problem(&s, "qwen-per-token", true, false).contains("direct run"));
        let why = login_problem(&s, "qwen9", false, true);
        assert!(why.contains("defines no model `qwen9`"), "{why}");
        // the version guard: an older or missing $version would be migrated (written) by the CLI
        let old = read_user_settings(user_file(r#""$version": 3,"#, "").as_bytes()).unwrap();
        assert!(login_problem(&old, "qwen4-max", false, true).contains("\"$version\": 3"));
        let none = read_user_settings(user_file("", "").as_bytes()).unwrap();
        assert!(login_problem(&none, "qwen4-max", false, true).contains("no \"$version\""));
        // no auth type selected
        let raw = br#"{"$version":4,"modelProviders":{"openai":[{"id":"qwen4-max","baseUrl":"https://coding.dashscope.aliyuncs.com/v1","envKey":"BAILIAN_CODING_PLAN_API_KEY"}]}}"#;
        let s = read_user_settings(raw).unwrap();
        let why = login_problem(&s, "qwen4-max", false, true);
        assert!(
            why.contains("/auth") && why.contains("endpoint mode"),
            "{why}"
        );
        assert!(why.contains("environment variables"), "{why}");
        // (F02-3) only a key type is taken - even when an entry on a plan host sits under the
        // selected sign-in's own name
        for (t, words) in [
            ("qwen-oauth", "Qwen OAuth"),
            ("qwen-subscription", "Qwen subscription"),
            ("vertex-ai", "Application Default Credentials"),
            ("use-credentials", "not one C3 knows"),
        ] {
            let raw = format!(
                r#"{{"$version":4,"security":{{"auth":{{"selectedType":"{t}"}}}},"modelProviders":{{"{t}":[{{"id":"qwen4-max","baseUrl":"https://coding.dashscope.aliyuncs.com/v1","envKey":"BAILIAN_CODING_PLAN_API_KEY"}}]}}}}"#
            );
            let s = read_user_settings(raw.as_bytes()).unwrap();
            let why = login_problem(&s, "qwen4-max", true, true);
            assert!(why.contains(words), "{t}: {why}");
            assert!(
                why.contains("/auth") && why.contains("endpoint mode"),
                "{t}: {why}"
            );
            assert!(login_entry(&s, "qwen4-max").is_err(), "{t}");
        }
        for t in LOGIN_KEY_TYPES {
            assert_eq!(login_type_problem(t), None, "{t}");
        }
        // an unknown type is shown capped, on one line
        let long = format!("x\n{}", "y".repeat(200));
        let why = login_type_problem(&long).unwrap();
        assert!(
            !why.contains('\n') && !why.contains(&"y".repeat(60)),
            "{why}"
        );
        // the selected key type must be the protocol the model's entry lives under
        let raw = br#"{"$version":4,"security":{"auth":{"selectedType":"anthropic"}},"modelProviders":{"openai":[{"id":"qwen4-max","baseUrl":"https://coding.dashscope.aliyuncs.com/v1","envKey":"BAILIAN_CODING_PLAN_API_KEY"}]}}"#;
        let s = read_user_settings(raw).unwrap();
        assert!(login_problem(&s, "qwen4-max", false, true).contains("defines no model"));
        // a plan key name on another host is named in the refusal
        let raw = br#"{"$version":4,"security":{"auth":{"selectedType":"openai"}},"modelProviders":{"openai":[{"id":"m","baseUrl":"https://proxy.example/v1","envKey":"BAILIAN_TOKEN_PLAN_API_KEY"}]}}"#;
        let s = read_user_settings(raw).unwrap();
        let why = login_problem(&s, "m", false, true);
        assert!(why.contains("Token Plan's, but the host is not"), "{why}");
        // an environment reference is refused
        let raw = br#"{"$version":4,"security":{"auth":{"selectedType":"openai"}},"modelProviders":{"openai":[{"id":"m","baseUrl":"$MY_URL","envKey":"K"}]}}"#;
        let s = read_user_settings(raw).unwrap();
        assert!(login_problem(&s, "m", true, true).contains("environment variable"));
        // a model twice under the selected protocol is ambiguous
        let raw = br#"{"$version":4,"security":{"auth":{"selectedType":"openai"}},"modelProviders":{"openai":[{"id":"m","baseUrl":"https://coding.dashscope.aliyuncs.com/v1"},{"id":"m","baseUrl":"https://x.example"}]}}"#;
        let s = read_user_settings(raw).unwrap();
        assert!(login_problem(&s, "m", false, true).contains("more than once"));
    }

    #[test]
    fn the_login_mode_runs_only_on_a_measured_cli_line() {
        for v in [
            "0.29.5",
            "0.29.0",
            "v0.29.12",
            "0.29.6-nightly.1",
            " 0.29.5\n",
            "0.31.0",
        ] {
            assert_eq!(login_version_problem(v), "", "{v}");
        }
        for v in [
            "0.30.0", "0.28.9", "1.29.0", "", "unknown", "0.2", "0.29x.1",
        ] {
            let why = login_version_problem(v);
            assert!(why.contains("endpoint mode"), "{v}: {why}");
            assert!(why.contains("0.29.x, 0.31.x"), "{v}: {why}");
        }
        assert!(login_version_problem("0.30.1").contains("version 0.30.1"));
        assert!(login_version_problem("").contains("version unknown"));
    }

    #[test]
    fn model_ids() {
        for m in ["qwen4-max", "qwen3-coder-plus", "qwen/qwen3.5:free", "Q1"] {
            assert!(model_ok(m), "{m}");
        }
        for m in ["", "-x", "a b", "a\"b", "a$b", &"x".repeat(129)] {
            assert!(!model_ok(m), "{m}");
            assert!(!model_problem(m).is_empty());
        }
    }
}

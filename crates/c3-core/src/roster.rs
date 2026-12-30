//! The reviewer roster format (`Read-ReviewerRoster`): fail-closed validation of the
//! roster JSON, plus the `codex_config` / `-CodexConfig` item rules
//! (`ConvertFrom-CodexConfigItems`).
//!
//! Wave 26 (companions decisions D1, D8, D12) adds four keys, all validated here to the
//! plugin's exact refusal wording: the per-entry `lab` (a non-empty string, kept canonical
//! lowercase - D1), `roles` (an array of role slugs the entry is willing to take - D8) and
//! `ext` (an object, the extension point of other implementations; validated only, never
//! read or written - D12), and the top-level `require` (`{"<purpose>": ["<reviewer>", ...]}`:
//! the reviewers a `-Panel` of that purpose must include - D7; every matcher must name an
//! entry at load or the roster is unusable) and `ext`. `roster_version` stays `1`.
//!
//! 0.6.0 (wave 29b, E5/E7 - C3 wave 1b): the per-entry `plan` (a slug naming the coding plan
//! whose quota the entry's route spends, on an entry of ANY engine - [`PLAN_SLUG_RE`]) and the
//! key `endpoint`; a `parallel` key may name a plan.
//!
//! 0.6.0 (wave 29 / 29b - C3 wave 4): the `claude` engine - `auth` `subscription` (the default) |
//! `api-key` | `endpoint`, a model of the engine's closed table (`[1m]` allowed) or, with auth
//! `endpoint`, the provider's own id (never an Anthropic one, E11), and the `endpoint` object
//! `{base_url, env_key, timeout_ms}` (required with auth `endpoint`, refused everywhere else).

use serde_json::Value;

use crate::lineage::{engine_spec, format_lineage, ENGINE_NAMES};

/// The consult purposes (`$script:ConsultPurposes`), the keys `require` may name.
pub const CONSULT_PURPOSES: &[&str] = &[
    "framing",
    "decision",
    "checkpoint",
    "core-contract",
    "acceptance",
    "diff-review",
    "stuck",
    "chore",
];

/// (0.6.0, wave 29b E5) The plan slug: 2 to 32 characters - lowercase letters, digits and `-`,
/// starting with a letter (`$script:PlanSlugRe`, matched case-sensitively).
pub const PLAN_SLUG_RE: &str = r"^[a-z][a-z0-9-]{1,31}$";

/// Whether `value` is a plan slug ([`PLAN_SLUG_RE`]).
pub fn is_plan_slug(value: &str) -> bool {
    regex::Regex::new(PLAN_SLUG_RE).unwrap().is_match(value)
}

/// (0.6.0, wave 29) A claude model's 1M-context suffix `[1m]` (any case) stripped - the rest of the
/// name obeys the roster's string rules.
fn strip_1m_suffix(v: &str) -> String {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"(?i)\[1m\]$").unwrap())
        .replace(v, "")
        .to_string()
}

/// The refusal `why` of a `plan` value that is not a slug (`at` is `entry <n>`; `got` the
/// value as compact JSON) - the plugin's exact wording.
pub fn plan_slug_problem(at: &str, got: &str) -> String {
    format!(
        "{at}: plan must be a slug of 2 to 32 characters - lowercase letters, digits and \"-\", starting with a letter (e.g. \"zai\"; got {got})"
    )
}

/// One validated roster entry.
#[derive(Debug, Clone, Default)]
pub struct RosterEntry {
    pub position: usize,
    pub provider: String,
    pub model: String,
    pub codex_config: Vec<String>,
    pub auth: String,
    /// `always` (the default), `weighty` or (0.6.0) `light`: with -Panel a weighty entry joins
    /// only on the weighty purposes (or -PanelAll); a light one joins on the light purposes and
    /// stands in on a weighty purpose only when no other entry of its provider label runs.
    pub panel: String,
    pub engine: String,
    pub engine_declared: bool,
    /// (wave 26, D1) the lab behind the model, canonical lowercase; `""` when the entry names
    /// none (the panel then derives it from the model id's prefix).
    pub lab: String,
    /// (wave 26, D8) the role slugs the entry is willing to take under a panel's `-Roles`.
    pub roles: Vec<String>,
    /// (wave 26b, D11) the member's own turn timeout in seconds (>= 60); `0` when the entry
    /// names none (the run then takes the purpose default). An explicit `--timeout-sec` still wins.
    pub timeout_sec: i64,
    /// (wave 26b, D12) the member's stall cut in seconds without an event (>= 0; `0` = off); `-1`
    /// when the entry names none (the run then takes `--stall-sec`, else 900, or 1800 at effort max / xhigh).
    pub stall_sec: i64,
    /// (wave 26b, D16) the reviewer's context window in tokens (>= 32000); `0` when the entry
    /// names none (no context budgeting for this reviewer).
    pub context_tokens: i64,
    /// (0.6.0, wave 29b E5) the coding plan whose quota this entry's route spends (a slug,
    /// [`PLAN_SLUG_RE`]); `""` when the entry names none. Every entry of one plan shares its
    /// quota (a usage limit on one route marks the others out) and its scheduling group.
    pub plan: String,
    /// (wave 9, D4) The plan's cap windows the entry declares under `ext.c3.plan_caps`
    /// (`monthly` | `weekly` | `daily`); empty when it declares none. The plugin validates `ext`
    /// as an object only, so the key is invisible to it.
    pub plan_caps: Vec<String>,
    /// (wave 9, D4) `ext.c3.reset_hint` - when the declared cap resets (see
    /// [`crate::plan::next_cap_reset`]); `""` when none.
    pub reset_hint: String,
    /// (0.2.3, work-mode quota resume) `ext.quota_window_sec` - how long after a worker run hits
    /// this entry's usage limit `c3 work` waits before it resumes the child when the reset time
    /// is unknown (seconds, >= 60); `0` when the entry names none (the run takes `--quota-window-sec`,
    /// else 18000 = 5 h). The plugin validates `ext` as an object only, so the key is invisible to it.
    pub quota_window_sec: i64,
    /// (0.2.4, work-mode F89-4) `ext.unrestricted` - the operator's opt-in to run a work worker
    /// without the `--allow` grammar and (for muse) with `--disable-sandbox`. `false` when the
    /// entry names none. Invisible to the plugin (ext is an object).
    pub unrestricted: bool,
    /// (0.2.4, reviewer-protection) `ext.on_request` - the entry is never seated automatically
    /// (not by the bare default, not by any panel draw, not by `--panel-all`). It runs only when
    /// named exactly: `--provider <label> --model <its model>`, or a `--require` matcher that names
    /// the entry itself (`#<n>` or `<provider> :: <model> [engine]`). `false` when the entry names
    /// none. Invisible to the plugin (ext is an object).
    pub on_request: bool,
    /// (0.2.4, reviewer-protection) `ext.reserve_percent` - a PROTECTED entry keeps back its last
    /// N % of every long budget window (1..=50); `0` when the entry names none. The entry is HELD
    /// (skipped by the bare default and the panel, refused when named) when, on any long non-stale
    /// window whose reset is still ahead, `used% >= min(elapsed% + N, 100 - N)` - unless the purpose
    /// is standing (acceptance / core-contract) or `--spend-reserve` is given. Invisible to the
    /// plugin (ext is an object).
    pub reserve_percent: i64,
    /// (0.6.0, wave 29b E1) The claude entry's endpoint (auth `endpoint` only; its `plan` is the
    /// entry's). (C3) A mimo entry's endpoint too (auth `endpoint` only, required there).
    pub endpoint: Option<crate::claude::ClaudeEndpoint>,
    /// (C3) `ext.c3.api_billing: "accepted"` - a mimo entry whose route is not the Xiaomi MiMo
    /// Token Plan may bill per token: an endpoint off the plan host, or the CLI's sign-in to the
    /// pay-as-you-go provider (the http engine's field of the same name, here on a roster entry;
    /// [`crate::mimo::billing_problem`], [`crate::mimo::login_billing_problem`]). `false` when the
    /// entry names none. Only a mimo entry takes it.
    pub api_billing_accepted: bool,
    /// (C3) `ext.c3.login_provider` - the mimo CLI provider id a login-mode entry's turns use
    /// (`xiaomi-token-plan-<region>`; another id only with `api_billing: "accepted"`,
    /// [`crate::mimo::login_provider_problem`]). `""` = discovered from the CLI at run time.
    pub login_provider: String,
    /// (C3-only, `ext.c3.inactive`) The operator marked this entry's plan or provider label
    /// inactive: it stays fully preconfigured but is invisible to selection, scheduling, probing
    /// and listing. Computed after the entries are built (an item names `plan` OR `provider`), so
    /// the roster positions stay stable - an inactive entry keeps its position. Invisible to the
    /// plugin (`ext` is a free-form object there).
    pub inactive: bool,
    /// (C3-only) The entry's `engine` is a syntactically valid engine name
    /// (`^[a-z][a-z0-9-]{0,31}$`) that this c3 build does not know - a half-upgraded machine
    /// reading a roster written by a newer one. The entry is parsed (so the roster still loads)
    /// but kept `inactive` and skips every engine-specific check (model requirement,
    /// `codex_config`/`auth` rules) that would otherwise refuse it.
    pub unknown_engine: bool,
    /// (0.2.19, `ext.c3.acceptor`) The operator marks the entry strong enough to accept a result:
    /// on the standing purposes (acceptance / core-contract) the bare default draws among the
    /// acceptors and a panel seats them first. `false` when the entry names none. A stand-in never
    /// inherits it from its primary. Invisible to the plugin (`ext` is an object there).
    pub acceptor: bool,
    /// (0.2.19, `ext.c3.stands_in_for`) The reviewer matcher the entry names as its primary (the
    /// syntax of `require`), as written (trimmed); `""` when the entry names none. Resolved by
    /// [`resolve_stand_ins`] into [`RosterEntry::stands_in_for`].
    pub stands_in_for_matcher: String,
    /// (0.2.19) The roster position of the entry this one stands in for: an automatic selection
    /// (the bare default, a panel draw, the standing walk) seats it only while that primary is out
    /// (unavailable or refused); named, it runs like any entry. `None` when it names none.
    pub stands_in_for: Option<usize>,
    /// (0.2.19, `ext.c3.arena`) The Arena board row this entry's model corresponds to, for when the
    /// automatic name matching cannot find it (trimmed, at most 80 characters); `None` when none.
    pub arena: Option<String>,
    /// (`c3 roster session`) For which roles this session's roster leaves the entry out, by
    /// [`SessionRole`]. Never read from the roster file; all `false` without a session roster.
    pub session_out: [bool; 3],
}

/// What a run asks of a roster entry, as a session's roster sorts it (`c3 roster session role`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionRole {
    /// Every consultation that is not an advisor's: diff-review, checkpoint, acceptance, none.
    Reviewer = 0,
    /// The purposes framing, decision and stuck.
    Advisor = 1,
    /// `c3 work`.
    Worker = 2,
}

impl SessionRole {
    pub const ALL: [SessionRole; 3] = [
        SessionRole::Reviewer,
        SessionRole::Advisor,
        SessionRole::Worker,
    ];

    /// The role a consultation of `purpose` asks for.
    pub fn of_purpose(purpose: &str) -> SessionRole {
        match purpose {
            "framing" | "decision" | "stuck" => SessionRole::Advisor,
            _ => SessionRole::Reviewer,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            SessionRole::Reviewer => "reviewer",
            SessionRole::Advisor => "advisor",
            SessionRole::Worker => "worker",
        }
    }
}

/// The roster of one session in force over the roster file (`c3 roster session`): what it says, for
/// the lines and records of a run. Which entries it leaves out is in [`RosterEntry::session_out`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionRoster {
    /// `only #1 zai, #3 kimi; advisor #3 kimi (this claude-code session)`.
    pub text: String,
    /// The ledger's record of it.
    pub record: Value,
    /// Per [`SessionRole`]: whether it limits who takes that role.
    pub limits: [bool; 3],
}

/// When (`YYYY-MM-DD`) and why a plan or a label was switched off; empty where nothing is recorded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OffMark {
    pub since: String,
    pub why: String,
}

/// The record of one item of `ext.c3.inactive`: as which kind of name it was switched off.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InactiveRecord {
    pub item: String,
    pub plan: Option<OffMark>,
    pub label: Option<OffMark>,
}

/// The roster (`Read-ReviewerRoster`'s result).
#[derive(Debug, Clone, Default)]
pub struct Roster {
    pub exists: bool,
    pub path: String,
    pub disabled: bool,
    pub entries: Vec<RosterEntry>,
    /// Ordinal, insertion-ordered `parallel` map: label -> n.
    pub parallel: Vec<(String, i64)>,
    /// (wave 26, D7) ordinal, insertion-ordered `require` map: purpose -> the reviewer
    /// matchers a `-Panel` of that purpose must include (each already validated to name an
    /// entry). Empty when the roster names no `require`.
    pub require: Vec<(String, Vec<String>)>,
    /// (M7b-b) The `http` reviewers parsed from the top-level `ext.c3.reviewers` extension
    /// (invisible to the plugin, which validates `ext` as an object only). They are also
    /// appended to [`Roster::entries`] as synthesized `http` entries so the panel and
    /// `c3 providers` see them; this list keeps their full request config, looked up by
    /// [`RosterEntry::position`]. Populated by the `c3` roster loader, never by
    /// [`validate_roster`] (which stays byte-parity with the plugin's validator).
    pub http_reviewers: Vec<crate::roster_ext::HttpReviewer>,
    /// (C3-only, `ext.c3.inactive`) The plan slugs or provider labels the operator marked inactive
    /// (trimmed, in file order). Each matches an entry by `entry.plan == item || entry.provider ==
    /// item`; the matched entries carry [`RosterEntry::inactive`]. Invisible to the plugin (`ext`
    /// is validated as an object only). Populated by [`validate_roster`].
    pub inactive: Vec<String>,
    /// (`ext.c3.inactive_meta`) When and why an item of [`Roster::inactive`] was switched off, as
    /// `c3 roster off` records it: `{"<item>": {"plan": {"since", "why"}, "label": {...}}}`. A
    /// sibling key, because an older c3 refuses a roster whose `inactive` holds anything but strings.
    /// An item without a readable record is off all the same; a broken record is a warning.
    pub inactive_meta: Vec<InactiveRecord>,
    /// (C3-only) Non-fatal roster warnings - currently just the one per entry whose `engine`
    /// this build does not know ([`RosterEntry::unknown_engine`]). The roster still loads; these
    /// are surfaced by `c3 providers` as `warning: ...` lines.
    pub warnings: Vec<String>,
    /// The session's roster in force; set by the `c3` loader of a routing path only, never here.
    pub session: Option<SessionRoster>,
    pub error: String,
}

impl Roster {
    /// Why this session's roster leaves `e` out of `role`; `None` when it does not.
    pub fn session_out(&self, e: &RosterEntry, role: SessionRole) -> Option<String> {
        e.session_out[role as usize].then(|| {
            format!(
                "outside this session's roster for the role {}",
                role.as_str()
            )
        })
    }

    /// The refusal when this session's roster leaves no active entry that `can` take `role`.
    pub fn session_nobody(
        &self,
        role: SessionRole,
        can: &dyn Fn(&RosterEntry) -> bool,
    ) -> Option<String> {
        let s = self.session.as_ref()?;
        let left = |e: &RosterEntry| !e.session_out[role as usize] && can(e);
        if !s.limits[role as usize] || self.active_entries().any(left) {
            return None;
        }
        Some(format!(
            "this session's roster leaves nobody for the role {} ({}); nothing was started - `c3 roster session show` lists it, `c3 roster session clear` ends it",
            role.as_str(),
            s.text
        ))
    }

    /// ` - this session's roster is in force: ...`, the end of a refusal; `""` without one.
    pub fn session_note(&self) -> String {
        self.session
            .as_ref()
            .map(|s| format!(" - this session's roster is in force: {}", s.text))
            .unwrap_or_default()
    }

    /// The entries that are NOT inactive, in roster order - the choke point every surface that
    /// selects, schedules, probes or lists reviewers/workers iterates instead of `entries`, so an
    /// inactive entry is invisible to it while its position stays stable (`entries` keeps it).
    pub fn active_entries(&self) -> impl Iterator<Item = &RosterEntry> {
        self.entries.iter().filter(|e| !e.inactive)
    }

    /// Whether `item` (a plan slug or a provider label) is on the inactive list.
    pub fn is_item_inactive(&self, item: &str) -> bool {
        self.inactive.iter().any(|i| i == item)
    }

    /// The record of `item` in `ext.c3.inactive_meta`, when it has a readable one.
    pub fn inactive_record(&self, item: &str) -> Option<&InactiveRecord> {
        self.inactive_meta.iter().find(|r| r.item == item)
    }

    /// Whether `item` is off as a plan and whether as a provider label. An item on the list is off
    /// as both; only when entries carry the name as a plan AND as a label does its record say which
    /// of the two is meant (an older c3 ignores the record and hides both).
    pub fn off_as(&self, item: &str) -> (bool, bool) {
        if !self.is_item_inactive(item) {
            return (false, false);
        }
        let both = self.entries.iter().any(|e| e.plan == item)
            && self.entries.iter().any(|e| e.provider == item);
        match self.inactive_record(item) {
            Some(r) if both => (r.plan.is_some(), r.label.is_some()),
            _ => (true, true),
        }
    }

    /// Mark every entry whose `plan` or `provider` is on [`Roster::inactive`] ([`Roster::off_as`]).
    /// Idempotent; called after the plugin entries are built (in [`validate_roster`]) and again by
    /// the `c3` loader after it appends the `ext.c3.reviewers` http entries, so both kinds carry the
    /// flag.
    pub fn apply_inactive(&mut self) {
        let off: Vec<(String, (bool, bool))> = self
            .inactive
            .iter()
            .map(|i| (i.clone(), self.off_as(i)))
            .collect();
        for e in self.entries.iter_mut() {
            e.inactive = off.iter().any(|(i, (plan, label))| {
                (*plan && !e.plan.is_empty() && *i == e.plan) || (*label && *i == e.provider)
            }) || e.unknown_engine;
        }
    }
}

/// `ext.c3.inactive_meta` of a roster, read leniently: what is not of the shape C3 writes gives a
/// warning and counts as no record (the item stays off), never a refused roster.
fn inactive_meta(data: &serde_json::Map<String, Value>) -> (Vec<InactiveRecord>, Vec<String>) {
    let (mut out, mut warnings) = (Vec::new(), Vec::new());
    let Some(meta) = data
        .get("ext")
        .and_then(|e| e.get("c3"))
        .and_then(|c| c.get("inactive_meta"))
    else {
        return (out, warnings);
    };
    let Some(items) = meta.as_object() else {
        warnings.push(format!(
            "ext.c3.inactive_meta must be an object (got {}) - ignored",
            compact(meta)
        ));
        return (out, warnings);
    };
    for (item, v) in items {
        let mark = |kind: &str| {
            v.get(kind).and_then(Value::as_object).map(|m| {
                let text = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                OffMark {
                    since: text("since"),
                    why: text("why"),
                }
            })
        };
        let record = InactiveRecord {
            item: item.trim().to_string(),
            plan: mark("plan"),
            label: mark("label"),
        };
        if record.plan.is_none() && record.label.is_none() {
            warnings.push(format!(
                "ext.c3.inactive_meta: '{item}' names neither \"plan\" nor \"label\" - ignored"
            ));
        } else {
            out.push(record);
        }
    }
    (out, warnings)
}

/// Every roster position of a `(provider, engine)` label, in roster order (`[]` when
/// none). This is the data behind the JSON `roster_positions` (wave 24b) and the
/// table's ROSTER column.
pub fn positions_for(entries: &[RosterEntry], provider: &str, engine: &str) -> Vec<i64> {
    entries
        .iter()
        .filter(|e| e.provider == provider && e.engine == engine)
        .map(|e| e.position as i64)
        .collect()
}

fn is_json_integer(v: &Value) -> bool {
    if v.is_i64() || v.is_u64() {
        return true;
    }
    if let Some(f) = v.as_f64() {
        return f.fract() == 0.0;
    }
    false
}

fn compact(v: &Value) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

/// `Get-RosterStringProblem` (wave 26b, D3): the first delimiter of the reviewer matcher
/// (`::`, `[`, `]`) or of the seed text (`|`, `,`) - or `#` (a position matcher) - found in a
/// roster string, quoted, else `None`. Blanks around the value are refused by the callers'
/// own checks.
fn roster_string_problem(value: &str) -> Option<&'static str> {
    ["::", "[", "]", "|", ",", "#"]
        .into_iter()
        .find(|d| value.contains(d))
}

/// `Get-IdentityStringProblem` (wave 27c, D10 / F30-9): THE character rule of a provider label and
/// a model id that the roster's validator and `CODEX_CONSULT_COORDINATOR` share - a non-empty
/// string without surrounding blanks and without the matcher's and the seed's delimiters
/// ([`roster_string_problem`]). Interior blanks are allowed. `None`, or why not (`is empty`,
/// `has surrounding blanks`, `must not contain '::'`).
pub fn identity_string_problem(value: &str) -> Option<String> {
    if value.trim().is_empty() {
        return Some("is empty".to_string());
    }
    if value != value.trim() {
        return Some("has surrounding blanks".to_string());
    }
    roster_string_problem(value).map(|d| format!("must not contain '{d}'"))
}

/// `ConvertTo-TomlBasicString`: escape backslash and double quote.
fn to_toml_basic_string(v: &str) -> String {
    v.replace('\\', "\\\\").replace('"', "\\\"")
}

/// `ConvertFrom-CodexConfigItems`: (items, error). `home_dir` supplies `~` expansion.
pub fn convert_from_codex_config_items(
    values: &[String],
    label: &str,
    home_dir: Option<&str>,
) -> (Vec<String>, String) {
    let mut items = Vec::new();
    let key_re = regex::Regex::new(r"^[A-Za-z0-9_.]+=.+$").unwrap();
    let tilde_re = regex::Regex::new(r"^~[\\/]").unwrap();
    let literal_re = regex::Regex::new(r#"^(["'0-9\[{]|true$|false$)"#).unwrap();
    let reserved = [
        "model",
        "model_provider",
        "profile",
        "model_reasoning_effort",
        "model_providers",
    ];
    for cfg_arg in values {
        let trimmed = cfg_arg.trim();
        if trimmed.is_empty() {
            continue;
        }
        for item in split_config_items(trimmed) {
            let item = item.trim();
            if !key_re.is_match(item) {
                return (
                    Vec::new(),
                    format!("{label} '{item}' is malformed: expected key=value (key: letters, digits, _ and .; a non-empty value)."),
                );
            }
            let eq = item.find('=').unwrap();
            let key = &item[..eq];
            let mut value = item[eq + 1..].to_string();
            if reserved.contains(&key) || key.starts_with("model_providers.") {
                return (
                    Vec::new(),
                    format!("{label} '{item}' is refused: {key} is part of the reviewer identity and effort the bridge records (use -Model / -Provider / -Effort; providers belong in the Codex config)."),
                );
            }
            if tilde_re.is_match(&value) {
                let home = home_dir.unwrap_or("");
                let home = home.trim_end_matches(['\\', '/']);
                value = format!("{home}{}", &value[1..]).replace('\\', "/");
            }
            if !literal_re.is_match(&value) {
                value = format!("\"{}\"", to_toml_basic_string(&value));
            }
            items.push(format!("{key}={value}"));
        }
    }
    (items, String::new())
}

/// Split a `-CodexConfig` string at commas that begin the next `key=` (the PowerShell
/// `,(?=\s*[A-Za-z0-9_.]+=)`, without lookahead).
fn split_config_items(s: &str) -> Vec<String> {
    let chars: Vec<char> = s.chars().collect();
    let key_start = regex::Regex::new(r"^\s*[A-Za-z0-9_.]+=").unwrap();
    let mut parts = Vec::new();
    let mut start = 0usize;
    for i in 0..chars.len() {
        if chars[i] == ',' {
            let rest: String = chars[i + 1..].iter().collect();
            if key_start.is_match(&rest) {
                parts.push(chars[start..i].iter().collect());
                start = i + 1;
            }
        }
    }
    parts.push(chars[start..].iter().collect());
    parts
}

/// `ConvertTo-SlugList` (wave 26, D3/D8): split every value at commas, trim, lower-case, drop
/// the empties, dedupe keeping the first, and validate each against the slug pattern
/// `^[a-z0-9][a-z0-9._-]{0,40}$`. Returns `(items, error)`; `error` is the plugin's exact
/// refusal (empty on success).
pub fn convert_to_slug_list(values: &[String], what: &str) -> (Vec<String>, String) {
    let re = regex::Regex::new(r"^[a-z0-9][a-z0-9._-]{0,40}$").unwrap();
    let mut items: Vec<String> = Vec::new();
    for v in values {
        for piece in v.split(',') {
            let trimmed = piece.trim();
            let s = trimmed.to_lowercase();
            if s.is_empty() {
                continue;
            }
            if !re.is_match(&s) {
                return (
                    Vec::new(),
                    format!("{what} '{trimmed}' is not a slug (lowercase letters, digits, dot, dash, underscore; at most 41 characters, starting with a letter or digit)"),
                );
            }
            if !items.contains(&s) {
                items.push(s);
            }
        }
    }
    (items, String::new())
}

/// `Resolve-ReviewerMatcher` (wave 26, D7): resolve one `-Require` / roster `require` matcher
/// against the entries validated so far - `#<n>` (the entry at position n), a bare provider
/// label (every entry of it), or `<provider> :: <model>`, either form with an optional
/// ` [<engine>]` suffix. Compared field by field on what the roster names (provider and model
/// ordinal, the engine), never on a display string. Returns `(positions, error)`; `positions`
/// is in roster order, `error` is the plugin's exact refusal (empty on success).
pub fn resolve_reviewer_matcher(entries: &[RosterEntry], matcher: &str) -> (Vec<i64>, String) {
    let fail = |why: String| (Vec::new(), why);
    let g = match parse_reviewer_matcher_grammar(matcher) {
        Ok(g) => g,
        Err(why) => return fail(why),
    };
    if let Some(pos) = g.position {
        let hit: Vec<i64> = entries
            .iter()
            .filter(|e| e.position as i64 == pos)
            .map(|e| e.position as i64)
            .collect();
        if hit.is_empty() {
            return fail(format!(
                "'{}' names no roster position (the roster has {} entries)",
                matcher.trim(),
                entries.len()
            ));
        }
        return (hit, String::new());
    }
    let provider = g.provider.unwrap_or_default();
    let hits: Vec<i64> = entries
        .iter()
        .filter(|e| {
            e.provider == provider
                && g.model.as_ref().is_none_or(|m| &e.model == m)
                && g.engine.as_ref().is_none_or(|en| &e.engine == en)
        })
        .map(|e| e.position as i64)
        .collect();
    if hits.is_empty() {
        return fail(format!("'{matcher}' matches no roster entry"));
    }
    (hits, String::new())
}

/// The parsed shape of a reviewer matcher, independent of any roster (`parse_reviewer_matcher_grammar`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MatcherGrammar {
    /// A `#<n>` roster position, when the matcher is one.
    pub position: Option<i64>,
    /// The provider label (`None` only for a `#<n>` position).
    pub provider: Option<String>,
    /// The model, when the matcher is `<provider> :: <model>`.
    pub model: Option<String>,
    /// The engine of a ` [<engine>]` suffix.
    pub engine: Option<String>,
}

/// (wave 27c, D10) The ONE grammar of a reviewer matcher — a `#<n>` position, a bare provider
/// label, or `<provider> :: <model>`, any form with an optional ` [<engine>]` suffix — shared by
/// the roster's `Resolve-ReviewerMatcher` and the `CODEX_CONSULT_COORDINATOR` matcher, so what the
/// roster accepts as a provider/model/engine string the coordinator value accepts. `Err` carries
/// the plugin's exact refusal `<why>` (the caller wraps it). Membership is NOT checked here — that
/// is the roster's (or the coordinator's) job.
pub fn parse_reviewer_matcher_grammar(matcher: &str) -> Result<MatcherGrammar, String> {
    let t = matcher.trim();
    if t.is_empty() {
        return Err("an empty reviewer matcher".to_string());
    }
    let pos_re = regex::Regex::new(r"^#(\d+)$").unwrap();
    if let Some(c) = pos_re.captures(t) {
        return Ok(MatcherGrammar {
            position: Some(c[1].parse().unwrap_or(0)),
            ..Default::default()
        });
    }
    let mut rest = t.to_string();
    let mut engine: Option<String> = None;
    let eng_re = regex::Regex::new(r"^(.*\S)\s+\[([A-Za-z0-9_-]+)\]$").unwrap();
    if let Some(c) = eng_re.captures(t) {
        rest = c[1].to_string();
        let e = c[2].to_lowercase();
        if !ENGINE_NAMES.contains(&e.as_str()) {
            return Err(format!(
                "'{t}' names the engine '{e}' (known: {})",
                ENGINE_NAMES.join(", ")
            ));
        }
        engine = Some(e);
    }
    let mut provider = rest.clone();
    let mut model: Option<String> = None;
    if let Some(sep) = rest.find(" :: ") {
        let p = rest[..sep].trim().to_string();
        let m = rest[sep + 4..].trim().to_string();
        if p.is_empty() || m.is_empty() {
            return Err(format!("'{t}' is not '<provider> :: <model>'"));
        }
        provider = p;
        model = Some(m);
    }
    // (wave 5) no character rule here - `ConvertFrom-ReviewerMatcher` has none: a label or model
    // no roster entry has simply matches nothing (-Require), and `CODEX_CONSULT_COORDINATOR`
    // applies `identity_string_problem` after the parse (`Resolve-CoordinatorIdentity`).
    Ok(MatcherGrammar {
        position: None,
        provider: Some(provider),
        model,
        engine,
    })
}

/// Validate the roster JSON text of a file known to exist and be readable.
/// `home_dir` is used only for `codex_config` `~` expansion.
pub fn validate_roster(path: &str, text: &str, home_dir: Option<&str>) -> Roster {
    let mut r = Roster {
        exists: true,
        path: path.to_string(),
        ..Default::default()
    };
    let data: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => {
            r.error = roster_refusal(
                path,
                &format!("it does not parse: {}", crate::one_line(&e.to_string())),
            );
            return r;
        }
    };
    let obj = match data.as_object() {
        Some(o) => o,
        None => {
            r.error = roster_refusal(path, "the top level is not a JSON object");
            return r;
        }
    };
    let mut why = String::new();
    for key in obj.keys() {
        if !["roster_version", "reviewers", "parallel", "require", "ext"].contains(&key.as_str()) {
            why = format!("unknown key '{key}' at the top level (allowed: roster_version, reviewers, parallel, require, ext)");
            break;
        }
    }
    // (wave 26, D12) top-level ext: validated as an object only (checked before roster_version,
    // matching the plugin's order so the same refusal wins when several keys are wrong).
    if why.is_empty() {
        if let Some(xv) = obj.get("ext") {
            if !xv.is_object() {
                why = format!(
                    "ext must be an object (the extension point of other implementations; got {})",
                    compact(xv)
                );
            }
        }
    }
    if why.is_empty() {
        match obj.get("roster_version") {
            None => why = "roster_version is missing (expected 1)".into(),
            Some(v) if !is_json_integer(v) || v.as_i64() != Some(1) => {
                why = format!("roster_version must be 1 (got {})", compact(v));
            }
            _ => {}
        }
    }
    if why.is_empty() {
        match obj.get("reviewers") {
            None => why = "reviewers is missing".into(),
            Some(v) if !v.is_array() => why = "reviewers is not an array".into(),
            Some(v) if v.as_array().unwrap().is_empty() => why = "reviewers is empty".into(),
            _ => {}
        }
    }
    let mut entries: Vec<RosterEntry> = Vec::new();
    if why.is_empty() {
        let reviewers = obj["reviewers"].as_array().unwrap();
        let engine_name_re = regex::Regex::new(r"^[a-z][a-z0-9-]{0,31}$").unwrap();
        for (idx, item) in reviewers.iter().enumerate() {
            let pos = idx + 1;
            let at = format!("entry {pos}");
            let iobj = match item.as_object() {
                Some(o) => o,
                None => {
                    why = format!("{at} is not an object");
                    break;
                }
            };
            for key in iobj.keys() {
                if ![
                    "provider",
                    "model",
                    "codex_config",
                    "auth",
                    // (0.6.0, wave 29b E1/E5) the claude engine's endpoint block (refused below on
                    // every entry C3 can run) and the plan of any entry
                    "endpoint",
                    "plan",
                    "panel",
                    "engine",
                    "lab",
                    "roles",
                    "timeout_sec",
                    "stall_sec",
                    "context_tokens",
                    "ext",
                ]
                .contains(&key.as_str())
                {
                    why = format!(
                        "{at} has an unknown key '{key}' (allowed: provider, model, codex_config, auth, endpoint, plan, panel, engine, lab, roles, timeout_sec, stall_sec, context_tokens, ext)"
                    );
                    break;
                }
            }
            if !why.is_empty() {
                break;
            }
            // (wave 26b, D3 / F22-2, F22-4) the matcher's and the seed's delimiters never
            // inside a provider label, a model or an engine: '::', '[', ']', '|', ',', '#'.
            // (0.6.0, wave 29) a claude model may end with the 1M-context suffix [1m] - the rest
            // obeys the rule.
            let is_claude_item = iobj.get("engine").and_then(|v| v.as_str()) == Some("claude");
            let strip_1m = strip_1m_suffix;
            let mut d3_bad = false;
            for sk in ["provider", "model", "engine"] {
                if let Some(sv) = iobj.get(sk).and_then(|v| v.as_str()) {
                    let sv = if sk == "model" && is_claude_item {
                        strip_1m(sv)
                    } else {
                        sv.to_string()
                    };
                    if let Some(bad) = roster_string_problem(&sv) {
                        why = format!("roster entry #{pos}: {sk} must not contain '{bad}'");
                        d3_bad = true;
                        break;
                    }
                }
            }
            if d3_bad {
                break;
            }
            // (wave 26b, D11) timeout_sec: an integer from 60 to 86400 (seconds). The three numeric
            // keys come first, then ext and the plan - the plugin's per-entry order (0.6.0).
            let mut timeout_sec: i64 = 0;
            if let Some(tv) = iobj.get("timeout_sec") {
                if !is_json_integer(tv)
                    || tv.as_f64().unwrap_or(0.0) < 60.0
                    || tv.as_f64().unwrap_or(0.0) > 86400.0
                {
                    why = format!(
                        "{at}: timeout_sec must be an integer from 60 to 86400 (seconds; got {})",
                        compact(tv)
                    );
                    break;
                }
                timeout_sec = tv.as_i64().unwrap_or(0);
            }
            // (wave 26b, D16) context_tokens: an integer from 32000 to 100000000.
            let mut context_tokens: i64 = 0;
            if let Some(cv) = iobj.get("context_tokens") {
                if !is_json_integer(cv)
                    || cv.as_f64().unwrap_or(0.0) < 32000.0
                    || cv.as_f64().unwrap_or(0.0) > 100_000_000.0
                {
                    why = format!(
                        "{at}: context_tokens must be an integer from 32000 to 100000000 (the reviewer's context window in tokens, e.g. 256000; got {})",
                        compact(cv)
                    );
                    break;
                }
                context_tokens = cv.as_i64().unwrap_or(0);
            }
            // (wave 26b, D12) stall_sec: an integer from 0 (off) to 86400 (seconds without an event).
            let mut stall_sec: i64 = -1;
            if let Some(sv) = iobj.get("stall_sec") {
                if !is_json_integer(sv)
                    || sv.as_f64().unwrap_or(-1.0) < 0.0
                    || sv.as_f64().unwrap_or(-1.0) > 86400.0
                {
                    why = format!(
                        "{at}: stall_sec must be an integer from 0 (off) to 86400 (seconds without an event; got {})",
                        compact(sv)
                    );
                    break;
                }
                stall_sec = sv.as_i64().unwrap_or(-1);
            }
            // ext (D12): validated as an object, otherwise ignored.
            let mut plan_caps: Vec<String> = Vec::new();
            let mut reset_hint = String::new();
            let mut quota_window_sec: i64 = 0;
            let mut unrestricted = false;
            let mut on_request = false;
            let mut reserve_percent: i64 = 0;
            let mut api_billing_accepted = false;
            let mut login_provider = String::new();
            let mut acceptor = false;
            let mut stands_in_for_matcher = String::new();
            let mut arena: Option<String> = None;
            if let Some(xv) = iobj.get("ext") {
                if !xv.is_object() {
                    why = format!("{at}: ext must be an object (the extension point of other implementations; got {})", compact(xv));
                    break;
                }
                // (0.2.3, work-mode quota resume) ext.quota_window_sec: the resume window when a
                // reset time is unknown (seconds, >= 60). Invisible to the plugin (ext is an object).
                if let Some(qw) = xv.get("quota_window_sec") {
                    match qw.as_i64() {
                        Some(n) if n >= 60 => quota_window_sec = n,
                        _ => {
                            why = format!("{at}: ext.quota_window_sec must be an integer of at least 60 seconds (the work-run resume window when the reset time is unknown; got {})", compact(qw));
                            break;
                        }
                    }
                }
                // (0.2.4, work-mode F89-4) ext.unrestricted: the operator's opt-in to run a work
                // worker without the --allow grammar (and muse's --disable-sandbox). A boolean.
                if let Some(uv) = xv.get("unrestricted") {
                    match uv.as_bool() {
                        Some(b) => unrestricted = b,
                        None => {
                            why = format!(
                                "{at}: ext.unrestricted must be a boolean (the work-run opt-in to run a worker without the --allow grammar; got {})",
                                compact(uv)
                            );
                            break;
                        }
                    }
                }
                // (0.2.4, reviewer-protection) ext.on_request: the entry is seated only when named
                // exactly (never by the bare default, a panel draw or --panel-all). A boolean.
                if let Some(ov) = xv.get("on_request") {
                    match ov.as_bool() {
                        Some(b) => on_request = b,
                        None => {
                            why = format!(
                                "{at}: ext.on_request must be a boolean (the entry is seated only when named exactly; got {})",
                                compact(ov)
                            );
                            break;
                        }
                    }
                }
                // (0.2.4, reviewer-protection) ext.reserve_percent: the protected entry's reserve,
                // an integer 1..=50 (the last N % of every long budget window kept back).
                if let Some(rv) = xv.get("reserve_percent") {
                    match rv.as_i64() {
                        Some(n) if (1..=50).contains(&n) => reserve_percent = n,
                        _ => {
                            why = format!(
                                "{at}: ext.reserve_percent must be an integer from 1 to 50 (the protected reserve kept back on every long budget window; got {})",
                                compact(rv)
                            );
                            break;
                        }
                    }
                }
                // (wave 9, D4) C3's own per-entry extension: the plan's cap windows and when they reset
                if let Some(c3x) = xv.get("c3").and_then(|c| c.as_object()) {
                    if let Some(pc) = c3x.get("plan_caps") {
                        match pc.as_array() {
                            Some(a)
                                if !a.is_empty()
                                    && a.iter().all(|v| {
                                        v.as_str().is_some_and(|s| {
                                            ["monthly", "weekly", "daily"].contains(&s)
                                        })
                                    }) =>
                            {
                                plan_caps = a
                                    .iter()
                                    .filter_map(|v| v.as_str().map(str::to_string))
                                    .collect();
                            }
                            _ => {
                                why = format!("{at}: ext.c3.plan_caps must be a non-empty array of \"monthly\", \"weekly\" or \"daily\" (got {})", compact(pc));
                                break;
                            }
                        }
                    }
                    if let Some(rh) = c3x.get("reset_hint") {
                        match rh.as_str() {
                            Some(s)
                                if crate::plan::next_cap_reset(s, chrono::Utc::now()).is_some() =>
                            {
                                reset_hint = s.to_string()
                            }
                            _ => {
                                why = format!("{at}: ext.c3.reset_hint must be \"monthly:<DD>T<HH:MM><offset>\", \"weekly:<Mon..Sun>T<HH:MM><offset>\" or \"daily:<HH:MM><offset>\" (got {})", compact(rh));
                                break;
                            }
                        }
                    }
                    // (C3) ext.c3.api_billing: a mimo entry off the Token Plan accepts per-token
                    // billing (only "accepted"; checked against the engine below)
                    if let Some(av) = c3x.get("api_billing") {
                        match av.as_str() {
                            Some("accepted") => api_billing_accepted = true,
                            _ => {
                                why = format!("{at}: ext.c3.api_billing may only be \"accepted\" (it accepts per-token billing on an endpoint that is not the lab's subscription plan; omit it otherwise; got {})", compact(av));
                                break;
                            }
                        }
                    }
                    // (C3) ext.c3.login_provider: the mimo CLI provider of a login entry (shape and
                    // engine checked below, once the engine and the billing acceptance are known)
                    if let Some(lv) = c3x.get("login_provider") {
                        match lv.as_str() {
                            Some(v) if !v.trim().is_empty() => {
                                login_provider = v.trim().to_string()
                            }
                            _ => {
                                why = format!("{at}: ext.c3.login_provider must be a mimo provider id such as \"xiaomi-token-plan-<region>\" (got {})", compact(lv));
                                break;
                            }
                        }
                    }
                    // (0.2.19) the routing marks: acceptor, stands_in_for, arena. A refusal names the
                    // key and the JSON type found, never the value.
                    if let Some(av) = c3x.get("acceptor") {
                        match av.as_bool() {
                            Some(b) => acceptor = b,
                            None => {
                                why = acceptor_problem(&format!("{at}: ext.c3.acceptor"), av);
                                break;
                            }
                        }
                    }
                    if let Some(sv) = c3x.get("stands_in_for") {
                        match stands_in_for_value(sv) {
                            Some(m) => stands_in_for_matcher = m,
                            None => {
                                why = stands_in_for_problem(
                                    &format!("{at}: ext.c3.stands_in_for"),
                                    sv,
                                );
                                break;
                            }
                        }
                    }
                    if let Some(nv) = c3x.get("arena") {
                        match arena_value(nv) {
                            Some(n) => arena = Some(n),
                            None => {
                                why = arena_problem(&format!("{at}: ext.c3.arena"), nv);
                                break;
                            }
                        }
                    }
                }
            }
            // (0.6.0, wave 29b E5) the plan (the quota a route shares with the other routes to the
            // same coding plan): a slug, on any entry of any engine.
            let mut plan = String::new();
            if let Some(pv) = iobj.get("plan") {
                match pv.as_str() {
                    Some(s) if is_plan_slug(s) => plan = s.to_string(),
                    _ => {
                        why = plan_slug_problem(&at, &compact(pv));
                        break;
                    }
                }
            }
            // lab (D1): a non-empty string without surrounding blanks, kept canonical lowercase.
            let mut lab = String::new();
            if let Some(lv) = iobj.get("lab") {
                match lv.as_str() {
                    Some(s) if !s.trim().is_empty() && s == s.trim() => {
                        lab = s.to_lowercase();
                    }
                    _ => {
                        why = format!("{at}: lab must be a non-empty string without surrounding blanks (e.g. \"moonshot\"; omit it to take the lab from the model id)");
                        break;
                    }
                }
            }
            // roles (D8): an array of role slugs the entry is willing to take.
            let mut roles: Vec<String> = Vec::new();
            if let Some(rv) = iobj.get("roles") {
                let all_strings = rv
                    .as_array()
                    .map(|a| a.iter().all(|x| x.is_string()))
                    .unwrap_or(false);
                if !all_strings {
                    why = format!(
                        "{at}: roles must be an array of role names (e.g. [\"security\", \"tests\"])"
                    );
                    break;
                }
                let strs: Vec<String> = rv
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| x.as_str().unwrap().to_string())
                    .collect();
                let (parsed, err) = convert_to_slug_list(&strs, "role");
                if !err.is_empty() {
                    why = format!("{at}: roles: {err}");
                    break;
                }
                roles = parsed;
            }
            // provider
            let provider = match iobj.get("provider").and_then(|v| v.as_str()) {
                Some(s) if !s.trim().is_empty() && s == s.trim() => s.to_string(),
                _ => {
                    why = format!(
                        "{at} needs a provider: a non-empty string without surrounding blanks"
                    );
                    break;
                }
            };
            // model
            let mut model = String::new();
            if let Some(mv) = iobj.get("model") {
                // (wave 29) a claude model is checked without its [1m] suffix
                let checked = mv.as_str().map(|s| {
                    if is_claude_item {
                        strip_1m(s)
                    } else {
                        s.to_string()
                    }
                });
                match (mv.as_str(), checked) {
                    (Some(s), Some(c)) if !c.trim().is_empty() && c == c.trim() => {
                        model = s.to_string()
                    }
                    _ => {
                        why = format!("{at}: model must be a non-empty string without surrounding blanks (omit it to use the Codex config's model)");
                        break;
                    }
                }
            }
            // codex_config
            let mut cfg_items: Vec<String> = Vec::new();
            if let Some(cv) = iobj.get("codex_config") {
                let all_strings = cv
                    .as_array()
                    .map(|a| a.iter().all(|x| x.is_string()))
                    .unwrap_or(false);
                if !all_strings {
                    why = format!("{at}: codex_config must be an array of key=value strings");
                    break;
                }
                let strs: Vec<String> = cv
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| x.as_str().unwrap().to_string())
                    .collect();
                let (parsed, err) =
                    convert_from_codex_config_items(&strs, "codex_config", home_dir);
                if !err.is_empty() {
                    why = format!("{at}: {}", err.trim_end_matches('.'));
                    break;
                }
                cfg_items = parsed;
            }
            // auth - (0.6.0, wave 29) claude takes subscription | api-key | endpoint (checked below
            // once the engine is known)
            let mut auth = String::new();
            if let Some(av) = iobj.get("auth") {
                if is_claude_item {
                    match av.as_str() {
                        Some(a) if crate::claude::CLAUDE_AUTH_MODES.contains(&a) => {
                            auth = a.to_string()
                        }
                        _ => {
                            why = format!(
                                "{at}: auth of engine claude must be \"subscription\" (the claude.ai login, the default) or \"api-key\" (ANTHROPIC_API_KEY) or \"endpoint\" (a third-party Anthropic-compatible endpoint named by the entry's \"endpoint\") (got {})",
                                compact(av)
                            );
                            break;
                        }
                    }
                } else if iobj.get("engine").and_then(|v| v.as_str()) == Some("mimo") {
                    // (C3) mimo: "login" (the mimo CLI's own sign-in, the default) or "endpoint"
                    // (the entry's endpoint and key variable) - the claude engine's convention
                    match av.as_str() {
                        Some(a) if crate::mimo::AUTH_MODES.contains(&a) => auth = a.to_string(),
                        _ => {
                            why = format!(
                                "{at}: auth of engine mimo must be \"login\" (the mimo CLI's own sign-in, the default) or \"endpoint\" (an endpoint named by the entry's \"endpoint\") (got {})",
                                compact(av)
                            );
                            break;
                        }
                    }
                } else if iobj.get("engine").and_then(|v| v.as_str()) == Some("qwen") {
                    // (C3) qwen: "login" (the qwen CLI's own sign-in, the default) or "endpoint"
                    // (the entry's endpoint and key variable) - the mimo engine's convention
                    match av.as_str() {
                        Some(a) if crate::qwen::AUTH_MODES.contains(&a) => auth = a.to_string(),
                        _ => {
                            why = format!(
                                "{at}: auth of engine qwen must be \"login\" (the qwen CLI's own sign-in, the default) or \"endpoint\" (an endpoint named by the entry's \"endpoint\") (got {})",
                                compact(av)
                            );
                            break;
                        }
                    }
                } else {
                    if av.as_str() != Some("none") {
                        why = format!("{at}: auth may only be \"none\" (an endpoint that needs no credential; omit it otherwise)");
                        break;
                    }
                    auth = "none".into();
                }
            }
            // panel
            let mut panel = "always".to_string();
            if let Some(pv) = iobj.get("panel") {
                match pv.as_str() {
                    Some(s) if s == "always" || s == "weighty" || s == "light" => {
                        panel = s.to_string()
                    }
                    _ => {
                        why = format!(
                            "{at}: panel must be \"always\", \"weighty\" or \"light\" (got {})",
                            compact(pv)
                        );
                        break;
                    }
                }
            }
            // engine
            let mut engine = "codex".to_string();
            let mut engine_declared = false;
            let mut unknown_engine = false;
            if let Some(ev) = iobj.get("engine") {
                match ev.as_str() {
                    Some(s) if ENGINE_NAMES.contains(&s) => {
                        engine = s.to_string();
                        engine_declared = true;
                    }
                    Some(s) if engine_name_re.is_match(s) => {
                        engine = s.to_string();
                        engine_declared = true;
                        unknown_engine = true;
                        r.warnings.push(format!(
                            "entry {pos}: engine \"{s}\" is unknown to this c3 build - entry skipped (upgrade c3 to use it)"
                        ));
                    }
                    _ => {
                        why = format!(
                            "{at}: engine must be one of: {} (got {})",
                            ENGINE_NAMES.join(", "),
                            compact(ev)
                        );
                        break;
                    }
                }
            }
            // (C3-only) an unknown-but-well-formed engine name (a half-upgraded machine reading a
            // roster written by a newer c3) skips every engine-specific check below - they would
            // refuse an entry this build simply does not recognize yet. The entry is still parsed
            // and kept (as `inactive`) so the rest of the roster loads.
            let mut entry_endpoint: Option<crate::claude::ClaudeEndpoint> = None;
            if !unknown_engine {
                if engine != "codex" {
                    if model.is_empty() {
                        why = format!(
                            "{at}: engine {engine} needs a model (the full model id, e.g. {})",
                            engine_spec(&engine).map(|s| s.model_example).unwrap_or("")
                        );
                        break;
                    }
                    if iobj.contains_key("codex_config") {
                        why = format!("{at}: codex_config does not apply to engine {engine} (it configures codex exec)");
                        break;
                    }
                    if iobj.contains_key("auth")
                        && engine != "claude"
                        && engine != "mimo"
                        && engine != "qwen"
                    {
                        why = format!("{at}: auth does not apply to engine {engine} (the {engine} CLI keeps its own sign-in)");
                        break;
                    }
                }
                // (0.6.0, wave 29, item 8, D4) a claude entry: a model of the engine's table; auth
                // defaults to subscription. (wave 29b, E1, E2) auth endpoint: the `endpoint` object is
                // REQUIRED (and refused with every other auth and engine), the model the open id pattern.
                if engine == "claude" {
                    if auth.is_empty() {
                        auth = "subscription".into();
                    }
                    let mp = crate::claude::model_problem(&model, &auth);
                    if !mp.is_empty() {
                        why = format!("{at}: the claude model '{model}' {mp}");
                        break;
                    }
                }
                // (C3) a mimo or qwen entry: auth defaults to login (the CLI's own sign-in)
                if (engine == "mimo" || engine == "qwen") && auth.is_empty() {
                    auth = "login".into();
                }
                let takes_endpoint = engine == "claude" || engine == "mimo" || engine == "qwen";
                if iobj.contains_key("endpoint") && !(takes_endpoint && auth == "endpoint") {
                    why = format!(
                        "{at}: endpoint applies only to engine claude, mimo or qwen with auth \"endpoint\" (this entry: engine {engine}{})",
                        if takes_endpoint {
                            format!(", auth {auth}")
                        } else {
                            String::new()
                        }
                    );
                    break;
                }
                if engine == "claude" && auth == "endpoint" {
                    let Some(ev) = iobj.get("endpoint") else {
                        why = format!("{at}: auth \"endpoint\" needs an \"endpoint\" object {{\"base_url\": \"https://...\", \"env_key\": \"<VARIABLE NAME>\"}} - the Anthropic-compatible endpoint and the variable that holds its token");
                        break;
                    };
                    match crate::claude::endpoint_from_value(ev, &plan) {
                        Ok(ep) => entry_endpoint = Some(ep),
                        Err(e) => {
                            why = format!("{at}: {e}");
                            break;
                        }
                    }
                }
                // (C3) a mimo entry: a MiMo model id; auth endpoint: the endpoint REQUIRED - the base
                // URL and the NAME of the variable that holds the key (the same rules as claude's;
                // never a default region). `timeout_ms` is claude's API_TIMEOUT_MS: refused here.
                if engine == "mimo" {
                    let mp = crate::mimo::model_problem(&model);
                    if !mp.is_empty() {
                        why = format!("{at}: the mimo model {mp}");
                        break;
                    }
                }
                if engine == "mimo" && auth == "endpoint" {
                    let Some(ev) = iobj.get("endpoint") else {
                        why = format!("{at}: auth \"endpoint\" of engine mimo needs an \"endpoint\" object {{\"base_url\": \"https://token-plan-<region>.xiaomimimo.com/v1\", \"env_key\": \"<VARIABLE NAME>\"}} - the Xiaomi MiMo endpoint and the variable that holds its key (there is no default; without auth the entry uses the mimo CLI's own sign-in)");
                        break;
                    };
                    if ev.get("timeout_ms").is_some() {
                        why = format!("{at}: endpoint.timeout_ms applies only to engine claude (API_TIMEOUT_MS); a mimo endpoint takes base_url and env_key");
                        break;
                    }
                    match crate::claude::endpoint_from_value(ev, &plan) {
                        Ok(ep) => entry_endpoint = Some(ep),
                        Err(e) => {
                            why = format!("{at}: {e}");
                            break;
                        }
                    }
                }
                // (C3) a qwen entry: a model id the engine takes; auth endpoint: the endpoint
                // REQUIRED (no default region, no default endpoint), validated like mimo's
                if engine == "qwen" {
                    let mp = crate::qwen::model_problem(&model);
                    if !mp.is_empty() {
                        why = format!("{at}: the qwen model {mp}");
                        break;
                    }
                }
                if engine == "qwen" && auth == "endpoint" {
                    let Some(ev) = iobj.get("endpoint") else {
                        why = format!("{at}: auth \"endpoint\" of engine qwen needs an \"endpoint\" object {{\"base_url\": \"https://token-plan.<region>.maas.aliyuncs.com/compatible-mode/v1\", \"env_key\": \"<VARIABLE NAME>\"}} - the OpenAI-compatible endpoint and the variable that holds its key (there is no default; without auth the entry uses the qwen CLI's own sign-in)");
                        break;
                    };
                    if ev.get("timeout_ms").is_some() {
                        why = format!("{at}: endpoint.timeout_ms applies only to engine claude (API_TIMEOUT_MS); a qwen endpoint takes base_url and env_key");
                        break;
                    }
                    match crate::claude::endpoint_from_value(ev, &plan) {
                        Ok(ep) => entry_endpoint = Some(ep),
                        Err(e) => {
                            why = format!("{at}: {e}");
                            break;
                        }
                    }
                }
                if api_billing_accepted && engine != "mimo" && engine != "qwen" {
                    why = format!("{at}: ext.c3.api_billing applies only to engine mimo or qwen (this entry: engine {engine}; an http reviewer takes it in ext.c3.reviewers)");
                    break;
                }
                if !login_provider.is_empty() {
                    if !(engine == "mimo" && auth == "login") {
                        why = format!("{at}: ext.c3.login_provider applies only to engine mimo with auth \"login\" (this entry: engine {engine}{})", if engine == "mimo" { format!(", auth {auth}") } else { String::new() });
                        break;
                    }
                    let lp =
                        crate::mimo::login_provider_problem(&login_provider, api_billing_accepted);
                    if !lp.is_empty() {
                        why = format!("{at}: ext.c3.login_provider {lp}");
                        break;
                    }
                }
            }
            if let Some(other) = entries
                .iter()
                .find(|e| e.provider == provider && e.engine != engine)
            {
                why = format!(
                    "entries {} and {pos} use the provider label '{provider}' with two engines ({}, {engine}); a label names one engine",
                    other.position, other.engine
                );
                break;
            }
            if let Some(dup) = entries
                .iter()
                .find(|e| e.provider == provider && e.model == model)
            {
                let l = if !model.is_empty() {
                    format_lineage(&provider, &model)
                } else {
                    format!("{provider} (no model)")
                };
                why = format!(
                    "entries {} and {pos} are the same reviewer {l}",
                    dup.position
                );
                break;
            }
            entries.push(RosterEntry {
                position: pos,
                provider,
                model,
                codex_config: cfg_items,
                auth,
                panel,
                engine,
                engine_declared,
                lab,
                roles,
                timeout_sec,
                stall_sec,
                context_tokens,
                plan,
                plan_caps,
                reset_hint,
                quota_window_sec,
                unrestricted,
                on_request,
                reserve_percent,
                endpoint: entry_endpoint,
                api_billing_accepted,
                login_provider,
                inactive: unknown_engine,
                unknown_engine,
                acceptor,
                stands_in_for_matcher,
                stands_in_for: None,
                arena,
                session_out: [false; 3],
            });
        }
    }
    // parallel
    if why.is_empty() {
        if let Some(pv) = obj.get("parallel") {
            match pv.as_object() {
                None => {
                    why = format!(
                        "parallel must be an object {{\"<provider label>\": <n>}} (got {})",
                        compact(pv)
                    )
                }
                Some(pmap) => {
                    for (name, val) in pmap {
                        // (0.6.0, wave 29b E7) a key names a provider label or a plan (the plan's
                        // scheduling group)
                        if !entries
                            .iter()
                            .any(|e| &e.provider == name || (!e.plan.is_empty() && &e.plan == name))
                        {
                            why = format!("parallel names the provider label '{name}', which no entry of the roster uses (as its provider label or its plan)");
                            break;
                        }
                        if !is_json_integer(val) || val.as_f64().unwrap_or(0.0) < 1.0 {
                            why = format!(
                                "parallel.{name} must be an integer >= 1 (got {})",
                                compact(val)
                            );
                            break;
                        }
                        r.parallel.push((name.clone(), val.as_i64().unwrap_or(0)));
                    }
                }
            }
        }
    }
    // require (D7): {"<purpose>": ["<reviewer>", ...]}; every matcher must name an entry at
    // load, else the roster is unusable.
    if why.is_empty() {
        if let Some(qv) = obj.get("require") {
            match qv.as_object() {
                None => {
                    why = format!(
                    "require must be an object {{\"<purpose>\": [\"<reviewer>\", ...]}} (got {})",
                    compact(qv)
                )
                }
                Some(qmap) => {
                    for (name, val) in qmap {
                        if !CONSULT_PURPOSES.contains(&name.as_str()) {
                            why = format!(
                                "require names the purpose '{name}' (known: {})",
                                CONSULT_PURPOSES.join(", ")
                            );
                            break;
                        }
                        let arr = val.as_array();
                        let ok = arr.map(|a| !a.is_empty()).unwrap_or(false)
                            && arr
                                .unwrap()
                                .iter()
                                .all(|x| x.as_str().map(|s| !s.trim().is_empty()).unwrap_or(false));
                        if !ok {
                            why = format!("require.{name} must be a non-empty array of reviewers (\"#<position>\", \"<provider>\" or \"<provider> :: <model>\", optionally with \" [<engine>]\")");
                            break;
                        }
                        let matchers: Vec<String> = arr
                            .unwrap()
                            .iter()
                            .map(|x| x.as_str().unwrap().to_string())
                            .collect();
                        let mut bad = false;
                        for m in &matchers {
                            let (_positions, err) = resolve_reviewer_matcher(&entries, m);
                            if !err.is_empty() {
                                why = format!("require.{name}: {err}");
                                bad = true;
                                break;
                            }
                        }
                        if bad {
                            break;
                        }
                        r.require.push((
                            name.clone(),
                            matchers.iter().map(|m| m.trim().to_string()).collect(),
                        ));
                    }
                }
            }
        }
    }
    // (C3-only, ext.c3.inactive) The plan slugs / provider labels the operator marked inactive.
    // Parsed AFTER every plugin-visible refusal so those win first (the plugin ignores ext's
    // content, so this is a C3-only stricter check in the style of the per-entry ext.c3.* ones).
    if why.is_empty() {
        if let Some(inactive) = obj
            .get("ext")
            .and_then(|e| e.get("c3"))
            .and_then(|c| c.get("inactive"))
        {
            match inactive.as_array() {
                Some(a) => {
                    for v in a {
                        match v.as_str() {
                            Some(s) if !s.trim().is_empty() => {
                                let item = s.trim().to_string();
                                if !r.inactive.contains(&item) {
                                    r.inactive.push(item);
                                }
                            }
                            _ => {
                                why = format!("ext.c3.inactive must be an array of non-empty plan or provider names (got {})", compact(inactive));
                                break;
                            }
                        }
                    }
                }
                None => {
                    why = format!(
                        "ext.c3.inactive must be an array of non-empty plan or provider names (got {})",
                        compact(inactive)
                    );
                }
            }
        }
    }
    // (0.2.19, C3-only) every ext.c3.stands_in_for names exactly one other entry, never a stand-in
    // itself. It resolves against the whole roster - the plugin's entries and the http reviewers of
    // ext.c3.reviewers, parsed here only to be named (the c3 loader validates them, refuses on their
    // own errors and resolves again once they are appended). When they do not parse, the loader's
    // refusal of them comes first and the resolution waits for it.
    if why.is_empty()
        && (entries.iter().any(|e| !e.stands_in_for_matcher.is_empty())
            || has_http_stand_ins(&data))
    {
        if let Ok(http) = crate::roster_ext::parse_ext_reviewers(&data, entries.len()) {
            let mut all = entries.clone();
            all.extend(http.iter().map(|h| h.to_entry()));
            match resolve_stand_ins(&mut all) {
                Ok(()) => {
                    for (e, resolved) in entries.iter_mut().zip(all.iter()) {
                        e.stands_in_for = resolved.stands_in_for;
                    }
                }
                Err(w) => why = w,
            }
        }
    }
    if !why.is_empty() {
        r.error = roster_refusal(path, &why);
        return r;
    }
    let (meta, warnings) = inactive_meta(obj);
    r.inactive_meta = meta;
    r.warnings.extend(warnings);
    r.entries = entries;
    r.apply_inactive();
    r
}

/// (0.2.19) Whether an http reviewer of `ext.c3.reviewers` names a `stands_in_for`.
fn has_http_stand_ins(data: &Value) -> bool {
    data.pointer("/ext/c3/reviewers")
        .and_then(|v| v.as_array())
        .is_some_and(|a| a.iter().any(|r| r.get("stands_in_for").is_some()))
}

/// (0.2.19) The longest `arena` row name a roster entry may name.
pub const ARENA_NAME_MAX: usize = 80;

/// (0.2.19) An `acceptor` value of the wrong JSON type: `<at> must be a boolean (...; got <type>)`.
/// `at` names the entry and the key (`entry 2: ext.c3.acceptor`).
pub fn acceptor_problem(at: &str, v: &Value) -> String {
    format!(
        "{at} must be a boolean (true marks an entry strong enough to accept a result; got {})",
        crate::roster_ext::json_type(v)
    )
}

/// (0.2.19) A `stands_in_for` value: a non-empty string (trimmed) - the matcher is resolved later
/// ([`resolve_stand_ins`]). `None` when it is not one.
pub fn stands_in_for_value(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
        .map(str::to_string)
}

/// (0.2.19) The refusal of a `stands_in_for` value that is not a non-empty string.
pub fn stands_in_for_problem(at: &str, v: &Value) -> String {
    format!(
        "{at} must be a non-empty reviewer matcher (\"<provider>\" or \"<provider> :: <model>\", the syntax of require: the entry this one stands in for; got {})",
        crate::roster_ext::json_type(v)
    )
}

/// (0.2.19) An `arena` value: a non-empty string (trimmed) of at most [`ARENA_NAME_MAX`] characters
/// without control characters. `None` when it is not one.
pub fn arena_value(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| {
            !s.is_empty() && s.chars().count() <= ARENA_NAME_MAX && !s.chars().any(char::is_control)
        })
        .map(str::to_string)
}

/// (0.2.19) The refusal of an `arena` value that is not a short row name.
pub fn arena_problem(at: &str, v: &Value) -> String {
    format!(
        "{at} must be a non-empty string of at most {ARENA_NAME_MAX} characters (the Arena board row of this entry's model; got {})",
        crate::roster_ext::json_type(v)
    )
}

/// (0.2.19) Resolve every entry's `stands_in_for` matcher ([`RosterEntry::stands_in_for_matcher`])
/// against `entries` with the matcher code of `require` ([`resolve_reviewer_matcher`]): it must name
/// exactly ONE entry, not the entry itself, and that entry must not stand in for another one (no
/// chains). Sets [`RosterEntry::stands_in_for`] on success; `Err(why)` names the entry by its roster
/// position and shows the matcher (a label, as `require`'s refusals do). Idempotent: the `c3` loader
/// calls it again once the http reviewers are appended.
pub fn resolve_stand_ins(entries: &mut [RosterEntry]) -> Result<(), String> {
    let mut resolved: Vec<(usize, usize)> = Vec::new();
    for e in entries.iter() {
        let m = e.stands_in_for_matcher.trim();
        if m.is_empty() {
            continue;
        }
        let at = format!("roster entry #{}: ext.c3.stands_in_for", e.position);
        let (hits, err) = resolve_reviewer_matcher(entries, m);
        if !err.is_empty() {
            return Err(format!("{at}: {err}"));
        }
        if hits.len() != 1 {
            let list = hits
                .iter()
                .map(|p| format!("#{p}"))
                .collect::<Vec<_>>()
                .join(", ");
            return Err(format!(
                "{at}: '{m}' names {} entries ({list}); it must name exactly one other entry (\"<provider> :: <model>\" or \"#<n>\")",
                hits.len()
            ));
        }
        let target = hits[0] as usize;
        if target == e.position {
            return Err(format!(
                "{at}: '{m}' names the entry itself; it must name another entry (the one it stands in for)"
            ));
        }
        if entries
            .iter()
            .any(|t| t.position == target && !t.stands_in_for_matcher.trim().is_empty())
        {
            return Err(format!(
                "{at}: '{m}' names #{target}, which stands in for another entry itself; a stand-in's primary is never a stand-in (no chains)"
            ));
        }
        resolved.push((e.position, target));
    }
    for e in entries.iter_mut() {
        e.stands_in_for = resolved
            .iter()
            .find(|(p, _)| *p == e.position)
            .map(|(_, t)| *t);
    }
    Ok(())
}

/// The full refusal message wrapper for a `why` (used by the runtime for the
/// not-a-file / empty cases too).
pub fn roster_refusal(path: &str, why: &str) -> String {
    format!(
        "the reviewer roster '{path}' is not usable: {why}. Fix it or move it aside - an existing roster is never ignored (CODEX_CONSULT_ROSTER names another file)."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(json: &str) -> Roster {
        let r = validate_roster("R.json", json, None);
        assert!(r.error.is_empty(), "unexpected refusal: {}", r.error);
        r
    }

    #[test]
    fn lab_roles_require_are_exposed() {
        let r = ok(r##"{
            "roster_version": 1,
            "reviewers": [
                {"provider": "openai", "model": "gpt-6-astra", "lab": "OpenAI", "roles": ["security", "tests"]},
                {"provider": "ZAI", "model": "glm-5.3"}
            ],
            "require": {"framing": ["#1", "ZAI"]},
            "ext": {"note": "ignored"}
        }"##);
        assert_eq!(r.entries[0].lab, "openai", "lab kept canonical lowercase");
        assert_eq!(r.entries[0].roles, vec!["security", "tests"]);
        assert!(r.entries[1].lab.is_empty());
        assert_eq!(
            r.require,
            vec![(
                "framing".to_string(),
                vec!["#1".to_string(), "ZAI".to_string()]
            )]
        );
    }

    #[test]
    fn lab_must_be_a_clean_string() {
        let r = validate_roster(
            "R.json",
            r##"{"roster_version":1,"reviewers":[{"provider":"openai","model":"m","lab":" moon "}]}"##,
            None,
        );
        assert!(
            r.error
                .contains("entry 1: lab must be a non-empty string without surrounding blanks"),
            "{}",
            r.error
        );
    }

    #[test]
    fn roles_must_be_string_array_of_slugs() {
        let bad_type = validate_roster(
            "R.json",
            r##"{"roster_version":1,"reviewers":[{"provider":"openai","model":"m","roles":"security"}]}"##,
            None,
        );
        assert!(
            bad_type
                .error
                .contains("entry 1: roles must be an array of role names"),
            "{}",
            bad_type.error
        );
        let bad_slug = validate_roster(
            "R.json",
            r##"{"roster_version":1,"reviewers":[{"provider":"openai","model":"m","roles":["Bad Role"]}]}"##,
            None,
        );
        assert!(
            bad_slug
                .error
                .contains("entry 1: roles: role 'Bad Role' is not a slug"),
            "{}",
            bad_slug.error
        );
    }

    #[test]
    fn require_validation() {
        let unknown_purpose = validate_roster(
            "R.json",
            r##"{"roster_version":1,"reviewers":[{"provider":"openai","model":"m"}],"require":{"nope":["#1"]}}"##,
            None,
        );
        assert!(
            unknown_purpose
                .error
                .contains("require names the purpose 'nope' (known: framing, decision"),
            "{}",
            unknown_purpose.error
        );
        let no_entry = validate_roster(
            "R.json",
            r##"{"roster_version":1,"reviewers":[{"provider":"openai","model":"m"}],"require":{"framing":["#9"]}}"##,
            None,
        );
        assert!(
            no_entry.error.contains(
                "require.framing: '#9' names no roster position (the roster has 1 entries)"
            ),
            "{}",
            no_entry.error
        );
        let empty = validate_roster(
            "R.json",
            r##"{"roster_version":1,"reviewers":[{"provider":"openai","model":"m"}],"require":{"framing":[]}}"##,
            None,
        );
        assert!(
            empty
                .error
                .contains("require.framing must be a non-empty array of reviewers"),
            "{}",
            empty.error
        );
    }

    #[test]
    fn ext_must_be_an_object() {
        let r = validate_roster(
            "R.json",
            r##"{"roster_version":1,"reviewers":[{"provider":"openai","model":"m"}],"ext":[]}"##,
            None,
        );
        assert!(
            r.error.contains(
                "ext must be an object (the extension point of other implementations; got [])"
            ),
            "{}",
            r.error
        );
        let entry = validate_roster(
            "R.json",
            r##"{"roster_version":1,"reviewers":[{"provider":"openai","model":"m","ext":5}]}"##,
            None,
        );
        assert!(entry.error.contains("entry 1: ext must be an object (the extension point of other implementations; got 5)"), "{}", entry.error);
    }

    #[test]
    fn roster_string_problem_finds_each_forbidden_delimiter() {
        assert_eq!(roster_string_problem("a::b"), Some("::"));
        assert_eq!(roster_string_problem("a[b"), Some("["));
        assert_eq!(roster_string_problem("a]b"), Some("]"));
        assert_eq!(roster_string_problem("a|b"), Some("|"));
        assert_eq!(roster_string_problem("a,b"), Some(","));
        assert_eq!(roster_string_problem("a#1"), Some("#"));
        assert_eq!(roster_string_problem("clean-value"), None);
    }

    #[test]
    fn roster_rejects_forbidden_delimiters_in_provider_model_and_engine() {
        let cases = [
            (
                "provider",
                "a::b",
                "roster entry #1: provider must not contain '::'",
            ),
            (
                "provider",
                "a[b",
                "roster entry #1: provider must not contain '['",
            ),
            (
                "provider",
                "a]b",
                "roster entry #1: provider must not contain ']'",
            ),
            (
                "provider",
                "a#1",
                "roster entry #1: provider must not contain '#'",
            ),
            (
                "model",
                "glm|5",
                "roster entry #1: model must not contain '|'",
            ),
            (
                "model",
                "glm,5",
                "roster entry #1: model must not contain ','",
            ),
            (
                "model",
                "glm]5",
                "roster entry #1: model must not contain ']'",
            ),
            (
                "engine",
                "co::dex",
                "roster entry #1: engine must not contain '::'",
            ),
        ];
        for (key, value, expected) in cases {
            let text = format!(
                r#"{{"roster_version":1,"reviewers":[{{"provider":"openai","model":"m","{key}":{value:?}}}]}}"#
            );
            let r = validate_roster("R.json", &text, None);
            assert!(
                r.error.contains(expected),
                "{key}={value}: expected {expected:?} in {}",
                r.error
            );
        }
    }

    #[test]
    fn roster_accepts_clean_provider_model_and_engine_strings() {
        let r = ok(r##"{
            "roster_version": 1,
            "reviewers": [
                {"provider": "openai", "model": "gpt-6-astra"},
                {"provider": "gemini", "engine": "agy", "model": "gemini-3.8-flash-high"}
            ]
        }"##);
        assert_eq!(r.entries[0].provider, "openai");
        assert_eq!(r.entries[1].engine, "agy");
    }

    #[test]
    fn matcher_forms_resolve() {
        let entries = ok(r##"{"roster_version":1,"reviewers":[
            {"provider":"gemini","engine":"agy","model":"gemini-3.8-flash-high"},
            {"provider":"gemini","engine":"agy","model":"gemini-3.1-pro-high"}
        ]}"##)
        .entries;
        assert_eq!(resolve_reviewer_matcher(&entries, "gemini").0, vec![1, 2]);
        assert_eq!(
            resolve_reviewer_matcher(&entries, "gemini :: gemini-3.1-pro-high [agy]").0,
            vec![2]
        );
        assert!(!resolve_reviewer_matcher(&entries, "gemini :: nope")
            .1
            .is_empty());
        assert!(
            resolve_reviewer_matcher(&entries, "gemini :: gemini-3.8-flash-high [muse]")
                .1
                .contains("matches no roster entry")
        );
    }

    #[test]
    fn panel_light_is_the_third_weight() {
        let r = ok(
            r##"{"roster_version":1,"reviewers":[{"provider":"ZAI","model":"glm-5.3","panel":"weighty"},{"provider":"ZAI","model":"glm-5.3-flash","panel":"light"},{"provider":"openai","model":"gpt-5.1"}]}"##,
        );
        let panels: Vec<&str> = r.entries.iter().map(|e| e.panel.as_str()).collect();
        assert_eq!(panels, vec!["weighty", "light", "always"]);
        let bad = validate_roster(
            "R.json",
            r##"{"roster_version":1,"reviewers":[{"provider":"openai","model":"m","panel":"heavy"}]}"##,
            None,
        );
        assert!(
            bad.error
                .contains(r#"entry 1: panel must be "always", "weighty" or "light" (got "heavy")"#),
            "{}",
            bad.error
        );
    }

    // UNIT (wave 9, D4): an entry declares its plan cap under ext.c3 (invisible to the plugin).
    #[test]
    fn an_entry_declares_its_plan_cap_under_ext_c3() {
        let ok = validate_roster(
            "R.json",
            r#"{"roster_version":1,"reviewers":[{"provider":"alibaba","model":"qwen3.8-max","ext":{"c3":{"plan_caps":["monthly"],"reset_hint":"monthly:27T00:00+08:00"}}}]}"#,
            None,
        );
        assert!(ok.error.is_empty(), "{}", ok.error);
        assert_eq!(ok.entries[0].plan_caps, vec!["monthly".to_string()]);
        assert_eq!(ok.entries[0].reset_hint, "monthly:27T00:00+08:00");
        let plain = validate_roster(
            "R.json",
            r#"{"roster_version":1,"reviewers":[{"provider":"alibaba","model":"qwen3.8-max","ext":{"other":1}}]}"#,
            None,
        );
        assert!(plain.entries[0].plan_caps.is_empty() && plain.entries[0].reset_hint.is_empty());
        assert!(why(
            r#"{"roster_version":1,"reviewers":[{"provider":"alibaba","model":"m","ext":{"c3":{"plan_caps":["yearly"]}}}]}"#
        )
        .contains("ext.c3.plan_caps must be"));
        assert!(why(
            r#"{"roster_version":1,"reviewers":[{"provider":"alibaba","model":"m","ext":{"c3":{"reset_hint":"soon"}}}]}"#
        )
        .contains("ext.c3.reset_hint must be"));
        // UNIT (F66-4): non-ASCII and other malformed hints are a validation error, never a panic
        for bad in [
            "daily:00:00日abcd",
            "monthly:27T00:00日+08:00",
            "weekly:日T00:00+00:00",
            "monthly:é27T00:00+08:00",
            "daily:",
            "daily:0:0+0:0",
            "daily:00:00+",
            "monthly:T00:00+08:00",
            "weekly:FunT00:00+00:00",
            ":",
            "",
        ] {
            let json = format!(
                r#"{{"roster_version":1,"reviewers":[{{"provider":"alibaba","model":"m","ext":{{"c3":{{"reset_hint":"{bad}"}}}}}}]}}"#
            );
            assert!(why(&json).contains("ext.c3.reset_hint must be"), "{bad}");
        }
    }

    #[test]
    fn on_request_and_reserve_percent_parse_under_ext() {
        // (0.2.4, reviewer-protection) both settings live under the entry's ext object.
        let r = ok(
            r#"{"roster_version":1,"reviewers":[{"provider":"openai","model":"gpt-6-astra","ext":{"reserve_percent":15}},{"provider":"meta","engine":"muse","model":"muse-wonder-1.0","ext":{"on_request":true}}]}"#,
        );
        assert_eq!(r.entries[0].reserve_percent, 15);
        assert!(!r.entries[0].on_request);
        assert!(r.entries[1].on_request);
        assert_eq!(r.entries[1].reserve_percent, 0);
        // Defaults when the keys are absent.
        let plain = ok(r#"{"roster_version":1,"reviewers":[{"provider":"openai","model":"m"}]}"#);
        assert!(!plain.entries[0].on_request && plain.entries[0].reserve_percent == 0);
        // Validation: on_request must be a boolean; reserve_percent an integer 1..=50.
        assert!(why(
            r#"{"roster_version":1,"reviewers":[{"provider":"openai","model":"m","ext":{"on_request":"yes"}}]}"#
        )
        .contains("ext.on_request must be a boolean"));
        for bad in ["0", "51", "-1", "15.5", "\"15\""] {
            let json = format!(
                r#"{{"roster_version":1,"reviewers":[{{"provider":"openai","model":"m","ext":{{"reserve_percent":{bad}}}}}]}}"#
            );
            assert!(
                why(&json).contains("ext.reserve_percent must be an integer from 1 to 50"),
                "{bad}"
            );
        }
        // The boundary values 1 and 50 are accepted.
        let b = ok(
            r#"{"roster_version":1,"reviewers":[{"provider":"a","model":"m","ext":{"reserve_percent":1}},{"provider":"b","model":"m","ext":{"reserve_percent":50}}]}"#,
        );
        assert_eq!(b.entries[0].reserve_percent, 1);
        assert_eq!(b.entries[1].reserve_percent, 50);
    }

    fn why(json: &str) -> String {
        let r = validate_roster("R.json", json, None);
        assert!(!r.error.is_empty(), "expected a refusal: {json}");
        let pre = "the reviewer roster 'R.json' is not usable: ";
        let s = r.error.strip_prefix(pre).unwrap_or(&r.error);
        s.split(". Fix it or move it aside")
            .next()
            .unwrap()
            .to_string()
    }

    #[test]
    fn plan_is_a_slug_on_any_engine() {
        // (0.6.0, wave 29b E5) a plan on a codex entry and on an agy/muse entry; omitted = ""
        let r = ok(
            r##"{"roster_version":1,"reviewers":[{"provider":"ZAI","model":"glm-5.3","plan":"zai"},{"provider":"gemini","engine":"agy","model":"gemini-3-pro","plan":"google-ai-pro"},{"provider":"openai","model":"gpt-5.1"},{"provider":"ZAI2","model":"glm-5.3-flash","plan":"zai"}]}"##,
        );
        let plans: Vec<&str> = r.entries.iter().map(|e| e.plan.as_str()).collect();
        assert_eq!(plans, vec!["zai", "google-ai-pro", "", "zai"]);
        // the slug rule (case-sensitive, 2..32, a letter first, letters/digits/-)
        for good in [
            "zai",
            "ab",
            "a1",
            "kimi-code",
            "a234567890123456789012345678901b",
        ] {
            assert!(is_plan_slug(good), "{good}");
        }
        for bad in [
            "",
            "z",
            "Zai",
            "1zai",
            "-zai",
            "zai_x",
            "zai.x",
            "zai x",
            "a2345678901234567890123456789012c",
        ] {
            assert!(!is_plan_slug(bad), "{bad}");
        }
        let text = |v: &str| {
            format!(
                "entry 1: plan must be a slug of 2 to 32 characters - lowercase letters, digits and \"-\", starting with a letter (e.g. \"zai\"; got {v})"
            )
        };
        assert_eq!(
            why(r##"{"roster_version":1,"reviewers":[{"provider":"ZAI","plan":"ZAI"}]}"##),
            text("\"ZAI\"")
        );
        assert_eq!(
            why(r##"{"roster_version":1,"reviewers":[{"provider":"ZAI","plan":"z"}]}"##),
            text("\"z\"")
        );
        assert_eq!(
            why(r##"{"roster_version":1,"reviewers":[{"provider":"ZAI","plan":5}]}"##),
            text("5")
        );
        assert_eq!(
            why(r##"{"roster_version":1,"reviewers":[{"provider":"ZAI","plan":["zai"]}]}"##),
            text("[\"zai\"]")
        );
        assert_eq!(
            why(r##"{"roster_version":1,"reviewers":[{"provider":"ZAI","plan":null}]}"##),
            text("null")
        );
        // the plugin's per-entry order: timeout/context/stall, ext, plan, then lab ...
        assert_eq!(
            why(r##"{"roster_version":1,"reviewers":[{"provider":"ZAI","plan":"Z","lab":""}]}"##),
            text("\"Z\"")
        );
        assert!(why(
            r##"{"roster_version":1,"reviewers":[{"provider":"ZAI","plan":"Z","timeout_sec":5}]}"##
        )
        .starts_with("entry 1: timeout_sec must be"));
        assert!(why(
            r##"{"roster_version":1,"reviewers":[{"provider":"ZAI","plan":"Z","ext":1}]}"##
        )
        .starts_with("entry 1: ext must be an object"));
    }

    #[test]
    fn the_unknown_key_list_and_the_endpoint_key_are_the_plugins() {
        assert_eq!(
            why(r##"{"roster_version":1,"reviewers":[{"provider":"ZAI","modle":"glm-5.3"}]}"##),
            "entry 1 has an unknown key 'modle' (allowed: provider, model, codex_config, auth, endpoint, plan, panel, engine, lab, roles, timeout_sec, stall_sec, context_tokens, ext)"
        );
        // endpoint is the claude engine's (auth "endpoint", wave 4): refused on every engine C3 runs
        assert_eq!(
            why(r##"{"roster_version":1,"reviewers":[{"provider":"ZAI","endpoint":{"base_url":"https://api.z.ai/api/anthropic","env_key":"K"},"plan":"zai"}]}"##),
            "entry 1: endpoint applies only to engine claude, mimo or qwen with auth \"endpoint\" (this entry: engine codex)"
        );
        assert_eq!(
            why(r##"{"roster_version":1,"reviewers":[{"provider":"gemini","engine":"agy","model":"gemini-3-pro","endpoint":{}}]}"##),
            "entry 1: endpoint applies only to engine claude, mimo or qwen with auth \"endpoint\" (this entry: engine agy)"
        );
    }

    // (ext.c3.inactive) the operator marks a plan/label inactive: the matched entries carry the
    // flag, positions stay stable, and the shared validator still accepts everything else.
    #[test]
    fn inactive_marks_entries_by_plan_or_label_keeping_positions() {
        let r = ok(r##"{
            "roster_version": 1,
            "reviewers": [
                {"provider": "openai", "model": "gpt-6"},
                {"provider": "byteplus-claude", "model": "glm-5.3", "plan": "byteplus"},
                {"provider": "byteplus-claude", "model": "glm-5.3-flash", "plan": "byteplus"},
                {"provider": "ZAI", "model": "glm-5.3", "plan": "zai"}
            ],
            "ext": {"c3": {"inactive": ["byteplus", "ZAI"]}}
        }"##);
        assert_eq!(r.inactive, vec!["byteplus".to_string(), "ZAI".to_string()]);
        // positions are never renumbered: #n of the others stays valid.
        assert_eq!(
            r.entries.iter().map(|e| e.position).collect::<Vec<_>>(),
            vec![1, 2, 3, 4]
        );
        // entry 1 active; 2,3 inactive by plan byteplus; 4 inactive by provider label ZAI.
        assert_eq!(
            r.entries.iter().map(|e| e.inactive).collect::<Vec<_>>(),
            vec![false, true, true, true]
        );
        assert_eq!(
            r.active_entries().map(|e| e.position).collect::<Vec<_>>(),
            vec![1]
        );
        assert!(r.is_item_inactive("byteplus") && !r.is_item_inactive("openai"));
    }

    // A name that is a plan of one entry and the label of another: a plain string hides both, a
    // record says which of the two is off - and it decides nothing for a name of one kind.
    #[test]
    fn a_record_narrows_a_name_of_both_kinds_and_a_broken_one_only_warns() {
        let load = |meta: &str, item: &str| {
            let r = validate_roster(
                "r.json",
                &format!(
                    r##"{{"roster_version":1,"reviewers":[
                        {{"provider":"a","model":"m","plan":"nat"}},
                        {{"provider":"nat","model":"m"}},
                        {{"provider":"solo","model":"m"}}
                    ],"ext":{{"c3":{{"inactive":["{item}"]{meta}}}}}}}"##
                ),
                None,
            );
            assert!(r.error.is_empty(), "{}", r.error);
            let off: Vec<bool> = r.entries.iter().map(|e| e.inactive).collect();
            (off, r.warnings.len())
        };
        assert_eq!(load("", "nat"), (vec![true, true, false], 0));
        let plan = r#","inactive_meta":{"nat":{"plan":{"since":"2026-12-27","why":"x"}},"solo":{"plan":{}}}"#;
        assert_eq!(load(plan, "nat"), (vec![true, false, false], 0));
        assert_eq!(load(plan, "solo"), (vec![false, false, true], 0));
        let label = r#","inactive_meta":{"nat":{"label":{}}}"#;
        assert_eq!(load(label, "nat"), (vec![false, true, false], 0));
        for broken in [
            r#","inactive_meta":["nat"]"#,
            r#","inactive_meta":{"nat":"because"}"#,
        ] {
            assert_eq!(
                load(broken, "nat"),
                (vec![true, true, false], 1),
                "{broken}"
            );
        }
    }

    #[test]
    fn inactive_bad_shapes_are_refused_and_empty_is_accepted() {
        assert_eq!(
            why(r##"{"roster_version":1,"reviewers":[{"provider":"openai","model":"m"}],"ext":{"c3":{"inactive":"byteplus"}}}"##),
            "ext.c3.inactive must be an array of non-empty plan or provider names (got \"byteplus\")"
        );
        assert_eq!(
            why(
                r##"{"roster_version":1,"reviewers":[{"provider":"openai","model":"m"}],"ext":{"c3":{"inactive":[""]}}}"##
            ),
            "ext.c3.inactive must be an array of non-empty plan or provider names (got [\"\"])"
        );
        assert_eq!(
            why(
                r##"{"roster_version":1,"reviewers":[{"provider":"openai","model":"m"}],"ext":{"c3":{"inactive":[5]}}}"##
            ),
            "ext.c3.inactive must be an array of non-empty plan or provider names (got [5])"
        );
        // an empty list is harmless (nothing inactive).
        let r = ok(
            r##"{"roster_version":1,"reviewers":[{"provider":"openai","model":"m"}],"ext":{"c3":{"inactive":[]}}}"##,
        );
        assert!(r.inactive.is_empty() && !r.entries[0].inactive);
    }

    #[test]
    fn parallel_and_require_may_name_an_inactive_plan() {
        // an inactive plan/label does not make the roster unusable: parallel and require still
        // validate (require names an entry at load - an inactive entry is still an entry; the
        // explicit-request refusal lives in the c3 layer, not this shared validator).
        let r = ok(r##"{
            "roster_version": 1,
            "reviewers": [
                {"provider": "bp", "model": "m", "plan": "byteplus"},
                {"provider": "openai", "model": "gpt-6"}
            ],
            "parallel": {"byteplus": 2},
            "require": {"framing": ["#1"]},
            "ext": {"c3": {"inactive": ["byteplus"]}}
        }"##);
        assert!(r.entries[0].inactive);
        assert_eq!(r.parallel, vec![("byteplus".to_string(), 2)]);
        assert_eq!(
            r.require,
            vec![("framing".to_string(), vec!["#1".to_string()])]
        );
    }

    #[test]
    fn parallel_may_name_a_plan() {
        // (0.6.0, wave 29b E7) a parallel key names a provider label or a plan
        let r = ok(
            r##"{"roster_version":1,"reviewers":[{"provider":"ZAI","model":"glm-5.3","plan":"zai"},{"provider":"openai","model":"gpt-5.1"}],"parallel":{"zai":2,"openai":1}}"##,
        );
        assert_eq!(
            r.parallel,
            vec![("zai".to_string(), 2), ("openai".to_string(), 1)]
        );
        assert_eq!(
            why(r##"{"roster_version":1,"reviewers":[{"provider":"ZAI","model":"glm-5.3"}],"parallel":{"zai":2}}"##),
            "parallel names the provider label 'zai', which no entry of the roster uses (as its provider label or its plan)"
        );
        assert_eq!(
            why(
                r##"{"roster_version":1,"reviewers":[{"provider":"ZAI","model":"glm-5.3","plan":"zai"}],"parallel":{"zai":0}}"##
            ),
            "parallel.zai must be an integer >= 1 (got 0)"
        );
    }

    #[test]
    fn the_claude_engine_keys() {
        // (0.6.0, wave 29 / 29b) the claude entry: the model table ([1m] allowed), auth
        // subscription (default) | api-key | endpoint, the endpoint block and its refusals
        let r = ok(
            r##"{"roster_version":1,"reviewers":[{"provider":"anthropic","engine":"claude","model":"claude-opus-5-5[1m]","auth":"subscription","panel":"weighty"},{"provider":"anthropic","engine":"claude","model":"sonnet","auth":"api-key"},{"provider":"anthropic","engine":"claude","model":"haiku"},{"provider":"ZAI-claude","engine":"claude","model":"glm-5.3","auth":"endpoint","endpoint":{"base_url":"https://api.z.ai/api/anthropic","env_key":"ZAI_KEY"},"plan":"zai"}],"parallel":{"anthropic":2,"zai":2}}"##,
        );
        assert_eq!(r.entries[0].model, "claude-opus-5-5[1m]");
        assert_eq!(r.entries[0].auth, "subscription");
        assert_eq!(r.entries[1].auth, "api-key");
        assert_eq!(r.entries[2].auth, "subscription");
        let ep = r.entries[3].endpoint.as_ref().unwrap();
        assert_eq!(ep.env_key, "ZAI_KEY");
        assert_eq!(ep.timeout_ms, 3_000_000);
        assert_eq!(ep.plan, "zai");
        assert!(r.entries[2].endpoint.is_none());
        // (Part B) a NEW Claude id of a known family loads without a release (published shape).
        let r2 = ok(
            r##"{"roster_version":1,"reviewers":[{"provider":"anthropic","engine":"claude","model":"claude-opus-6-1","auth":"subscription"},{"provider":"anthropic","engine":"claude","model":"claude-sonnet-7","auth":"api-key"}]}"##,
        );
        assert!(r2.error.is_empty(), "{}", r2.error);
        assert_eq!(r2.entries[0].model, "claude-opus-6-1");
        assert_eq!(r2.entries[1].model, "claude-sonnet-7");
        let cases = [
            (r##"{"roster_version":1,"reviewers":[{"provider":"anthropic","engine":"claude","model":"opus","auth":"key"}]}"##, "entry 1: auth of engine claude must be \"subscription\" (the claude.ai login, the default) or \"api-key\" (ANTHROPIC_API_KEY) or \"endpoint\" (a third-party Anthropic-compatible endpoint named by the entry's \"endpoint\") (got \"key\")"),
            (r##"{"roster_version":1,"reviewers":[{"provider":"anthropic","engine":"claude","model":"claude-nonexistent-9"}]}"##, "entry 1: the claude model 'claude-nonexistent-9' is not in the claude engine's model table, nor of the published Claude shape claude-(fable|opus|sonnet|haiku)-<digits>[-<digits>] (opus, sonnet, haiku, fable, claude-fable-5-2, claude-fable-5-1, claude-fable-5, claude-opus-5-6, claude-opus-5-5, claude-opus-5, claude-opus-4-8, claude-opus-4-7, claude-opus-4-6, claude-sonnet-5-6, claude-sonnet-5-5, claude-sonnet-5, claude-sonnet-4-6, claude-haiku-5-5, claude-haiku-4-5; each may end with [1m])"),
            (r##"{"roster_version":1,"reviewers":[{"provider":"anthropic","engine":"claude"}]}"##, "entry 1: engine claude needs a model (the full model id, e.g. claude-sonnet-5-5)"),
            (r##"{"roster_version":1,"reviewers":[{"provider":"anthropic","engine":"claude","model":"opus","codex_config":["a=b"]}]}"##, "entry 1: codex_config does not apply to engine claude (it configures codex exec)"),
            (r##"{"roster_version":1,"reviewers":[{"provider":"g","engine":"agy","model":"gemini-3.8-flash-high","auth":"api-key"}]}"##, "entry 1: auth may only be \"none\" (an endpoint that needs no credential; omit it otherwise)"),
            (r##"{"roster_version":1,"reviewers":[{"provider":"openai","model":"gpt-5.1[1m]"}]}"##, "roster entry #1: model must not contain '['"),
            (r##"{"roster_version":1,"reviewers":[{"provider":"x","engine":"claude","model":"glm-5.3","auth":"endpoint"}]}"##, "entry 1: auth \"endpoint\" needs an \"endpoint\" object {\"base_url\": \"https://...\", \"env_key\": \"<VARIABLE NAME>\"} - the Anthropic-compatible endpoint and the variable that holds its token"),
            (r##"{"roster_version":1,"reviewers":[{"provider":"x","engine":"claude","model":"sonnet","auth":"api-key","endpoint":{"base_url":"https://a.example/v","env_key":"ABC"}}]}"##, "entry 1: endpoint applies only to engine claude, mimo or qwen with auth \"endpoint\" (this entry: engine claude, auth api-key)"),
            (r##"{"roster_version":1,"reviewers":[{"provider":"x","engine":"claude","model":"FABLE","auth":"endpoint","endpoint":{"base_url":"https://a.example/v","env_key":"ABC"}}]}"##, "entry 1: the claude model 'FABLE' is an Anthropic model id, which the endpoint route cannot carry"),
            (r##"{"roster_version":1,"reviewers":[{"provider":"x","engine":"claude","model":"glm-5.3","auth":"endpoint","endpoint":{"base_url":"https://user:SECRETPW@api.z.ai/x","env_key":"ABC"}}]}"##, "entry 1: endpoint.base_url must be an absolute https URL without credentials, query or fragment"),
            // (F02-1) the URL parser reads SECRETPW.example, the lineage reading api.z.ai
            (r##"{"roster_version":1,"reviewers":[{"provider":"x","engine":"claude","model":"glm-5.3","auth":"endpoint","endpoint":{"base_url":"https://SECRETPW.example\\@api.z.ai/x","env_key":"ABC"}}]}"##, "entry 1: endpoint.base_url must be an absolute https URL without credentials, query or fragment"),
            (r##"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","auth":"endpoint","endpoint":{"base_url":"https://SECRETPW.example\\@token-plan-ams.xiaomimimo.com/v1","env_key":"ABC"}}]}"##, "entry 1: endpoint.base_url must be an absolute https URL without credentials, query or fragment"),
            (r##"{"roster_version":1,"reviewers":[{"provider":"ZAI","model":"glm-5.3","plan":"zai"},{"provider":"ZAI","engine":"claude","model":"glm-5.3","auth":"endpoint","endpoint":{"base_url":"https://api.z.ai/api/anthropic","env_key":"ABC"},"plan":"zai"}]}"##, "entries 1 and 2 use the provider label 'ZAI' with two engines (codex, claude); a label names one engine"),
        ];
        for (json, want) in cases {
            let w = why(json);
            assert!(w.contains(want), "{json}\n{w}");
            assert!(!w.contains("SECRETPW"));
        }
    }

    #[test]
    fn unknown_engine_is_skipped_not_refused() {
        // (half-upgraded machine) a roster written by a newer c3 names an engine this build does
        // not know yet - the entry is parsed, kept (inactive), and loading goes on with a warning
        // instead of refusing the whole roster.
        let r = ok(
            r##"{"roster_version":1,"reviewers":[{"provider":"kimi","engine":"zork","model":"m"}]}"##,
        );
        assert!(r.error.is_empty());
        assert_eq!(r.entries.len(), 1);
        assert!(r.entries[0].unknown_engine);
        assert!(r.entries[0].inactive);
        assert_eq!(r.entries[0].engine, "zork");
        assert_eq!(r.warnings.len(), 1);
        assert_eq!(
            r.warnings[0],
            "entry 1: engine \"zork\" is unknown to this c3 build - entry skipped (upgrade c3 to use it)"
        );
    }

    // (C3) a mimo entry: the endpoint is required (no default region), validated like claude's
    // (https, the variable NAME), never with timeout_ms; a MiMo model id; ext.c3.api_billing only
    // "accepted" and only on a mimo entry. No refusal echoes the base URL or the key name's value.
    #[test]
    fn a_mimo_entry_is_login_by_default_or_names_its_endpoint() {
        let r = ok(
            r##"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","plan":"mimo","auth":"endpoint","endpoint":{"base_url":"https://token-plan-ams.xiaomimimo.com/v1","env_key":"MIMO_API_KEY"}}]}"##,
        );
        let e = &r.entries[0];
        assert_eq!(e.engine, "mimo");
        let ep = e.endpoint.as_ref().unwrap();
        assert_eq!(ep.host_name, "token-plan-ams.xiaomimimo.com");
        assert_eq!(ep.env_key, "MIMO_API_KEY");
        assert_eq!(ep.plan, "mimo");
        assert!(!e.api_billing_accepted);
        let api = ok(
            r##"{"roster_version":1,"reviewers":[{"provider":"mimo-api","engine":"mimo","model":"mimo-v3.0-max","auth":"endpoint","endpoint":{"base_url":"https://api.xiaomimimo.com/v1","env_key":"MIMO_API_KEY"},"ext":{"c3":{"api_billing":"accepted"}}}]}"##,
        );
        assert!(api.entries[0].api_billing_accepted);
        assert_eq!(r.entries[0].auth, "endpoint");
        // no auth: the mimo CLI's own sign-in, no endpoint (a login entry may accept the
        // pay-as-you-go sign-in route too)
        let login = ok(
            r##"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","ext":{"c3":{"api_billing":"accepted"}}}]}"##,
        );
        assert_eq!(login.entries[0].auth, "login");
        assert!(login.entries[0].endpoint.is_none());
        assert!(login.entries[0].api_billing_accepted);
        let named = ok(
            r##"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-flash","auth":"login"}]}"##,
        );
        assert_eq!(named.entries[0].auth, "login");
        assert_eq!(named.entries[0].login_provider, "");
        // (C3) the login provider of an entry: a Token Plan id, or another only with api_billing
        let lp = ok(
            r##"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","ext":{"c3":{"login_provider":"xiaomi-token-plan-sgp"}}}]}"##,
        );
        assert_eq!(lp.entries[0].login_provider, "xiaomi-token-plan-sgp");
        let payg = ok(
            r##"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","ext":{"c3":{"login_provider":"xiaomi","api_billing":"accepted"}}}]}"##,
        );
        assert_eq!(payg.entries[0].login_provider, "xiaomi");
        let cases = [
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","ext":{"c3":{"login_provider":"xiaomi"}}}]}"##,
                "entry 1: ext.c3.login_provider `xiaomi` is not a Xiaomi MiMo Token Plan provider",
            ),
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","ext":{"c3":{"login_provider":"Xiaomi Token Plan"}}}]}"##,
                "entry 1: ext.c3.login_provider must be a mimo provider id",
            ),
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","ext":{"c3":{"login_provider":5}}}]}"##,
                "entry 1: ext.c3.login_provider must be a mimo provider id",
            ),
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","auth":"endpoint","endpoint":{"base_url":"https://token-plan-ams.xiaomimimo.com/v1","env_key":"MIMO_API_KEY"},"ext":{"c3":{"login_provider":"xiaomi-token-plan-ams"}}}]}"##,
                "entry 1: ext.c3.login_provider applies only to engine mimo with auth \"login\" (this entry: engine mimo, auth endpoint)",
            ),
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"ZAI","model":"glm-5.3","ext":{"c3":{"login_provider":"xiaomi-token-plan-ams"}}}]}"##,
                "entry 1: ext.c3.login_provider applies only to engine mimo with auth \"login\" (this entry: engine codex)",
            ),
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","auth":"endpoint"}]}"##,
                "entry 1: auth \"endpoint\" of engine mimo needs an \"endpoint\" object",
            ),
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","endpoint":{"base_url":"https://token-plan-ams.xiaomimimo.com/v1","env_key":"MIMO_API_KEY"}}]}"##,
                "entry 1: endpoint applies only to engine claude, mimo or qwen with auth \"endpoint\" (this entry: engine mimo, auth login)",
            ),
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","auth":"subscription"}]}"##,
                "entry 1: auth of engine mimo must be \"login\"",
            ),
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"gpt-5.1"}]}"##,
                "entry 1: the mimo model 'gpt-5.1' is not a MiMo model id",
            ),
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","auth":"endpoint","endpoint":{"base_url":"http://token-plan-ams.xiaomimimo.com/v1","env_key":"MIMO_API_KEY"}}]}"##,
                "entry 1: endpoint.base_url must be an absolute https URL",
            ),
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","auth":"endpoint","endpoint":{"base_url":"https://token-plan-ams.xiaomimimo.com/v1","env_key":"tp-SECRETKEY123"}}]}"##,
                "entry 1: endpoint.env_key must be the NAME of the environment variable",
            ),
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","auth":"endpoint","endpoint":{"base_url":"https://token-plan-ams.xiaomimimo.com/v1","env_key":"MIMO_API_KEY","timeout_ms":600000}}]}"##,
                "entry 1: endpoint.timeout_ms applies only to engine claude",
            ),
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"gpt-5.1","auth":"endpoint","endpoint":{"base_url":"https://token-plan-ams.xiaomimimo.com/v1","env_key":"MIMO_API_KEY"}}]}"##,
                "entry 1: the mimo model 'gpt-5.1' is not a MiMo model id",
            ),
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","auth":"endpoint","endpoint":{"base_url":"https://api.xiaomimimo.com/v1","env_key":"MIMO_API_KEY"},"ext":{"c3":{"api_billing":"yes"}}}]}"##,
                "entry 1: ext.c3.api_billing may only be \"accepted\"",
            ),
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"ZAI","model":"glm-5.3","ext":{"c3":{"api_billing":"accepted"}}}]}"##,
                "entry 1: ext.c3.api_billing applies only to engine mimo or qwen (this entry: engine codex",
            ),
        ];
        for (json, want) in cases {
            let w = why(json);
            assert!(w.contains(want), "{json}\n{w}");
            assert!(
                !w.contains("SECRETKEY") && !w.contains("token-plan-ams") && !w.contains("http://"),
                "{w}"
            );
        }
    }

    // (C3) a qwen entry: login by default (no endpoint, no key variable), the endpoint required with
    // auth endpoint (no default region), a model id the engine takes, api_billing accepted only.
    #[test]
    fn a_qwen_entry_is_login_by_default_or_names_its_endpoint() {
        let login = ok(
            r##"{"roster_version":1,"reviewers":[{"provider":"qwen","engine":"qwen","model":"qwen4-max","plan":"alibaba"}]}"##,
        );
        let e = &login.entries[0];
        assert_eq!(e.engine, "qwen");
        assert_eq!(e.auth, "login");
        assert!(e.endpoint.is_none());
        assert!(!e.api_billing_accepted);
        let ep = ok(
            r##"{"roster_version":1,"reviewers":[{"provider":"qwen","engine":"qwen","model":"qwen4-max","plan":"alibaba","auth":"endpoint","endpoint":{"base_url":"https://token-plan.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1","env_key":"ALIBABA_API_KEY"}}]}"##,
        );
        let e = &ep.entries[0];
        assert_eq!(e.auth, "endpoint");
        let p = e.endpoint.as_ref().unwrap();
        assert_eq!(p.host_name, "token-plan.ap-southeast-1.maas.aliyuncs.com");
        assert_eq!(p.env_key, "ALIBABA_API_KEY");
        let api = ok(
            r##"{"roster_version":1,"reviewers":[{"provider":"qwen-api","engine":"qwen","model":"qwen4-max","auth":"endpoint","endpoint":{"base_url":"https://dashscope-intl.aliyuncs.com/compatible-mode/v1","env_key":"DASHSCOPE_API_KEY"},"ext":{"c3":{"api_billing":"accepted"}}}]}"##,
        );
        assert!(api.entries[0].api_billing_accepted);
        let cases = [
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"qwen","engine":"qwen","model":"qwen4-max","auth":"endpoint"}]}"##,
                "entry 1: auth \"endpoint\" of engine qwen needs an \"endpoint\" object",
            ),
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"qwen","engine":"qwen","model":"qwen4-max","endpoint":{"base_url":"https://token-plan.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1","env_key":"ALIBABA_API_KEY"}}]}"##,
                "entry 1: endpoint applies only to engine claude, mimo or qwen with auth \"endpoint\" (this entry: engine qwen, auth login)",
            ),
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"qwen","engine":"qwen","model":"qwen4-max","auth":"subscription"}]}"##,
                "entry 1: auth of engine qwen must be \"login\"",
            ),
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"qwen","engine":"qwen","model":"qwen 4"}]}"##,
                "entry 1: the qwen model 'qwen 4' is not a model id the qwen engine takes",
            ),
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"qwen","engine":"qwen","model":"qwen4-max","auth":"endpoint","endpoint":{"base_url":"https://token-plan.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1","env_key":"ALIBABA_API_KEY","timeout_ms":60000}}]}"##,
                "entry 1: endpoint.timeout_ms applies only to engine claude",
            ),
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"qwen","engine":"qwen","model":"qwen4-max","auth":"endpoint","endpoint":{"base_url":"https://token-plan.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1","env_key":"sk-SECRETKEY"}}]}"##,
                "endpoint.env_key must be the NAME",
            ),
            (
                r##"{"roster_version":1,"reviewers":[{"provider":"qwen","engine":"qwen","model":"qwen4-max","ext":{"c3":{"login_provider":"x"}}}]}"##,
                "entry 1: ext.c3.login_provider applies only to engine mimo",
            ),
        ];
        for (json, want) in cases {
            let w = why(json);
            assert!(w.contains(want), "{json}\n{w}");
            assert!(
                !w.contains("SECRETKEY") && !w.contains("token-plan.ap"),
                "{w}"
            );
        }
    }

    #[test]
    fn a_non_string_engine_still_refuses() {
        let w = why(
            r##"{"roster_version":1,"reviewers":[{"provider":"kimi","engine":5,"model":"m"}]}"##,
        );
        assert!(
            w.contains(
                "entry 1: engine must be one of: codex, agy, muse, claude, grok, kimi, vibe, mcode, zcode, mimo, qwen (got 5)"
            ),
            "{w}"
        );
    }

    // (0.2.19) the routing marks under an entry's ext.c3: acceptor, stands_in_for, arena. A stand-in
    // never inherits its primary's marks; a roster without them keeps every default.
    #[test]
    fn routing_marks_parse_under_ext_c3() {
        let r = ok(r##"{"roster_version":1,"reviewers":[
            {"provider":"openai","model":"gpt-6.2-astra","panel":"weighty","ext":{"reserve_percent":15,"c3":{"acceptor":true,"arena":" GPT-6.2 Astra (Max) "}}},
            {"provider":"openai-api","model":"gpt-6.2-astra","ext":{"c3":{"stands_in_for":" openai :: gpt-6.2-astra "}}},
            {"provider":"ZAI","model":"glm-5.4","ext":{"c3":{"acceptor":false}}},
            {"provider":"kimi","model":"k3.1-pro","ext":{"c3":{"stands_in_for":"#3"}}}
        ]}"##);
        assert!(r.entries[0].acceptor);
        assert_eq!(r.entries[0].arena.as_deref(), Some("GPT-6.2 Astra (Max)"));
        assert_eq!(r.entries[0].stands_in_for, None);
        assert_eq!(r.entries[1].stands_in_for, Some(1));
        assert_eq!(
            r.entries[1].stands_in_for_matcher,
            "openai :: gpt-6.2-astra"
        );
        // a stand-in is a separate entry: no acceptor, panel or reserve from its primary
        assert!(!r.entries[1].acceptor);
        assert_eq!(r.entries[1].panel, "always");
        assert_eq!(r.entries[1].reserve_percent, 0);
        assert!(!r.entries[2].acceptor && r.entries[2].arena.is_none());
        assert_eq!(r.entries[3].stands_in_for, Some(3));
        let plain = ok(
            r#"{"roster_version":1,"reviewers":[{"provider":"openai","model":"m","ext":{"c3":{"other":1}}}]}"#,
        );
        let e = &plain.entries[0];
        assert!(!e.acceptor && e.stands_in_for.is_none() && e.arena.is_none());
        assert!(e.stands_in_for_matcher.is_empty());
    }

    #[test]
    fn routing_marks_of_a_wrong_type_are_refused_by_key_and_type() {
        let case = |c3: &str| {
            why(&format!(
                r#"{{"roster_version":1,"reviewers":[{{"provider":"openai","model":"m"}},{{"provider":"b","model":"m","ext":{{"c3":{c3}}}}}]}}"#
            ))
        };
        let w = case(r#"{"acceptor":"yes-SECRET"}"#);
        assert_eq!(w, "entry 2: ext.c3.acceptor must be a boolean (true marks an entry strong enough to accept a result; got a string of 10 characters)");
        assert!(case(r#"{"acceptor":1}"#).ends_with("got a number)"));
        let w = case(r#"{"stands_in_for":5}"#);
        assert!(
            w.starts_with("entry 2: ext.c3.stands_in_for must be a non-empty reviewer matcher")
                && w.ends_with("got a number)"),
            "{w}"
        );
        assert!(case(r#"{"stands_in_for":"  "}"#).ends_with("got a string of 2 characters)"));
        assert!(case(r#"{"stands_in_for":["openai"]}"#).ends_with("got an array)"));
        let w = case(r#"{"arena":true}"#);
        assert!(
            w.starts_with(
                "entry 2: ext.c3.arena must be a non-empty string of at most 80 characters"
            ) && w.ends_with("got a boolean)"),
            "{w}"
        );
        let long = "x".repeat(81);
        let w = case(&format!(r#"{{"arena":"{long}"}}"#));
        assert!(w.ends_with("got a string of 81 characters)"), "{w}");
        assert!(!w.contains(&long));
        assert!(case(r#"{"arena":""}"#).ends_with("got a string of 0 characters)"));
        // 80 characters are accepted
        let ok80 = ok(&format!(
            r#"{{"roster_version":1,"reviewers":[{{"provider":"b","model":"m","ext":{{"c3":{{"arena":"{}"}}}}}}]}}"#,
            "y".repeat(80)
        ));
        assert_eq!(ok80.entries[0].arena.as_ref().map(|a| a.len()), Some(80));
    }

    #[test]
    fn stands_in_for_names_exactly_one_other_entry_that_stands_in_for_none() {
        let itself = why(
            r##"{"roster_version":1,"reviewers":[{"provider":"a","model":"m","ext":{"c3":{"stands_in_for":"a :: m"}}}]}"##,
        );
        assert_eq!(itself, "roster entry #1: ext.c3.stands_in_for: 'a :: m' names the entry itself; it must name another entry (the one it stands in for)");
        let nothing = why(
            r##"{"roster_version":1,"reviewers":[{"provider":"a","model":"m","ext":{"c3":{"stands_in_for":"zzz"}}}]}"##,
        );
        assert_eq!(
            nothing,
            "roster entry #1: ext.c3.stands_in_for: 'zzz' matches no roster entry"
        );
        let no_position = why(
            r##"{"roster_version":1,"reviewers":[{"provider":"a","model":"m","ext":{"c3":{"stands_in_for":"#7"}}}]}"##,
        );
        assert!(
            no_position.contains("'#7' names no roster position"),
            "{no_position}"
        );
        let two = why(
            r##"{"roster_version":1,"reviewers":[{"provider":"a","model":"m1"},{"provider":"a","model":"m2"},{"provider":"b","model":"m","ext":{"c3":{"stands_in_for":"a"}}}]}"##,
        );
        assert_eq!(two, "roster entry #3: ext.c3.stands_in_for: 'a' names 2 entries (#1, #2); it must name exactly one other entry (\"<provider> :: <model>\" or \"#<n>\")");
        let chain = why(
            r##"{"roster_version":1,"reviewers":[{"provider":"a","model":"m"},{"provider":"b","model":"m","ext":{"c3":{"stands_in_for":"a"}}},{"provider":"c","model":"m","ext":{"c3":{"stands_in_for":"b :: m"}}}]}"##,
        );
        assert_eq!(chain, "roster entry #3: ext.c3.stands_in_for: 'b :: m' names #2, which stands in for another entry itself; a stand-in's primary is never a stand-in (no chains)");
        // two stand-ins of one primary are fine
        let r = ok(
            r##"{"roster_version":1,"reviewers":[{"provider":"a","model":"m"},{"provider":"b","model":"m","ext":{"c3":{"stands_in_for":"a"}}},{"provider":"c","model":"m","ext":{"c3":{"stands_in_for":"#1"}}}]}"##,
        );
        let targets: Vec<Option<usize>> = r.entries.iter().map(|e| e.stands_in_for).collect();
        assert_eq!(targets, vec![None, Some(1), Some(1)]);
    }

    // (0.2.19) an http reviewer of ext.c3.reviewers takes the marks as plain keys, may stand in for a
    // plugin entry, and a plugin entry may name an http reviewer as its primary.
    #[test]
    fn stands_in_for_resolves_across_the_http_reviewers() {
        let text = r##"{"roster_version":1,"reviewers":[{"provider":"openai","model":"gpt-6.2-astra"},{"provider":"ZAI","model":"glm-5.4","ext":{"c3":{"stands_in_for":"openrouter :: z-ai/glm-5.4"}}}],
            "ext":{"c3":{"reviewers":[
                {"provider":"openrouter","model":"openai/gpt-6.2-astra","acceptor":true,"arena":"GPT-6.2 Astra (Max)","stands_in_for":"#1"},
                {"provider":"openrouter","model":"z-ai/glm-5.4"}
            ]}}}"##;
        let mut r = ok(text);
        assert_eq!(r.entries.len(), 2);
        assert_eq!(r.entries[1].stands_in_for, Some(4));
        // the c3 loader appends the http reviewers and resolves again
        let data: Value = serde_json::from_str(text).unwrap();
        let http = crate::roster_ext::parse_ext_reviewers(&data, r.entries.len()).unwrap();
        assert!(http[0].acceptor);
        assert_eq!(http[0].arena.as_deref(), Some("GPT-6.2 Astra (Max)"));
        r.entries.extend(http.iter().map(|h| h.to_entry()));
        resolve_stand_ins(&mut r.entries).unwrap();
        let targets: Vec<Option<usize>> = r.entries.iter().map(|e| e.stands_in_for).collect();
        assert_eq!(targets, vec![None, Some(4), Some(1), None]);
        assert!(r.entries[2].acceptor && !r.entries[3].acceptor);
        // an http stand-in that names a stand-in is refused by validate_roster already
        let bad = why(
            r##"{"roster_version":1,"reviewers":[{"provider":"openai","model":"m"},{"provider":"b","model":"m","ext":{"c3":{"stands_in_for":"openai"}}}],
                "ext":{"c3":{"reviewers":[{"provider":"openrouter","model":"x/y","stands_in_for":"b"}]}}}"##,
        );
        assert!(bad.starts_with("roster entry #3: ext.c3.stands_in_for: 'b' names #2, which stands in for another entry itself"), "{bad}");
    }

    #[test]
    fn unknown_engine_entry_stays_out_of_active_entries() {
        let r = ok(
            r##"{"roster_version":1,"reviewers":[{"provider":"kimi","engine":"zork","model":"m"},{"provider":"openai","model":"gpt-6-astra"}]}"##,
        );
        let active: Vec<&str> = r.active_entries().map(|e| e.provider.as_str()).collect();
        assert_eq!(active, vec!["openai"]);
    }
}

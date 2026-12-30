//! The panel plan (wave 26): default size, lab derivation, endpoint groups + the concurrency
//! plan, required-reviewer resolution and the seeded seat selection (`Select-PanelRouting`).
//! A port of `Get-PanelDefaultSize`, `Get-ModelLab`/`Get-EntryLab`, `Get-EndpointGroups`,
//! `Get-PanelPlan`, `Resolve-RequiredReviewers` and `Select-PanelRouting`.

use c3_core::lineage::format_reviewer_lineage;
use c3_core::roster::{resolve_reviewer_matcher, Roster, RosterEntry};
use chrono::{DateTime, Utc};

use crate::router::{self, PriorUse, RouterContext};

use super::routing::{
    self, invoke_panel_draw, panel_seed, Candidate, Rating, RoutingScore, ROUTING_EXPLORE,
    ROUTING_MIN_RATINGS, ROUTING_NEUTRAL,
};

/// Purposes on which a framing/decision panel warns below two seats.
const PANEL_FLOOR_PURPOSES: &[&str] = &["framing", "decision"];

/// The vendor prefix table (`$script:LabVendors`), first match in table order as the plugin walks
/// it. (0.2.5, wave C1) Every model family of the current roster resolves: `grok` (xAI) joined, and
/// the OpenAI `o<digit>` reasoning ids resolve in [`model_lab`] (a bare `o` prefix would catch
/// `opus`). (0.2.5 R4, F16-7 / F17-4) A prefix matches only at a boundary ([`prefix_at_boundary`]),
/// and every maker of the roster has a lab: MiniMax and Meta's Llama ids joined, so the prefix table
/// and [`c3_core::claude::lab_of_host`] name the same lab for every host that function knows.
const LAB_VENDORS: &[(&str, &str)] = &[
    ("qwen", "alibaba"),
    ("deepseek", "deepseek"),
    ("kimi", "moonshot"),
    ("k3", "moonshot"),
    ("glm", "zhipu"),
    ("dola", "bytedance"),
    ("seed", "bytedance"),
    ("mimo", "xiaomi"),
    ("minimax", "minimax"),
    ("gemini", "google"),
    ("muse", "meta"),
    ("meta-llama", "meta"),
    ("llama", "meta"),
    ("mistral", "mistral"),
    ("devstral", "mistral"),
    ("grok", "xai"),
    ("gpt", "openai"),
    // (0.6.0, wave 29) the claude engine's ids
    ("claude", "anthropic"),
];

/// (0.6.0, wave 29) The claude engine's model aliases: an id that IS one of them (a `[1m]` suffix
/// aside) is Anthropic's. (0.2.5 R4, F16-7) Never a prefix - `opus-custom` is not Anthropic's model
/// (only a `claude-` id is).
const LAB_ALIASES: &[(&str, &str)] = &[
    ("opus", "anthropic"),
    ("sonnet", "anthropic"),
    ("haiku", "anthropic"),
    ("fable", "anthropic"),
];

/// Whether `id` starts with `prefix` at a boundary: the id ends there, or the next character is
/// `-`, `_`, `.`, `/`, `:` or a digit (`qwen3`, `glm-5`, `k3.1`; not `seedream`, `gptx`).
fn prefix_at_boundary(id: &str, prefix: &str) -> bool {
    id.strip_prefix(prefix).is_some_and(|rest| {
        rest.chars()
            .next()
            .is_none_or(|c| matches!(c, '-' | '_' | '.' | '/' | ':') || c.is_ascii_digit())
    })
}

/// `Get-PanelDefaultSize` (D6): the default seats for a purpose (`0` = every eligible member).
pub fn default_size(purpose: &str) -> i32 {
    match purpose {
        "" | "chore" | "checkpoint" => 1,
        "diff-review" => 2,
        "framing" | "decision" => 3,
        "core-contract" | "acceptance" => 4,
        "stuck" => 0,
        _ => 1,
    }
}

/// `Get-ModelLab`: the lab a model id belongs to by its vendor prefix; `""` when unknown.
/// (0.2.5, wave C1) An OpenAI `o<digit>` id (`o3`, `o4-mini`) is openai; an id with a `/` that
/// does not resolve whole (an OpenRouter-style `vendor/model`) is tried by its last segment.
/// (0.2.5 R4) Case-folded, a `[1m]` suffix dropped; a prefix counts only at a boundary, an alias of
/// the claude engine only as the whole id.
pub fn model_lab(model: &str) -> String {
    let lower = model.trim().to_lowercase();
    let m = lower.strip_suffix("[1m]").unwrap_or(&lower).trim();
    if m.is_empty() {
        return String::new();
    }
    let by_prefix = |id: &str| -> Option<&'static str> {
        if let Some((_, lab)) = LAB_ALIASES.iter().find(|(a, _)| *a == id) {
            return Some(*lab);
        }
        for (prefix, lab) in LAB_VENDORS {
            if prefix_at_boundary(id, prefix) {
                return Some(*lab);
            }
        }
        // (0.2.16, W2a-7) the z.ai plan's own ids (`zai-glm-5-3`) are Zhipu's, as the `glm` ids
        // are - only an id with more after `zai-`: the bare token `zai` is a plan slug and names no
        // lab (`c3 maintain`'s catalog alias relies on that, see [`lab_named_by`]).
        if id
            .strip_prefix("zai")
            .and_then(|rest| rest.strip_prefix(['-', '_', '.', '/']))
            .is_some_and(|rest| !rest.is_empty())
        {
            return Some("zhipu");
        }
        let mut chars = id.chars();
        if chars.next() == Some('o') && chars.next().is_some_and(|c| c.is_ascii_digit()) {
            return Some("openai");
        }
        None
    };
    if let Some(lab) = by_prefix(m) {
        return lab.to_string();
    }
    if let Some((_, last)) = m.rsplit_once('/') {
        if let Some(lab) = by_prefix(last) {
            return lab.to_string();
        }
    }
    String::new()
}

/// (0.2.5 D3) The lab ONE token of a model id or a plan slug names, by the same table: the lab of
/// its vendor prefix ([`model_lab`]: `kimi`, `kimi-code` -> moonshot), else the token itself when it
/// is a lab of the table (`moonshot`, `alibaba`); `""` for anything else. `c3 maintain` asks it
/// whether a roster id's leading token names its maker or its plan's vendor.
pub fn lab_named_by(token: &str) -> String {
    let lab = model_lab(token);
    if !lab.is_empty() {
        return lab;
    }
    let t = token.trim().to_lowercase();
    let is_lab =
        LAB_VENDORS.iter().any(|(_, l)| *l == t) || LAB_ALIASES.iter().any(|(_, l)| *l == t);
    if is_lab && !t.is_empty() {
        t
    } else {
        String::new()
    }
}

/// `roster` | `vendor` | `singleton`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LabSource {
    Roster,
    Vendor,
    Singleton,
}

impl LabSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            LabSource::Roster => "roster",
            LabSource::Vendor => "vendor",
            LabSource::Singleton => "singleton",
        }
    }
}

/// `Get-EntryLab` (D1): the entry's declared `lab`, else the vendor table on its resolved model,
/// else a singleton lab (its lineage, lowercased). `model`/`lineage` are the resolved values.
/// (0.2.5 R4, F16-7) A declared lab is case-folded (`OpenAI` and `openai` are one lab).
pub fn entry_lab(declared_lab: &str, model: &str, lineage: &str) -> (String, LabSource) {
    let declared = declared_lab.trim();
    if !declared.is_empty() {
        return (declared.to_lowercase(), LabSource::Roster);
    }
    let v = model_lab(model);
    if !v.is_empty() {
        return (v, LabSource::Vendor);
    }
    (lineage.to_lowercase(), LabSource::Singleton)
}

/// The lab of a roster entry as the panel seats it: (0.6.0, wave 29b, E5) a claude endpoint entry
/// without a declared `lab` takes the lab of its base URL's host first, else [`entry_lab`] on the
/// resolved `model` / `lineage`. (0.2.23) A model id that names another maker wins over the host: a
/// plan may serve a foreign model (`DeepSeek-Flash` on MiniMax's endpoint is DeepSeek's). Only a
/// `claude` id does not: such an endpoint maps Claude's names to its own model. In the plugin-compat
/// run the host decides alone, as in the plugin (F02-5 of release-0.2.23).
pub fn member_lab(entry: &RosterEntry, model: &str, lineage: &str) -> (String, LabSource) {
    member_lab_in(entry, model, lineage, c3_core::spelling::plugin())
}

/// [`member_lab`] with the plugin-compatible run named (`plugin`).
fn member_lab_in(
    entry: &RosterEntry,
    model: &str,
    lineage: &str,
    plugin: bool,
) -> (String, LabSource) {
    let host_lab = match (&entry.endpoint, entry.lab.trim().is_empty()) {
        (Some(ep), true) if entry.auth == "endpoint" => c3_core::claude::lab_of_host(&ep.host_name),
        _ => "",
    };
    if !host_lab.is_empty() {
        let named = if plugin {
            String::new()
        } else {
            model_lab(model)
        };
        let lab = if named.is_empty() || named == "anthropic" {
            host_lab.to_string()
        } else {
            named
        };
        (lab, LabSource::Vendor)
    } else {
        entry_lab(&entry.lab, model, lineage)
    }
}

// ------------------------------------------------------------------ the coordinator's lab (0.2.16)

/// The lab of a coding host ([`c3_core::host::coordinator_host`]'s ids): the maker of the model the
/// host runs by default. `""` for an unknown host.
pub fn host_lab(host: &str) -> &'static str {
    match host {
        "claude-code" => "anthropic",
        "antigravity" => "google",
        "codex" => "openai",
        "kimi" | "kimi-code" => "moonshot",
        "qwen" | "qwen-code" => "alibaba",
        "muse" => "meta",
        "zcode" => "zhipu",
        "grok" => "xai",
        "vibe" => "mistral",
        "mcode" => "minimax",
        _ => "",
    }
}

/// (0.2.16) The coordinator's lab without a roster to look its label up in: [`coordinator_lab_in`]
/// with no entries.
pub fn coordinator_lab(c: &c3_core::ledger::Coordinator) -> String {
    coordinator_lab_in(c, &[])
}

/// (0.2.16) The coordinator's lab: the lab of the model `CODEX_CONSULT_COORDINATOR` names (the
/// prefix table), else of the provider it names (`anthropic`, `openai-sol` by its first token),
/// else (F02-2) of the roster `entries` that provider label names (`zai` -> its entries' lab, as the
/// panel seats them, [`member_lab`]) when they all agree, else - the variable unset, or naming
/// nothing known - the lab of the detected host ([`host_lab`]). `""` when none is known (the rule
/// is then off).
pub fn coordinator_lab_in(c: &c3_core::ledger::Coordinator, entries: &[RosterEntry]) -> String {
    coordinator_in(c, entries).lab
}

/// (coordinator model) The coordinator as the coordinator-lab rule sees it: its lab
/// ([`coordinator_lab_in`]; `""` = the rule is off) and its own model when the record names one
/// and the lab came from that named identity (not from the host alone). The one value every place
/// that applies the rule carries; [`CoordinatorLab::keeps_out`] is the one decision.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CoordinatorLab {
    pub lab: String,
    pub model: Option<String>,
}

impl From<&str> for CoordinatorLab {
    /// A coordinator of which only the lab is known (the whole lab stays out on every purpose).
    fn from(lab: &str) -> Self {
        CoordinatorLab {
            lab: lab.to_string(),
            model: None,
        }
    }
}

/// (coordinator model) The ladders of the labs whose families are ranked, low to high: on a
/// weighty purpose a reviewer of the coordinator's lab may sit only when its family stands above
/// the coordinator's. A lab without a ladder keeps its whole lab out. The ladder lets a reviewer
/// past this rule only: `on_request`, a reserve hold and every other gate still keep it out. Arena
/// ratings are not used for this.
const LAB_LADDERS: &[(&str, &[&str])] = &[
    ("anthropic", &["haiku", "sonnet", "opus", "fable"]),
    (
        "google",
        &["flash-lite", "flash", "helium", "carbon", "neon"],
    ),
    ("openai", &["luna", "terra", "sol", "astra"]),
    ("meta", &["glimmer", "ember", "spark", "wonder"]),
];

/// (coordinator model) The rung of `model` on `ladder`: the family that is a whole word of the id
/// (between `-`, `.`, `_`, `/` or the ends; any case and a trailing `[1m]` ignored; a longer family
/// such as `flash-lite` before the shorter `flash` it contains). `None` when no family, or two different ones, are found.
fn ladder_rung(ladder: &[&str], model: &str) -> Option<usize> {
    let lower = model.trim().to_lowercase();
    let words: Vec<&str> = lower
        .strip_suffix("[1m]")
        .unwrap_or(&lower)
        .split(['-', '.', '_', '/'])
        .collect();
    let mut found: Option<usize> = None;
    let mut i = 0;
    while i < words.len() {
        // the longest family that starts at this word
        let hit = ladder
            .iter()
            .enumerate()
            .filter_map(|(rung, family)| {
                let parts: Vec<&str> = family.split('-').collect();
                words[i..]
                    .starts_with(&parts)
                    .then_some((rung, parts.len()))
            })
            .max_by_key(|&(_, len)| len);
        match hit {
            Some((rung, len)) => {
                if found.is_some_and(|f| f != rung) {
                    return None;
                }
                found = Some(rung);
                i += len;
            }
            None => i += 1,
        }
    }
    found
}

/// (arena) Whether two models of `lab` are of one family on that lab's ladder ([`ladder_rung`]):
/// `None` when the lab has no ladder or either family is not known.
pub fn same_family(lab: &str, a: &str, b: &str) -> Option<bool> {
    let (_, ladder) = LAB_LADDERS.iter().find(|(l, _)| *l == lab)?;
    Some(ladder_rung(ladder, a)? == ladder_rung(ladder, b)?)
}

impl CoordinatorLab {
    /// (coordinator model) The one decision of the coordinator-lab rule: whether a reviewer of
    /// `member_lab` running `member_model` is kept out of a seat on `purpose`. Not of the
    /// coordinator's lab (or no lab known): never. Of it: on a weighty purpose
    /// ([`c3_core::purpose::is_weighty`]) only a reviewer whose family stands ABOVE the
    /// coordinator's on that lab's ladder may sit; the same family (another version, effort,
    /// provider or engine), a lower one, and anything not known (the coordinator's model, either
    /// family, a lab without a ladder) stay out. On every other purpose the whole lab stays out.
    pub fn keeps_out(&self, member_lab: &str, member_model: &str, purpose: &str) -> bool {
        if self.lab.is_empty() || member_lab != self.lab {
            return false;
        }
        if !c3_core::purpose::is_weighty(purpose) {
            return true;
        }
        let Some(own) = self.model.as_deref() else {
            return true;
        };
        let Some((_, ladder)) = LAB_LADDERS.iter().find(|(lab, _)| *lab == self.lab) else {
            return true;
        };
        match (ladder_rung(ladder, own), ladder_rung(ladder, member_model)) {
            (Some(coordinator), Some(member)) => member <= coordinator,
            _ => true,
        }
    }
}

/// (coordinator model) [`CoordinatorLab`] of a coordinator record: [`coordinator_lab_in`]'s lab,
/// and the record's model when that lab came from its named model or provider.
pub fn coordinator_in(c: &c3_core::ledger::Coordinator, entries: &[RosterEntry]) -> CoordinatorLab {
    if c.named() {
        let lab = named_coordinator_lab(c, entries);
        if !lab.is_empty() {
            return CoordinatorLab {
                lab,
                model: c
                    .model
                    .as_deref()
                    .map(str::trim)
                    .filter(|m| !m.is_empty())
                    .map(str::to_string),
            };
        }
    }
    CoordinatorLab::from(host_lab(&c.host))
}

/// The lab of a named coordinator: of its model (the prefix table), else of its provider, else of
/// the roster entries its provider label names; `""` when none is known.
fn named_coordinator_lab(c: &c3_core::ledger::Coordinator, entries: &[RosterEntry]) -> String {
    if let Some(lab) = c.model.as_deref().map(model_lab).filter(|l| !l.is_empty()) {
        return lab;
    }
    if let Some(p) = c.provider.as_deref() {
        let lab = lab_named_by(p);
        if !lab.is_empty() {
            return lab;
        }
        let first = p.split(['-', '_', '.']).next().unwrap_or("");
        let lab = lab_named_by(first);
        if !lab.is_empty() {
            return lab;
        }
        return roster_label_lab(p, entries);
    }
    String::new()
}

/// (0.2.16, F02-2) The lab of the roster entries a provider `label` names (any case), as the panel
/// seats them ([`member_lab`] on the entry's own model): that lab when every such entry has the
/// same known one (declared, or by the vendor table / endpoint host), `""` when no entry carries
/// the label, their labs differ, or one has no known lab (a lineage of its own).
fn roster_label_lab(label: &str, entries: &[RosterEntry]) -> String {
    let label = label.trim();
    if label.is_empty() {
        return String::new();
    }
    // (Kimi F06-1) the ACTIVE entries decide, as on every selecting surface: an entry the operator
    // retired (`ext.c3.inactive`) must not veto the lab of the ones in use. A label that only
    // inactive entries carry is still that plan's label, so they are asked when no active one has it
    let named = |inactive: bool| {
        agreed_lab(
            entries
                .iter()
                .filter(|e| e.inactive == inactive && e.provider.eq_ignore_ascii_case(label)),
        )
    };
    named(false).or_else(|| named(true)).unwrap_or_default()
}

/// The lab every entry of `named` has: `None` when `named` is empty, `Some("")` when their labs
/// differ or one has no known lab (a lineage of its own).
fn agreed_lab<'a>(named: impl Iterator<Item = &'a RosterEntry>) -> Option<String> {
    let mut found: Option<String> = None;
    for e in named {
        let engine = if e.engine.is_empty() {
            "codex"
        } else {
            e.engine.as_str()
        };
        let lineage = format_reviewer_lineage(&e.provider, &e.model, engine);
        let (lab, source) = member_lab(e, &e.model, &lineage);
        if lab.is_empty()
            || source == LabSource::Singleton
            || found.as_ref().is_some_and(|f| *f != lab)
        {
            return Some(String::new());
        }
        found = Some(lab);
    }
    found
}

/// Whether the coordinator-lab rule is in force: always, except in the plugin-compat run
/// (`C3_PLUGIN_COMPAT=1`), whose oracle texts are the plugin's draw.
pub fn coordinator_lab_rule_on() -> bool {
    !c3_core::spelling::plugin()
}

/// The skip kind of a member the coordinator-lab rule kept out.
pub const COORDINATOR_LAB_SKIP: &str = "coordinator-lab";

/// The skip reason of a reviewer of the coordinator's lab: `coordinator's lab (anthropic) - name
/// it with --require`. `flag` is how it is named on this path (`--require` for a panel,
/// `--provider` for a single run).
pub fn coordinator_lab_reason(lab: &str, flag: &str) -> String {
    format!("coordinator's lab ({lab}) - name it with {flag}")
}

/// The one line said when the rule kept reviewers out:
/// `2 reviewer(s) of the coordinator's lab (anthropic) not seated; name one with --require`.
pub fn coordinator_lab_note(n: usize, lab: &str, flag: &str) -> String {
    format!("{n} reviewer(s) of the coordinator's lab ({lab}) not seated; name one with {flag}")
}

/// The one line said when the rule would have left no candidate and was not applied.
pub fn coordinator_lab_fallback_note(lab: &str) -> String {
    format!(
        "only reviewers of the coordinator's lab ({lab}) are available; seated anyway (the coordinator-lab rule fell back)"
    )
}

/// (0.2.16) The coordinator-lab rule over the members a panel draw (or the routed bare default)
/// seats from on `purpose`: every `run` member the coordinator keeps out
/// ([`CoordinatorLab::keeps_out`]: its lab, but on a weighty purpose not a senior family of it)
/// that is not `required` becomes `skipped` (kind [`COORDINATOR_LAB_SKIP`],
/// [`coordinator_lab_reason`]), and the line to print is returned. When that would leave no
/// candidate (no `run` member, and no required member a soft gate held back), nothing is changed
/// and the fallback line is returned. `None` when the rule changed nothing (no lab, no member kept
/// out). Pure: the caller decides whether the rule is in force.
pub fn apply_coordinator_lab_rule(
    members: &mut [MemberInput],
    coordinator: &CoordinatorLab,
    purpose: &str,
    required: &[i64],
    flag: &str,
) -> Option<String> {
    let lab = coordinator.lab.as_str();
    if lab.is_empty() {
        return None;
    }
    let is_req = |m: &MemberInput| required.contains(&(m.entry.position as i64));
    let kept_out = |m: &MemberInput| {
        let lineage = format_reviewer_lineage(&m.provider, &m.model, &m.engine);
        coordinator.keeps_out(
            &member_lab(&m.entry, &m.model, &lineage).0,
            &m.model,
            purpose,
        )
    };
    let hit: Vec<usize> = members
        .iter()
        .enumerate()
        .filter(|(_, m)| m.state == "run" && !is_req(m) && kept_out(m))
        .map(|(i, _)| i)
        .collect();
    if hit.is_empty() {
        return None;
    }
    let left = members.iter().enumerate().any(|(i, m)| {
        if hit.contains(&i) {
            return false;
        }
        m.state == "run"
            || (is_req(m)
                && m.state == "skipped"
                && matches!(
                    m.skip_kind.as_str(),
                    "weighty" | "light" | "request" | "standin" | "unchecked"
                ))
    });
    if !left {
        return Some(coordinator_lab_fallback_note(lab));
    }
    for &i in &hit {
        let m = &mut members[i];
        m.state = "skipped".into();
        m.reason = coordinator_lab_reason(lab, flag);
        m.skip_kind = COORDINATOR_LAB_SKIP.into();
    }
    Some(coordinator_lab_note(hit.len(), lab, flag))
}

/// (0.3.1) Seats left over when every checked reviewer has one go to entries whose availability
/// check reached no answer (skip kind `unchecked`), in roster order and one per lab; `size` 0 seats
/// them all. `keeps_out` leaves out the coordinator's lab as the draw does.
pub fn admit_unchecked(
    members: &mut [MemberInput],
    size: i64,
    required: &[i64],
    keeps_out: &dyn Fn(&str, &str) -> bool,
) {
    let lab_of = |m: &MemberInput| {
        let lineage = format_reviewer_lineage(&m.provider, &m.model, &m.engine);
        member_lab(&m.entry, &m.model, &lineage).0
    };
    let mut labs: Vec<String> = Vec::new();
    for m in members.iter() {
        let named = required.contains(&(m.entry.position as i64));
        let lab = lab_of(m);
        if (m.state == "run" || named) && !labs.contains(&lab) {
            labs.push(lab);
        }
    }
    for m in members.iter_mut() {
        let lab = lab_of(m);
        if m.skip_kind != "unchecked"
            || required.contains(&(m.entry.position as i64))
            || keeps_out(&lab, &m.model)
            || (size > 0 && (labs.len() as i64 >= size || labs.contains(&lab)))
        {
            continue;
        }
        m.state = "run".into();
        m.skip_kind = String::new();
        m.reason = format!("seated unchecked ({})", m.reason);
        labs.push(lab);
    }
}

// ------------------------------------------------------------------ endpoint groups + concurrency

/// One endpoint group in the concurrency plan.
#[derive(Debug, Clone)]
pub struct PlanGroup {
    pub labels: Vec<String>,
    pub limit: i64,
    pub positions: Vec<i64>,
}

/// `Get-PanelPlan`'s result.
#[derive(Debug, Clone)]
pub struct PanelPlan {
    pub groups: Vec<PlanGroup>,
    /// roster position -> group index.
    pub group_of: Vec<(i64, usize)>,
    pub cap: i64,
    /// The most members that can run at once.
    pub effective: i64,
    /// `at once` | `one after another` | `at most <k> at a time`.
    pub text: String,
    /// Ordered label -> its group's limit, roster order.
    pub limits: Vec<(String, i64)>,
}

/// A runner for the endpoint-group computation: its roster label (provider), position,
/// endpoint fingerprint (empty when the identity is unresolved) and (wave 1b, 0.6.0 E7) its
/// roster entry's plan (empty without one).
#[derive(Debug, Clone, Default)]
pub struct Runner {
    pub position: i64,
    pub label: String,
    pub fingerprint: String,
    pub plan: String,
    /// (0.6.0, wave 29, D5) `engine:<name>` for an engine whose members share ONE scheduling
    /// group (claude: `ParallelScope 'engine'`), `""` otherwise.
    pub scope: String,
}

struct EndpointGroups {
    labels: Vec<String>,
    groups: Vec<(Vec<String>, Vec<i64>)>, // (labels, positions)
    group_of: Vec<(i64, usize)>,
    index_of_label: Vec<(String, usize)>,
}

/// `Get-EndpointGroups -Scheduling`: one group per provider label, merged with any label sharing
/// its provider fingerprint, to a fixed point. Groups are numbered in first-member order.
/// (wave 29b, E7) A runner with a roster `plan` adds the key `plan:<slug>`, so the members of one
/// plan share a group across engines and routes (the availability view does not group by plan:
/// only a quota failure propagates over a plan, E5).
fn endpoint_groups(runners: &[Runner]) -> EndpointGroups {
    let mut labels: Vec<String> = Vec::new();
    // label -> set of fingerprints.
    let mut fps: Vec<(String, Vec<String>)> = Vec::new();
    for m in runners {
        if !labels.contains(&m.label) {
            labels.push(m.label.clone());
            fps.push((m.label.clone(), Vec::new()));
        }
        if !m.fingerprint.is_empty() {
            let e = fps.iter_mut().find(|(l, _)| *l == m.label).unwrap();
            if !e.1.contains(&m.fingerprint) {
                e.1.push(m.fingerprint.clone());
            }
        }
        if !m.plan.is_empty() {
            let key = format!("plan:{}", m.plan);
            let e = fps.iter_mut().find(|(l, _)| *l == m.label).unwrap();
            if !e.1.contains(&key) {
                e.1.push(key);
            }
        }
        // (0.6.0, wave 29, D5) the members of a ParallelScope-engine engine share one group
        if !m.scope.is_empty() {
            let e = fps.iter_mut().find(|(l, _)| *l == m.label).unwrap();
            if !e.1.contains(&m.scope) {
                e.1.push(m.scope.clone());
            }
        }
    }
    let fp_of = |label: &str| -> &[String] { &fps.iter().find(|(l, _)| l == label).unwrap().1 };
    // group id per label, initially its own index; merge labels sharing a fingerprint.
    let mut group_of_label: Vec<usize> = (0..labels.len()).collect();
    let mut changed = true;
    while changed {
        changed = false;
        for i in 0..labels.len() {
            for j in (i + 1)..labels.len() {
                if group_of_label[i] == group_of_label[j] {
                    continue;
                }
                let shared = fp_of(&labels[i])
                    .iter()
                    .any(|f| fp_of(&labels[j]).contains(f));
                if !shared {
                    continue;
                }
                let keep = group_of_label[i].min(group_of_label[j]);
                let drop = group_of_label[i].max(group_of_label[j]);
                for g in group_of_label.iter_mut() {
                    if *g == drop {
                        *g = keep;
                    }
                }
                changed = true;
            }
        }
    }
    // Build groups in first-member order.
    let mut groups: Vec<(Vec<String>, Vec<i64>)> = Vec::new();
    let mut index_of: Vec<(usize, usize)> = Vec::new(); // group-id -> groups index
    let mut group_of: Vec<(i64, usize)> = Vec::new();
    for m in runners {
        let li = labels.iter().position(|l| *l == m.label).unwrap();
        let gid = group_of_label[li];
        let gi = match index_of.iter().find(|(g, _)| *g == gid) {
            Some((_, idx)) => *idx,
            None => {
                let idx = groups.len();
                index_of.push((gid, idx));
                groups.push((Vec::new(), Vec::new()));
                idx
            }
        };
        if !groups[gi].0.contains(&m.label) {
            groups[gi].0.push(m.label.clone());
        }
        groups[gi].1.push(m.position);
        group_of.push((m.position, gi));
    }
    let mut index_of_label: Vec<(String, usize)> = Vec::new();
    for l in &labels {
        let li = labels.iter().position(|x| x == l).unwrap();
        let gid = group_of_label[li];
        let gi = index_of.iter().find(|(g, _)| *g == gid).unwrap().1;
        index_of_label.push((l.clone(), gi));
    }
    EndpointGroups {
        labels,
        groups,
        group_of,
        index_of_label,
    }
}

/// `Get-PanelPlan`: the concurrency plan. `parallel` is the roster's `parallel` map (label or
/// plan -> n); `cap` is `-PanelConcurrency` (0 = no cap). (wave 29b, E7) A group that holds
/// members of a plan is limited by the plan too: the plan's own `parallel` value (default 1)
/// caps it, and a label without a `parallel` value of its own takes its plans' (the smallest) -
/// so `{"parallel": {"zai": 2}}` lets two routes of plan zai run at once, and without it they
/// run one after another.
pub fn panel_plan(runners: &[Runner], parallel: &[(String, i64)], cap: i64) -> PanelPlan {
    let eg = endpoint_groups(runners);
    let mut effective: i64 = 0;
    let mut out: Vec<PlanGroup> = Vec::new();
    let parallel_of =
        |k: &str| -> Option<i64> { parallel.iter().find(|(pl, _)| pl == k).map(|(_, n)| *n) };
    // (E7) the plans of each label among the runners, first-seen order
    let mut plans_of: Vec<(String, Vec<String>)> = Vec::new();
    for m in runners {
        let idx = match plans_of.iter().position(|(l, _)| *l == m.label) {
            Some(i) => i,
            None => {
                plans_of.push((m.label.clone(), Vec::new()));
                plans_of.len() - 1
            }
        };
        if !m.plan.is_empty() && !plans_of[idx].1.contains(&m.plan) {
            plans_of[idx].1.push(m.plan.clone());
        }
    }
    let plan_limit = |p: &str| -> i64 { parallel_of(p).unwrap_or(1) };
    for (labels, positions) in &eg.groups {
        let mut limit: i64 = 0;
        for l in labels {
            let l_plans: &[String] = plans_of
                .iter()
                .find(|(x, _)| x == l)
                .map(|(_, v)| v.as_slice())
                .unwrap_or(&[]);
            let v = match parallel_of(l) {
                Some(n) => n,
                None if !l_plans.is_empty() => {
                    l_plans.iter().map(|p| plan_limit(p)).min().unwrap_or(1)
                }
                None => 1,
            };
            if limit == 0 || v < limit {
                limit = v;
            }
            for p in l_plans {
                let pv = plan_limit(p);
                if pv < limit {
                    limit = pv;
                }
            }
        }
        effective += limit.min(positions.len() as i64);
        out.push(PlanGroup {
            labels: labels.clone(),
            limit,
            positions: positions.clone(),
        });
    }
    let mut limits: Vec<(String, i64)> = Vec::new();
    for l in &eg.labels {
        let gi = eg.index_of_label.iter().find(|(x, _)| x == l).unwrap().1;
        limits.push((l.clone(), out[gi].limit));
    }
    if cap > 0 && cap < effective {
        effective = cap;
    }
    let count = runners.len() as i64;
    let text = if effective >= count {
        "at once".to_string()
    } else if effective <= 1 {
        "one after another".to_string()
    } else {
        format!("at most {effective} at a time")
    };
    PanelPlan {
        groups: out,
        group_of: eg.group_of,
        cap,
        effective,
        text,
        limits,
    }
}

// ---------------------------------------------------------------------- required reviewers (D7)

/// `Resolve-RequiredReviewers`' result.
#[derive(Debug, Clone, Default)]
pub struct RequiredReviewers {
    /// Roster positions, sorted, unique.
    pub positions: Vec<i64>,
    pub matchers: Vec<String>,
    /// `""` | `-Require` | `-Require none` | `roster require.<purpose>`.
    pub source: String,
    pub error: String,
    /// What the roster file requires and this session's roster leaves out - (the matcher, the
    /// entries as `#<n>, #<m>`): said, not required.
    pub dropped: Vec<(String, String)>,
}

/// `Resolve-RequiredReviewers` (D7): `-Require`'s matchers (`explicit`; `none` alone drops the
/// requirement), else the roster's `require` for `purpose` (a panel run only, `use_roster`).
pub fn resolve_required_reviewers(
    roster: &Roster,
    require: &[String],
    purpose: &str,
    explicit: bool,
    use_roster: bool,
) -> RequiredReviewers {
    let mut r = RequiredReviewers::default();
    let mut matchers: Vec<String> = Vec::new();
    if explicit {
        for v in require {
            for p in v.split(',') {
                let t = p.trim();
                if !t.is_empty() {
                    matchers.push(t.to_string());
                }
            }
        }
        if matchers.len() == 1 && matchers[0].eq_ignore_ascii_case("none") {
            r.source = "-Require none".into();
            return r;
        }
        if matchers.iter().any(|m| m.eq_ignore_ascii_case("none")) {
            r.error = "-Require none stands alone (it drops the roster's requirement); do not combine it with reviewers".into();
            return r;
        }
        r.source = "-Require".into();
    } else if use_roster {
        if let Some((_, ms)) = roster.require.iter().find(|(p, _)| p == purpose) {
            for m in ms {
                matchers.push(m.clone());
            }
            r.source = format!("roster require.{purpose}");
        }
    }
    if matchers.is_empty() {
        return r;
    }
    if !roster.exists {
        r.error = "-Require names reviewers of the roster, and there is no reviewer roster".into();
        return r;
    }
    let mut set: Vec<i64> = Vec::new();
    let mut gone: Vec<String> = Vec::new();
    for m in &matchers {
        let (positions, err) = resolve_reviewer_matcher(&roster.entries, m);
        if !err.is_empty() {
            r.error = format!("{}: {}", r.source, err);
            return r;
        }
        // (ext.c3.inactive) a matcher that names ONLY inactive entries is an explicit request for
        // an inactive reviewer - it fails clearly rather than silently matching nothing.
        let active: Vec<i64> = positions
            .iter()
            .copied()
            .filter(|p| {
                !roster
                    .entries
                    .iter()
                    .any(|e| e.position as i64 == *p && e.inactive)
            })
            .collect();
        if active.is_empty() {
            r.error = format!(
                "reviewer '{}' is inactive (ext.c3.inactive in the roster)",
                m.trim()
            );
            return r;
        }
        // (0.3.1) a bare label never seats an on-request entry: only `#<n>` or the full name does
        let exact = m.trim().starts_with('#') || m.contains(" :: ");
        let named: Vec<i64> = active
            .iter()
            .copied()
            .filter(|p| {
                exact
                    || c3_core::spelling::plugin()
                    || !roster
                        .entries
                        .iter()
                        .any(|e| e.position as i64 == *p && e.on_request)
            })
            .collect();
        let list = |of: &[i64]| {
            of.iter()
                .map(|p| format!("#{p}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        if named.is_empty() {
            r.error = format!(
                "{}: '{}' names only entries that run on request; name the one you mean ({})",
                r.source,
                m.trim(),
                list(&active)
            );
            return r;
        }
        // (`c3 roster session`) what the command requires is refused when this session's roster
        // leaves any of it out; what the roster file requires gives way to the session's word for
        // the entries left out, and is said
        let role = c3_core::roster::SessionRole::of_purpose(purpose);
        let (left_out, named): (Vec<i64>, Vec<i64>) = named.into_iter().partition(|p| {
            roster
                .entries
                .iter()
                .any(|e| e.position as i64 == *p && roster.session_out(e, role).is_some())
        });
        if !left_out.is_empty() {
            if explicit {
                let what = if named.is_empty() {
                    "is".to_string()
                } else {
                    format!("names {}, which is", list(&left_out))
                };
                r.error = format!(
                    "{}: '{}' {what} outside this session's roster for the role {}{}",
                    r.source,
                    m.trim(),
                    role.as_str(),
                    roster.session_note()
                );
                return r;
            }
            r.dropped.push((m.trim().to_string(), list(&left_out)));
            if named.is_empty() {
                gone.push(m.trim().to_string());
            }
        }
        for p in named {
            if !set.contains(&p) {
                set.push(p);
            }
        }
    }
    set.sort_unstable();
    r.positions = set;
    matchers.retain(|m| !gone.iter().any(|g| g == m.trim()));
    r.matchers = matchers;
    r
}

// ---------------------------------------------------------------------- seat selection (routing)

/// A member fed to `select_panel_routing` — `Select-PanelMembers`' resolved output.
#[derive(Debug, Clone)]
pub struct MemberInput {
    pub entry: RosterEntry,
    /// The resolved identity's provider/model/engine (may differ from the entry's — config model).
    pub provider: String,
    pub model: String,
    pub engine: String,
    /// `run` | `skipped` (with a reason) at input; `select_panel_routing` may add `not-picked`.
    pub state: String,
    pub reason: String,
    /// The `Select-PanelMembers` skip kind (`weighty` / `light` matter: a required entry only
    /// that gate held back rejoins).
    pub skip_kind: String,
    /// (wave 9) the budget multiplier of this member's plan (`1.0` = no budget signal); the caller
    /// computes it from [`crate::budget`] so the seating stays a pure, network-free function.
    pub budget_mult: f64,
    /// (0.2.19) the Arena board rating of this member's model (`None`: no table, or no row) - the
    /// acceptor tier of a standing purpose weighs `rank factor x budget_mult` with it
    /// ([`crate::router::arena::acceptor_weights`]). The caller fills it, so the seating stays pure.
    pub arena_rating: Option<f64>,
}

/// A member after seating.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SeatedMember {
    pub position: i64,
    pub lineage: String,
    pub lab: String,
    pub lab_source: LabSource,
    pub score: RoutingScore,
    pub required: bool,
    pub state: String,
    pub reason: String,
    pub rule: String,
    pub slot: i32,
    /// (wave 9) the member's roster `plan` and its budget multiplier (`1.0` = no signal); the
    /// routed draw weighs `score * mult`.
    pub plan: String,
    pub mult: f64,
}

/// The routing record (the ledger's `panel.routing`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct RoutingRecord {
    pub mode: String,
    pub order: String,
    pub fallback: String,
    pub seed: String,
    pub nonce: String,
    pub nonce_source: String,
    pub size: i64,
    pub size_asked: i64,
    pub size_source: String,
    pub reserve: i64,
    pub eligible: Vec<EligibleRow>,
    pub picked: Vec<PickedRow>,
    pub explored: Vec<String>,
    pub required: Vec<String>,
    /// (C3, M9) the content of the trailing `ext` key: `{ c3: { router: {...} } }` when the
    /// router used priors or non-default parameters, (0.2.5, wave C1) `c3.seating` when the
    /// one-seat-per-lab / upper-tier rules could change the seats; `None` writes no key, so the
    /// record stays byte-identical to the plugin's.
    pub ext: Option<serde_json::Value>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EligibleRow {
    pub position: i64,
    pub lineage: String,
    pub lab: String,
    pub lab_source: String,
    pub score: f64,
    pub basis: String,
    pub ratings: f64,
    pub required: bool,
    /// (wave 9) the budget multiplier of the member's plan (`1.0` = none); the draw weighs
    /// `score * mult`, and `c3 router replay` reads it back.
    pub mult: f64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PickedRow {
    pub slot: i32,
    pub position: i64,
    pub lineage: String,
    pub lab: String,
    pub rule: String,
    /// (wave 9) the budget multiplier applied to this seat's draw weight (`1.0` = none).
    pub mult: f64,
}

/// `Select-PanelRouting`'s result. (0.3.1) A detached panel's launcher hands it to the background.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PanelRoutingResult {
    /// Every member in roster order (state updated: `not-picked` for eligible-but-unseated).
    pub members: Vec<SeatedMember>,
    /// The seated members, in seat order.
    pub picked: Vec<SeatedMember>,
    /// (C3 panel re-seat (c)) the eligible-but-unseated members, in draw order - the reserve a
    /// before-start preflight failure promotes from, so the panel keeps its planned size.
    pub reserve: Vec<SeatedMember>,
    pub k: i64,
    pub size_asked: i64,
    pub routing: RoutingRecord,
    pub warnings: Vec<String>,
}

/// (0.3.1) Whether the seats a launcher drew still name the reviewers it announced.
pub fn check_given_seats(
    given: &PanelRoutingResult,
    members: &[MemberInput],
) -> Result<(), String> {
    for s in given.picked.iter().chain(&given.reserve) {
        let same = members.iter().any(|m| {
            m.entry.position as i64 == s.position
                && c3_core::lineage::format_reviewer_lineage(&m.provider, &m.model, &m.engine)
                    == s.lineage
        });
        if !same {
            return Err(format!(
                "the roster changed after the start: its entry #{} is no longer the reviewer the start announced ({}); nothing was started - start the panel again.",
                s.position, s.lineage
            ));
        }
    }
    Ok(())
}

/// (0.2.5, wave C1) The not-picked reason of a member kept out because its lab holds a seat.
pub fn lab_seated_reason(lab: &str, by: i64) -> String {
    format!("lab {lab} already seated by #{by}")
}

/// Whether a not-picked reason is [`lab_seated_reason`]'s.
pub fn is_lab_seated_reason(reason: &str) -> bool {
    reason.starts_with("lab ") && reason.contains(" already seated by #")
}

/// Round to `d` decimals (banker's rounding matches PowerShell's `[Math]::Round`).
fn round(x: f64, d: i32) -> f64 {
    let f = 10f64.powi(d);
    (x * f).round() / f
}

/// Inputs shared by [`select_panel_routing`] and [`select_panel_routing_with`]: the members to
/// seat, the panel size and its source, the draw order, the ratings/purpose/topics the routed draw
/// scores on, the clock, the task/brief/nonce identity and the required positions. Borrowed so
/// callers pass without cloning.
pub struct PanelRoutingInput<'a> {
    pub members: &'a [MemberInput],
    pub size: i32,
    pub size_source: &'a str,
    pub order: &'a str,
    pub ratings: &'a [Rating],
    pub purpose: &'a str,
    pub topics: &'a [String],
    pub utc_now: DateTime<Utc>,
    pub task: &'a str,
    pub brief_sha: &'a str,
    pub nonce: &'a str,
    pub nonce_source: &'a str,
    pub required: &'a [i64],
}

/// [`select_panel_routing_with`]'s state up to the draw - shared with [`lab_seat_marks`], so `c3
/// router explain` judges eligibility, labs, pins and the upper tier exactly as the panel does.
struct Prepared {
    /// Every member in roster order, enriched (a required member a soft gate held back rejoined).
    seated: Vec<SeatedMember>,
    prior_uses: Vec<PriorUse>,
    /// Indices into `seated` of the eligible (state `run`).
    eligible_idx: Vec<usize>,
    eligible_count: i64,
    compat: bool,
    /// (0.2.5, wave C1) one seat per lab applies.
    lab_rule: bool,
    panel_all: bool,
    k: i64,
    size_asked: i64,
    size_source: String,
    pinned_count: i64,
    size_raised: bool,
    /// `routed` | `roster` (after the "no ratings" fallback).
    mode: String,
    fallback: String,
    seed_bytes: Vec<u8>,
    seed_hex: String,
    /// The draw candidates: the eligible members in roster order.
    cands: Vec<Candidate>,
    k_before_labs: i64,
    /// The upper-tier positions (empty: the guarantee is not in force).
    tier: Vec<i64>,
    /// (0.2.19) How many seats the tier is owed (1: the weighty tier; more: the acceptor tier).
    tier_seats: usize,
    /// (0.2.19) The acceptor tier's draw weights by position (empty for the weighty tier).
    tier_weights: Vec<(i64, f64)>,
    /// (0.2.19) The tier is the acceptors of a standing purpose.
    acceptor_tier: bool,
}

/// The enrichment, eligibility, size, mode, seed, candidates and upper tier of
/// [`select_panel_routing_with`] - everything before the draw.
fn prepare(ctx: &RouterContext, input: &PanelRoutingInput) -> Prepared {
    let &PanelRoutingInput {
        members,
        size,
        size_source,
        order,
        ratings,
        purpose,
        topics,
        utc_now,
        task,
        brief_sha,
        nonce,
        required,
        ..
    } = input;
    // Enrich each member: a required member that only the weighty gate (0.6.0: or the light gate)
    // held back rejoins as `run`.
    let mut seated: Vec<SeatedMember> = Vec::new();
    let mut prior_uses: Vec<PriorUse> = Vec::new();
    for m in members {
        let mut state = m.state.clone();
        let mut reason = m.reason.clone();
        let is_req = required.contains(&(m.entry.position as i64));
        // A required member that only a soft gate held back rejoins: the weighty / light panel
        // gate, or (0.2.4) `request` - an on-request entry a -Require names runs. A held protected
        // entry (`reserve`) never reaches here: the required-outage check refuses the run first.
        // (0.2.19) `standin` too: a stand-in a -Require names runs whatever its primary's state.
        // (0.3.1) and `unchecked`: a required reviewer whose check reached no answer is tried.
        if is_req
            && state == "skipped"
            && (m.skip_kind == "weighty"
                || m.skip_kind == "light"
                || m.skip_kind == "request"
                || m.skip_kind == "standin"
                || m.skip_kind == "unchecked")
        {
            state = "run".into();
            reason = String::new();
        }
        let engine = if !m.engine.is_empty() {
            m.engine.clone()
        } else if !m.entry.engine.is_empty() {
            m.entry.engine.clone()
        } else {
            "codex".into()
        };
        let lineage = format_reviewer_lineage(&m.provider, &m.model, &engine);
        let (lab, lab_source) = member_lab(&m.entry, &m.model, &lineage);
        let scored = router::score(
            ratings,
            router::Lineage {
                provider: &m.provider,
                model: &m.model,
                engine: &engine,
            },
            purpose,
            topics,
            utc_now,
            ctx,
        );
        if let Some(mut u) = scored.prior {
            u.position = m.entry.position as i64;
            prior_uses.push(u);
        }
        let score = scored.base;
        let score_value = score.score;
        seated.push(SeatedMember {
            position: m.entry.position as i64,
            lineage,
            lab,
            lab_source,
            score,
            required: is_req,
            state,
            reason,
            rule: String::new(),
            slot: 0,
            plan: m.entry.plan.clone(),
            // (wave 9) the plan multiplier, but never a boost for a below-neutral lineage.
            mult: crate::budget::effective_multiplier(
                score_value,
                ROUTING_NEUTRAL,
                if m.budget_mult.is_finite() && m.budget_mult > 0.0 {
                    m.budget_mult
                } else {
                    1.0
                },
            ),
        });
    }

    // Eligible = state 'run'.
    let eligible_idx: Vec<usize> = seated
        .iter()
        .enumerate()
        .filter(|(_, m)| m.state == "run")
        .map(|(i, _)| i)
        .collect();
    let eligible_count = eligible_idx.len() as i64;

    // (0.2.5, wave C1) A C3 panel seats ONE entry per lab (the model's maker): two models of one
    // vendor repeat each other, so their agreement is not corroboration. Not for the routed bare
    // default (one reviewer), not for -PanelAll (every eligible entry, warned below), and not in the
    // plugin-compat run (`C3_PLUGIN_COMPAT=1`), whose oracle texts are the plugin's draw.
    let compat = c3_core::spelling::plugin();
    let lab_rule = !compat && size_source != "bare-default" && size_source != "-PanelAll";
    let panel_all = !compat && size_source == "-PanelAll";

    let mut k: i64 = size as i64;
    if k <= 0 {
        k = eligible_count;
    }
    let size_asked = k;
    let mut size_source = size_source.to_string();
    let pinned_count = eligible_idx.iter().filter(|&&i| seated[i].required).count() as i64;
    // (wave 26c) the required reviewers raise the size when they outnumber the asked size; the
    // source becomes `required` and a warning is emitted.
    let mut size_raised = false;
    if k < pinned_count {
        k = pinned_count;
        size_raised = true;
        size_source = "required".to_string();
    }
    if k > eligible_count {
        k = eligible_count;
    }

    // The record names the priors of the eligible only.
    prior_uses.retain(|u| {
        eligible_idx
            .iter()
            .any(|&i| seated[i].position == u.position)
    });

    let mut mode = order.to_string();
    let mut fallback = String::new();
    // (M9) a published prior cell is evidence too: a fresh installation with priors routes
    // instead of falling back to the roster order. Without priors this is the plugin's rule.
    // (0.2.23) C3's neutral draw needs no evidence: it is always drawn.
    let has_prior_cell = prior_uses.iter().any(|u| u.prior_basis != "none");
    if mode == "routed"
        && !ctx.neutral
        && !has_prior_cell
        && !eligible_idx
            .iter()
            .any(|&i| seated[i].score.all >= ROUTING_MIN_RATINGS as i64)
    {
        mode = "roster".into();
        fallback = "no ratings".into();
    }

    let lineages: Vec<String> = eligible_idx
        .iter()
        .map(|&i| seated[i].lineage.clone())
        .collect();
    let (seed_bytes, seed_hex, _) = panel_seed(task, purpose, brief_sha, &lineages, nonce);

    // The draw candidates: the eligible members in roster order.
    let cands: Vec<Candidate> = eligible_idx
        .iter()
        .map(|&i| Candidate {
            position: seated[i].position,
            lab: seated[i].lab.clone(),
            // (wave 9) budget-aware: the lineage's score scaled by its plan's multiplier.
            weight: seated[i].score.score * seated[i].mult,
            pinned: seated[i].required,
        })
        .collect();
    // (0.2.5, wave C1) one seat per lab caps the panel at every pin plus one seat per other lab.
    let k_before_labs = k;
    if lab_rule {
        k = k.min(routing::lab_seat_cap(&cands) as i64);
    }
    // (0.2.5, wave C1) the upper tier: on a weighty purpose a panel of two or more seats holds at
    // least one `panel: weighty` entry when one is eligible (available, not held, not on-request -
    // every such skip already left it out of the eligible).
    //
    // (0.2.19) On a standing purpose whose members carry the acceptor mark, the eligible acceptors
    // ARE the upper tier: they take every seat they can fill after the pins (one per lab), drawn
    // with the acceptor weight (rank factor x plan multiplier, no exploration); only the seats left
    // over go to the ordinary draw. With no eligible acceptor the weighty tier stays.
    let acceptor_idx: Vec<usize> = if lab_rule && c3_core::purpose::is_standing(purpose) {
        eligible_idx
            .iter()
            .copied()
            .filter(|&i| members[i].entry.acceptor)
            .collect()
    } else {
        Vec::new()
    };
    let acceptor_tier = !acceptor_idx.is_empty();
    let (tier, tier_seats, tier_weights): (Vec<i64>, usize, Vec<(i64, f64)>) = if acceptor_tier {
        let ratings: Vec<Option<f64>> = acceptor_idx
            .iter()
            .map(|&i| members[i].arena_rating)
            .collect();
        let budgets: Vec<f64> = acceptor_idx
            .iter()
            .map(|&i| members[i].budget_mult)
            .collect();
        let weights = crate::router::arena::acceptor_weights(&ratings, &budgets);
        (
            acceptor_idx.iter().map(|&i| seated[i].position).collect(),
            usize::MAX,
            acceptor_idx
                .iter()
                .zip(weights)
                .map(|(&i, w)| (seated[i].position, w.weight))
                .collect(),
        )
    } else if lab_rule && c3_core::purpose::is_weighty(purpose) && k >= 2 {
        (
            eligible_idx
                .iter()
                .filter(|&&i| members[i].entry.panel == "weighty")
                .map(|&i| seated[i].position)
                .collect(),
            1,
            Vec::new(),
        )
    } else {
        (Vec::new(), 1, Vec::new())
    };

    Prepared {
        seated,
        prior_uses,
        eligible_idx,
        eligible_count,
        compat,
        lab_rule,
        panel_all,
        k,
        size_asked,
        size_source,
        pinned_count,
        size_raised,
        mode,
        fallback,
        seed_bytes,
        seed_hex,
        cands,
        k_before_labs,
        tier,
        tier_seats,
        tier_weights,
        acceptor_tier,
    }
}

/// `Select-PanelRouting` (D1, D4-D7) with the plugin's weights: no priors, default parameters.
pub fn select_panel_routing(input: &PanelRoutingInput) -> PanelRoutingResult {
    select_panel_routing_with(&RouterContext::default(), input)
}

/// `Select-PanelRouting` with the weight source of router v1 (M9): the same draw, the score
/// from [`router::score`]. With no priors in `ctx` and default parameters every number and
/// every byte of the record equals [`select_panel_routing`]'s.
pub fn select_panel_routing_with(
    ctx: &RouterContext,
    input: &PanelRoutingInput,
) -> PanelRoutingResult {
    let &PanelRoutingInput {
        purpose,
        order,
        nonce,
        nonce_source,
        ..
    } = input;
    // (0.2.23) The plugin's draw fills the first seats among labs weighing at least `neutral`: a
    // reviewer marked better than an unknown one. Without marks every weight is the budget alone,
    // and that floor would shut out every plan a little ahead of its calendar.
    let neutral = if ctx.neutral { 0.0 } else { ROUTING_NEUTRAL };
    let Prepared {
        mut seated,
        prior_uses,
        eligible_idx,
        eligible_count,
        compat,
        lab_rule,
        panel_all,
        k,
        size_asked,
        size_source,
        pinned_count,
        size_raised,
        mode,
        fallback,
        seed_bytes,
        seed_hex,
        cands,
        k_before_labs,
        tier,
        tier_seats,
        tier_weights,
        acceptor_tier,
    } = prepare(ctx, input);
    let upper = routing::UpperTier {
        positions: &tier,
        seats: tier_seats,
        weights: &tier_weights,
        explore: acceptor_tier.then_some(0.0),
    };

    // Seats: (member index into `seated`, rule).
    let mut seats: Vec<(usize, i32, String)> = Vec::new();
    // (C3 panel re-seat (c)) the eligible-but-unseated members in draw order, for promotion when a
    // seat is lost to a before-start preflight failure.
    let mut reserve_positions: Vec<i64> = Vec::new();
    // (0.2.5, wave C1) the eligible kept out because their lab holds a seat: (position, by).
    let mut kept_out: Vec<(i64, i64)> = Vec::new();
    let seat_index =
        |position: i64| -> usize { seated.iter().position(|m| m.position == position).unwrap() };
    if mode == "routed" {
        let drawn = if lab_rule {
            let d = routing::invoke_lab_draw_tiered(
                &cands,
                k as usize,
                &seed_bytes,
                neutral,
                ROUTING_EXPLORE,
                &upper,
                routing::LabModel::Draw,
            );
            for s in routing::invoke_lab_draw_reserve(
                &cands,
                &d.seats,
                &seed_bytes,
                ROUTING_EXPLORE,
                routing::LabModel::Draw,
            ) {
                reserve_positions.push(s.position);
            }
            kept_out = d.lab_seated;
            d.seats
        } else {
            let drawn =
                invoke_panel_draw(&cands, k as usize, &seed_bytes, neutral, ROUTING_EXPLORE);
            // the reserve continues the SAME seeded draw past the panel's seats
            for s in
                routing::invoke_panel_draw_reserve(&cands, &drawn, &seed_bytes, ROUTING_EXPLORE)
            {
                reserve_positions.push(s.position);
            }
            drawn
        };
        for s in drawn {
            seats.push((seat_index(s.position), s.slot, s.rule));
        }
    } else if lab_rule {
        // roster order, one seat per lab (the first entry of each lab in roster order)
        let (d, reserve) = routing::roster_lab_seats_tiered(&cands, k as usize, &upper);
        reserve_positions = reserve;
        kept_out = d.lab_seated;
        for s in d.seats {
            seats.push((seat_index(s.position), s.slot, s.rule));
        }
    } else {
        // roster order: required first, then the rest, up to k.
        let mut chosen: Vec<usize> = Vec::new();
        for &i in &eligible_idx {
            if seated[i].required {
                chosen.push(i);
            }
        }
        for &i in &eligible_idx {
            if chosen.len() as i64 >= k {
                break;
            }
            if !seated[i].required {
                chosen.push(i);
            }
        }
        // the reserve is the remaining eligible in roster order
        for &i in &eligible_idx {
            if !chosen.contains(&i) {
                reserve_positions.push(seated[i].position);
            }
        }
        let mut slot = 0;
        for i in chosen {
            slot += 1;
            let rule = if seated[i].required {
                "required"
            } else {
                "roster"
            }
            .to_string();
            seats.push((i, slot, rule));
        }
    }

    // Stamp rule/slot; mark unseated eligible as not-picked.
    for (mi, slot, rule) in &seats {
        seated[*mi].rule = rule.clone();
        seated[*mi].slot = *slot;
        // (0.2.19) with the acceptor tier in force every seat says what it is (a stand-in's own
        // reason follows)
        if acceptor_tier {
            let what = if input.members[*mi].entry.acceptor {
                "acceptor"
            } else {
                "not an acceptor"
            };
            let own = std::mem::take(&mut seated[*mi].reason);
            seated[*mi].reason = if own.is_empty() {
                what.to_string()
            } else {
                format!("{what}; {own}")
            };
        }
    }
    for &i in &eligible_idx {
        if seated[i].slot <= 0 {
            seated[i].state = "not-picked".into();
            seated[i].reason = match kept_out.iter().find(|(p, _)| *p == seated[i].position) {
                Some((_, by)) => lab_seated_reason(&seated[i].lab, *by),
                None => format!("panel size {k}"),
            };
        }
    }

    // Warnings.
    let mut warnings: Vec<String> = Vec::new();
    if size_raised {
        warnings.push(format!(
            "panel size raised: asked {size_asked}, required {pinned_count}"
        ));
    }
    if k < k_before_labs {
        warnings.push(format!(
            "panel size reduced: asked {size_asked}, eligible {eligible_count}, one seat per lab leaves {k} (--panel-all seats every entry)"
        ));
    } else if k < size_asked {
        warnings.push(format!(
            "panel size reduced: asked {size_asked}, eligible {eligible_count}"
        ));
    }
    // (0.2.5, wave C1) two required reviewers of one lab are both seated (an explicit ask), and
    // -PanelAll seats every entry: say once which labs hold more than one seat.
    let shared_labs = |only_pinned: bool| -> Vec<(String, Vec<i64>)> {
        let mut by_lab: Vec<(String, Vec<i64>)> = Vec::new();
        for (mi, _, _) in &seats {
            let m = &seated[*mi];
            if only_pinned && !m.required {
                continue;
            }
            match by_lab.iter_mut().find(|(l, _)| *l == m.lab) {
                Some((_, ps)) => ps.push(m.position),
                None => by_lab.push((m.lab.clone(), vec![m.position])),
            }
        }
        by_lab.retain(|(_, ps)| ps.len() > 1);
        by_lab
    };
    let hash_list = |ps: &[i64]| -> String {
        ps.iter()
            .map(|p| format!("#{p}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    if lab_rule {
        for (lab, ps) in shared_labs(true) {
            warnings.push(format!(
                "required reviewers {} share lab {lab} - each is seated because it is required (a panel otherwise seats one entry per lab)",
                hash_list(&ps)
            ));
        }
    }
    if panel_all {
        let shared = shared_labs(false);
        if !shared.is_empty() {
            let labs: Vec<String> = shared
                .iter()
                .map(|(lab, ps)| format!("lab {lab} holds {} ({})", ps.len(), hash_list(ps)))
                .collect();
            warnings.push(format!(
                "--panel-all seats every eligible entry: {} - a panel otherwise seats one entry per lab",
                labs.join("; ")
            ));
        }
    }
    // (0.2.5 R4, F16-8 / F17-3) the upper-tier guarantee missed because every eligible weighty
    // entry shares a lab with a seat already taken (a required one): said out loud - the one-lab
    // rule is not relaxed.
    if let Some(w) = tier_missed_warning(
        purpose,
        &tier,
        &cands,
        &seats,
        &seated,
        k.max(0) as usize,
        if acceptor_tier {
            "an acceptor"
        } else {
            "a weighty entry"
        },
    ) {
        warnings.push(w);
    }
    if mode == "routed" || lab_rule {
        for &i in &eligible_idx {
            if seated[i].lab_source == LabSource::Singleton {
                warnings.push(format!(
                    "routing: no lab known for #{} {} (its model id has no known vendor prefix) - it counts as a lab of its own; give its roster entry a \"lab\"",
                    seated[i].position, seated[i].lineage
                ));
            }
        }
    }
    if size_source != "-PanelSize"
        && PANEL_FLOOR_PURPOSES.contains(&purpose)
        && (seats.len() as i64) < 2
    {
        let n = seats.len();
        warnings.push(format!(
            "panel floor: a {purpose} panel runs {n} member{} - {purpose} questions should hear at least 2 reviewers (pass -PanelSize to choose the size explicitly)",
            if n != 1 { "s" } else { "" }
        ));
    }

    let reserve = seats
        .iter()
        .filter(|(_, _, r)| r.starts_with("lab-"))
        .count() as i64;
    // (0.2.5, wave C1) The record says when the C3 seating rules could seat differently from the
    // plugin's draw - two eligible entries share a lab, or an upper-tier seat was drawn - so `c3
    // router replay` replays it with the same rules: `ext.c3.seating = {labs: "one-per-lab", tier:
    // [the upper-tier positions, empty when the guarantee was not in force]}`. Otherwise the draws
    // are the same and the record stays the plugin's.
    let mut ext = router::routing_ext(ctx, &prior_uses);
    // (0.2.23) the draw weighed the budget alone, without the plugin's floor: replay must know
    if ctx.neutral && mode == "routed" {
        let v = ext.get_or_insert_with(|| serde_json::json!({ "c3": {} }));
        v["c3"]["weighs"] = serde_json::json!("budget");
    }
    let labs_shared = cands
        .iter()
        .enumerate()
        .any(|(i, c)| cands[..i].iter().any(|o| o.lab == c.lab));
    let tier_seated = seats.iter().any(|(_, _, r)| r.starts_with("tier"));
    // (0.2.19, F03-5) the acceptor tier is recorded whenever it was in force (an eligible acceptor
    // on a standing purpose), even when the pins left it no seat and no labs collide: replay must
    // know the tier was there. An unmarked roster never has it, so its record is unchanged.
    if lab_rule && (labs_shared || tier_seated || acceptor_tier) {
        let v = ext.get_or_insert_with(|| serde_json::json!({ "c3": {} }));
        v["c3"]["seating"] = serde_json::json!({ "labs": "one-per-lab", "tier": tier });
        // (0.2.23) a routed record was drawn with the entry of a lab drawn among its entries
        // (`lab_model: "draw"`); one without the key was drawn with the lab's best entry and
        // replays under that rule. Roster order takes the first entry, so it has no key.
        if mode == "routed" {
            v["c3"]["seating"]["lab_model"] = serde_json::json!("draw");
        }
        // (0.2.19) the acceptor tier: its kind and its draw weights, so `c3 router replay` draws the
        // same seats (every seat the acceptors fill, by these weights, no exploration)
        if acceptor_tier {
            v["c3"]["seating"]["tier_kind"] = serde_json::json!("acceptor");
            v["c3"]["seating"]["tier_weights"] = serde_json::Value::Array(
                tier_weights
                    .iter()
                    .map(|(p, w)| serde_json::json!({ "position": p, "weight": w }))
                    .collect(),
            );
        }
    }
    // (0.2.5 R4, F16-6) The record keeps `score` and `budget_mult` rounded (for display, as the
    // plugin writes them); a routed draw weighed the UNROUNDED values, so when rounding lost
    // anything the record also carries them at full precision - `ext.c3.draw = [{position, score,
    // mult}]`, eligible order - and `c3 router replay` weighs those: a near tie replays to the
    // winner it had. Roster order weighs nothing, and a record that rounding did not change stays
    // the plugin's.
    if !compat && mode == "routed" {
        let lossy = eligible_idx.iter().any(|&i| {
            round(seated[i].score.score, 4) != seated[i].score.score
                || round(seated[i].mult, 4) != seated[i].mult
        });
        if lossy {
            let draw: Vec<serde_json::Value> = eligible_idx
                .iter()
                .map(|&i| {
                    serde_json::json!({
                        "position": seated[i].position,
                        "score": seated[i].score.score,
                        "mult": seated[i].mult,
                    })
                })
                .collect();
            let v = ext.get_or_insert_with(|| serde_json::json!({ "c3": {} }));
            v["c3"]["draw"] = serde_json::Value::Array(draw);
        }
    }
    let routing = RoutingRecord {
        mode: mode.clone(),
        order: order.to_string(),
        fallback,
        seed: seed_hex,
        nonce: nonce.to_string(),
        nonce_source: nonce_source.to_string(),
        size: k,
        size_asked,
        size_source: size_source.to_string(),
        reserve,
        eligible: eligible_idx
            .iter()
            .map(|&i| EligibleRow {
                position: seated[i].position,
                lineage: seated[i].lineage.clone(),
                lab: seated[i].lab.clone(),
                lab_source: seated[i].lab_source.as_str().to_string(),
                score: round(seated[i].score.score, 4),
                basis: seated[i].score.basis.clone(),
                ratings: round(seated[i].score.ratings, 2),
                required: seated[i].required,
                mult: round(seated[i].mult, 4),
            })
            .collect(),
        picked: seats
            .iter()
            .map(|(mi, slot, rule)| PickedRow {
                slot: *slot,
                position: seated[*mi].position,
                lineage: seated[*mi].lineage.clone(),
                lab: seated[*mi].lab.clone(),
                rule: rule.clone(),
                mult: round(seated[*mi].mult, 4),
            })
            .collect(),
        explored: seats
            .iter()
            .filter(|(_, _, r)| r.ends_with("-explore"))
            .map(|(mi, _, _)| seated[*mi].lineage.clone())
            .collect(),
        required: eligible_idx
            .iter()
            .filter(|&&i| seated[i].required)
            .map(|&i| seated[i].lineage.clone())
            .collect(),
        ext,
    };

    let picked: Vec<SeatedMember> = seats.iter().map(|(mi, _, _)| seated[*mi].clone()).collect();
    // (C3 panel re-seat (c)) the reserve members (not-picked eligible), in draw order
    let reserve: Vec<SeatedMember> = reserve_positions
        .iter()
        .filter_map(|pos| seated.iter().find(|m| m.position == *pos).cloned())
        .collect();

    PanelRoutingResult {
        members: seated,
        picked,
        reserve,
        k,
        size_asked,
        routing,
        warnings,
    }
}

/// (0.2.5 R4, F16-8 / F17-3) The warning for an upper-tier guarantee the one-lab rule could not
/// keep: the seat was owed (`tier` names the eligible weighty positions and no pin is one of them),
/// no seat went to the tier, and every tier entry's lab already holds a seat. Names the purpose,
/// each lab and the entries it kept out. (0.2.5 D1, F30-2) Also when the required entries fill
/// every seat of the panel (no tier seat could be drawn, whatever lab a weighty entry is of): "the
/// required entries fill all N seats", with the weighty entries kept out.
fn tier_missed_warning(
    purpose: &str,
    tier: &[i64],
    cands: &[Candidate],
    seats: &[(usize, i32, String)],
    seated: &[SeatedMember],
    k: usize,
    noun: &str,
) -> Option<String> {
    if tier.is_empty()
        || cands.iter().any(|c| c.pinned && tier.contains(&c.position))
        || seats.iter().any(|(_, _, r)| r.starts_with("tier"))
    {
        return None;
    }
    let shown_at = |position: i64| -> String {
        seated
            .iter()
            .find(|m| m.position == position)
            .map(|m| format!("#{} {}", m.position, m.lineage))
            .unwrap_or_else(|| format!("#{position}"))
    };
    // (F30-2) the required entries take every seat: no tier seat could be drawn at all
    if !seats.is_empty() && seats.len() >= k && seats.iter().all(|(_, _, r)| r == "required") {
        let kept: Vec<String> = cands
            .iter()
            .filter(|c| tier.contains(&c.position))
            .map(|c| shown_at(c.position))
            .collect();
        return Some(format!(
            "upper tier missed: the required entries fill all {} seats - purpose {purpose} owes a seat to {noun}, keeping out {}",
            seats.len(),
            kept.join(", ")
        ));
    }
    let seated_at = |lab: &str| -> Option<i64> {
        seats
            .iter()
            .map(|(mi, _, _)| &seated[*mi])
            .find(|m| m.lab == lab)
            .map(|m| m.position)
    };
    // (lab, the seat holding it, the tier entries it keeps out)
    let mut parts: Vec<(String, i64, Vec<String>)> = Vec::new();
    for c in cands.iter().filter(|c| tier.contains(&c.position)) {
        let by = seated_at(&c.lab)?;
        let shown = seated
            .iter()
            .find(|m| m.position == c.position)
            .map(|m| format!("#{} {}", m.position, m.lineage))
            .unwrap_or_else(|| format!("#{}", c.position));
        match parts.iter_mut().find(|(l, _, _)| *l == c.lab) {
            Some((_, _, kept)) => kept.push(shown),
            None => parts.push((c.lab.clone(), by, vec![shown])),
        }
    }
    let text: Vec<String> = parts
        .iter()
        .map(|(lab, by, kept)| {
            format!(
                "lab {lab} is held by #{by}, keeping out {}",
                kept.join(", ")
            )
        })
        .collect();
    Some(format!(
        "upper tier missed: purpose {purpose} owes a seat to {noun}, but every eligible one shares a lab with a seat already taken ({}) - one seat per lab",
        text.join("; ")
    ))
}

/// (0.2.5 R4, F16-6 / F17-2) What `c3 router explain` marks on each roster entry, by position: why
/// an entry would not run (`not eligible: <reason>` - the panel's own skip reason; an on-request
/// entry and one held by its reserve are left to explain's own marks), and, under the one-seat-per-
/// lab rule, which entry holds its lab's seat when it is not this one - a required entry, the
/// upper-tier entry (certain, or when the routed upper-tier draw falls to that lab), else the lab's
/// representative in the draw. Judged by [`select_panel_routing_with`]'s own preparation and the
/// draw's own pools ([`routing::lab_stands`]), for the inputs a panel of this purpose would get.
/// (0.2.5 D1, F31-6) The marks come with the order the seats were judged in - the one the real
/// panel would use: `routed`, or `roster` (asked for, or the "no ratings" fallback).
pub fn lab_seat_marks(ctx: &RouterContext, input: &PanelRoutingInput) -> SeatMarks {
    let p = prepare(ctx, input);
    let mut out = SeatMarks {
        marks: Vec::new(),
        mode: p.mode.clone(),
        fallback: p.fallback.clone(),
    };
    let marks = &mut out.marks;
    for (i, m) in p.seated.iter().enumerate() {
        let kind = input
            .members
            .get(i)
            .map(|x| x.skip_kind.as_str())
            .unwrap_or("");
        if m.state != "run" && kind != "request" && kind != "reserve" {
            marks.push((m.position, format!("not eligible: {}", m.reason)));
        }
    }
    if !p.lab_rule {
        return out;
    }
    let upper = routing::UpperTier {
        positions: &p.tier,
        seats: p.tier_seats,
        weights: &p.tier_weights,
        explore: p.acceptor_tier.then_some(0.0),
    };
    let stands = routing::lab_stands_tiered(
        &p.cands,
        p.k.max(0) as usize,
        &upper,
        p.mode != "routed",
        routing::LabModel::Draw,
    );
    // (0.2.23) "#1 76 %, #6 24 %": the chances of a drawn seat, whole percents
    let chances = |list: &[(i64, f64)]| -> String {
        list.iter()
            .map(|(p, c)| format!("#{p} {} %", (c * 100.0).round() as i64))
            .collect::<Vec<_>>()
            .join(", ")
    };
    for c in p.cands.iter().filter(|c| !c.pinned) {
        let Some(st) = stands.iter().find(|s| s.lab == c.lab) else {
            continue;
        };
        let lab = &st.lab;
        let me = c.position;
        // the old wording where the lab's seat has one candidate, the drawn lists where it has several
        let multi_tier = st.tier_draw.len() > 1;
        let multi_open = st.open_draw.len() > 1;
        let text = if let Some(&pin) = st.pins.first() {
            Some(format!(
                "lab {lab}: #{pin} takes its seat (required) - one seat per lab"
            ))
        } else {
            match (st.tier, st.open) {
                (Some(_), _) if st.tier_certain && multi_tier => {
                    let list = chances(&st.tier_draw);
                    Some(if st.tier_draw.iter().any(|(p, _)| *p == me) {
                        format!("lab {lab}: its seat (upper tier) is drawn among {list}")
                    } else {
                        format!("lab {lab}: its seat goes to the upper tier ({list}) - one seat per lab")
                    })
                }
                (Some(t), _) if st.tier_certain => (t != me).then(|| {
                    format!("lab {lab}: #{t} takes its seat (upper tier) - one seat per lab")
                }),
                (Some(t), Some(_)) if multi_open => {
                    let own = format!("its seat is drawn among {}", chances(&st.open_draw));
                    let upper = if multi_tier {
                        format!("it is drawn among {}", chances(&st.tier_draw))
                    } else {
                        format!("#{t} takes it")
                    };
                    Some(format!(
                        "lab {lab}: {own}; when the upper-tier draw falls to lab {lab}, {upper}"
                    ))
                }
                (_, Some(_)) if multi_open => Some(format!(
                    "lab {lab}: its seat is drawn among {}",
                    chances(&st.open_draw)
                )),
                (_, Some(r)) => {
                    (r != me).then(|| format!("lab {lab}: #{r} takes its seat - one seat per lab"))
                }
                _ => None,
            }
        };
        if let Some(t) = text {
            marks.push((me, t));
        }
    }
    out
}

/// (0.2.5 D1, F31-6) What [`lab_seat_marks`] returns: the marks by position and the order the
/// seats were judged in (`routed` | `roster`, with the fallback's reason - `no ratings` - when the
/// routed order fell back).
#[derive(Debug, Clone, Default)]
pub struct SeatMarks {
    pub marks: Vec<(i64, String)>,
    pub mode: String,
    pub fallback: String,
}

// re-export the neutral/explore constants used by callers/tests.
pub use routing::{ROUTING_EXPLORE as EXPLORE, ROUTING_NEUTRAL as NEUTRAL};

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(position: usize, provider: &str, model: &str) -> RosterEntry {
        RosterEntry {
            position,
            provider: provider.into(),
            model: model.into(),
            engine: "codex".into(),
            ..Default::default()
        }
    }

    fn member(position: usize, provider: &str, model: &str, state: &str) -> MemberInput {
        MemberInput {
            entry: entry(position, provider, model),
            provider: provider.into(),
            model: model.into(),
            engine: "codex".into(),
            state: state.into(),
            reason: String::new(),
            skip_kind: String::new(),
            budget_mult: 1.0,
            arena_rating: None,
        }
    }

    #[test]
    fn default_sizes_match_the_r14_table() {
        assert_eq!(default_size(""), 1);
        assert_eq!(default_size("chore"), 1);
        assert_eq!(default_size("checkpoint"), 1);
        assert_eq!(default_size("diff-review"), 2);
        assert_eq!(default_size("framing"), 3);
        assert_eq!(default_size("decision"), 3);
        assert_eq!(default_size("core-contract"), 4);
        assert_eq!(default_size("acceptance"), 4);
        assert_eq!(default_size("stuck"), 0);
        assert_eq!(default_size("unknown-purpose"), 1);
    }

    #[test]
    fn model_lab_uses_the_vendor_prefix_table() {
        assert_eq!(model_lab("glm-5.3"), "zhipu");
        assert_eq!(model_lab("gpt-6-astra"), "openai");
        assert_eq!(model_lab("gemini-3-pro"), "google");
        assert_eq!(model_lab("muse-spark"), "meta");
        assert_eq!(model_lab("kimi-k2"), "moonshot");
        assert_eq!(model_lab("mystery-1"), "");
    }

    /// (0.2.16, W2a-7) the z.ai plan's own ids are Zhipu's, as the `glm` ids are - so one seat per
    /// lab and the coordinator-lab rule treat `zai-glm-5-3` and `glm-5.3` as one lab.
    #[test]
    fn a_zai_model_id_is_zhipu_like_glm() {
        assert_eq!(model_lab("zai-glm-5-3"), "zhipu");
        assert_eq!(model_lab("ZAI-GLM-5.4"), "zhipu");
        assert_eq!(model_lab("glm-5.3"), model_lab("zai-glm-5-3"));
        // the bare plan token names no lab (c3 maintain's catalog alias), and a prefix counts only
        // at a boundary
        assert_eq!(lab_named_by("zai"), "");
        assert_eq!(model_lab("zai-"), "");
        assert_eq!(model_lab("zaibatsu-1"), "");
    }

    fn coord(
        source: &str,
        provider: Option<&str>,
        model: Option<&str>,
        host: &str,
    ) -> c3_core::ledger::Coordinator {
        c3_core::ledger::Coordinator {
            provider: provider.map(|s| s.to_string()),
            model: model.map(|s| s.to_string()),
            host: host.into(),
            source: source.into(),
            ..Default::default()
        }
    }

    /// (0.2.16) The coordinator's lab: the model `CODEX_CONSULT_COORDINATOR` names, else the provider
    /// it names, else the host's lab; every host id of `coordinator_host_from` has one.
    #[test]
    fn the_coordinator_lab_comes_from_the_named_model_then_the_host() {
        assert_eq!(
            coordinator_lab(&coord(
                "explicit",
                Some("zai"),
                Some("glm-5.3"),
                "claude-code"
            )),
            "zhipu"
        );
        assert_eq!(
            coordinator_lab(&coord("explicit", Some("anthropic"), None, "codex")),
            "anthropic"
        );
        assert_eq!(
            coordinator_lab(&coord("explicit", Some("openai-sol"), None, "unknown")),
            "openai"
        );
        // a name the table does not know: the host decides
        assert_eq!(
            coordinator_lab(&coord(
                "explicit",
                Some("byteplus"),
                Some("mystery-1"),
                "grok"
            )),
            "xai"
        );
        assert_eq!(
            coordinator_lab(&coord("inferred", None, None, "claude-code")),
            "anthropic"
        );
        assert_eq!(coordinator_lab(&coord("none", None, None, "unknown")), "");
        for (host, lab) in [
            ("claude-code", "anthropic"),
            ("antigravity", "google"),
            ("codex", "openai"),
            ("kimi-code", "moonshot"),
            ("kimi", "moonshot"),
            ("qwen-code", "alibaba"),
            ("qwen", "alibaba"),
            ("muse", "meta"),
            ("zcode", "zhipu"),
            ("grok", "xai"),
            ("vibe", "mistral"),
            ("mcode", "minimax"),
            ("unknown", ""),
        ] {
            assert_eq!(host_lab(host), lab, "{host}");
        }
    }

    /// (0.2.16, F02-2) A coordinator named by a bare provider label that is neither a model id nor a
    /// lab name (`zai`, a custom roster label) takes the lab of the roster entries carrying that
    /// label when they agree; an unknown label, entries of two labs, or an entry of no known lab
    /// leave it to the host. The skip line names the lab found this way.
    #[test]
    fn a_bare_coordinator_label_takes_the_lab_of_its_roster_entries() {
        let declared = RosterEntry {
            lab: "Moonshot".into(),
            ..entry(6, "myplan", "mystery-2")
        };
        let entries = vec![
            entry(1, "zai", "glm-5.3"),
            entry(2, "zai", "glm-5.4-air"),
            entry(3, "mix", "glm-5.3"),
            entry(4, "mix", "gpt-6"),
            entry(5, "lonely", "mystery-1"),
            declared,
            entry(7, "openai", "gpt-6"),
            // (Kimi F06-1) a retired entry under a label in use, with another lab
            RosterEntry {
                lab: "Moonshot".into(),
                inactive: true,
                ..entry(8, "zai", "mystery-3")
            },
            // a label only a retired entry carries
            RosterEntry {
                inactive: true,
                ..entry(9, "retired", "glm-5.3")
            },
        ];
        let lab = |provider: &str| {
            coordinator_lab_in(
                &coord("explicit", Some(provider), None, "claude-code"),
                &entries,
            )
        };
        assert_eq!(
            lab("zai"),
            "zhipu",
            "the active entries decide; a retired one with another lab does not veto"
        );
        assert_eq!(lab("ZAI"), "zhipu", "a label is matched in any case");
        assert_eq!(
            lab("retired"),
            "zhipu",
            "a label only retired entries carry still names its lab"
        );
        assert_eq!(lab("myplan"), "moonshot", "a declared lab counts");
        assert_eq!(
            lab("nobody"),
            "anthropic",
            "an unknown label: the host's lab"
        );
        assert_eq!(lab("mix"), "anthropic", "two labs: the host's lab");
        assert_eq!(lab("lonely"), "anthropic", "no known lab: the host's lab");
        // without a roster the label names nothing: the host's lab, as before
        assert_eq!(
            coordinator_lab(&coord("explicit", Some("zai"), None, "claude-code")),
            "anthropic"
        );
        // a named model still decides first
        assert_eq!(
            coordinator_lab_in(
                &coord("explicit", Some("zai"), Some("gpt-6"), "claude-code"),
                &entries
            ),
            "openai"
        );
        // an inferred record names no label of its own: the host decides
        assert_eq!(
            coordinator_lab_in(&coord("inferred", Some("zai"), None, "grok"), &entries),
            "xai"
        );
        // a host-model record resolves by its named model/provider
        assert_eq!(
            coordinator_lab_in(
                &coord(
                    c3_core::host::HOST_MODEL_SOURCE,
                    Some("anthropic-agy"),
                    Some("claude-opus-5-5-high"),
                    "antigravity"
                ),
                &entries
            ),
            "anthropic"
        );
        // the skip line names the lab found through the roster
        let mut ms = vec![
            member(1, "zai", "glm-5.3", "run"),
            member(7, "openai", "gpt-6", "run"),
        ];
        let note =
            apply_coordinator_lab_rule(&mut ms, &lab("zai").as_str().into(), "", &[], "--require");
        assert_eq!(
            note.as_deref(),
            Some("1 reviewer(s) of the coordinator's lab (zhipu) not seated; name one with --require")
        );
        assert_eq!(ms[0].state, "skipped");
        assert_eq!(
            ms[0].reason,
            "coordinator's lab (zhipu) - name it with --require"
        );
    }

    /// (0.2.16) The rule keeps the coordinator's lab out of a draw: every `run` member of it that
    /// no requirement names becomes skipped with the coordinator-lab reason, and the one line says
    /// how many; a required one stays.
    #[test]
    fn the_coordinator_lab_rule_skips_the_labs_members_and_says_so() {
        let mut ms = vec![
            member(1, "anthropic", "opus", "run"),
            member(2, "zai", "glm-5.3", "run"),
            member(3, "anthropic", "claude-sonnet-5", "run"),
            member(4, "gemini", "gemini-3-pro", "skipped"),
        ];
        let line = apply_coordinator_lab_rule(&mut ms, &"anthropic".into(), "", &[], "--require");
        assert_eq!(
            line.as_deref(),
            Some("2 reviewer(s) of the coordinator's lab (anthropic) not seated; name one with --require")
        );
        assert_eq!(ms[0].state, "skipped");
        assert_eq!(ms[0].skip_kind, COORDINATOR_LAB_SKIP);
        assert_eq!(
            ms[0].reason,
            "coordinator's lab (anthropic) - name it with --require"
        );
        assert_eq!(ms[1].state, "run");
        assert_eq!(ms[2].state, "skipped");
        assert_eq!(ms[3].state, "skipped");
        assert_eq!(ms[3].skip_kind, "");

        // a required member of the lab is seated as before; the other one is not
        let mut ms = vec![
            member(1, "anthropic", "opus", "run"),
            member(2, "zai", "glm-5.3", "run"),
            member(3, "anthropic", "claude-sonnet-5", "run"),
        ];
        let line = apply_coordinator_lab_rule(&mut ms, &"anthropic".into(), "", &[3], "--require");
        assert_eq!(
            line.as_deref(),
            Some("1 reviewer(s) of the coordinator's lab (anthropic) not seated; name one with --require")
        );
        assert_eq!(ms[0].state, "skipped");
        assert_eq!(ms[2].state, "run");

        // no lab, or no member of it: nothing changes, nothing is said
        let mut ms = vec![member(1, "zai", "glm-5.3", "run")];
        assert_eq!(
            apply_coordinator_lab_rule(&mut ms, &"".into(), "", &[], "--require"),
            None
        );
        assert_eq!(
            apply_coordinator_lab_rule(&mut ms, &"anthropic".into(), "", &[], "--require"),
            None
        );
        assert_eq!(ms[0].state, "run");
    }

    /// (0.2.16) When only the coordinator's lab is left, the rule falls back: the members stay as
    /// they were and the fallback line says so. A required member a soft gate held back counts as a
    /// candidate (it rejoins), so then the rule does apply.
    #[test]
    fn the_coordinator_lab_rule_falls_back_when_it_would_leave_no_candidate() {
        let mut ms = vec![
            member(1, "anthropic", "opus", "run"),
            member(2, "zai", "glm-5.3", "skipped"),
        ];
        let line = apply_coordinator_lab_rule(&mut ms, &"anthropic".into(), "", &[], "--require");
        assert_eq!(
            line.as_deref(),
            Some("only reviewers of the coordinator's lab (anthropic) are available; seated anyway (the coordinator-lab rule fell back)")
        );
        assert_eq!(ms[0].state, "run");

        let mut ms = vec![
            member(1, "anthropic", "opus", "run"),
            member(2, "zai", "glm-5.3", "skipped"),
        ];
        ms[1].skip_kind = "weighty".into();
        let line = apply_coordinator_lab_rule(&mut ms, &"anthropic".into(), "", &[2], "--require");
        assert!(line.unwrap().starts_with("1 reviewer(s)"));
        assert_eq!(ms[0].state, "skipped");
    }

    /// (0.2.16) The rule runs before the draw: a panel of a coordinator from Anthropic seats no
    /// Anthropic reviewer on its own, -PanelAll included.
    #[test]
    fn a_panel_after_the_rule_seats_no_reviewer_of_the_coordinators_lab() {
        for (size, source) in [(2, "purpose"), (0, "-PanelAll")] {
            let mut ms = vec![
                member(1, "anthropic", "opus", "run"),
                member(2, "zai", "glm-5.3", "run"),
                member(3, "gemini", "gemini-3-pro", "run"),
            ];
            apply_coordinator_lab_rule(&mut ms, &"anthropic".into(), "", &[], "--require").unwrap();
            let r = select_panel_routing(&PanelRoutingInput {
                members: &ms,
                size,
                size_source: source,
                order: "roster",
                ratings: &[],
                purpose: "diff-review",
                topics: &[],
                utc_now: chrono::Utc::now(),
                task: "t",
                brief_sha: "",
                nonce: "n",
                nonce_source: "test",
                required: &[],
            });
            let seated: Vec<i64> = r.picked.iter().map(|p| p.position).collect();
            assert!(!seated.contains(&1), "{source}: {seated:?}");
            assert_eq!(seated.len(), 2, "{source}: {seated:?}");
            let one = r.members.iter().find(|m| m.position == 1).unwrap();
            assert_eq!(one.state, "skipped");
        }
    }

    /// (coordinator model) A coordinator of `lab` running `model`.
    fn led_by(lab: &str, model: &str) -> CoordinatorLab {
        CoordinatorLab {
            lab: lab.into(),
            model: Some(model.into()),
        }
    }

    /// (coordinator model) The members of `ms` the rule leaves in the draw on `purpose`.
    fn seated_after_rule(
        mut ms: Vec<MemberInput>,
        c: &CoordinatorLab,
        purpose: &str,
        required: &[i64],
    ) -> (Vec<usize>, Option<String>) {
        let line = apply_coordinator_lab_rule(&mut ms, c, purpose, required, "--require");
        let run = ms
            .iter()
            .filter(|m| m.state == "run")
            .map(|m| m.entry.position)
            .collect();
        (run, line)
    }

    /// (coordinator model, B1-B3) Opus leads: Fable may sit on each weighty purpose, never on
    /// diff-review or a bare run; Opus and Sonnet stay out on every purpose, through either provider
    /// (the native claude entry and the Antigravity one, with an effort suffix). The line about the
    /// others keeps today's text.
    #[test]
    fn under_opus_only_fable_of_the_lab_may_take_a_weighty_seat() {
        let ms = || {
            vec![
                member(1, "anthropic", "fable", "run"),
                member(2, "anthropic", "opus", "run"),
                member(3, "anthropic-agy", "claude-opus-5-5-high", "run"),
                member(4, "anthropic", "claude-sonnet-5-5", "run"),
                member(5, "anthropic-agy", "claude-fable-5-2-max", "run"),
                member(6, "zai", "glm-5.3", "run"),
            ]
        };
        let opus = led_by("anthropic", "claude-opus-5-5");
        for purpose in c3_core::purpose::WEIGHTY_PURPOSES {
            let (run, line) = seated_after_rule(ms(), &opus, purpose, &[]);
            assert_eq!(run, vec![1, 5, 6], "{purpose}");
            assert_eq!(
                line.as_deref(),
                Some("3 reviewer(s) of the coordinator's lab (anthropic) not seated; name one with --require"),
                "{purpose}"
            );
        }
        for purpose in ["diff-review", "checkpoint", "chore", ""] {
            let (run, line) = seated_after_rule(ms(), &opus, purpose, &[]);
            assert_eq!(run, vec![6], "{purpose:?}");
            assert!(line.unwrap().starts_with("5 reviewer(s)"), "{purpose:?}");
        }
        // the reason of a kept-out member stays today's text
        let mut kept = ms();
        apply_coordinator_lab_rule(&mut kept, &opus, "acceptance", &[], "--require");
        assert_eq!(kept[1].skip_kind, COORDINATOR_LAB_SKIP);
        assert_eq!(
            kept[1].reason,
            "coordinator's lab (anthropic) - name it with --require"
        );
        // an alias as the coordinator's model, and an effort suffix on it, change nothing
        for own in ["opus", "claude-opus-5-5-high", "CLAUDE-OPUS-5-5[1m]"] {
            let (run, _) = seated_after_rule(ms(), &led_by("anthropic", own), "acceptance", &[]);
            assert_eq!(run, vec![1, 5, 6], "{own}");
        }
    }

    /// (`F02-4` of release-0.2.22) `[1m]` after a bare alias hides no family.
    #[test]
    fn a_long_context_suffix_changes_no_rung() {
        for own in ["opus[1m]", "claude-opus-5-5[1m]", "opus"] {
            let opus = led_by("anthropic", own);
            for senior in ["fable", "fable[1m]", "claude-fable-5-2[1m]"] {
                assert!(
                    !opus.keeps_out("anthropic", senior, "acceptance"),
                    "{own} {senior}"
                );
                assert!(opus.keeps_out("anthropic", senior, "diff-review"));
            }
            for same in ["opus[1m]", "Sonnet[1M]", "haiku"] {
                assert!(
                    opus.keeps_out("anthropic", same, "acceptance"),
                    "{own} {same}"
                );
            }
        }
    }

    /// (coordinator model, B1) Fable leads: nothing of the lab stands above it - Opus and every other
    /// Anthropic reviewer stay out on every purpose.
    #[test]
    fn under_fable_the_whole_lab_stays_out() {
        let fable = led_by("anthropic", "claude-fable-5-2");
        for purpose in ["acceptance", "stuck", "framing", "diff-review"] {
            let (run, _) = seated_after_rule(
                vec![
                    member(1, "anthropic", "fable", "run"),
                    member(2, "anthropic", "opus", "run"),
                    member(3, "anthropic-agy", "claude-opus-5-5-high", "run"),
                    member(4, "zai", "glm-5.3", "run"),
                ],
                &fable,
                purpose,
                &[],
            );
            assert_eq!(run, vec![4], "{purpose}");
        }
    }

    /// (coordinator model, B1-B2) The Google and OpenAI ladders: Helium leads -> Carbon and Neon
    /// may sit, Flash and Helium not; Neon leads -> nothing; Sol leads -> Astra may sit, another
    /// Sol version (either way round) and Terra not.
    #[test]
    fn the_google_and_openai_ladders_let_only_a_senior_family_sit() {
        let google = || {
            vec![
                member(1, "gemini", "gemini-4-flash-lite", "run"),
                member(2, "gemini", "gemini-4-flash", "run"),
                member(3, "gemini", "gemini-helium-high", "run"),
                member(4, "gemini", "gemini-4-carbon", "run"),
                member(5, "gemini-agy", "gemini-4-neon-medium", "run"),
                member(6, "zai", "glm-5.3", "run"),
            ]
        };
        let (run, _) = seated_after_rule(
            google(),
            &led_by("google", "gemini-helium"),
            "decision",
            &[],
        );
        assert_eq!(run, vec![4, 5, 6]);
        let (run, _) = seated_after_rule(
            google(),
            &led_by("google", "gemini-4-neon-high"),
            "decision",
            &[],
        );
        assert_eq!(run, vec![6]);
        // flash-lite is its own rung below flash: under Flash-Lite, Flash may sit
        let (run, _) = seated_after_rule(
            google(),
            &led_by("google", "gemini-4-flash-lite"),
            "acceptance",
            &[],
        );
        assert_eq!(run, vec![2, 3, 4, 5, 6]);

        let openai = || {
            vec![
                member(1, "openai", "gpt-6.3-astra", "run"),
                member(2, "openai", "gpt-6.1-sol", "run"),
                member(3, "openai-sol", "gpt-6.2-sol-xhigh", "run"),
                member(4, "openai", "gpt-6-terra", "run"),
                member(5, "zai", "glm-5.3", "run"),
            ]
        };
        let (run, _) = seated_after_rule(
            openai(),
            &led_by("openai", "gpt-6.2-sol"),
            "acceptance",
            &[],
        );
        assert_eq!(run, vec![1, 5], "gpt-6.1-sol under gpt-6.2-sol stays out");
        let (run, _) = seated_after_rule(
            openai(),
            &led_by("openai", "gpt-6.1-sol-high"),
            "acceptance",
            &[],
        );
        assert_eq!(run, vec![1, 5], "gpt-6.2-sol under gpt-6.1-sol stays out");
        let (run, _) = seated_after_rule(
            openai(),
            &led_by("openai", "gpt-6.3-astra"),
            "core-contract",
            &[],
        );
        assert_eq!(run, vec![5]);
        let (run, _) = seated_after_rule(
            openai(),
            &led_by("openai", "gpt-6.2-sol"),
            "diff-review",
            &[],
        );
        assert_eq!(run, vec![5]);
    }

    /// (coordinator model, B3) Not known = kept out: the coordinator's model not known, a family
    /// that is on no ladder on either side (`gemini-4-argon`), a lab without a ladder (xAI), an
    /// unknown model - the whole lab stays out on every purpose, as today.
    #[test]
    fn anything_not_known_keeps_the_whole_lab_out() {
        let google = || {
            vec![
                member(1, "gemini", "gemini-4-neon", "run"),
                member(2, "gemini", "gemini-4-argon", "run"),
                member(3, "zai", "glm-5.3", "run"),
            ]
        };
        for c in [
            CoordinatorLab::from("google"),
            led_by("google", "gemini-4-argon"),
            led_by("google", "mystery-model"),
        ] {
            let (run, _) = seated_after_rule(google(), &c, "acceptance", &[]);
            assert_eq!(run, vec![3], "{c:?}");
        }
        // the reviewer's family unknown: Argon stays out under Helium, Neon may sit
        let (run, _) = seated_after_rule(
            google(),
            &led_by("google", "gemini-helium"),
            "acceptance",
            &[],
        );
        assert_eq!(run, vec![1, 3]);
        // xAI has no ladder
        let (run, _) = seated_after_rule(
            vec![
                member(1, "xai", "grok-5-heavy", "run"),
                member(2, "xai", "grok-5", "run"),
                member(3, "zai", "glm-5.3", "run"),
            ],
            &led_by("xai", "grok-5"),
            "acceptance",
            &[],
        );
        assert_eq!(run, vec![3]);
        // a model of no lab-ladder family in an Anthropic lab: kept out
        let (run, _) = seated_after_rule(
            vec![
                member(1, "anthropic", "fable", "run"),
                member(2, "zai", "glm-5.3", "run"),
            ],
            &led_by("anthropic", "claude-mystery-1"),
            "acceptance",
            &[],
        );
        assert_eq!(run, vec![2]);
    }

    /// (coordinator model, B2) The Meta ladder: Spark leads -> Wonder may sit on a weighty purpose
    /// (not on diff-review); Wonder leads -> Spark stays out. The ladder lets a member past this rule
    /// only: an on-request Wonder (held back by its own gate before the rule) stays out.
    #[test]
    fn the_meta_ladder_lets_wonder_sit_under_spark_but_never_past_on_request() {
        let meta = || {
            vec![
                member(1, "muse", "muse-wonder", "run"),
                member(2, "muse", "muse-spark-1.3", "run"),
                member(3, "zai", "glm-5.3", "run"),
            ]
        };
        let spark = led_by("meta", "muse-spark");
        let (run, _) = seated_after_rule(meta(), &spark, "decision", &[]);
        assert_eq!(run, vec![1, 3]);
        // the contributor edition is a Spark: Wonder may sit under it, another Spark may not
        let contributor = led_by("meta", "muse-spark-1.3-contributor");
        let (run, _) = seated_after_rule(meta(), &contributor, "acceptance", &[]);
        assert_eq!(run, vec![1, 3]);
        let (run, _) = seated_after_rule(meta(), &spark, "diff-review", &[]);
        assert_eq!(run, vec![3]);
        let (run, _) = seated_after_rule(meta(), &led_by("meta", "muse-wonder"), "stuck", &[]);
        assert_eq!(run, vec![3]);
        // an on-request Wonder: the panel's own gate held it back, the rule does not seat it
        let mut on_request = meta();
        on_request[0].state = "skipped".into();
        on_request[0].skip_kind = "request".into();
        on_request[0].entry.on_request = true;
        let (run, _) = seated_after_rule(on_request, &spark, "acceptance", &[]);
        assert_eq!(run, vec![3]);
    }

    /// (coordinator model, B5) `--require` still seats a kept-out member, and the fallback still
    /// seats the lab when nothing else is available; a senior member let through is a candidate,
    /// so the rule applies then.
    #[test]
    fn require_and_the_fallback_stand_under_the_senior_rule() {
        let opus = led_by("anthropic", "claude-opus-5-5");
        let (run, _) = seated_after_rule(
            vec![
                member(1, "anthropic", "opus", "run"),
                member(2, "anthropic", "sonnet", "run"),
                member(3, "zai", "glm-5.3", "run"),
            ],
            &opus,
            "acceptance",
            &[1],
        );
        assert_eq!(run, vec![1, 3]);
        let (run, line) = seated_after_rule(
            vec![
                member(1, "anthropic", "opus", "run"),
                member(2, "zai", "glm-5.3", "skipped"),
            ],
            &opus,
            "acceptance",
            &[],
        );
        assert_eq!(run, vec![1]);
        assert_eq!(
            line.as_deref(),
            Some("only reviewers of the coordinator's lab (anthropic) are available; seated anyway (the coordinator-lab rule fell back)")
        );
        let (run, line) = seated_after_rule(
            vec![
                member(1, "anthropic", "opus", "run"),
                member(2, "anthropic", "fable", "run"),
                member(3, "zai", "glm-5.3", "skipped"),
            ],
            &opus,
            "acceptance",
            &[],
        );
        assert_eq!(run, vec![2]);
        assert!(line.unwrap().starts_with("1 reviewer(s)"));
    }

    /// (coordinator model) The coordinator's model is carried only when the record names it and
    /// the lab came from that identity: an inferred record, or a named one whose lab only the host
    /// gives, carry the lab alone.
    #[test]
    fn the_coordinators_model_is_carried_only_with_a_lab_it_names() {
        assert_eq!(
            coordinator_in(
                &coord(
                    c3_core::host::HOST_MODEL_SOURCE,
                    Some("anthropic"),
                    Some("claude-opus-5-5"),
                    "claude-code"
                ),
                &[]
            ),
            led_by("anthropic", "claude-opus-5-5")
        );
        assert_eq!(
            coordinator_in(&coord("inferred", None, None, "claude-code"), &[]),
            CoordinatorLab::from("anthropic")
        );
        assert_eq!(
            coordinator_in(
                &coord("explicit", Some("byteplus"), Some("mystery-1"), "grok"),
                &[]
            ),
            CoordinatorLab::from("xai")
        );
        assert_eq!(
            coordinator_in(&coord("explicit", Some("anthropic"), None, "codex"), &[]),
            CoordinatorLab::from("anthropic")
        );
    }

    /// (0.2.16, RC5) When the coordinator-lab rule leaves a framing or decision panel below two
    /// seats, the panel-floor warning still fires beside the rule's own line.
    #[test]
    fn the_panel_floor_warning_still_fires_after_the_coordinator_lab_rule() {
        for purpose in ["framing", "decision"] {
            let mut ms = vec![
                member(1, "anthropic", "opus", "run"),
                member(2, "zai", "glm-5.3", "run"),
            ];
            let note =
                apply_coordinator_lab_rule(&mut ms, &"anthropic".into(), "", &[], "--require");
            assert_eq!(
                note.as_deref(),
                Some("1 reviewer(s) of the coordinator's lab (anthropic) not seated; name one with --require")
            );
            let r = select_panel_routing(&PanelRoutingInput {
                members: &ms,
                size: default_size(purpose),
                size_source: "purpose",
                order: "roster",
                ratings: &[],
                purpose,
                topics: &[],
                utc_now: chrono::Utc::now(),
                task: "t",
                brief_sha: "",
                nonce: "n",
                nonce_source: "test",
                required: &[],
            });
            let seated: Vec<i64> = r.picked.iter().map(|p| p.position).collect();
            assert_eq!(seated, vec![2], "{purpose}");
            let floor = format!(
                "panel floor: a {purpose} panel runs 1 member - {purpose} questions should hear at least 2 reviewers (pass -PanelSize to choose the size explicitly)"
            );
            assert!(r.warnings.contains(&floor), "{purpose}: {:?}", r.warnings);
        }
    }

    #[test]
    fn entry_lab_prefers_declared_then_vendor_then_singleton() {
        let (l, s) = entry_lab("customlab", "glm-5.3", "zai :: glm-5.3");
        assert_eq!((l.as_str(), s), ("customlab", LabSource::Roster));
        let (l, s) = entry_lab("", "glm-5.3", "zai :: glm-5.3");
        assert_eq!((l.as_str(), s), ("zhipu", LabSource::Vendor));
        let (l, s) = entry_lab("", "mystery", "lab :: mystery");
        assert_eq!((l.as_str(), s), ("lab :: mystery", LabSource::Singleton));
    }

    #[test]
    fn endpoint_groups_merge_shared_fingerprints() {
        // Two labels sharing a fingerprint merge into one group; a distinct one stays apart.
        let runners = vec![
            Runner {
                position: 1,
                label: "agy1".into(),
                fingerprint: "google".into(),
                plan: String::new(),
                scope: String::new(),
            },
            Runner {
                position: 2,
                label: "agy2".into(),
                fingerprint: "google".into(),
                plan: String::new(),
                scope: String::new(),
            },
            Runner {
                position: 3,
                label: "zai".into(),
                fingerprint: "zaifp".into(),
                plan: String::new(),
                scope: String::new(),
            },
        ];
        let plan = panel_plan(&runners, &[], 0);
        assert_eq!(plan.groups.len(), 2);
        // agy1+agy2 share a group.
        assert!(plan.groups[0].labels.contains(&"agy1".to_string()));
        assert!(plan.groups[0].labels.contains(&"agy2".to_string()));
        assert_eq!(plan.groups[0].positions, vec![1, 2]);
    }

    #[test]
    fn concurrency_respects_parallel_and_cap() {
        let runners = vec![
            Runner {
                position: 1,
                label: "zai".into(),
                fingerprint: "a".into(),
                plan: String::new(),
                scope: String::new(),
            },
            Runner {
                position: 2,
                label: "byteplus".into(),
                fingerprint: "b".into(),
                plan: String::new(),
                scope: String::new(),
            },
            Runner {
                position: 3,
                label: "byteplus".into(),
                fingerprint: "b".into(),
                plan: String::new(),
                scope: String::new(),
            },
            Runner {
                position: 4,
                label: "byteplus".into(),
                fingerprint: "b".into(),
                plan: String::new(),
                scope: String::new(),
            },
        ];
        // byteplus raised to 3 parallel; zai default 1 => effective = 1 + min(3,3) = 4.
        let plan = panel_plan(&runners, &[("byteplus".into(), 3)], 0);
        assert_eq!(plan.effective, 4);
        assert_eq!(plan.text, "at once");
        // Cap of 2 dominates.
        let plan = panel_plan(&runners, &[("byteplus".into(), 3)], 2);
        assert_eq!(plan.effective, 2);
        assert_eq!(plan.text, "at most 2 at a time");
        // No parallel: byteplus is one-at-a-time => effective = 1 (zai) + 1 (byteplus) = 2.
        let plan = panel_plan(&runners, &[], 0);
        assert_eq!(plan.effective, 2);
    }

    fn runner(position: i64, label: &str, fingerprint: &str, plan: &str) -> Runner {
        Runner {
            position,
            label: label.into(),
            fingerprint: fingerprint.into(),
            plan: plan.into(),
            scope: String::new(),
        }
    }

    #[test]
    fn a_plan_is_one_scheduling_group_across_routes() {
        // (wave 29b, E7 - harness-claude's "E7: every plan is a scheduling group across engines",
        // with two routes C3 runs) a ZAI member and a ZAI-b member of plan zai on two endpoints
        // share one group beside an openai member: "at most 2 at a time".
        let runners = vec![
            runner(1, "ZAI", "fp-zai", "zai"),
            runner(2, "ZAI-b", "fp-zai-b", "zai"),
            runner(3, "openai", "fp-openai", ""),
        ];
        let plan = panel_plan(&runners, &[], 0);
        assert_eq!(plan.groups.len(), 2);
        assert_eq!(plan.groups[0].positions, vec![1, 2]);
        assert_eq!(plan.groups[0].limit, 1);
        assert_eq!(plan.text, "at most 2 at a time");
        // "parallel": {"zai": 2} -> at once (both labels take their plan's value)
        let plan = panel_plan(&runners, &[("zai".into(), 2)], 0);
        assert_eq!(plan.groups[0].limit, 2);
        assert_eq!(plan.text, "at once");
        // raising both labels but not the plan keeps them one after another
        let plan = panel_plan(&runners, &[("ZAI".into(), 2), ("ZAI-b".into(), 2)], 0);
        assert_eq!(plan.groups[0].limit, 1);
        assert_eq!(plan.text, "at most 2 at a time");
        // a label's own value below the plan's wins
        let plan = panel_plan(&runners, &[("zai".into(), 3), ("ZAI".into(), 1)], 0);
        assert_eq!(plan.groups[0].limit, 1);
        // without the plan they run at once (two endpoints)
        let no_plan = vec![
            runner(1, "ZAI", "fp-zai", ""),
            runner(2, "ZAI-b", "fp-zai-b", ""),
            runner(3, "openai", "fp-openai", ""),
        ];
        let plan = panel_plan(&no_plan, &[], 0);
        assert_eq!(plan.groups.len(), 3);
        assert_eq!(plan.text, "at once");
        // two plans stay apart
        let two = vec![
            runner(1, "ZAI", "fp-zai", "zai"),
            runner(2, "mimo", "fp-mimo", "mimo"),
        ];
        assert_eq!(panel_plan(&two, &[], 0).text, "at once");
    }

    #[test]
    fn required_none_drops_the_requirement() {
        let roster = Roster {
            exists: true,
            ..Default::default()
        };
        let r = resolve_required_reviewers(&roster, &["none".into()], "framing", true, false);
        assert_eq!(r.source, "-Require none");
        assert!(r.positions.is_empty());
        assert!(r.error.is_empty());
    }

    #[test]
    fn required_none_cannot_combine() {
        let roster = Roster {
            exists: true,
            ..Default::default()
        };
        let r = resolve_required_reviewers(
            &roster,
            &["#1".into(), "none".into()],
            "framing",
            true,
            false,
        );
        assert!(r.error.contains("stands alone"));
    }

    #[test]
    fn required_resolves_positions_from_matchers() {
        let roster = Roster {
            exists: true,
            entries: vec![entry(1, "openai", "gpt-6"), entry(2, "zai", "glm-5.3")],
            ..Default::default()
        };
        let r = resolve_required_reviewers(&roster, &["#2".into()], "framing", true, false);
        assert_eq!(r.positions, vec![2]);
        assert_eq!(r.source, "-Require");
    }

    /// One matcher, one entry inside the session's roster and one outside.
    #[test]
    fn a_matcher_half_outside_the_session_is_refused_or_said() {
        let mut roster = Roster {
            exists: true,
            entries: vec![entry(1, "nat", "a"), entry(2, "nat", "b")],
            require: vec![("framing".into(), vec!["nat".into()])],
            session: Some(Default::default()),
            ..Default::default()
        };
        roster.entries[1].session_out = [true; 3];
        let r = resolve_required_reviewers(&roster, &["nat".into()], "framing", true, false);
        assert!(r.positions.is_empty());
        assert!(
            r.error
                .contains("'nat' names #2, which is outside this session's roster"),
            "{}",
            r.error
        );
        let r = resolve_required_reviewers(&roster, &[], "framing", false, true);
        assert_eq!((r.error.as_str(), r.positions), ("", vec![1]));
        assert_eq!(r.matchers, ["nat"]);
        assert_eq!(r.dropped, [("nat".to_string(), "#2".to_string())]);
        // a bare label does not name an on-request entry, so nothing of it is left out
        roster.entries[1].on_request = true;
        let r = resolve_required_reviewers(&roster, &["nat".into()], "framing", true, false);
        assert_eq!((r.error.as_str(), r.positions), ("", vec![1]));
    }

    #[test]
    fn roster_order_seats_required_first_then_roster() {
        let members = vec![
            member(1, "openai", "gpt-6", "run"),
            member(2, "zai", "glm-5.3", "run"),
            member(3, "google", "gemini-3", "run"),
        ];
        let res = select_panel_routing(&PanelRoutingInput {
            members: &members,
            size: 2,
            size_source: "-PanelSize",
            order: "roster",
            ratings: &[],
            purpose: "framing",
            topics: &[],
            utc_now: Utc::now(),
            task: "task",
            brief_sha: "sha",
            nonce: "nonce",
            nonce_source: "-PanelSeed",
            required: &[3],
        });
        // required #3 takes seat 1, then roster order fills seat 2 with #1.
        assert_eq!(res.picked.len(), 2);
        assert_eq!(res.picked[0].position, 3);
        assert_eq!(res.picked[0].rule, "required");
        assert_eq!(res.picked[1].position, 1);
        assert_eq!(res.picked[1].rule, "roster");
        // #2 is eligible but not picked.
        let m2 = res.members.iter().find(|m| m.position == 2).unwrap();
        assert_eq!(m2.state, "not-picked");
        assert_eq!(m2.reason, "panel size 2");
    }

    // (C3 panel re-seat (c)) the reserve is the eligible-but-unseated members in draw order - the
    // list a before-start preflight failure promotes from, so the panel keeps its planned size.
    #[test]
    fn the_reserve_is_the_unseated_eligible_in_draw_order() {
        let members = vec![
            member(1, "openai", "gpt-6", "run"),
            member(2, "zai", "glm-5.3", "run"),
            member(3, "google", "gemini-3", "run"),
            member(4, "moonshot", "kimi-k2", "run"),
        ];
        let res = select_panel_routing(&PanelRoutingInput {
            members: &members,
            size: 2,
            size_source: "-PanelSize",
            order: "roster",
            ratings: &[],
            purpose: "framing",
            topics: &[],
            utc_now: Utc::now(),
            task: "task",
            brief_sha: "sha",
            nonce: "nonce",
            nonce_source: "-PanelSeed",
            required: &[3],
        });
        // seats: required #3, then #1 (roster order)
        let picked: Vec<i64> = res.picked.iter().map(|p| p.position).collect();
        assert_eq!(picked, vec![3, 1]);
        // reserve: the remaining eligible, in roster order, none of them a seated one
        let reserve: Vec<i64> = res.reserve.iter().map(|m| m.position).collect();
        assert_eq!(reserve, vec![2, 4]);
        assert!(res.reserve.iter().all(|m| !picked.contains(&m.position)));
    }

    // a member skipped at selection (e.g. the model is not supported on this login) is neither
    // seated nor in the reserve - only eligible `run` members can be promoted.
    #[test]
    fn a_skipped_member_is_excluded_from_seats_and_reserve() {
        let mut m3 = member(3, "google", "gemini-3", "skipped");
        m3.reason = "model not supported on this login".into();
        m3.skip_kind = "unavailable".into();
        let members = vec![
            member(1, "openai", "gpt-6", "run"),
            member(2, "zai", "glm-5.3", "run"),
            m3,
            member(4, "moonshot", "kimi-k2", "run"),
        ];
        let res = select_panel_routing(&PanelRoutingInput {
            members: &members,
            size: 2,
            size_source: "-PanelSize",
            order: "roster",
            ratings: &[],
            purpose: "framing",
            topics: &[],
            utc_now: Utc::now(),
            task: "task",
            brief_sha: "sha",
            nonce: "nonce",
            nonce_source: "-PanelSeed",
            required: &[],
        });
        let picked: Vec<i64> = res.picked.iter().map(|p| p.position).collect();
        assert_eq!(picked, vec![1, 2]);
        let reserve: Vec<i64> = res.reserve.iter().map(|m| m.position).collect();
        // #4 remains eligible for promotion; the skipped #3 never appears
        assert_eq!(reserve, vec![4]);
        assert!(!reserve.contains(&3));
    }

    #[test]
    fn routed_falls_back_to_roster_without_ratings() {
        let members = vec![
            member(1, "openai", "gpt-6", "run"),
            member(2, "zai", "glm-5.3", "run"),
        ];
        let res = select_panel_routing(&PanelRoutingInput {
            members: &members,
            size: 2,
            size_source: "-PanelSize",
            order: "routed",
            ratings: &[],
            purpose: "framing",
            topics: &[],
            utc_now: Utc::now(),
            task: "task",
            brief_sha: "sha",
            nonce: "nonce",
            nonce_source: "date",
            required: &[],
        });
        assert_eq!(res.routing.mode, "roster");
        assert_eq!(res.routing.fallback, "no ratings");
    }

    fn priors_ctx(cells: &str) -> RouterContext {
        let body = format!(
            r#"{{"priors_version":1,"generated":"2026-09-29T00:00:00Z","window_days":90,"cells":[{cells}]}}"#
        );
        RouterContext {
            params: Default::default(),
            priors: Some(crate::router::Priors::validate(body.as_bytes()).unwrap()),
            source: Default::default(),
            neutral: false,
        }
    }

    /// (0.2.23) C3's own draw: the marks weigh nothing, and it draws without any.
    #[test]
    fn the_neutral_draw_weighs_the_budget_alone() {
        let mut members = vec![
            member(1, "openai", "gpt-6", "run"),
            member(2, "zai", "glm-5.3", "run"),
            member(3, "google", "gemini-3", "run"),
        ];
        members[1].budget_mult = 0.5;
        let now = Utc::now();
        let marks: Vec<Rating> = (0..9)
            .map(|_| Rating {
                provider: "zai".into(),
                model: "glm-5.3".into(),
                engine: "codex".into(),
                purpose: "framing".into(),
                topics: vec![],
                consult_when: Some(now.into()),
                useful: "yes".into(),
            })
            .collect();
        let ctx = RouterContext {
            neutral: true,
            ..Default::default()
        };
        let draw = |ratings: &[Rating], nonce: &str| {
            select_panel_routing_with(
                &ctx,
                &PanelRoutingInput {
                    members: &members,
                    size: 1,
                    size_source: "-PanelSize",
                    order: "routed",
                    ratings,
                    purpose: "framing",
                    topics: &[],
                    utc_now: now,
                    task: "task",
                    brief_sha: "sha",
                    nonce,
                    nonce_source: "date",
                    required: &[],
                },
            )
        };
        let mut first: std::collections::BTreeMap<i64, i64> = Default::default();
        for i in 0..400 {
            let nonce = i.to_string();
            let res = draw(&marks, &nonce);
            assert_eq!(
                (res.routing.mode.as_str(), res.routing.fallback.as_str()),
                ("routed", "")
            );
            for e in &res.routing.eligible {
                assert_eq!(
                    (e.score, e.basis.as_str(), e.ratings),
                    (ROUTING_NEUTRAL, "neutral", 0.0)
                );
            }
            assert_eq!(res.picked[0].position, draw(&[], &nonce).picked[0].position);
            // the record says what it weighed, and replays; under the plugin's floor (#2 could
            // never be drawn there) a seat of #2 would not
            let v = crate::panel::run::routing_value(&res.routing);
            assert_eq!(v["ext"]["c3"]["weighs"], "budget");
            let replay = |v: &serde_json::Value| {
                crate::router::replay::replay_record(&serde_json::from_value(v.clone()).unwrap())
            };
            assert_eq!(replay(&v), None, "nonce {nonce}");
            if res.picked[0].position == 2 {
                let mut old = v.clone();
                old["ext"]["c3"].as_object_mut().unwrap().remove("weighs");
                assert!(replay(&old).is_some(), "nonce {nonce}");
            }
            *first.entry(res.picked[0].position).or_insert(0) += 1;
        }
        // nine marks "yes" do not help #2; its half spent plan seats it about half as often
        assert!(first[&2] < first[&1] && first[&2] < first[&3], "{first:?}");
        assert!((first[&1] - first[&3]).abs() < 60, "{first:?}");
    }

    fn routed(ctx: &RouterContext, members: &[MemberInput]) -> PanelRoutingResult {
        select_panel_routing_with(
            ctx,
            &PanelRoutingInput {
                members,
                size: 2,
                size_source: "-PanelSize",
                order: "routed",
                ratings: &[],
                purpose: "framing",
                topics: &[],
                utc_now: Utc::now(),
                task: "task",
                brief_sha: "sha",
                nonce: "nonce",
                nonce_source: "date",
                required: &[],
            },
        )
    }

    #[test]
    fn priors_route_a_fresh_installation_and_are_recorded() {
        let members = vec![
            member(1, "openai", "gpt-6", "run"),
            member(2, "zai", "glm-5.3", "run"),
            member(3, "google", "gemini-3", "run"),
        ];
        let ctx = priors_ctx(
            r#"{"provider":"zai","model":"glm-5.3","engine":"codex","purpose":"framing","topic":"","mean":0.9,"n":40}"#,
        );
        let res = routed(&ctx, &members);
        // A published cell is evidence: no roster fallback although nobody has a local mark.
        assert_eq!(res.routing.mode, "routed");
        assert_eq!(res.routing.fallback, "");
        let glm = res
            .routing
            .eligible
            .iter()
            .find(|e| e.position == 2)
            .unwrap();
        assert_eq!(glm.basis, "prior");
        assert!(glm.score > ROUTING_NEUTRAL);
        let other = res
            .routing
            .eligible
            .iter()
            .find(|e| e.position == 1)
            .unwrap();
        assert_eq!(other.basis, "neutral");
        assert_eq!(other.score, ROUTING_NEUTRAL);
        // The record says which priors shaped the draw, under ONE trailing object.
        let ext = res
            .routing
            .ext
            .expect("ext is written when priors are loaded");
        assert_eq!(ext["c3"]["router"]["router"], "v1");
        let uses = ext["c3"]["router"]["prior_use"].as_array().unwrap();
        assert_eq!(uses.len(), 3);
        assert_eq!(uses[1]["position"], 2);
        assert_eq!(uses[1]["prior_basis"], "lineage+purpose");
    }

    #[test]
    fn without_priors_the_record_is_the_plugins() {
        let members = vec![
            member(1, "openai", "gpt-6", "run"),
            member(2, "zai", "glm-5.3", "run"),
        ];
        let res = routed(&RouterContext::default(), &members);
        assert_eq!(res.routing.mode, "roster");
        assert_eq!(res.routing.fallback, "no ratings");
        assert!(res.routing.ext.is_none());
        for e in &res.routing.eligible {
            assert_eq!(e.score, ROUTING_NEUTRAL);
            assert_eq!(e.basis, "neutral");
        }
    }

    #[test]
    fn priors_without_a_cell_for_anyone_keep_the_roster_fallback() {
        let members = vec![
            member(1, "openai", "gpt-6", "run"),
            member(2, "zai", "glm-5.3", "run"),
        ];
        let ctx = priors_ctx(
            r#"{"provider":"xiaomi","model":"mimo-v2.6-pro","engine":"codex","purpose":"","topic":"","mean":0.8,"n":12}"#,
        );
        let res = routed(&ctx, &members);
        assert_eq!(res.routing.mode, "roster");
        assert_eq!(res.routing.fallback, "no ratings");
        // Priors were loaded, so the record still names them.
        assert!(res.routing.ext.is_some());
    }

    // ------------------------------------------------ (0.2.5, wave C1) one seat per lab, the tier

    fn input<'a>(
        members: &'a [MemberInput],
        size: i32,
        size_source: &'a str,
        purpose: &'a str,
        nonce: &'a str,
        required: &'a [i64],
    ) -> PanelRoutingInput<'a> {
        PanelRoutingInput {
            members,
            size,
            size_source,
            order: "routed",
            ratings: &[],
            purpose,
            topics: &[],
            utc_now: Utc::now(),
            task: "task",
            brief_sha: "sha",
            nonce,
            nonce_source: "-PanelSeed",
            required,
        }
    }

    fn weighty(mut m: MemberInput) -> MemberInput {
        m.entry.panel = "weighty".into();
        m
    }

    /// A claude endpoint entry on a made-up host (no lab of its own).
    fn endpoint_member(position: usize, provider: &str, model: &str) -> MemberInput {
        let mut m = member(position, provider, model, "run");
        m.engine = "claude".into();
        m.entry.engine = "claude".into();
        m.entry.auth = "endpoint".into();
        m.entry.endpoint = Some(c3_core::claude::ClaudeEndpoint {
            base_url: "https://llm.example.test/anthropic".into(),
            canonical: "https://llm.example.test/anthropic".into(),
            host_name: "llm.example.test".into(),
            env_key: "EXAMPLE_KEY".into(),
            ..Default::default()
        });
        m
    }

    /// Ratings that put `model` (provider `prov`, codex engine) over the routed threshold, so the
    /// draw routes.
    fn ratings_for(prov: &str, model: &str, purpose: &str) -> Vec<Rating> {
        ratings_on(prov, model, "codex", purpose)
    }

    fn ratings_on(prov: &str, model: &str, engine: &str, purpose: &str) -> Vec<Rating> {
        let now = Utc::now().fixed_offset();
        (0..3)
            .map(|_| Rating {
                provider: prov.into(),
                model: model.into(),
                engine: engine.into(),
                purpose: purpose.into(),
                topics: vec![],
                consult_when: Some(now),
                useful: "yes".into(),
            })
            .collect()
    }

    #[test]
    fn model_lab_covers_the_roster_families() {
        for (id, lab) in [
            ("grok-4.7", "xai"),
            ("muse-spark-1.3-contributor", "meta"),
            ("muse-wonder-1.0", "meta"),
            ("muse-ember-1.1", "meta"),
            ("deepseek-v4.1-flash-1017", "deepseek"),
            ("qwen4-max", "alibaba"),
            ("kimi-code/k3.1-pro", "moonshot"),
            ("kimi-code/kimi-for-coding", "moonshot"),
            ("k3.1-pro", "moonshot"),
            ("glm-5.3-flash", "zhipu"),
            ("mimo-v2.6-pro", "xiaomi"),
            ("gemini-3.8-flash-high", "google"),
            ("gpt-6.2-astra", "openai"),
            ("o3", "openai"),
            ("o4-mini", "openai"),
            ("claude-opus-5-5", "anthropic"),
            ("opus", "anthropic"),
            ("dola-seed-2-0-pro", "bytedance"),
            ("seed-oss", "bytedance"),
            // an OpenRouter-style id resolves by its last segment
            ("x-ai/grok-5", "xai"),
            ("google/gemini-4", "google"),
        ] {
            assert_eq!(model_lab(id), lab, "{id}");
        }
        assert_eq!(model_lab("orca-1"), "");
        // no singleton warning for a roster family any more
        let members = vec![
            member(1, "grok", "grok-4.7", "run"),
            member(2, "meta", "muse-spark-1.3-contributor", "run"),
        ];
        let res = select_panel_routing(&input(&members, 2, "purpose", "framing", "n", &[]));
        assert!(
            !res.warnings.iter().any(|w| w.contains("no lab known")),
            "{:?}",
            res.warnings
        );
    }

    // The 2026-11-20 panel (roster order, no ratings): glm-5.3, glm-5.3-flash, mimo - the second
    // GLM is kept out, the next lab takes its seat.
    #[test]
    fn two_glm_entries_never_sit_in_one_panel() {
        let members = vec![
            endpoint_member(1, "ZAI-claude", "glm-5.3"),
            endpoint_member(2, "ZAI-claude", "glm-5.3-flash"),
            endpoint_member(3, "mimo-claude", "mimo-v2.6-pro"),
            member(4, "gemini", "gemini-3.8-flash-high", "run"),
        ];
        let res = select_panel_routing(&input(&members, 3, "purpose", "framing", "n", &[]));
        assert_eq!(res.routing.mode, "roster");
        let picked: Vec<i64> = res.picked.iter().map(|p| p.position).collect();
        assert_eq!(picked, vec![1, 3, 4]);
        let m2 = res.members.iter().find(|m| m.position == 2).unwrap();
        assert_eq!(m2.state, "not-picked");
        assert_eq!(m2.reason, "lab zhipu already seated by #1");
        assert!(is_lab_seated_reason(&m2.reason));
        // the reserve never holds a seated lab
        assert!(res.reserve.iter().all(|m| m.position != 2));
        // the record says so, for the replay
        let ext = res.routing.ext.expect("seating recorded");
        assert_eq!(ext["c3"]["seating"]["labs"], "one-per-lab");
        // routed (with ratings), over many seeds: never two zhipu seats
        let ratings = ratings_on("ZAI-claude", "glm-5.3-flash", "claude", "framing");
        let mut flash_seats = [0usize; 2];
        for n in 1..=200 {
            let nonce = n.to_string();
            let mut inp = input(&members, 3, "purpose", "framing", &nonce, &[]);
            inp.ratings = &ratings;
            let res = select_panel_routing(&inp);
            assert_eq!(res.routing.mode, "routed");
            let labs: Vec<&str> = res.picked.iter().map(|p| p.lab.as_str()).collect();
            assert_eq!(
                labs.iter().filter(|l| **l == "zhipu").count(),
                1,
                "nonce {n}: {labs:?}"
            );
            // (0.2.23) the lab's seat is drawn between the two entries, the better-rated flash
            // more often
            for p in [1, 2] {
                flash_seats[p - 1] += res.picked.iter().filter(|x| x.position == p as i64).count();
            }
        }
        assert!(
            flash_seats[0] > 0 && flash_seats[1] > flash_seats[0],
            "{flash_seats:?}"
        );
    }

    // Qwen and DeepSeek behind ONE label are two labs: both seatable.
    #[test]
    fn qwen_and_deepseek_behind_one_label_are_two_labs() {
        let members = vec![
            endpoint_member(1, "alibaba-claude", "qwen4-max"),
            endpoint_member(2, "alibaba-claude", "deepseek-v4.1-flash-1017"),
            endpoint_member(3, "byteplus-claude", "deepseek-v4-1-flash"),
        ];
        let res = select_panel_routing(&input(&members, 3, "-PanelSize", "framing", "n", &[]));
        let picked: Vec<(i64, &str)> = res
            .picked
            .iter()
            .map(|p| (p.position, p.lab.as_str()))
            .collect();
        assert_eq!(picked, vec![(1, "alibaba"), (2, "deepseek")]);
        // the second deepseek (another label) is kept out, and the size says why
        let m3 = res.members.iter().find(|m| m.position == 3).unwrap();
        assert_eq!(m3.reason, "lab deepseek already seated by #2");
        assert!(res
            .warnings
            .iter()
            .any(|w| w.contains("one seat per lab leaves 2")));
    }

    // --require naming two entries of one lab: both seated, with a warning; -PanelAll seats every
    // entry and warns once; the bare default keeps the plugin's draw.
    #[test]
    fn require_two_of_one_lab_seats_both_with_a_warning() {
        let members = vec![
            member(1, "ZAI", "glm-5.3", "run"),
            member(2, "ZAI", "glm-5.3-flash", "run"),
            member(3, "ZAI", "glm-5.2", "run"),
            member(4, "gemini", "gemini-3", "run"),
        ];
        let res = select_panel_routing(&input(&members, 3, "purpose", "framing", "n", &[1, 2]));
        let picked: Vec<(i64, &str)> = res
            .picked
            .iter()
            .map(|p| (p.position, p.rule.as_str()))
            .collect();
        assert_eq!(
            picked,
            vec![(1, "required"), (2, "required"), (4, "roster")]
        );
        assert_eq!(
            res.members.iter().find(|m| m.position == 3).unwrap().reason,
            "lab zhipu already seated by #1"
        );
        let w: Vec<&String> = res
            .warnings
            .iter()
            .filter(|w| w.starts_with("required reviewers #1, #2 share lab zhipu"))
            .collect();
        assert_eq!(w.len(), 1, "{:?}", res.warnings);

        let all = select_panel_routing(&input(&members, 0, "-PanelAll", "framing", "n", &[]));
        assert_eq!(all.picked.len(), 4);
        let w: Vec<&String> = all
            .warnings
            .iter()
            .filter(|w| w.starts_with("--panel-all seats every eligible entry"))
            .collect();
        assert_eq!(w.len(), 1, "{:?}", all.warnings);
        assert!(w[0].contains("lab zhipu holds 3 (#1, #2, #3)"), "{}", w[0]);
        assert!(
            all.routing.ext.is_none(),
            "-PanelAll keeps the plugin's record"
        );

        // the routed bare default (one reviewer) draws over every entry as before: across seeds
        // both GLM entries can be the pick (one-per-lab would always take the first)
        let two = vec![
            member(1, "ZAI", "glm-5.3", "run"),
            member(2, "ZAI", "glm-5.3-flash", "run"),
        ];
        let mut ratings = ratings_for("ZAI", "glm-5.3", "framing");
        ratings.extend(ratings_for("ZAI", "glm-5.3-flash", "framing"));
        let mut seen: Vec<i64> = Vec::new();
        for n in 1..=60 {
            let nonce = n.to_string();
            let mut inp = input(&two, 1, "bare-default", "framing", &nonce, &[]);
            inp.ratings = &ratings;
            let res = select_panel_routing(&inp);
            assert_eq!(res.routing.mode, "routed");
            // the plugin's draw: no seating rules recorded (R4: the draw's unrounded values are)
            let ext = res.routing.ext.as_ref().expect("the unrounded draw values");
            assert!(ext["c3"].get("seating").is_none(), "{ext}");
            assert!(ext["c3"]["draw"].is_array(), "{ext}");
            let p = res.picked[0].position;
            if !seen.contains(&p) {
                seen.push(p);
            }
        }
        seen.sort_unstable();
        assert_eq!(seen, vec![1, 2]);
    }

    // The upper tier: on a weighty purpose a panel of two or more seats holds a `panel: weighty`
    // entry when one is eligible - not on a light purpose, not when the panel has one seat.
    #[test]
    fn a_weighty_purpose_seats_the_upper_tier() {
        let members = vec![
            member(1, "ZAI", "glm-5.3", "run"),
            member(2, "mimo", "mimo-v2.6-pro", "run"),
            member(3, "gemini", "gemini-3", "run"),
            weighty(member(4, "kimi", "kimi-for-coding", "run")),
        ];
        // roster order (no ratings): the tier entry takes the first seat
        let res = select_panel_routing(&input(&members, 3, "purpose", "framing", "n", &[]));
        let picked: Vec<(i64, &str)> = res
            .picked
            .iter()
            .map(|p| (p.position, p.rule.as_str()))
            .collect();
        assert_eq!(picked, vec![(4, "tier"), (1, "roster"), (2, "roster")]);
        assert_eq!(
            res.routing.ext.as_ref().unwrap()["c3"]["seating"]["tier"],
            serde_json::json!([4])
        );
        // routed: the well-rated three would win, yet every panel holds the tier entry
        let mut ratings = ratings_for("ZAI", "glm-5.3", "framing");
        ratings.extend(ratings_for("mimo", "mimo-v2.6-pro", "framing"));
        ratings.extend(ratings_for("gemini", "gemini-3", "framing"));
        for n in 1..=100 {
            let nonce = n.to_string();
            let mut inp = input(&members, 3, "purpose", "framing", &nonce, &[]);
            inp.ratings = &ratings;
            let res = select_panel_routing(&inp);
            assert_eq!(res.routing.mode, "routed");
            assert!(res.picked.iter().any(|p| p.position == 4), "nonce {n}");
        }
        // a light purpose (the weighty gate is passed here only to prove the purpose decides): no
        // tier seat; a one-seat panel: none either
        let res = select_panel_routing(&input(&members, 3, "purpose", "diff-review", "n", &[]));
        assert!(res.picked.iter().all(|p| p.rule != "tier"));
        assert!(res.routing.ext.is_none());
        let res = select_panel_routing(&input(&members, 1, "-PanelSize", "framing", "n", &[]));
        assert_eq!(res.picked.len(), 1);
        assert_eq!(res.picked[0].position, 1);
    }

    // A routed record carrying the seating rules replays identically (`c3 router replay`).
    #[test]
    fn a_one_per_lab_record_replays_identically() {
        let members = vec![
            member(1, "ZAI", "glm-5.3", "run"),
            weighty(member(2, "ZAI", "glm-5.3-flash", "run")),
            member(3, "mimo", "mimo-v2.6-pro", "run"),
            member(4, "gemini", "gemini-3", "run"),
            weighty(member(5, "kimi", "kimi-for-coding", "run")),
        ];
        let mut ratings = ratings_for("ZAI", "glm-5.3", "framing");
        ratings.extend(ratings_for("gemini", "gemini-3", "framing"));
        for n in 1..=40 {
            let nonce = n.to_string();
            for order in ["routed", "roster"] {
                let mut inp = input(&members, 3, "purpose", "framing", &nonce, &[]);
                inp.ratings = &ratings;
                inp.order = order;
                let res = select_panel_routing(&inp);
                let v = crate::panel::run::routing_value(&res.routing);
                let rec: c3_core::ledger::PanelRouting = serde_json::from_value(v).unwrap();
                assert!(
                    crate::router::replay::replay_record(&rec).is_none(),
                    "nonce {n} {order}: {:?}",
                    crate::router::replay::replay_record(&rec)
                );
            }
        }
    }

    fn acceptor(mut m: MemberInput) -> MemberInput {
        m.entry.acceptor = true;
        m
    }

    // (0.2.23) The acceptor seat of a lab with two acceptors is drawn between them, and the record of
    // such a panel replays to the one that sat.
    #[test]
    fn a_drawn_acceptor_seat_replays() {
        let members = vec![
            acceptor(member(1, "gemini", "gemini-4-neon-high", "run")),
            acceptor(member(2, "gemini", "gemini-4-carbon-high", "run")),
            acceptor(member(3, "mimo", "mimo-v2.6-pro", "run")),
            member(4, "ZAI", "glm-5.3", "run"),
        ];
        let ratings = ratings_for("ZAI", "glm-5.3", "acceptance");
        let mut sat = [0usize; 2];
        for n in 1..=100 {
            let nonce = n.to_string();
            let mut inp = input(&members, 3, "purpose", "acceptance", &nonce, &[]);
            inp.ratings = &ratings;
            let res = select_panel_routing(&inp);
            let google: Vec<i64> = res
                .picked
                .iter()
                .map(|p| p.position)
                .filter(|p| *p < 3)
                .collect();
            assert_eq!(google.len(), 1, "nonce {n}");
            sat[google[0] as usize - 1] += 1;
            let v = crate::panel::run::routing_value(&res.routing);
            assert_eq!(v["ext"]["c3"]["seating"]["tier_kind"], "acceptor");
            assert_eq!(v["ext"]["c3"]["seating"]["lab_model"], "draw");
            let rec: c3_core::ledger::PanelRouting = serde_json::from_value(v).unwrap();
            assert_eq!(
                crate::router::replay::replay_record(&rec),
                None,
                "nonce {n}"
            );
        }
        assert!(sat[0] > 20 && sat[1] > 20, "{sat:?}");
    }

    // (0.2.19) A standing purpose seats the acceptors first - every seat they can fill after the
    // pins, one per lab - and the ordinary draw fills the rest; the seats say what they are.
    #[test]
    fn a_standing_purpose_seats_the_acceptors_first() {
        let members = vec![
            member(1, "ZAI", "glm-5.3", "run"),
            acceptor(member(2, "mimo", "mimo-v2.6-pro", "run")),
            acceptor(member(3, "gemini", "gemini-3", "run")),
            weighty(member(4, "kimi", "kimi-for-coding", "run")),
        ];
        // roster order: the two acceptors, then the first ordinary entry (the weighty tier is
        // replaced, so #4 holds no owed seat)
        let res = select_panel_routing(&input(&members, 3, "purpose", "acceptance", "n", &[]));
        let picked: Vec<(i64, &str, &str)> = res
            .picked
            .iter()
            .map(|p| (p.position, p.rule.as_str(), p.reason.as_str()))
            .collect();
        assert_eq!(
            picked,
            vec![
                (2, "tier", "acceptor"),
                (3, "tier", "acceptor"),
                (1, "roster", "not an acceptor")
            ]
        );
        let seating = &res.routing.ext.as_ref().unwrap()["c3"]["seating"];
        assert_eq!(seating["tier"], serde_json::json!([2, 3]));
        assert_eq!(seating["tier_kind"], "acceptor");
        // routed: the well-rated ordinary entries would win, yet every panel holds both acceptors
        let mut ratings = ratings_for("ZAI", "glm-5.3", "acceptance");
        ratings.extend(ratings_for("kimi", "kimi-for-coding", "acceptance"));
        for n in 1..=100 {
            let nonce = n.to_string();
            let mut inp = input(&members, 3, "purpose", "acceptance", &nonce, &[]);
            inp.ratings = &ratings;
            let res = select_panel_routing(&inp);
            assert_eq!(res.routing.mode, "routed");
            let seated: Vec<i64> = res.picked.iter().map(|p| p.position).collect();
            assert!(
                seated.contains(&2) && seated.contains(&3),
                "nonce {n}: {seated:?}"
            );
            // the record replays identically
            let v = crate::panel::run::routing_value(&res.routing);
            let rec: c3_core::ledger::PanelRouting = serde_json::from_value(v).unwrap();
            assert!(
                crate::router::replay::replay_record(&rec).is_none(),
                "nonce {n}: {:?}",
                crate::router::replay::replay_record(&rec)
            );
        }
        // a one-seat panel: an acceptor holds it
        let res = select_panel_routing(&input(&members, 1, "-PanelSize", "acceptance", "n", &[]));
        assert_eq!(res.picked.len(), 1);
        assert_eq!(res.picked[0].position, 2);
        // a pin keeps its precedence: the required ordinary entry and one acceptor in two seats
        let res = select_panel_routing(&input(&members, 2, "-PanelSize", "acceptance", "n", &[4]));
        let seated: Vec<(i64, &str)> = res
            .picked
            .iter()
            .map(|p| (p.position, p.reason.as_str()))
            .collect();
        assert_eq!(seated, vec![(4, "not an acceptor"), (2, "acceptor")]);
        // (F03-5) the tier in force without a seat (the pin takes the only one) and no shared lab:
        // the record still names the acceptor tier, and it replays identically
        let two = vec![
            member(1, "ZAI", "glm-5.3", "run"),
            acceptor(member(2, "mimo", "mimo-v2.6-pro", "run")),
        ];
        let res = select_panel_routing(&input(&two, 1, "-PanelSize", "acceptance", "n", &[1]));
        let seated: Vec<i64> = res.picked.iter().map(|p| p.position).collect();
        assert_eq!(seated, vec![1]);
        let seating = &res.routing.ext.as_ref().unwrap()["c3"]["seating"];
        assert_eq!(seating["tier_kind"], "acceptor");
        assert_eq!(seating["tier"], serde_json::json!([2]));
        let v = crate::panel::run::routing_value(&res.routing);
        let rec: c3_core::ledger::PanelRouting = serde_json::from_value(v).unwrap();
        assert!(
            crate::router::replay::replay_record(&rec).is_none(),
            "{:?}",
            crate::router::replay::replay_record(&rec)
        );
        // not a standing purpose: the acceptor mark changes nothing
        let res = select_panel_routing(&input(&members, 3, "purpose", "framing", "n", &[]));
        assert!(res
            .picked
            .iter()
            .any(|p| p.position == 4 && p.rule == "tier"));
        assert!(res.picked.iter().all(|p| p.reason != "acceptor"));
    }

    // (0.2.19) Without the mark a standing purpose seats as before; acceptors of one lab hold one
    // seat; one of the coordinator's lab is kept out like any other member.
    #[test]
    fn the_acceptor_tier_needs_an_eligible_acceptor_and_keeps_one_seat_per_lab() {
        let plain = vec![
            member(1, "ZAI", "glm-5.3", "run"),
            member(2, "mimo", "mimo-v2.6-pro", "run"),
            weighty(member(3, "kimi", "kimi-for-coding", "run")),
        ];
        let res = select_panel_routing(&input(&plain, 2, "-PanelSize", "acceptance", "n", &[]));
        let picked: Vec<(i64, &str)> = res
            .picked
            .iter()
            .map(|p| (p.position, p.rule.as_str()))
            .collect();
        // the weighty tier, as before
        assert_eq!(picked, vec![(3, "tier"), (1, "roster")]);
        assert!(res.routing.ext.as_ref().unwrap()["c3"]["seating"]
            .get("tier_kind")
            .is_none());
        // two acceptors of one lab: one tier seat for the lab, the rest to the ordinary draw
        let same_lab = vec![
            acceptor(member(1, "ZAI", "glm-5.3", "run")),
            acceptor(member(2, "ZAI", "glm-5.3-flash", "run")),
            member(3, "mimo", "mimo-v2.6-pro", "run"),
        ];
        let res = select_panel_routing(&input(
            &same_lab,
            2,
            "-PanelSize",
            "core-contract",
            "n",
            &[],
        ));
        let picked: Vec<(i64, &str)> = res
            .picked
            .iter()
            .map(|p| (p.position, p.rule.as_str()))
            .collect();
        assert_eq!(picked, vec![(1, "tier"), (3, "roster")]);
        // the coordinator's lab (anthropic) is kept out before the seats are drawn: its acceptor
        // never takes an owed seat, the other acceptor does
        let mut members = vec![
            acceptor(member(1, "anthropic", "claude-opus-5-5", "run")),
            acceptor(member(2, "gemini", "gemini-3", "run")),
            member(3, "mimo", "mimo-v2.6-pro", "run"),
        ];
        assert!(apply_coordinator_lab_rule(
            &mut members,
            &"anthropic".into(),
            "",
            &[],
            "--require"
        )
        .is_some());
        let res = select_panel_routing(&input(&members, 2, "-PanelSize", "acceptance", "n", &[]));
        let picked: Vec<(i64, &str)> = res
            .picked
            .iter()
            .map(|p| (p.position, p.reason.as_str()))
            .collect();
        assert_eq!(picked, vec![(2, "acceptor"), (3, "not an acceptor")]);
        // a stand-in a --require names rejoins like an on-request entry
        let mut held = member(4, "kimi", "kimi-for-coding", "skipped");
        held.skip_kind = "standin".into();
        held.reason = "stand-in for #3; it runs when #3 is out (name it to run it now)".into();
        let members = vec![member(3, "mimo", "mimo-v2.6-pro", "run"), held];
        let res = select_panel_routing(&input(&members, 2, "-PanelSize", "checkpoint", "n", &[4]));
        assert!(
            res.picked.iter().any(|p| p.position == 4),
            "{:?}",
            res.picked
        );
    }

    #[test]
    fn framing_below_two_seats_warns_unless_explicit_size() {
        // One eligible member, purpose framing, size from purpose default => floor warning.
        let members = vec![member(1, "openai", "gpt-6", "run")];
        let res = select_panel_routing(&PanelRoutingInput {
            members: &members,
            size: 3,
            size_source: "purpose",
            order: "roster",
            ratings: &[],
            purpose: "framing",
            topics: &[],
            utc_now: Utc::now(),
            task: "task",
            brief_sha: "sha",
            nonce: "nonce",
            nonce_source: "date",
            required: &[],
        });
        assert!(res.warnings.iter().any(|w| w.starts_with("panel floor:")));
        // Explicit -PanelSize suppresses the floor warning.
        let res = select_panel_routing(&PanelRoutingInput {
            members: &members,
            size: 1,
            size_source: "-PanelSize",
            order: "roster",
            ratings: &[],
            purpose: "framing",
            topics: &[],
            utc_now: Utc::now(),
            task: "task",
            brief_sha: "sha",
            nonce: "nonce",
            nonce_source: "date",
            required: &[],
        });
        assert!(!res.warnings.iter().any(|w| w.starts_with("panel floor:")));
    }

    // ------------------------------------------------ (0.2.5 R4) labs, explain, tier, precision

    // (R4, F16-7 / F17-4) Every maker of the roster has a lab; a prefix counts only at a boundary;
    // a claude alias only as the whole id; a declared lab is case-folded.
    #[test]
    fn every_maker_has_a_lab_and_prefixes_match_at_a_boundary() {
        for (id, lab) in [
            ("minimax-m3", "minimax"),
            ("MiniMax-M2.5", "minimax"),
            ("meta-llama/llama-4-maverick", "meta"),
            ("llama-3.3-70b", "meta"),
            ("llama4", "meta"),
            ("minimax/minimax-m3", "minimax"),
            ("qwen3-coder", "alibaba"),
            ("glm_5", "zhipu"),
            ("kimi:k2", "moonshot"),
            ("claude-opus-4-8", "anthropic"),
            ("opus", "anthropic"),
            ("opus[1m]", "anthropic"),
            ("Sonnet", "anthropic"),
        ] {
            assert_eq!(model_lab(id), lab, "{id}");
        }
        for id in [
            "opus-custom",
            "opus2",
            "sonnet-mini",
            "fablelike",
            "seedream-3",
            "gptx",
            "glmish",
            "claudette",
            "minimaxer",
            "llamafile-x",
        ] {
            assert_eq!(model_lab(id), "", "{id}");
        }
        // the four entries of F16-7
        let lab = |lab: &str, model: &str| {
            member_lab(
                &RosterEntry {
                    lab: lab.into(),
                    ..entry(1, "p", model)
                },
                model,
                &format!("p :: {model}"),
            )
            .0
        };
        assert_ne!(lab("", "opus-custom"), lab("", "claude-opus-4-8"));
        assert_eq!(lab("OpenAI", "x-1"), lab("", "gpt-6.2-sol"));
        assert_eq!(lab(" OpenAI ", "x-1"), "openai");
        let mut ep = endpoint_member(1, "minimax-claude", "MiniMax-M2").entry;
        ep.endpoint.as_mut().unwrap().host_name = "api.minimax.io".into();
        assert_eq!(
            member_lab(&ep, "MiniMax-M2", "minimax-claude :: MiniMax-M2").0,
            lab("", "minimax-m2")
        );
        // (0.2.23) a foreign model on that plan is its maker's; a Claude name there is the host's own
        assert_eq!(
            member_lab(&ep, "DeepSeek-Flash", "minimax-claude :: DeepSeek-Flash").0,
            "deepseek"
        );
        assert_eq!(
            member_lab(&ep, "claude-opus-5-5", "minimax-claude :: claude-opus-5-5").0,
            "minimax"
        );
        // (F02-5 of release-0.2.23) the plugin goes by the host alone, and so does its compat run
        let lineage = "minimax-claude :: DeepSeek-Flash";
        assert_eq!(
            member_lab_in(&ep, "DeepSeek-Flash", lineage, true).0,
            "minimax"
        );
    }

    // (0.2.5 D3) A token names a lab by its vendor prefix (at a boundary) or by being a lab of the
    // table; anything else names none.
    #[test]
    fn a_token_names_a_lab_by_its_prefix_or_as_the_lab_itself() {
        assert_eq!(lab_named_by("kimi"), "moonshot");
        assert_eq!(lab_named_by("kimi-code"), "moonshot");
        assert_eq!(lab_named_by("Moonshot"), "moonshot");
        assert_eq!(lab_named_by("alibaba"), "alibaba");
        assert_eq!(lab_named_by("qwen"), "alibaba");
        assert_eq!(lab_named_by("supergrok"), "");
        assert_eq!(lab_named_by("zai"), "");
        assert_eq!(lab_named_by(""), "");
    }

    // (R4, F16-7) `lab_of_host` and the prefix table name the same lab for every host the function
    // knows: each of its labs has a prefix, and a model of that maker resolves to it.
    #[test]
    fn lab_of_host_and_the_prefix_table_agree() {
        for (host, model) in [
            ("api.openai.com", "gpt-6.2-sol"),
            ("chatgpt.com", "o4-mini"),
            ("api.z.ai", "glm-5.3"),
            ("open.bigmodel.cn", "glm-5.3-flash"),
            ("api.xiaomimimo.com", "mimo-v2.6-pro"),
            ("api.kimi.ai", "kimi-for-coding"),
            ("api.moonshot.ai", "kimi-k3"),
            ("api.minimax.io", "minimax-m3"),
            ("api.minimax.cn", "MiniMax-M2"),
        ] {
            let host_lab = c3_core::claude::lab_of_host(host);
            assert!(!host_lab.is_empty(), "{host}");
            assert!(
                LAB_VENDORS.iter().any(|(_, l)| *l == host_lab),
                "no prefix names lab {host_lab} ({host})"
            );
            assert_eq!(model_lab(model), host_lab, "{model} at {host}");
        }
    }

    // (R4, F16-8 / F17-3) On a weighty purpose, when every eligible weighty entry shares a lab with
    // a required (non-weighty) entry, no tier seat is drawn - the one-lab rule holds - and the plan
    // says so: the purpose, the lab and the entries kept out.
    #[test]
    fn a_missed_upper_tier_is_warned_about() {
        let members = vec![
            member(1, "kimi", "kimi-for-coding", "run"),
            weighty(member(2, "kimi-claude", "kimi-k3", "run")),
            member(3, "gemini", "gemini-3", "run"),
        ];
        for order in ["roster", "routed"] {
            let mut inp = input(&members, 2, "purpose", "acceptance", "n", &[1]);
            inp.order = order;
            let ratings = ratings_for("gemini", "gemini-3", "acceptance");
            inp.ratings = &ratings;
            let res = select_panel_routing(&inp);
            let picked: Vec<i64> = res.picked.iter().map(|p| p.position).collect();
            assert!(
                !picked.contains(&2),
                "{order}: the one-lab rule was relaxed: {picked:?}"
            );
            assert!(picked.contains(&1));
            let w: Vec<&String> = res
                .warnings
                .iter()
                .filter(|w| w.starts_with("upper tier missed:"))
                .collect();
            assert_eq!(w.len(), 1, "{order}: {:?}", res.warnings);
            assert!(w[0].contains("purpose acceptance"), "{}", w[0]);
            assert!(w[0].contains("lab moonshot is held by #1"), "{}", w[0]);
            assert!(w[0].contains("#2 kimi-claude :: kimi-k3"), "{}", w[0]);
        }
        // a weighty entry of a free lab is seated: no warning; a required weighty entry: none
        let free = vec![
            member(1, "kimi", "kimi-for-coding", "run"),
            weighty(member(2, "gemini", "gemini-3", "run")),
        ];
        let res = select_panel_routing(&input(&free, 2, "purpose", "acceptance", "n", &[1]));
        assert!(res.picked.iter().any(|p| p.position == 2));
        assert!(!res
            .warnings
            .iter()
            .any(|w| w.starts_with("upper tier missed:")));
        let res = select_panel_routing(&input(&members, 2, "purpose", "acceptance", "n", &[2]));
        assert!(!res
            .warnings
            .iter()
            .any(|w| w.starts_with("upper tier missed:")));
        // a light purpose owes no tier seat
        let res = select_panel_routing(&input(&members, 2, "purpose", "diff-review", "n", &[1]));
        assert!(!res
            .warnings
            .iter()
            .any(|w| w.starts_with("upper tier missed:")));
    }

    // (0.2.5 D1, F30-2) The required entries fill every seat of a weighty purpose's panel while an
    // eligible weighty entry of another lab exists: no tier seat could be drawn, and the plan says
    // so ("the required entries fill all N seats"), naming the weighty entry kept out - in either
    // order.
    #[test]
    fn a_missed_upper_tier_is_warned_about_when_the_pins_fill_the_panel() {
        let members = vec![
            member(1, "kimi", "kimi-for-coding", "run"),
            member(2, "gemini", "gemini-3", "run"),
            weighty(member(3, "ZAI", "glm-5.3", "run")),
        ];
        for order in ["roster", "routed"] {
            let mut inp = input(&members, 2, "purpose", "acceptance", "n", &[1, 2]);
            inp.order = order;
            let res = select_panel_routing(&inp);
            let picked: Vec<i64> = res.picked.iter().map(|p| p.position).collect();
            assert_eq!(picked, vec![1, 2], "{order}");
            let w: Vec<&String> = res
                .warnings
                .iter()
                .filter(|w| w.starts_with("upper tier missed:"))
                .collect();
            assert_eq!(w.len(), 1, "{order}: {:?}", res.warnings);
            assert!(
                w[0].starts_with("upper tier missed: the required entries fill all 2 seats"),
                "{}",
                w[0]
            );
            assert!(w[0].contains("purpose acceptance"), "{}", w[0]);
            assert!(w[0].contains("#3 ZAI :: glm-5.3"), "{}", w[0]);
        }
        // room beside the pins: the weighty entry takes the tier seat, no warning
        let res = select_panel_routing(&input(&members, 3, "purpose", "acceptance", "n", &[1, 2]));
        assert!(res.picked.iter().any(|p| p.position == 3));
        assert!(!res
            .warnings
            .iter()
            .any(|w| w.starts_with("upper tier missed:")));
    }

    fn marks_of(members: &[MemberInput], purpose: &str, required: &[i64]) -> Vec<(i64, String)> {
        lab_seat_marks(
            &RouterContext::default(),
            &input(
                members,
                default_size(purpose),
                "purpose",
                purpose,
                "",
                required,
            ),
        )
        .marks
    }

    fn mark(marks: &[(i64, String)], position: i64) -> Option<String> {
        marks
            .iter()
            .find(|(p, _)| *p == position)
            .map(|(_, m)| m.clone())
    }

    // (R4, F16-6 / F17-2) `c3 router explain` judges a lab's seat with the panel's own eligibility:
    // an unavailable entry is no lab pick (its available sibling is), a required entry holds its
    // lab's seat although a sibling weighs more, and the upper-tier entry holds it on a weighty
    // purpose when the seat is certain to go to its lab.
    #[test]
    fn explain_marks_follow_the_panels_eligibility() {
        // #3 (better rated) is unavailable: #2 represents zhipu, #3 says why it does not run
        let mut down = member(3, "ZAI", "glm-5.3-flash", "skipped");
        down.reason = "unavailable: no key".into();
        down.skip_kind = "unavailable".into();
        let members = vec![
            member(1, "mimo", "mimo-v2.6-pro", "run"),
            member(2, "ZAI", "glm-5.3", "run"),
            down,
            member(4, "ZAI", "glm-5.2", "run"),
        ];
        let marks = marks_of(&members, "diff-review", &[]);
        assert_eq!(
            mark(&marks, 3).as_deref(),
            Some("not eligible: unavailable: no key")
        );
        assert_eq!(mark(&marks, 2), None);
        assert_eq!(
            mark(&marks, 4).as_deref(),
            Some("lab zhipu: #2 takes its seat - one seat per lab")
        );
        assert_eq!(mark(&marks, 1), None);

        // a required zhipu entry lighter than its unpinned sibling (rated better) holds the seat
        let members = vec![
            member(1, "ZAI", "glm-5.2", "run"),
            member(2, "ZAI", "glm-5.3", "run"),
            member(3, "mimo", "mimo-v2.6-pro", "run"),
        ];
        let ratings = ratings_for("ZAI", "glm-5.3", "diff-review");
        let mut inp = input(&members, 2, "purpose", "diff-review", "", &[1]);
        inp.ratings = &ratings;
        let marks = lab_seat_marks(&RouterContext::default(), &inp).marks;
        assert_eq!(
            mark(&marks, 2).as_deref(),
            Some("lab zhipu: #1 takes its seat (required) - one seat per lab")
        );
        assert_eq!(mark(&marks, 1), None);
        // and the real panel agrees, over many seeds
        for n in 1..=40 {
            let nonce = n.to_string();
            let mut inp = input(&members, 2, "purpose", "diff-review", &nonce, &[1]);
            inp.ratings = &ratings;
            let res = select_panel_routing(&inp);
            assert!(!res.picked.iter().any(|p| p.position == 2), "nonce {n}");
        }

        // a weighty purpose: the only weighty entry's lab takes the upper-tier seat with it, its
        // better-rated sibling is marked
        let members = vec![
            member(1, "ZAI", "glm-5.3-flash", "run"),
            weighty(member(2, "ZAI", "glm-5.3", "run")),
            member(3, "mimo", "mimo-v2.6-pro", "run"),
        ];
        let ratings = ratings_for("ZAI", "glm-5.3-flash", "framing");
        let mut inp = input(&members, 3, "purpose", "framing", "", &[]);
        inp.ratings = &ratings;
        let marks = lab_seat_marks(&RouterContext::default(), &inp).marks;
        assert_eq!(
            mark(&marks, 1).as_deref(),
            Some("lab zhipu: #2 takes its seat (upper tier) - one seat per lab")
        );
        assert_eq!(mark(&marks, 2), None);
        for n in 1..=40 {
            let nonce = n.to_string();
            let mut inp = input(&members, 3, "purpose", "framing", &nonce, &[]);
            inp.ratings = &ratings;
            let res = select_panel_routing(&inp);
            assert!(res.picked.iter().any(|p| p.position == 2), "nonce {n}");
            assert!(!res.picked.iter().any(|p| p.position == 1), "nonce {n}");
        }

        // two labs with weighty entries: the routed draw decides which lab gets the tier seat
        let members = vec![
            member(1, "ZAI", "glm-5.3-flash", "run"),
            weighty(member(2, "ZAI", "glm-5.3", "run")),
            weighty(member(3, "gemini", "gemini-3", "run")),
            member(4, "ZAI", "glm-5.2", "run"),
        ];
        let ratings = ratings_for("ZAI", "glm-5.3-flash", "framing");
        let mut inp = input(&members, 3, "purpose", "framing", "", &[]);
        inp.ratings = &ratings;
        let marks = lab_seat_marks(&RouterContext::default(), &inp).marks;
        // (0.2.23) every zhipu entry carries the same mark: the drawn list of the lab's ordinary
        // seat, and the single tier entry that takes it when the upper-tier draw falls to the lab
        let want = "lab zhipu: its seat is drawn among #1 61 %, #2 19 %, #4 19 %; when the upper-tier draw falls to lab zhipu, #2 takes it";
        for p in [1, 2, 4] {
            assert_eq!(mark(&marks, p).as_deref(), Some(want), "#{p}");
        }
        assert_eq!(mark(&marks, 3), None);
        // and the panel never seats two zhipu entries
        for n in 1..=60 {
            let nonce = n.to_string();
            let mut inp = input(&members, 3, "purpose", "framing", &nonce, &[]);
            inp.ratings = &ratings;
            let res = select_panel_routing(&inp);
            let zhipu = res
                .picked
                .iter()
                .filter(|p| [1, 2, 4].contains(&p.position))
                .count();
            assert_eq!(zhipu, 1, "nonce {n}");
        }
    }

    // (0.2.23) Where a lab has several open entries the routed seat is drawn among them, and
    // `explain` says so on EVERY entry of the lab, the best one included, with the chances.
    #[test]
    fn explain_marks_name_the_drawn_entries_of_a_lab() {
        // no upper tier: two equally rated zhipu entries share the lab's seat
        let members = vec![
            member(1, "ZAI", "glm-5.3", "run"),
            member(2, "ZAI", "glm-5.3-flash", "run"),
            member(3, "mimo", "mimo-v2.6-pro", "run"),
        ];
        let mut ratings = ratings_for("ZAI", "glm-5.3", "diff-review");
        ratings.extend(ratings_for("ZAI", "glm-5.3-flash", "diff-review"));
        let mut inp = input(&members, 2, "purpose", "diff-review", "", &[]);
        inp.ratings = &ratings;
        let marks = lab_seat_marks(&RouterContext::default(), &inp);
        assert_eq!(marks.mode, "routed");
        for p in [1, 2] {
            assert_eq!(
                mark(&marks.marks, p).as_deref(),
                Some("lab zhipu: its seat is drawn among #1 50 %, #2 50 %"),
                "#{p}"
            );
        }
        assert_eq!(mark(&marks.marks, 3), None);

        // an upper-tier seat certain to go to one lab, with two tier entries in it: the tier seat
        // is drawn between them; the lab's other entry says the seat goes to the upper tier
        let members = vec![
            member(1, "ZAI", "glm-5.3-flash", "run"),
            weighty(member(2, "ZAI", "glm-5.3", "run")),
            weighty(member(3, "ZAI", "glm-5.2", "run")),
            member(4, "mimo", "mimo-v2.6-pro", "run"),
        ];
        let mut ratings = ratings_for("ZAI", "glm-5.3", "framing");
        ratings.extend(ratings_for("ZAI", "glm-5.2", "framing"));
        let mut inp = input(&members, 3, "purpose", "framing", "", &[]);
        inp.ratings = &ratings;
        let marks = lab_seat_marks(&RouterContext::default(), &inp).marks;
        for p in [2, 3] {
            assert_eq!(
                mark(&marks, p).as_deref(),
                Some("lab zhipu: its seat (upper tier) is drawn among #2 50 %, #3 50 %"),
                "#{p}"
            );
        }
        assert_eq!(
            mark(&marks, 1).as_deref(),
            Some(
                "lab zhipu: its seat goes to the upper tier (#2 50 %, #3 50 %) - one seat per lab"
            )
        );
        // the panel agrees: one of the two tier entries sits, each in some panels, never #1
        let mut sat = [0usize; 2];
        for n in 1..=80 {
            let nonce = n.to_string();
            let mut inp = input(&members, 3, "purpose", "framing", &nonce, &[]);
            inp.ratings = &ratings;
            let res = select_panel_routing(&inp);
            let ps: Vec<i64> = res.picked.iter().map(|p| p.position).collect();
            assert!(!ps.contains(&1), "nonce {n}: {ps:?}");
            assert_eq!(
                ps.iter().filter(|p| **p == 2 || **p == 3).count(),
                1,
                "nonce {n}: {ps:?}"
            );
            sat[ps.contains(&3) as usize] += 1;
        }
        assert!(sat[0] > 10 && sat[1] > 10, "{sat:?}");

        // roster order takes the first entry: the wording is the old one
        let mut inp = input(&members, 3, "purpose", "framing", "", &[]);
        inp.order = "roster";
        let marks = lab_seat_marks(&RouterContext::default(), &inp).marks;
        assert_eq!(
            mark(&marks, 1).as_deref(),
            Some("lab zhipu: #2 takes its seat (upper tier) - one seat per lab")
        );
        assert_eq!(
            mark(&marks, 3).as_deref(),
            Some("lab zhipu: #2 takes its seat (upper tier) - one seat per lab")
        );
        assert_eq!(mark(&marks, 2), None);
        // a pin holds its lab's seat, drawn or not
        let mut inp = input(&members, 3, "purpose", "framing", "", &[1]);
        inp.ratings = &ratings;
        let marks = lab_seat_marks(&RouterContext::default(), &inp).marks;
        for p in [2, 3] {
            assert_eq!(
                mark(&marks, p).as_deref(),
                Some("lab zhipu: #1 takes its seat (required) - one seat per lab"),
                "#{p}"
            );
        }
    }

    // (0.2.23) A new routed record says `lab_model: "draw"` and replays identically; a record
    // without the key was seated by the lab's best entry and replays under that rule; a seat
    // changed in a record is found either way.
    #[test]
    fn a_record_without_lab_model_replays_under_the_old_rule() {
        let members = vec![
            member(1, "ZAI", "glm-5.3", "run"),
            member(2, "ZAI", "glm-5.3-flash", "run"),
            member(3, "mimo", "mimo-v2.6-pro", "run"),
        ];
        // #2 is rated better: it is the lab's best entry, #1 the one the draw sometimes seats
        let ratings = ratings_for("ZAI", "glm-5.3-flash", "framing");
        let replay = |v: &serde_json::Value| {
            let rec: c3_core::ledger::PanelRouting = serde_json::from_value(v.clone()).unwrap();
            crate::router::replay::replay_record(&rec)
        };
        let set_zhipu_seat = |v: &mut serde_json::Value, position: i64| {
            for row in v["picked"].as_array_mut().unwrap() {
                if [1, 2].contains(&row["position"].as_i64().unwrap()) {
                    row["position"] = serde_json::json!(position);
                }
            }
        };
        let (mut drew_weaker, mut drew_best) = (0, 0);
        for n in 1..=60 {
            let nonce = n.to_string();
            let mut inp = input(&members, 2, "purpose", "framing", &nonce, &[]);
            inp.ratings = &ratings;
            let res = select_panel_routing(&inp);
            let v = crate::panel::run::routing_value(&res.routing);
            assert_eq!(v["ext"]["c3"]["seating"]["lab_model"], "draw", "nonce {n}");
            assert_eq!(replay(&v), None, "nonce {n}");
            let seated = res
                .picked
                .iter()
                .find(|p| [1, 2].contains(&p.position))
                .unwrap()
                .position;
            let mut old = v.clone();
            old["ext"]["c3"]["seating"]
                .as_object_mut()
                .unwrap()
                .remove("lab_model");
            if seated == 1 {
                drew_weaker += 1;
                // the old rule would have seated the best entry: this record no longer replays...
                assert!(replay(&old).is_some(), "nonce {n}");
                // ...and a new record whose seat was changed to the best entry is found
                let mut moved = v.clone();
                set_zhipu_seat(&mut moved, 2);
                assert!(replay(&moved).is_some(), "nonce {n}");
                // an old record of that panel (the best entry, no key) replays as it was
                set_zhipu_seat(&mut old, 2);
            } else {
                drew_best += 1;
                assert_eq!(replay(&old), None, "nonce {n}");
            }
            assert_eq!(replay(&old), None, "nonce {n}");
        }
        assert!(
            drew_weaker > 0 && drew_best > drew_weaker,
            "{drew_weaker} {drew_best}"
        );
        // roster order takes the first entry and carries no key
        let mut inp = input(&members, 2, "purpose", "framing", "n", &[]);
        inp.order = "roster";
        let res = select_panel_routing(&inp);
        let v = crate::panel::run::routing_value(&res.routing);
        assert!(v["ext"]["c3"]["seating"].get("lab_model").is_none());
        assert_eq!(replay(&v), None);
    }

    // (R4, F16-6) A routed record keeps its scores and multipliers rounded for display and carries
    // the draw's unrounded values when rounding changed them; a record rounding did not change stays
    // the plugin's.
    #[test]
    fn a_routed_record_carries_the_draws_full_precision() {
        let mut a = member(1, "ZAI", "glm-5.3", "run");
        a.budget_mult = 0.123456789;
        let members = vec![a, member(2, "mimo", "mimo-v2.6-pro", "run")];
        let mut ratings = ratings_for("ZAI", "glm-5.3", "diff-review");
        ratings.extend(ratings_for("mimo", "mimo-v2.6-pro", "diff-review"));
        let mut inp = input(&members, 2, "-PanelSize", "diff-review", "n", &[]);
        inp.ratings = &ratings;
        let res = select_panel_routing(&inp);
        assert_eq!(res.routing.mode, "routed");
        let seated = res.members.iter().find(|m| m.position == 1).unwrap();
        let draw = res.routing.ext.as_ref().expect("ext")["c3"]["draw"].clone();
        assert_eq!(draw[0]["position"], 1);
        assert_eq!(draw[0]["mult"].as_f64(), Some(seated.mult));
        assert_eq!(draw[0]["score"].as_f64(), Some(seated.score.score));
        assert_eq!(res.routing.eligible[0].mult, round(seated.mult, 4));
        assert!(res.routing.ext.as_ref().unwrap()["c3"]
            .get("seating")
            .is_none());
        // roster order weighs nothing: no draw block
        let res = select_panel_routing(&input(&members, 2, "-PanelSize", "diff-review", "n", &[]));
        assert_eq!(res.routing.mode, "roster");
        assert!(res.routing.ext.is_none());
    }
}

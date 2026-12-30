//! The roster as a tree, and the switch for a plan or a label (`c3 roster`, the MCP tool
//! `c3_roster`).
//!
//! The flat roster file stays the only store: the tree is computed from it, positions never change,
//! and what is off is the list `ext.c3.inactive` (an array of strings, which older builds read) with
//! date and reason in its sibling `ext.c3.inactive_meta`.
//!
//! The view reads files only - the roster, the engines' own sign-in files, what the last `c3
//! maintain` pass collected, the recorded consultations - and asks no network and no engine. A
//! source it cannot read is called unknown. It changes nothing: what it finds, the coordinator puts
//! into the roster or switches off.

use std::collections::BTreeMap;

use c3_core::credential::State;
use c3_core::roster::{OffMark, Roster, RosterEntry};
use serde_json::{json, Value};

use crate::panel::plan::{lab_named_by, member_lab, LabSource};
use crate::providers;

/// What a name on the inactive list means: a plan slug or a provider label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plan,
    Label,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Plan => "plan",
            Kind::Label => "label",
        }
    }
}

/// The lab name of entries whose maker C3 cannot tell.
const NO_LAB: &str = "unknown";
/// How many model ids of one source the text names before it only counts.
const MODELS_SHOWN: usize = 6;
/// The names of what is off take at most this many characters in a line.
const NAMES_CHARS: usize = 160;
/// The longest reason `c3 roster off` takes, in characters.
const WHY_MAX: usize = 200;

// ---------------------------------------------------------------------------------- the tree

/// How a route reaches its lab's model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    /// The lab's own CLI on the lab's own endpoint.
    Native,
    /// Any other route without a primary.
    Route,
    /// It names a primary (`ext.c3.stands_in_for`) and runs only while that one is out.
    Fallback,
}

impl Role {
    fn word(self) -> &'static str {
        match self {
            Role::Native => "native",
            Role::Route => "route",
            Role::Fallback => "fallback",
        }
    }
}

/// One entry as the tree shows it.
struct Leaf<'a> {
    entry: &'a RosterEntry,
    model: String,
    role: Role,
}

impl Leaf<'_> {
    fn name(&self) -> String {
        let model = if self.model.is_empty() {
            "(config model)"
        } else {
            &self.model
        };
        shown(&format!(
            "#{} {} :: {model} [{}]",
            self.entry.position, self.entry.provider, self.entry.engine
        ))
    }
}

/// The lab whose CLI `engine` is; `""` for `http`, which is nobody's.
pub(crate) fn engine_lab(engine: &str) -> &'static str {
    match engine {
        "" | "codex" => "openai",
        "agy" => "google",
        "muse" => "meta",
        "claude" => "anthropic",
        "grok" => "xai",
        "kimi" => "moonshot",
        "vibe" => "mistral",
        "mcode" => "minimax",
        "zcode" => "zhipu",
        "mimo" => "xiaomi",
        "qwen" => "alibaba",
        _ => "",
    }
}

/// The lab of an entry with its resolved model.
fn lab_of(e: &RosterEntry, model: &str) -> String {
    match member_lab(e, model, "") {
        (_, LabSource::Singleton) => NO_LAB.to_string(),
        (lab, _) => lab,
    }
}

fn role_of(e: &RosterEntry, lab: &str) -> Role {
    // codex reaches OpenAI itself only as its built-in provider; claude with an endpoint of its own
    // is that endpoint's route
    let own_endpoint = match e.engine.as_str() {
        "" | "codex" => e.provider == "openai",
        "claude" => e.auth != "endpoint",
        _ => true,
    };
    if e.stands_in_for.is_some() {
        Role::Fallback
    } else if own_endpoint && engine_lab(&e.engine) == lab {
        Role::Native
    } else {
        Role::Route
    }
}

/// Lab -> its entries, natives first, then the other routes, then the fallbacks, each in roster order.
fn tree<'a>(
    roster: &'a Roster,
    model_of: &dyn Fn(&RosterEntry) -> String,
) -> BTreeMap<String, Vec<Leaf<'a>>> {
    let mut labs: BTreeMap<String, Vec<Leaf>> = BTreeMap::new();
    for entry in &roster.entries {
        let model = model_of(entry);
        let lab = lab_of(entry, &model);
        let role = role_of(entry, &lab);
        labs.entry(lab)
            .or_default()
            .push(Leaf { entry, model, role });
    }
    for leaves in labs.values_mut() {
        leaves.sort_by_key(|l| (l.role, l.entry.position));
    }
    labs
}

/// A text safe on one line: a character that garbles it is shown as its escape.
pub(crate) fn shown(text: &str) -> String {
    text.chars()
        .map(|c| {
            if crate::unicode::garbles_a_line(c) {
                c.escape_unicode().to_string()
            } else {
                c.to_string()
            }
        })
        .collect()
}

/// One switched-off name with its kind, its record and how many entries it holds.
struct Off {
    item: String,
    kind: Kind,
    mark: OffMark,
    entries: usize,
}

/// The kind of a name on the list that no entry carries any more: what its record says, else a label.
fn kind_of_gone(roster: &Roster, item: &str) -> Kind {
    match roster.inactive_record(item) {
        Some(r) if r.plan.is_some() && r.label.is_none() => Kind::Plan,
        _ => Kind::Label,
    }
}

/// Everything that is off, in file order. A name no entry carries any more is listed too, with no
/// entries.
fn off_items(roster: &Roster) -> Vec<Off> {
    let mut out = Vec::new();
    for item in &roster.inactive {
        let (as_plan, as_label) = roster.off_as(item);
        let plans = roster.entries.iter().filter(|e| e.plan == *item).count();
        let labels = roster
            .entries
            .iter()
            .filter(|e| e.provider == *item)
            .count();
        let record = roster.inactive_record(item);
        let mut push = |kind: Kind, entries: usize| {
            let mark = record.and_then(|r| match kind {
                Kind::Plan => r.plan.clone(),
                Kind::Label => r.label.clone(),
            });
            out.push(Off {
                item: item.clone(),
                kind,
                mark: mark.unwrap_or_default(),
                entries,
            });
        };
        if as_plan && plans > 0 {
            push(Kind::Plan, plans);
        }
        if as_label && labels > 0 {
            push(Kind::Label, labels);
        }
        if plans == 0 && labels == 0 {
            push(kind_of_gone(roster, item), 0);
        }
    }
    out
}

/// ` OFF (plan byteplus since 2026-12-27: not renewed)`; `""` for an active entry.
fn off_text(e: &RosterEntry, off: &[Off]) -> String {
    if !e.inactive {
        return String::new();
    }
    let mut by: Vec<String> = off
        .iter()
        .filter(|o| match o.kind {
            Kind::Plan => o.item == e.plan,
            Kind::Label => o.item == e.provider,
        })
        .map(|o| {
            let mut s = format!("{} {}", o.kind.word(), shown(&o.item));
            if !o.mark.since.is_empty() {
                s.push_str(&format!(" since {}", shown(&o.mark.since)));
            }
            if !o.mark.why.is_empty() {
                s.push_str(&format!(": {}", shown(&o.mark.why)));
            }
            s
        })
        .collect();
    if e.unknown_engine || by.is_empty() {
        by.push("its engine is unknown to this c3".to_string());
    }
    format!(" OFF ({})", by.join("; "))
}

/// What the machine tells of an engine without starting it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OnMachine {
    NotInstalled,
    SignedIn,
    NotSignedIn,
    /// Installed; codex, claude, agy, mimo, qwen and (without a readable sign-in file) others tell their
    /// sign-in only when they are started.
    Installed,
    /// The launcher lookup itself failed.
    Unknown,
}

impl OnMachine {
    fn of(engine: &str) -> OnMachine {
        match providers::resolve_engine_launcher(engine, "") {
            Err(_) => OnMachine::Unknown,
            Ok(l) if l.as_deref().unwrap_or("").is_empty() => OnMachine::NotInstalled,
            Ok(_) => match providers::local_engine_sign_in(engine).state {
                State::Ok => OnMachine::SignedIn,
                State::Missing => OnMachine::NotSignedIn,
                State::Unknown => OnMachine::Installed,
            },
        }
    }

    fn word(self) -> &'static str {
        match self {
            OnMachine::NotInstalled => "not installed",
            OnMachine::SignedIn => "signed in",
            OnMachine::NotSignedIn => "not signed in",
            OnMachine::Installed => "installed, sign-in unknown",
            OnMachine::Unknown => "unknown",
        }
    }
}

/// The settings that decide when an entry is seated, and whom it stands in for.
fn marks(e: &RosterEntry, roster: &Roster) -> String {
    let mut m: Vec<String> = Vec::new();
    if !e.plan.is_empty() {
        m.push(format!("plan {}", shown(&e.plan)));
    }
    if e.acceptor {
        m.push("acceptor".into());
    }
    if e.reserve_percent > 0 {
        m.push(format!("reserve {} %", e.reserve_percent));
    }
    if e.on_request {
        m.push("on request".into());
    }
    if e.panel != "always" && !e.panel.is_empty() {
        m.push(shown(&e.panel));
    }
    if let Some(p) = e.stands_in_for {
        let released = roster
            .entries
            .iter()
            .any(|x| x.position == p && x.inactive && !e.inactive);
        m.push(if released {
            format!("stands in for #{p}, which is off")
        } else {
            format!("stands in for #{p}")
        });
    }
    if m.is_empty() {
        String::new()
    } else {
        format!("  {}", m.join(", "))
    }
}

/// `4 entries, 3 on, 1 off`.
fn counts(leaves: &[Leaf]) -> String {
    let off = leaves.iter().filter(|l| l.entry.inactive).count();
    let n = leaves.len();
    let mut s = format!("{n} entr{}", if n == 1 { "y" } else { "ies" });
    if off > 0 {
        s.push_str(&format!(", {} on, {off} off", n - off));
    }
    s
}

/// One line per lab: its active native routes by name and what the machine tells of their engine,
/// everything else by position.
fn lab_line(lab: &str, leaves: &[Leaf], machine: &dyn Fn(&str) -> OnMachine) -> String {
    let active = |role: Role| -> Vec<&Leaf> {
        leaves
            .iter()
            .filter(|l| l.role == role && !l.entry.inactive)
            .collect()
    };
    let positions = |ls: &[&Leaf]| -> String {
        ls.iter()
            .map(|l| format!("#{}", l.entry.position))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let native = active(Role::Native);
    let mut parts = vec![if native.is_empty() {
        "no native route on".to_string()
    } else {
        format!(
            "native {}",
            native
                .iter()
                .map(|l| format!("{} ({})", l.name(), machine(&l.entry.engine).word()))
                .collect::<Vec<_>>()
                .join(", ")
        )
    }];
    for (role, word) in [(Role::Route, "other"), (Role::Fallback, "fallback")] {
        let ls = active(role);
        if !ls.is_empty() {
            parts.push(format!("{word} {}", positions(&ls)));
        }
    }
    let off = leaves.iter().filter(|l| l.entry.inactive).count();
    if off > 0 {
        parts.push(format!("{off} off"));
    }
    format!("{}: {}", shown(lab), parts.join("; "))
}

/// As many of `names` as fit into [`NAMES_CHARS`], and how many more there are.
pub(crate) fn capped(names: &[String]) -> String {
    let mut text = String::new();
    let mut left = names.len();
    for name in names {
        if text.chars().count() + name.chars().count() + 2 > NAMES_CHARS {
            break;
        }
        if !text.is_empty() {
            text.push_str(", ");
        }
        text.push_str(name);
        left -= 1;
    }
    if left > 0 {
        let and = if text.is_empty() { "" } else { " and " };
        text.push_str(&format!("{and}{left} more"));
    }
    text
}

/// The one line of what is off; `None` when nothing is. `--json` has every name.
fn off_line(off: &[Off]) -> Option<String> {
    if off.is_empty() {
        return None;
    }
    let names: Vec<String> = off
        .iter()
        .map(|o| format!("{} {} ({})", o.kind.word(), shown(&o.item), o.entries))
        .collect();
    Some(format!(
        "off: {} - `c3 roster <lab>` says since when and why",
        capped(&names)
    ))
}

// ------------------------------------------------------------------------- what is not in it

/// What the machine knows and the roster does not (R5). Every list holds names for the coordinator to
/// act on; `unknown` says what could not be read.
#[derive(Debug, Default, PartialEq)]
struct Report {
    /// Engines installed and signed in that no entry uses.
    engines: Vec<String>,
    /// Engines installed that no entry uses, whose sign-in only the engine itself can tell.
    engines_unchecked: Vec<String>,
    /// When the model lists were read (the end of the last maintenance pass).
    lists_read: String,
    /// Per plan or label with a list: the ids no entry names.
    models: Vec<(String, Vec<String>)>,
    /// Plans (or labels) whose newest record says there is no access: kind, name, date, message.
    no_access: Vec<(Kind, String, String, String)>,
    unknown: Vec<String>,
}

/// Whether a recorded failure says in words that the plan gives no access or is not paid. A status
/// code alone, a timeout, a used-up quota window and a wrong key say nothing of the kind.
fn says_no_access(text: &str) -> bool {
    use std::sync::OnceLock;
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| {
        regex::Regex::new(
            r"(?i)payment required|insufficient (?:account )?balance|balance (?:is )?(?:spent|exhausted|insufficient|too low)|(?:no|not have|without) (?:an? )?(?:active |valid )?(?:access|subscription|plan)\b|(?:subscription|plan|membership) (?:has |is |was )?(?:expired|ended|cancell?ed|inactive|not active)|not subscribed|unpaid",
        )
        .expect("a valid pattern")
    })
    .is_match(text)
}

/// The engines without an entry. An entry that is off counts: somebody decided about it.
fn missing_engines(
    roster: &Roster,
    installed: &dyn Fn(&str) -> bool,
    sign_in: &dyn Fn(&str) -> State,
    report: &mut Report,
) {
    for engine in c3_core::lineage::ENGINE_NAMES {
        let used = roster
            .entries
            .iter()
            .any(|e| e.engine == *engine || (e.engine.is_empty() && *engine == "codex"));
        if used || !installed(engine) {
            continue;
        }
        match sign_in(engine) {
            State::Ok => report.engines.push(engine.to_string()),
            State::Unknown => report.engines_unchecked.push(engine.to_string()),
            State::Missing => {}
        }
    }
}

/// The ids a collected list declares and no entry of the same source names.
fn missing_models(
    roster: &Roster,
    collected: Result<(String, Vec<crate::maintain::models::SourceList>), String>,
    report: &mut Report,
) {
    use crate::maintain::{models::source_for, web::strip_vendor};
    let (read, sources) = match collected {
        Ok(c) => c,
        Err(why) => {
            report.unknown.push(format!("the plans' models ({why})"));
            return;
        }
    };
    report.lists_read = read.chars().take(10).collect();
    let named = |e: &RosterEntry| {
        if e.plan.is_empty() {
            e.provider.clone()
        } else {
            e.plan.clone()
        }
    };
    let mut seen: Vec<String> = Vec::new();
    let mut without: Vec<String> = Vec::new();
    for e in roster.active_entries() {
        let source = source_for(e);
        let list = source
            .as_ref()
            .and_then(|s| sources.iter().find(|l| l.source == *s));
        let (Some(source), Some(list)) = (source, list) else {
            if !without.contains(&named(e)) {
                without.push(named(e));
            }
            continue;
        };
        if seen.contains(&source) {
            continue;
        }
        let ids: Vec<String> = list
            .ids
            .iter()
            .filter(|id| {
                !roster.entries.iter().any(|x| {
                    source_for(x).as_ref() == Some(&source)
                        && strip_vendor(&x.model).eq_ignore_ascii_case(strip_vendor(id))
                })
            })
            .cloned()
            .collect();
        if !ids.is_empty() {
            report.models.push((named(e), ids));
        }
        seen.push(source);
    }
    if !without.is_empty() {
        report.unknown.push(format!(
            "the models of {} (c3 maintain has no list)",
            without.join(", ")
        ));
    }
}

/// The active plans (an entry without one: its label) whose newest deciding record is a failure that
/// says there is no access. A later usable reply on any route of the plan answers it.
fn without_access(
    roster: &Roster,
    fingerprint: &dyn Fn(&RosterEntry) -> String,
    consults: &[Value],
    report: &mut Report,
) {
    let mut routes: Vec<(Kind, String, Vec<String>)> = Vec::new();
    for e in roster.active_entries() {
        let (kind, name) = if e.plan.is_empty() {
            (Kind::Label, &e.provider)
        } else {
            (Kind::Plan, &e.plan)
        };
        let print = fingerprint(e);
        match routes.iter_mut().find(|r| r.0 == kind && r.1 == *name) {
            Some(r) => r.2.push(print),
            None => routes.push((kind, name.clone(), vec![print])),
        }
    }
    for (kind, name, prints) in routes {
        let newest = consults
            .iter()
            .filter(|c| {
                c["reviewer"]["provider_fingerprint"]
                    .as_str()
                    .is_some_and(|p| !p.is_empty() && prints.iter().any(|x| x == p))
            })
            .filter_map(|c| {
                let when = chrono::DateTime::parse_from_rfc3339(c["when"].as_str()?).ok()?;
                let failure = &c["provider_failure"];
                let text = format!(
                    "{} {}",
                    failure["code"].as_str().unwrap_or(""),
                    failure["message"].as_str().unwrap_or("")
                );
                let usable = c["bridge_outcome"]
                    .as_str()
                    .is_some_and(c3_core::health::is_usable_outcome);
                if usable {
                    Some((when, None))
                } else if says_no_access(&text) {
                    Some((when, Some(text.trim().to_string())))
                } else {
                    None
                }
            })
            .max_by_key(|(when, _)| *when);
        if let Some((when, Some(text))) = newest {
            report
                .no_access
                .push((kind, name, when.format("%Y-%m-%d").to_string(), text));
        }
    }
}

fn report_lines(r: &Report) -> Vec<String> {
    let mut out = Vec::new();
    if !r.engines.is_empty() {
        out.push(format!(
            "signed in, without an entry: {}",
            r.engines.join(", ")
        ));
    }
    if !r.engines_unchecked.is_empty() {
        out.push(format!(
            "installed, without an entry, sign-in unknown: {}",
            r.engines_unchecked.join(", ")
        ));
    }
    if !r.models.is_empty() {
        let per: Vec<String> = r
            .models
            .iter()
            .map(|(name, ids)| {
                let more = ids.len().saturating_sub(MODELS_SHOWN);
                let ids = ids[..ids.len() - more].join(", ");
                let mut s = format!("{}: {}", shown(name), shown(&ids));
                if more > 0 {
                    s.push_str(&format!(" and {more} more"));
                }
                s
            })
            .collect();
        out.push(format!(
            "models without an entry (lists of {}): {}",
            if r.lists_read.is_empty() {
                "an unknown date"
            } else {
                &r.lists_read
            },
            per.join("; ")
        ));
    }
    for (kind, name, when, text) in &r.no_access {
        out.push(format!(
            "{} {} answered on {when}: \"{}\" - whether it is over is yours to say; to switch it off: {}",
            kind.word(),
            shown(name),
            shown(&text.chars().take(100).collect::<String>()),
            off_command(*kind, name)
        ));
    }
    if !r.unknown.is_empty() {
        out.push(format!("unknown: {}", shown(&r.unknown.join("; "))));
    }
    out
}

/// The command that switches `name` off, the reason left to who runs it.
fn off_command(kind: Kind, name: &str) -> String {
    let plain = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    let name = if plain {
        name.to_string()
    } else {
        format!("\"{}\"", shown(name))
    };
    format!("c3 roster off --{} {name} --why \"<reason>\"", kind.word())
}

/// The machine-wide health file, unless it is there and cannot be read as JSON.
fn health_problem() -> Option<String> {
    let path = c3_core::health::machine_health_path(&providers::get_codex_home())?;
    match c3_core::run_fs::read_bounded(&path) {
        Ok(b) => serde_json::from_slice::<Value>(&b)
            .is_err()
            .then(|| format!("{} is not readable", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => Some(format!("{} could not be read ({e})", path.display())),
    }
}

// ----------------------------------------------------------------------------------- the view

/// What resolves an entry's model and route: files and the environment, nothing is started.
fn context(roster: &Roster) -> providers::Ctx {
    providers::Ctx::for_consult(
        providers::read_codex_config(&providers::get_codex_config_path()),
        Vec::new(),
        roster.clone(),
        providers::resolve_codex_launcher("").unwrap_or_default(),
        std::env::var("OPENAI_BASE_URL").unwrap_or_default(),
        chrono::Utc::now(),
    )
}

/// The text (or JSON) of `c3 roster [<lab>]`.
pub fn show(lab: Option<&str>, as_json: bool) -> Result<String, String> {
    let roster = providers::read_reviewer_roster()?;
    if !roster.exists {
        return Err(if roster.disabled {
            "the roster is disabled (CODEX_CONSULT_ROSTER=none)".to_string()
        } else {
            format!(
                "no roster at '{}' (the setup-providers skill writes one)",
                roster.path
            )
        });
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
    let collab = providers::resolve_collab_root(&providers::resolve_repo_root(&cwd), ".collab");
    let ctx = context(&roster);
    let labs = tree(&roster, &|e| ctx.identity_of(e).model);
    let off = off_items(&roster);
    let machine = OnMachine::of;
    let report = || {
        let mut r = Report::default();
        missing_engines(
            &roster,
            &|e| matches!(providers::resolve_engine_launcher(e, ""), Ok(Some(l)) if !l.is_empty()),
            // codex, claude, agy, mimo and qwen tell their sign-in only when they are started
            &|e| providers::local_engine_sign_in(e).state,
            &mut r,
        );
        missing_models(&roster, crate::maintain::collected_models(), &mut r);
        without_access(
            &roster,
            &|e| ctx.identity_of(e).fingerprint,
            &providers::read_all_task_consults_health(&collab),
            &mut r,
        );
        if let Some(why) = health_problem() {
            r.unknown.push(format!("the recorded failures ({why})"));
        }
        r
    };
    if let Some(wanted) = lab {
        let key = find_lab(&labs, wanted)?;
        let leaves = &labs[&key];
        if as_json {
            return Ok(
                json!({ "lab": key, "entries": entries_json(leaves, &off, &machine) }).to_string(),
            );
        }
        let mut lines = vec![format!("{}: {}", shown(&key), counts(leaves))];
        for l in leaves {
            lines.push(format!(
                "  {:<8} {}{}{}{}",
                l.role.word(),
                l.name(),
                if l.role == Role::Native {
                    format!(" ({})", machine(&l.entry.engine).word())
                } else {
                    String::new()
                },
                marks(l.entry, &roster),
                off_text(l.entry, &off)
            ));
        }
        return Ok(lines.join("\n"));
    }
    if as_json {
        return Ok(whole_json(&roster, &labs, &off, &machine, &report()).to_string());
    }
    let all: usize = roster.entries.len();
    let on = roster.active_entries().count();
    let mut lines = vec![format!(
        "roster {}: {all} entries of {} labs, {on} on, {} off",
        shown(&roster.path),
        labs.len(),
        all - on
    )];
    lines.extend(
        labs.iter()
            .map(|(lab, leaves)| lab_line(lab, leaves, &machine)),
    );
    lines.extend(off_line(&off));
    lines.extend(report_lines(&report()));
    lines.extend(
        roster
            .warnings
            .iter()
            .map(|w| format!("warning: {}", shown(w))),
    );
    Ok(lines.join("\n"))
}

/// The lab `wanted` names: its own name in any case, or a name of its models (`glm` for zhipu).
fn find_lab(labs: &BTreeMap<String, Vec<Leaf>>, wanted: &str) -> Result<String, String> {
    let w = wanted.trim().to_lowercase();
    for name in [w.clone(), lab_named_by(&w)] {
        if labs.contains_key(&name) {
            return Ok(name);
        }
    }
    Err(format!(
        "no lab '{}' in the roster (labs: {})",
        shown(wanted),
        labs.keys().cloned().collect::<Vec<_>>().join(", ")
    ))
}

fn entries_json(leaves: &[Leaf], off: &[Off], machine: &dyn Fn(&str) -> OnMachine) -> Value {
    leaves
        .iter()
        .map(|l| {
            let e = l.entry;
            json!({
                "position": e.position,
                "role": l.role.word(),
                "provider": e.provider,
                "model": l.model,
                "engine": e.engine,
                "plan": e.plan,
                "on": !e.inactive,
                "off_by": off_text(e, off).trim(),
                "native_engine": (l.role == Role::Native).then(|| machine(&e.engine).word()),
                "stands_in_for": e.stands_in_for,
                "acceptor": e.acceptor,
                "on_request": e.on_request,
                "reserve_percent": e.reserve_percent,
            })
        })
        .collect()
}

fn whole_json(
    roster: &Roster,
    labs: &BTreeMap<String, Vec<Leaf>>,
    off: &[Off],
    machine: &dyn Fn(&str) -> OnMachine,
    r: &Report,
) -> Value {
    json!({
        "roster": roster.path,
        "labs": labs
            .iter()
            .map(|(lab, leaves)| json!({ "lab": lab, "entries": entries_json(leaves, off, machine) }))
            .collect::<Vec<_>>(),
        "off": off
            .iter()
            .map(|o| json!({
                "item": o.item,
                "kind": o.kind.word(),
                "since": o.mark.since,
                "why": o.mark.why,
                "entries": o.entries,
            }))
            .collect::<Vec<_>>(),
        "report": {
            "engines_signed_in_without_entry": r.engines,
            "engines_installed_sign_in_unknown": r.engines_unchecked,
            "model_lists_read": r.lists_read,
            "models_without_entry": r.models
                .iter()
                .map(|(name, ids)| json!({ "plan": name, "models": ids }))
                .collect::<Vec<_>>(),
            "no_access": r.no_access
                .iter()
                .map(|(kind, name, when, text)| json!({
                    "kind": kind.word(),
                    "name": name,
                    "when": when,
                    "message": text,
                    "command": off_command(*kind, name),
                }))
                .collect::<Vec<_>>(),
            "unknown": r.unknown,
        },
        "warnings": roster.warnings,
    })
}

// --------------------------------------------------------------------------------- the switch

/// `c3 roster off` (`why` given) and `on` (`None`): edit the roster file and say what changed.
pub fn switch(item: &str, kind: Option<Kind>, why: Option<&str>) -> Result<String, String> {
    let why = match why {
        None => None,
        Some(w) => {
            let w = w.trim();
            if w.is_empty() {
                return Err("--why needs a reason".to_string());
            }
            if w.chars().count() > WHY_MAX || w.chars().any(crate::unicode::garbles_a_line) {
                return Err(format!(
                    "--why takes one line of at most {WHY_MAX} plain characters"
                ));
            }
            Some(w)
        }
    };
    let roster = providers::read_reviewer_roster()?;
    if !roster.exists {
        return Err("there is no roster to change".to_string());
    }
    // the edit is computed from this text, and only over this text is it written
    let basis = c3_core::run_fs::read_bounded_text(&roster.path)
        .map_err(|e| format!("could not read the roster ({e})"))?;
    let now = chrono::Local::now();
    let (updated, kind) = edit(
        &roster.path,
        &basis,
        item,
        kind,
        why,
        &now.format("%Y-%m-%d").to_string(),
    )?;
    let notice = crate::maintain::models::commit_roster(
        &roster.path,
        &basis,
        &updated,
        &format!("bak-roster-{}", now.format("%Y%m%d")),
        "change",
    )
    .map_err(|e| format!("{e} - look at `c3 roster` and run the command again"))?;
    let after = providers::roster_from_text(&roster.path, &updated)?;
    let held: Vec<String> = after
        .entries
        .iter()
        .filter(|e| match kind {
            Kind::Plan => e.plan == item,
            Kind::Label => e.provider == item,
        })
        .map(|e| {
            let still = why.is_none() && e.inactive;
            format!("#{}{}", e.position, if still { " (still off)" } else { "" })
        })
        .collect();
    let mut text = format!(
        "{} {} is {} now ({}); {} of {} entries are on",
        kind.word(),
        shown(item),
        if why.is_some() { "off" } else { "on" },
        if held.is_empty() {
            "no entry".to_string()
        } else {
            held.join(" ")
        },
        after.active_entries().count(),
        after.entries.len()
    );
    if let Some(n) = notice {
        text.push_str(&format!("\nATTENTION: {n}"));
    }
    Ok(text)
}

/// The roster text with `item` switched off (`why` given) or on, and the kind it was taken as. Only
/// `ext.c3.inactive` and `ext.c3.inactive_meta` change, every other byte stays; the result passes
/// every rule of the loader, or nothing is returned.
///
/// `on` after `off` gives the bytes back: a member that `off` had to add goes again when nothing is
/// left in it (`ext` and `c3` too) - also one that stood there empty before, and a
/// leftover record of an item that was not off is replaced by the new one. A list with plain strings of an older c3 stays, empty.
fn edit(
    path: &str,
    basis: &str,
    item: &str,
    kind: Option<Kind>,
    why: Option<&str>,
    today: &str,
) -> Result<(String, Kind), String> {
    let roster = providers::roster_from_text(path, basis)?;
    let is_plan = !item.is_empty() && roster.entries.iter().any(|e| e.plan == item);
    let is_label = roster.entries.iter().any(|e| e.provider == item);
    let listed = roster.is_item_inactive(item);
    let kind = match (kind, is_plan, is_label) {
        (None, true, true) => {
            return Err(format!(
                "'{}' is a plan and a label - say which with --plan or --label",
                shown(item)
            ))
        }
        (Some(Kind::Plan), true, _) | (None, true, false) => Kind::Plan,
        (Some(Kind::Label), _, true) | (None, false, true) => Kind::Label,
        // a name whose entries are gone can still be taken off the list
        (k, false, false) if listed && why.is_none() => {
            k.unwrap_or_else(|| kind_of_gone(&roster, item))
        }
        (k, _, _) => {
            return Err(format!(
                "no entry of the roster has the {} '{}'",
                k.map_or("plan or label", Kind::word),
                shown(item)
            ))
        }
    };
    let (off_plan, off_label) = roster.off_as(item);
    if why.is_none()
        && !(if kind == Kind::Plan {
            off_plan
        } else {
            off_label
        })
    {
        return Err(format!("{} '{}' is not off", kind.word(), shown(item)));
    }
    // the other kind of the same name keeps its state
    let other = match kind {
        Kind::Plan => (Kind::Label, is_label && off_label),
        Kind::Label => (Kind::Plan, is_plan && off_plan),
    };
    let stays = why.is_some() || other.1;

    let mut expected: Value =
        serde_json::from_str(basis).map_err(|_| "the roster does not parse".to_string())?;
    let c3 = &expected["ext"]["c3"];
    let mut list: Vec<Value> = c3["inactive"].as_array().cloned().unwrap_or_default();
    let is_item = |v: &Value| v.as_str().is_some_and(|s| s.trim() == item);
    if !stays {
        list.retain(|v| !is_item(v));
    } else if !list.iter().any(is_item) {
        list.push(json!(item));
    }
    let had_meta = c3.get("inactive_meta").cloned();
    let recorded = had_meta.as_ref().is_some_and(|m| m[item].is_object());
    let mut meta = match &had_meta {
        None => serde_json::Map::new(),
        Some(Value::Object(m)) => m.clone(),
        Some(_) => {
            return Err(
                "ext.c3.inactive_meta is not an object - correct or remove it by hand".to_string(),
            )
        }
    };
    let mut record = match meta.get(item) {
        Some(Value::Object(m)) if listed => m.clone(),
        _ => serde_json::Map::new(),
    };
    match why {
        Some(why) => {
            // a new reason for what is off already keeps the day it went off
            let since = record
                .get(kind.word())
                .and_then(|m| m["since"].as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(today)
                .to_string();
            record.insert(
                kind.word().to_string(),
                json!({ "since": since, "why": why }),
            );
        }
        None => {
            record.remove(kind.word());
        }
    }
    if other.1 {
        record
            .entry(other.0.word().to_string())
            .or_insert_with(|| json!({}));
    } else {
        record.remove(other.0.word());
    }
    if stays {
        meta.insert(item.to_string(), Value::Object(record));
    } else {
        meta.shift_remove(item);
    }

    let text = |v: &Value| serde_json::to_string(v).map_err(|e| e.to_string());
    use crate::maintain::models::{list_with, list_without, remove_json_member, set_json_member};
    let mut updated = basis.to_string();
    const LIST: [&str; 3] = ["ext", "c3", "inactive"];
    const META: [&str; 3] = ["ext", "c3", "inactive_meta"];
    if !stays && list.is_empty() && recorded {
        updated = remove_json_member(&updated, &LIST)?;
        prune(&mut expected, "inactive");
    } else if c3.get("inactive") != Some(&Value::Array(list.clone())) {
        updated = match crate::maintain::models::json_member_text(basis, &LIST) {
            Some(old) if stays => set_json_member(&updated, &LIST, &list_with(old, item)?)?,
            Some(old) => set_json_member(&updated, &LIST, &list_without(old, item)?)?,
            None => set_json_member(&updated, &LIST, &text(&json!(list))?)?,
        };
        expected["ext"]["c3"]["inactive"] = Value::Array(list);
    }
    if stays || !meta.is_empty() {
        let meta = Value::Object(meta);
        updated = set_json_member(&updated, &META, &text(&meta)?)?;
        expected["ext"]["c3"]["inactive_meta"] = meta;
    } else if had_meta.is_some() {
        updated = remove_json_member(&updated, &META)?;
        prune(&mut expected, "inactive_meta");
    }
    let after: Value = serde_json::from_str(&updated)
        .map_err(|_| "the edited roster does not parse; nothing written".to_string())?;
    if after != expected {
        return Err("the edit would change more than what is off; nothing written".to_string());
    }
    providers::roster_from_text(path, &updated)
        .map_err(|e| format!("the edited roster does not load ({e}); nothing written"))?;
    Ok((updated, kind))
}

/// `ext.c3.<key>` taken out of the parsed roster, with every object above it that is empty then - what
/// `remove_json_member` does to the text.
fn prune(roster: &mut Value, key: &str) {
    if let Some(c3) = roster["ext"]["c3"].as_object_mut() {
        c3.shift_remove(key);
    }
    if roster["ext"]["c3"] == json!({}) {
        if let Some(ext) = roster["ext"].as_object_mut() {
            ext.shift_remove("c3");
        }
    }
    if roster["ext"] == json!({}) {
        if let Some(top) = roster.as_object_mut() {
            top.shift_remove("ext");
        }
    }
}

// ----------------------------------------------------------------- the session start, the doctor

/// The session-start line of what is off, so that a model that starts anew knows that something was
/// there; `None` when nothing is off or the roster does not load (the first line says that).
pub fn hook_line() -> Option<String> {
    let roster = providers::read_reviewer_roster().ok()?;
    hook_text(&off_items(&roster))
}

fn hook_text(off: &[Off]) -> Option<String> {
    if off.is_empty() {
        return None;
    }
    let names: Vec<String> = off.iter().map(|o| shown(&o.item)).collect();
    Some(format!(
        "c3: {} switched off in the roster (c3 roster): {}",
        off.len(),
        capped(&names)
    ))
}

/// (`c3 doctor`) The active codex and claude entries that reach another lab's model under that lab's
/// bare name, so that a reader takes the route for the lab's own: `(position, label, engine)`. The
/// name is the operator's; C3 never changes it.
pub fn bare_labels() -> Vec<(usize, String, String)> {
    providers::read_reviewer_roster()
        .map(|r| {
            let ctx = context(&r);
            bare_labels_of(&r, &|e| ctx.identity_of(e).model)
        })
        .unwrap_or_default()
}

fn bare_labels_of(
    roster: &Roster,
    model_of: &dyn Fn(&RosterEntry) -> String,
) -> Vec<(usize, String, String)> {
    roster
        .active_entries()
        .filter(|e| matches!(e.engine.as_str(), "codex" | "claude"))
        .filter(|e| {
            let lab = lab_of(e, &model_of(e));
            let label = e.provider.trim().to_lowercase();
            // `zai` and `z.ai` are Zhipu's own trade name, which the model table does not hold
            let names_lab = match label.as_str() {
                "zai" | "z.ai" => "zhipu".to_string(),
                l if l.contains(['-', '_', '.', '/', ':', ' ']) => String::new(),
                l => lab_named_by(l),
            };
            lab != NO_LAB && lab != engine_lab(&e.engine) && names_lab == lab
        })
        .map(|e| (e.position, e.provider.clone(), e.engine.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROSTER: &str = r##"{
  "roster_version": 1,
  "reviewers": [
    {"provider": "openai",  "model": "gpt-6.2-sol", "plan": "chatgpt", "ext": {"reserve_percent": 15}},
    {"provider": "claude", "engine": "claude",   "model": "opus", "plan": "claude-max"},
    {"provider": "spare", "model": "gpt-6.2-sol", "plan": "spare-plan", "ext": {"c3": {"stands_in_for": "openai"}}},
    {"provider": "zcode", "engine": "zcode", "model": "glm-5.4", "plan": "zai"},
    {"provider": "zai", "model": "glm-5.3", "plan": "other"}
  ],
  "ext": {
    "note": "mine",
    "c3": {
      "inactive": ["claude-max"]
    }
  }
}
"##;

    fn off(
        text: &str,
        item: &str,
        kind: Option<Kind>,
        why: &str,
        day: &str,
    ) -> Result<String, String> {
        edit("r.json", text, item, kind, Some(why), day).map(|(t, _)| t)
    }
    fn on(text: &str, item: &str, kind: Option<Kind>) -> Result<String, String> {
        edit("r.json", text, item, kind, None, "2026-12-27").map(|(t, _)| t)
    }
    fn load(text: &str) -> Roster {
        providers::roster_from_text("r.json", text).unwrap()
    }
    fn inactive(text: &str) -> Vec<usize> {
        load(text)
            .entries
            .iter()
            .filter(|e| e.inactive)
            .map(|e| e.position)
            .collect()
    }

    #[test]
    fn off_and_on_change_two_keys_and_no_other_byte() {
        let o = off(ROSTER, "chatgpt", None, "not renewed", "2026-12-27").unwrap();
        assert_eq!(
            o,
            ROSTER.replace(
                r#"["claude-max"]"#,
                "[\"claude-max\",\"chatgpt\"],\n      \"inactive_meta\": {\"chatgpt\":{\"plan\":{\"since\":\"2026-12-27\",\"why\":\"not renewed\"}}}"
            )
        );
        assert_eq!(inactive(&o), [1, 2]);
        // a second `off` keeps the day and takes the new reason
        let again = off(&o, "chatgpt", None, "trial over", "2027-01-05").unwrap();
        assert_eq!(again, o.replace("not renewed", "trial over"));
        // `on` takes the item and its record away
        let back = on(&again, "chatgpt", None).unwrap();
        assert_eq!(back, ROSTER, "off then on gives the same bytes");
        assert_eq!(inactive(&back), [2]);
        // an item an older c3 wrote has no record: `on` works, and no record is made up for it
        let old = on(ROSTER, "claude-max", None).unwrap();
        assert_eq!(old, ROSTER.replace(r#"["claude-max"]"#, "[]"));
    }

    #[test]
    fn a_roster_without_ext_gets_one() {
        let o = off(
            r#"{"roster_version":1,"reviewers":[{"provider":"a","model":"m"}]}"#,
            "a",
            None,
            "w",
            "2026-12-27",
        )
        .unwrap();
        assert_eq!(
            o,
            r#"{"roster_version":1,"reviewers":[{"provider":"a","model":"m"}], "ext": {"c3": {"inactive": ["a"], "inactive_meta": {"a":{"label":{"since":"2026-12-27","why":"w"}}}}}}"#
        );
    }

    #[test]
    fn off_then_on_gives_the_same_bytes_in_any_layout() {
        let bare = "{\"roster_version\":1,\"reviewers\":[{\"provider\":\"aa\",\"model\":\"m\"},{\"provider\":\"bb\",\"model\":\"m\"}]";
        for rest in [
            "}",
            "\n}\n",
            ",\n  \"ext\": {\"note\": 1}\n}",
            ",\n  \"ext\": {\n    \"c3\": {\n      \"x\": 1\n    }\n  }\n}\n",
            ",\"ext\":{\"c3\":{\"inactive\":[\n  \"bb\"\n ]}}}",
            ",\"ext\":{\"c3\":{ \"inactive\" : [ \"bb\" , \"gone\" ] , \"x\" : 1 } } }",
        ] {
            let before = format!("{bare}{rest}");
            let o = off(&before, "aa", None, "w", "d").unwrap();
            assert!(load(&o).entries[0].inactive, "{o}");
            assert_eq!(on(&o, "aa", None).unwrap(), before);
        }
        // the first of the list, and the one between two others
        let list = |l: &str| format!("{bare},\"ext\":{{\"c3\":{{\"inactive\":{l}}}}}}}");
        assert_eq!(
            on(&list(r#"["aa", "bb"]"#), "aa", None).unwrap(),
            list(r#"["bb"]"#)
        );
        assert_eq!(
            on(&list(r#"["bb", "aa", "gone"]"#), "aa", None).unwrap(),
            list(r#"["bb", "gone"]"#)
        );
        // another record stays
        let two = off(
            &off(&format!("{bare}}}"), "aa", None, "w", "d").unwrap(),
            "bb",
            None,
            "w",
            "d",
        );
        let one = on(&two.unwrap(), "aa", None).unwrap();
        assert!(load(&one).inactive_record("bb").is_some() && !load(&one).entries[0].inactive);
    }

    #[test]
    fn a_name_without_entries_is_listed_as_what_its_record_says() {
        let gone = ROSTER.replace(
            r#""inactive": ["claude-max"]"#,
            r#""inactive": ["gone", "old"], "inactive_meta": {"gone": {"plan": {"since": "2026-12-01", "why": "w"}}}"#,
        );
        let line = off_line(&off_items(&load(&gone))).unwrap();
        assert!(
            line.starts_with("off: plan gone (0), label old (0) - "),
            "{line}"
        );
        assert!(on(&gone, "gone", None)
            .unwrap()
            .contains(r#""inactive": ["old"]"#));
    }

    #[test]
    fn an_entry_off_for_two_reasons_shows_both() {
        let r = load(
            r#"{"roster_version":1,"reviewers":[{"provider":"aa","model":"m"},
                {"provider":"new","engine":"newcli","model":"m","plan":"nn"}],
                "ext":{"c3":{"inactive":["nn"]}}}"#,
        );
        assert_eq!(
            off_text(&r.entries[1], &off_items(&r)),
            " OFF (plan nn; its engine is unknown to this c3)"
        );
    }

    #[test]
    fn nothing_garbles_a_line_of_the_view() {
        let mut r = load(ROSTER);
        r.entries[0].plan = "a\nb".into();
        r.entries[0].panel = "c\u{202e}d".into();
        let m = marks(&r.entries[0], &r);
        assert!(
            m.contains("plan a\\u{a}b") && m.contains("c\\u{202e}d"),
            "{m}"
        );
        let lines = report_lines(&Report {
            models: vec![("p".into(), vec!["x\ny".into(), "z\u{202e}".into()])],
            ..Default::default()
        });
        assert!(lines[0].ends_with("p: x\\u{a}y, z\\u{202e}"), "{lines:?}");
    }

    #[test]
    fn unknown_ambiguous_and_wrong_kinds_are_refused() {
        // `zai` is the plan of #4 and the label of #5
        for r in [
            off(ROSTER, "zai", None, "w", "d"),
            on(
                &off(ROSTER, "zai", Some(Kind::Plan), "w", "d").unwrap(),
                "zai",
                None,
            ),
        ] {
            assert!(r.unwrap_err().contains("say which with --plan or --label"));
        }
        for (item, kind, says) in [
            (
                "nobody",
                None,
                "no entry of the roster has the plan or label 'nobody'",
            ),
            (
                "spare",
                Some(Kind::Plan),
                "no entry of the roster has the plan 'spare'",
            ),
            (
                "chatgpt",
                Some(Kind::Label),
                "no entry of the roster has the label 'chatgpt'",
            ),
            ("", None, "no entry of the roster"),
        ] {
            let why = off(ROSTER, item, kind, "w", "d").unwrap_err();
            assert!(why.contains(says), "{why}");
        }
        assert!(on(ROSTER, "chatgpt", None)
            .unwrap_err()
            .contains("is not off"));
        // a name whose entries are gone is still taken off the list
        let gone = ROSTER.replace(r#"["claude-max"]"#, r#"["claude-max", "gone"]"#);
        assert_eq!(inactive(&on(&gone, "gone", None).unwrap()), [2]);
        // what C3 did not write is not overwritten
        let foreign = ROSTER.replace(r#""note": "mine","#, "").replace(
            r#""inactive": ["claude-max"]"#,
            r#""inactive": ["claude-max"], "inactive_meta": "mine""#,
        );
        assert!(off(&foreign, "chatgpt", None, "w", "d").is_err());
        let twice = ROSTER.replace(r#""note": "mine""#, r#""c3": {}"#);
        assert!(off(&twice, "chatgpt", None, "w", "d").is_err());
    }

    #[test]
    fn a_name_of_both_kinds_is_switched_one_at_a_time() {
        let plan = off(ROSTER, "zai", Some(Kind::Plan), "p", "d1").unwrap();
        assert_eq!(inactive(&plan), [2, 4]);
        assert!(on(&plan, "zai", Some(Kind::Label))
            .unwrap_err()
            .contains("label 'zai' is not off"));
        let both = off(&plan, "zai", Some(Kind::Label), "l", "d2").unwrap();
        assert_eq!(inactive(&both), [2, 4, 5]);
        let label = on(&both, "zai", Some(Kind::Plan)).unwrap();
        assert_eq!(inactive(&label), [2, 5]);
        assert_eq!(
            inactive(&on(&label, "zai", Some(Kind::Label)).unwrap()),
            [2]
        );
        // a plain string (an older c3) hides both; taking one away leaves the other off
        let old = ROSTER.replace("claude-max\"]", "zai\"]");
        assert_eq!(inactive(&old), [4, 5]);
        assert_eq!(inactive(&on(&old, "zai", Some(Kind::Label)).unwrap()), [4]);
        assert_eq!(
            inactive(&off(&old, "zai", Some(Kind::Plan), "w", "d").unwrap()),
            [4, 5]
        );
    }

    /// A new engine without its lab here would show its native entry as another route.
    #[test]
    fn every_engine_with_a_cli_has_its_lab() {
        for e in c3_core::lineage::ENGINE_NAMES {
            assert!(!engine_lab(e).is_empty(), "{e}");
        }
        let r = load(
            r#"{"roster_version":1,"reviewers":[
                {"provider":"alibaba","engine":"claude","model":"qwen4-max","auth":"endpoint",
                 "endpoint":{"base_url":"https://token-plan.ap-southeast-1.maas.aliyuncs.com/x","env_key":"ALIBABA_API_KEY"}},
                {"provider":"qwen","engine":"qwen","model":"qwen4-max"}
            ]}"#,
        );
        let labs = tree(&r, &|e| e.model.clone());
        assert_eq!(
            lab_line("alibaba", &labs["alibaba"], &|_| OnMachine::Installed),
            "alibaba: native #2 qwen :: qwen4-max [qwen] (installed, sign-in unknown); other #1"
        );
    }

    #[test]
    fn the_tree_names_natives_routes_and_fallbacks_and_what_is_off() {
        let text = off(ROSTER, "chatgpt", None, "not renewed", "2026-12-27").unwrap();
        let r = load(&text);
        let labs = tree(&r, &|e| e.model.clone());
        let names: Vec<&String> = labs.keys().collect();
        assert_eq!(names, ["anthropic", "openai", "zhipu"]);
        let line = |l: &str| lab_line(l, &labs[l], &|_| OnMachine::SignedIn);
        assert_eq!(
            line("openai"),
            "openai: no native route on; fallback #3; 1 off"
        );
        assert_eq!(
            line("zhipu"),
            "zhipu: native #4 zcode :: glm-5.4 [zcode] (signed in); other #5"
        );
        let off = off_items(&r);
        assert_eq!(
            off_line(&off).unwrap(),
            "off: plan claude-max (1), plan chatgpt (1) - `c3 roster <lab>` says since when and why"
        );
        assert_eq!(
            off_text(&r.entries[0], &off),
            " OFF (plan chatgpt since 2026-12-27: not renewed)"
        );
        assert_eq!(
            marks(&r.entries[2], &r),
            "  plan spare-plan, stands in for #1, which is off"
        );
        assert_eq!(find_lab(&labs, "GLM").unwrap(), "zhipu");
        assert!(find_lab(&labs, "xai")
            .unwrap_err()
            .contains("labs: anthropic, openai, zhipu"));
        assert_eq!(off_line(&[]), None);
    }

    #[test]
    fn the_session_start_line_is_short_whatever_is_off() {
        assert_eq!(hook_text(&[]), None);
        let item = |name: String| Off {
            item: name,
            kind: Kind::Label,
            mark: OffMark::default(),
            entries: 1,
        };
        assert_eq!(
            hook_text(&[item("byteplus".into()), item("a\nb".into())]).unwrap(),
            "c3: 2 switched off in the roster (c3 roster): byteplus, a\\u{a}b"
        );
        let many: Vec<Off> = (0..60).map(|i| item(format!("provider-{i}"))).collect();
        let l = hook_text(&many).unwrap();
        assert!(l.chars().count() < crate::hook::MAX_LINE_CHARS, "{l}");
        assert!(
            l.starts_with("c3: 60 switched off") && l.ends_with(" more"),
            "{l}"
        );
        let l = off_line(&many).unwrap();
        assert!(
            l.chars().count() < 300 && l.contains(" more - `c3 roster"),
            "{l}"
        );
        let huge = hook_text(&[item("x".repeat(5000))]).unwrap();
        assert_eq!(huge, "c3: 1 switched off in the roster (c3 roster): 1 more");
    }

    #[test]
    fn engines_and_models_without_an_entry_are_reported_and_the_rest_is_unknown() {
        use crate::maintain::models::SourceList;
        let r = load(
            r#"{"roster_version":1,"reviewers":[
                {"provider":"grok","engine":"grok","model":"grok-4.7","plan":"supergrok"},
                {"provider":"kimi","engine":"kimi","model":"k3.1"},
                {"provider":"agy","engine":"agy","model":"gemini-4-pro"}
            ],"ext":{"c3":{"inactive":["agy"]}}}"#,
        );
        let mut got = Report::default();
        missing_engines(
            &r,
            &|e| e != "muse",
            &|e| match e {
                "vibe" => State::Ok,
                "zcode" => State::Missing,
                _ => State::Unknown,
            },
            &mut got,
        );
        assert_eq!(got.engines, ["vibe"], "agy is off, but it has an entry");
        assert_eq!(
            got.engines_unchecked,
            ["codex", "claude", "mcode", "mimo", "qwen"]
        );

        let list = |source: &str, ids: &[&str]| SourceList {
            source: source.into(),
            ids: ids.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        };
        let lists = vec![
            list("grok", &["GROK-4.7", "grok-5"]),
            list("agy", &["gemini-5"]),
            list("web:https://openrouter.ai/api/v1/models", &["xai/grok-9"]),
        ];
        missing_models(&r, Ok(("2026-12-26T03:00:00Z".into(), lists)), &mut got);
        assert_eq!(
            got.models,
            [("supergrok".to_string(), vec!["grok-5".to_string()])],
            "a plan that is off and a public catalog give nothing"
        );
        assert_eq!(
            got.unknown,
            ["the models of kimi (c3 maintain has no list)"]
        );
        assert_eq!(
            report_lines(&got),
            [
                "signed in, without an entry: vibe",
                "installed, without an entry, sign-in unknown: codex, claude, mcode, mimo, qwen",
                "models without an entry (lists of 2026-12-26): supergrok: grok-5",
                "unknown: the models of kimi (c3 maintain has no list)",
            ]
        );
        let mut unread = Report::default();
        missing_models(&r, Err("state.json is not readable".into()), &mut unread);
        assert_eq!(
            unread.unknown,
            ["the plans' models (state.json is not readable)"]
        );
        assert!(unread.models.is_empty());
    }

    #[test]
    fn a_plan_whose_last_word_is_no_access_comes_with_the_command() {
        let r = load(
            r#"{"roster_version":1,"reviewers":[
                {"provider":"a","model":"m","plan":"paid"},
                {"provider":"b","model":"m","plan":"paid"},
                {"provider":"c","model":"m","plan":"ended"},
                {"provider":"d","model":"m"},
                {"provider":"e","model":"m","plan":"quota"}
            ]}"#,
        );
        let failed = |route: &str, when: &str, code: &str, message: &str| {
            json!({
                "when": when, "bridge_outcome": "failed: provider error",
                "reviewer": {"provider_fingerprint": route},
                "provider_failure": {"code": code, "message": message}
            })
        };
        let usable = |route: &str, when: &str| {
            json!({
                "when": when, "bridge_outcome": "usable reply",
                "reviewer": {"provider_fingerprint": route}
            })
        };
        let consults = [
            // answered later by the other route of the plan
            failed("a", "2026-12-20T10:00:00+01:00", "402", "Payment required"),
            usable("b", "2026-12-21T10:00:00+01:00"),
            usable("c", "2026-12-01T10:00:00+01:00"),
            failed(
                "c",
                "2026-12-20T10:00:00+01:00",
                "403",
                "Your subscription has expired",
            ),
            // a later failure of another kind says nothing about access
            failed("c", "2026-12-22T10:00:00+01:00", "", "connection reset"),
            failed(
                "d",
                "2026-12-20T10:00:00+01:00",
                "",
                "no active subscription",
            ),
            failed(
                "e",
                "2026-12-20T10:00:00+01:00",
                "429",
                "usage limit reached, resets in 2 h",
            ),
        ];
        let mut got = Report::default();
        without_access(&r, &|e| e.provider.clone(), &consults, &mut got);
        let lines = report_lines(&got);
        assert_eq!(
            lines,
            [
                "plan ended answered on 2026-12-20: \"403 Your subscription has expired\" - whether it is over is yours to say; to switch it off: c3 roster off --plan ended --why \"<reason>\"",
                "label d answered on 2026-12-20: \"no active subscription\" - whether it is over is yours to say; to switch it off: c3 roster off --label d --why \"<reason>\"",
            ]
        );
        for words in [
            "402 Payment Required",
            "insufficient balance",
            "Your credit balance is too low",
            "You do not have access",
            "no access",
        ] {
            assert!(says_no_access(words), "{words}");
        }
        for words in [
            "401",
            "401 Unauthorized: invalid api key",
            "402",
            "403 Forbidden",
            "429 Too Many Requests",
            "429 usage limit reached, resets in 2 h",
            "timeout after 600 s",
            "no reply within the plan's window",
        ] {
            assert!(!says_no_access(words), "{words}");
        }
    }

    #[test]
    fn only_a_foreign_route_under_the_bare_lab_name_is_a_bare_label() {
        let r = load(
            r#"{"roster_version":1,"reviewers":[
                {"provider":"openai","model":"gpt-6.2-sol"},
                {"provider":"ZAI","model":"glm-5.3"},
                {"provider":"zai-codex","model":"glm-5.4"},
                {"provider":"deepseek","engine":"claude","model":"deepseek-v4-1-flash","auth":"endpoint","plan":"ds",
                 "endpoint":{"base_url":"https://api.deepseek.com/anthropic","env_key":"DS_KEY"}},
                {"provider":"mimo","model":"mimo-v2.6-pro"},
                {"provider":"kimi","engine":"kimi","model":"k3.1"},
                {"provider":"kilo","model":"glm-5.4"}
            ],"ext":{"c3":{"inactive":["mimo"]}}}"#,
        );
        let got: Vec<usize> = bare_labels_of(&r, &|e| e.model.clone())
            .iter()
            .map(|b| b.0)
            .collect();
        assert_eq!(got, [2, 4]);
        // an entry without a model is judged by the model it resolves to
        let r = load(r#"{"roster_version":1,"reviewers":[{"provider":"deepseek"}]}"#);
        assert!(bare_labels_of(&r, &|e| e.model.clone()).is_empty());
        assert_eq!(bare_labels_of(&r, &|_| "deepseek-v5".into()).len(), 1);
    }
}

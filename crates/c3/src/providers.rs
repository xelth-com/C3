//! `c3 providers`: list the Codex model providers (and the roster's non-codex engine
//! labels) and whether each is usable right now. A faithful port of
//! `codex-providers.ps1`, driving the pure formats in `c3-core` and adding the
//! runtime side: launcher discovery, `codex login status` / `agy models`, muse
//! `auth.json`, the task ledgers, the consult clock and the roster path.
//!
//! It honours the same environment as the PowerShell original: `CODEX_HOME`,
//! `CODEX_CONSULT_EXE` (`--codex-exe` wins), `CODEX_CONSULT_ROSTER`,
//! `CODEX_CONSULT_AGY_EXE` / `CODEX_CONSULT_MUSE_EXE` (`--engine-exe` wins),
//! `OPENAI_BASE_URL`, `CODEX_CONSULT_NOW` (test clock) and
//! `CODEX_CONSULT_TEST_LOGIN_TIMEOUT`. It never prints, logs or stores a credential
//! value, and it writes nothing.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use chrono::{DateTime, FixedOffset, Local, Utc};
use serde_json::{json, Value};

use c3_core::availability::{
    convert_to_availability_record, endpoint_groups, format_availability_line, format_roster_skips,
    AvailabilityInput, AvailabilityRecord,
};
use c3_core::config::{
    self, config_not_found, config_unreadable, provider_endpoint, provider_names,
    provider_set_problem, provider_table, scan_config_text, CodexConfig, Table,
};
use c3_core::credential::{CredentialResult, State};
use c3_core::effort::{caps, Models};
use c3_core::health::{endpoint_health, format_offset_iso, EndpointHealth};
use c3_core::lineage::{
    engine_spec, format_reviewer_lineage, install_launchers, launcher_names,
    resolve_reviewer_identity, ReviewerIdentity,
};
use c3_core::plan::{plan_quota, plan_quota_verdict, plan_routes, PlanQuota};
use c3_core::roster::{roster_refusal, validate_roster, Roster, RosterEntry};
use c3_core::verdict::{verdict_pre_credential, verdict_with_credential, PreflightVerdict};

/// The `c3 providers` options (parsed by the CLI).
#[derive(Debug, Clone, Default)]
pub struct Options {
    pub provider: String,
    pub collab_dir: String,
    pub json: bool,
    pub codex_exe: String,
    pub engine_exe: String,
    pub no_network: bool,
    pub short: bool,
}

/// Run `c3 providers`; returns the process exit code.
pub fn run(opts: Options) -> i32 {
    match run_inner(&opts) {
        Ok(code) => code,
        Err(msg) => {
            println!("codex-providers: {msg}");
            1
        }
    }
}

// A verdict attached to a row, in row order (the -Short line without a roster).
struct RowVerdict {
    verdict: PreflightVerdict,
    block: String,
    engine: String,
}

enum EffortModels {
    Any,
    List(Vec<String>),
    None,
}

struct Row {
    name: String,
    engine: String,
    kind: String,
    endpoint: String,
    wire_api: String,
    table: String,
    credentials: String,
    effort_vocabulary: String,
    effort_models: EffortModels,
    schema_transport: String,
    last_limit: Option<Value>,
    last_failure: Option<Value>,
    roster_position: Option<i64>,
    roster_positions: Vec<i64>,
    roster_selected: bool,
    verdict: String,
    health_source: String,
    /// (wave 8 = plugin wave 30) the endpoint's newest observed quota windows: `{text, primary,
    /// secondary, observed_at, source (recorded | rollout)}`, `None` when none was observed.
    quota: Option<Value>,
}

/// (wave 8 = plugin wave 30) A row's `quota` object from the endpoint health's window.
fn quota_json(health: Option<&c3_core::health::EndpointHealth>) -> Option<Value> {
    let h = health?;
    let w = h.window.as_ref()?;
    Some(json!({
        "text": h.window_text,
        "primary": w.quota["primary"].clone(),
        "secondary": w.quota["secondary"].clone(),
        "observed_at": c3_core::health::format_offset_iso(c3_core::quota::to_local(w.observed_at)),
        "source": w.source,
    }))
}

pub(crate) struct Ctx {
    config: CodexConfig,
    consults: Vec<Value>,
    pub(crate) roster: Roster,
    launcher: String,
    openai_base_url: String,
    utc_now: DateTime<Utc>,
    pub(crate) no_network: bool,
    login_cache: RefCell<HashMap<String, CredentialResult>>,
    engine_launchers: RefCell<HashMap<String, String>>,
    /// (wave 1b, E5) `Get-PlanQuota` per plan for this context's roster, consults and clock.
    plan_cache: RefCell<HashMap<String, PlanQuota>>,
    /// (0.2.16) The coordinator's lab ([`crate::panel::plan::coordinator_lab`]): the roster walk
    /// (the standing partner, `c3 providers`' "would select") does not seat a reviewer of it on its
    /// own. An empty lab (the default, and every test context) switches the rule off. (coordinator
    /// model) With the coordinator's model, when known: a senior family of the lab may sit on a
    /// weighty purpose ([`crate::panel::plan::CoordinatorLab::keeps_out`]).
    pub(crate) coordinator_lab: crate::panel::plan::CoordinatorLab,
    /// (0.2.16) The live windows (and the last failed read's class) per budget group, read once
    /// per context ([`Ctx::budget_verdict`]).
    budget_cache: RefCell<HashMap<String, (Vec<crate::budget::BudgetWindow>, String)>>,
}

/// Everything [`run_inner`] computes before it prints, so both the printing path and
/// [`short_line`] (the `c3 hook` reuse) can share one computation without a network call.
struct Prepared {
    ctx: Ctx,
    rows: Vec<Row>,
    where_: String,
    clock: DateTime<FixedOffset>,
    health_source: String,
    walk: Option<Walk>,
    availability_records: Vec<AvailabilityRecord>,
    availability_line: String,
    /// The plans whose long window resets within a day mostly unused
    /// ([`crate::budget::unspent_plans`]); empty with `--provider` and without a roster.
    unspent: Vec<String>,
    /// The line of this session's roster ([`crate::roster_session`]); `None` without one.
    session_line: Option<String>,
    /// (roster balance) The concentration warning line when one reviewer carried more than half of
    /// this repository's recent consultations; `None` otherwise.
    concentration: Option<String>,
    /// (A1) Per reviewer, this repository's reply outcomes over the concentration window: usable /
    /// failed with a reply / failed without a reply.
    reply_outcomes: Vec<ReplyOutcomes>,
}

fn prepare(opts: &Options) -> Result<Prepared, String> {
    let launcher = resolve_codex_launcher(&opts.codex_exe)?;
    let config_path = get_codex_config_path();
    let config = read_codex_config(&config_path);
    let where_ = if !config_path.is_empty() {
        config_path.clone()
    } else {
        "(no Codex home)".to_string()
    };
    let file_reason = if config.exists && !config.ok {
        config.reason.clone()
    } else {
        String::new()
    };

    let mut names: Vec<String> = vec!["openai".to_string()];
    for n in provider_names(&config) {
        if n != "openai" {
            names.push(n);
        }
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let repo_root = resolve_repo_root(&cwd);
    let collab_root = resolve_collab_root(&repo_root, &opts.collab_dir);
    // (wave 6) the header counts THIS repository's consultations (`codex-providers.ps1`:
    // `Read-AllTaskConsults`); the machine-wide health records join them only for the verdicts
    let mut consults = read_all_task_consults(&collab_root);
    let repo_consult_count = consults.len();
    consults.extend(machine_health_consults());
    let clock = get_consult_clock_peek()?;
    let utc_now = clock.with_timezone(&Utc);

    let (roster, session_line) = crate::roster_session::for_display(read_reviewer_roster()?);

    let mut engine_launchers: HashMap<String, String> = HashMap::new();
    if !opts.engine_exe.is_empty() {
        let engine = resolve_engine_exe_binding(&roster, &opts.provider)?;
        let l = resolve_engine_launcher(&engine, &opts.engine_exe)?.unwrap_or_default();
        engine_launchers.insert(engine, l);
    }

    // The provider labels of the other engines: one row each, in roster order. (ext.c3.inactive)
    // an inactive engine entry's label is hidden - `active_entries` drops it.
    let mut engine_labels: Vec<(String, String)> = Vec::new();
    for e in roster.active_entries() {
        if e.engine == "codex" {
            continue;
        }
        if !engine_labels.iter().any(|(n, _)| *n == e.provider) {
            engine_labels.push((e.provider.clone(), e.engine.clone()));
        }
    }
    // (ext.c3.inactive) hide the codex-config provider rows named by an inactive item (a plan slug
    // or label the operator listed); the roster-entry rows are already gone via `active_entries`.
    // (a name that is off only as a plan stays, as long as an active entry carries it as its label),
    // and those that reach an endpoint whose plan is off
    names.retain(|n| {
        roster.active_entries().any(|e| e.provider == *n)
            || off_in_roster(&roster, &config, n, "codex").is_none()
    });

    if !opts.provider.is_empty() {
        let mut known: Vec<String> = names.clone();
        known.extend(engine_labels.iter().map(|(n, _)| n.clone()));
        if !known.contains(&opts.provider) {
            return Err(format!(
                "no provider '{}' in {where_} (providers: {}).",
                opts.provider,
                known.join(", ")
            ));
        }
        let keep = names.contains(&opts.provider)
            && !engine_labels.iter().any(|(n, _)| *n == opts.provider);
        names = if keep {
            vec![opts.provider.clone()]
        } else {
            vec![]
        };
        engine_labels = roster
            .entries
            .iter()
            .find(|e| e.engine != "codex" && e.provider == opts.provider)
            .map(|e| vec![(e.provider.clone(), e.engine.clone())])
            .unwrap_or_default();
    }
    if opts.short && !opts.provider.is_empty() {
        return Err("-Short summarizes every reviewer of the roster; drop -Provider (or drop -Short for one provider's row).".into());
    }

    let ledger_count = count_task_ledgers(&collab_root);
    let consult_count = repo_consult_count;
    let health_source = format!(
        "{} ({} task ledger{}, {} consultation{})",
        collab_root.display(),
        ledger_count,
        if ledger_count != 1 { "s" } else { "" },
        consult_count,
        if consult_count != 1 { "s" } else { "" }
    );

    // (0.2.16) "would select" follows the coordinator-lab rule of the bare consult walk
    let coordinator_lab = providers_coordinator_lab(&roster);
    let ctx = Ctx {
        config,
        consults,
        roster,
        launcher,
        openai_base_url: std::env::var("OPENAI_BASE_URL").unwrap_or_default(),
        utc_now,
        // (0.2.16, F06-1) a reviewer or worker child reads what is cached and asks nobody: as if
        // `--no-network` was given (the child MCP server's `c3_providers` forces the same)
        no_network: opts.no_network || crate::budget::in_reading_child(),
        login_cache: RefCell::new(HashMap::new()),
        engine_launchers: RefCell::new(engine_launchers),
        plan_cache: RefCell::new(HashMap::new()),
        coordinator_lab,
        budget_cache: RefCell::new(HashMap::new()),
    };

    // The single-run walk ("would select") and every entry's availability.
    let walk = if ctx.roster.exists {
        Some(ctx.select_roster_reviewer())
    } else {
        None
    };
    let avail_records = if ctx.roster.exists {
        Some(ctx.roster_availability())
    } else {
        None
    };

    // ---- provider (codex) rows
    let mut rows: Vec<Row> = Vec::new();
    let mut row_verdicts: Vec<RowVerdict> = Vec::new();
    for name in &names {
        let (row, rv) = ctx.build_codex_row(name, &where_, &file_reason, &walk, &health_source);
        rows.push(row);
        row_verdicts.push(rv);
    }

    // ---- engine rows
    for (label, engine) in &engine_labels {
        let (row, rv) = ctx.build_engine_row(label, engine, &walk, &health_source);
        rows.push(row);
        row_verdicts.push(rv);
    }

    // ---- availability line
    let (availability_records, noun, suffix): (Vec<AvailabilityRecord>, &str, &str) =
        if let Some(recs) = &avail_records {
            (recs.clone(), "reviewers", "")
        } else {
            let mut recs = Vec::new();
            for (i, rv) in row_verdicts.iter().enumerate() {
                recs.push(convert_to_availability_record(&AvailabilityInput {
                    position: (i + 1) as i64,
                    provider: &rows[i].name,
                    model: "",
                    engine: &rv.engine,
                    group: i,
                    verdict: Some(&rv.verdict),
                    block: &rv.block,
                    now_utc: ctx.utc_now,
                }));
            }
            (recs, "providers", " (no reviewer roster)")
        };
    let availability_line =
        format_availability_line(&availability_records, noun, "codex-consult: ", suffix);

    let unspent = if ctx.roster.exists && opts.provider.is_empty() {
        ctx.unspent_plans()
    } else {
        Vec::new()
    };

    // (roster balance) THIS repository's recent consultation concentration (the first
    // `repo_consult_count` consults are this repo's, before the machine-health records were folded
    // in for the verdicts): a nudge when one reviewer carried more than half of them.
    let concentration = concentration_warning(
        &concentration_pairs(&ctx.consults[..repo_consult_count]),
        utc_now,
    )
    .map(|c| c.line());
    // (A1) the same ledger window, per reviewer: how many replies were usable, how many failed with
    // a reply preserved (a bridge false negative is visible here) and how many produced none.
    let kept = KeptReplyFiles::read(&collab_root);
    let reply_outcomes = reply_outcomes(
        &ctx.consults[..repo_consult_count],
        utc_now,
        &|c: &Value, rel: &str| kept.present(c, rel),
    );

    Ok(Prepared {
        ctx,
        rows,
        where_,
        clock,
        health_source,
        walk,
        availability_records,
        availability_line,
        unspent,
        session_line,
        concentration,
        reply_outcomes,
    })
}

/// (0.2.16) An available verdict's label with `notes` added inside its parenthesis, as the codex
/// `low quota` note is (`available (signed in; low quota: ...)`); another label is left alone.
fn label_with_notes(label: &str, notes: &str) -> String {
    if let Some(inner) = label
        .strip_prefix("available (")
        .and_then(|s| s.strip_suffix(')'))
    {
        format!("available ({inner}; {notes})")
    } else if label.is_empty() || label == "available" {
        format!("available ({notes})")
    } else {
        label.to_string()
    }
}

/// (0.2.16) The coordinator's lab for this process ([`crate::panel::plan::coordinator_lab_in`] of
/// the coordinator record `CODEX_CONSULT_COORDINATOR` and the host give, a bare provider label
/// looked up in the roster); `""` when the value does not parse (the consult itself refuses it) or
/// no lab is known.
fn providers_coordinator_lab(roster: &Roster) -> crate::panel::plan::CoordinatorLab {
    let entries = roster.exists.then_some(roster.entries.as_slice());
    crate::consult::orchestrate::resolve_coordinator(entries)
        .map(|c| crate::panel::plan::coordinator_in(&c, entries.unwrap_or(&[])))
        .unwrap_or_default()
}

fn run_inner(opts: &Options) -> Result<i32, String> {
    let p = prepare(opts)?;

    // ---- output
    if opts.short {
        if opts.json {
            print_short_json(
                &p.availability_line,
                &p.health_source,
                &p.availability_records,
                &p.ctx.roster,
                &p.reply_outcomes,
                &p.unspent,
                p.session_line.as_deref(),
            );
        } else {
            println!("{}", p.availability_line);
            if let Some(l) = &p.session_line {
                println!("{l}");
            }
            if let Some(l) = unspent_line(&p.unspent) {
                println!("{l}");
            }
            if let Some(c) = &p.concentration {
                println!("{c}");
            }
        }
        return Ok(0);
    }

    if opts.json {
        print_rows_json(&p.rows, &p.reply_outcomes);
    } else {
        print_table(
            &p.ctx,
            &p.rows,
            &p.where_,
            &p.clock,
            &p.health_source,
            &p.walk,
            &p.availability_line,
        );
        if let Some(l) = &p.session_line {
            println!("{l}");
        }
        if let Some(l) = unspent_line(&p.unspent) {
            println!("{l}");
        }
        if let Some(c) = &p.concentration {
            println!("{c}");
        }
        // (A1) the per-reviewer reply outcomes of the ledger window (one provider's with -Provider).
        for l in reply_outcome_lines(&p.reply_outcomes, &opts.provider) {
            println!("{l}");
        }
    }

    if !opts.provider.is_empty() {
        return Ok(exit_code_for_verdict(&p.rows[0].verdict));
    }
    Ok(0)
}

/// The `codex-consult:` availability line `providers --short` prints, computed WITHOUT
/// printing anything and without a network call (the caller passes `no_network: true`).
/// This is the reuse `c3 hook` needs: it produces the SessionStart line in-process
/// instead of shelling out to `codex-providers.ps1 -Short -Json -NoNetwork` and parsing
/// its `line` field, as `codex-consult-hook.ps1` does.
pub fn short_line(opts: &Options) -> Result<String, String> {
    Ok(short_line_and_unspent(opts)?.0)
}

/// [`short_line`] and the unspent plans ([`unspent_line`]), for the hook: it adds as many of them as
/// its line has room for.
pub fn short_line_and_unspent(opts: &Options) -> Result<(String, Vec<String>), String> {
    let p = prepare(opts)?;
    Ok((p.availability_line, p.unspent))
}

/// `unspent: anthropic-agy :: wk 0 % used, resets Mon 19:00; ...`; `None` when there is none.
pub fn unspent_line(unspent: &[String]) -> Option<String> {
    (!unspent.is_empty()).then(|| format!("unspent: {}", unspent.join("; ")))
}

/// The `-Provider` exit code: 0 available (wave 8: `available (low quota: ...)` too), 2 unavailable,
/// 3 unknown.
pub fn exit_code_for_verdict(verdict: &str) -> i32 {
    if verdict == "available" || verdict.starts_with("available (") {
        0
    } else if verdict.starts_with("unavailable") {
        2
    } else {
        3
    }
}

// (group, kind, reason, hit, until, short) for the D16 group-outage marking.
type GroupTrigger = (
    usize,
    String,
    String,
    Option<DateTime<FixedOffset>>,
    Option<DateTime<FixedOffset>>,
    String,
);

/// A roster entry that is out now, by what is recorded.
pub(crate) struct OutNow {
    pub provider: String,
    pub model: String,
    /// The verdict's kind, or `reserve` for an entry held back by its protected reserve.
    pub kind: String,
    pub until: Option<DateTime<Utc>>,
}

/// One budget group ([`crate::budget::budget_key`]) with its windows as they were last read.
pub(crate) struct PlanGroup {
    /// The group's key; the provider for entries without a group (`grouped` is false).
    pub key: String,
    pub grouped: bool,
    pub models: Vec<String>,
    pub windows: Vec<crate::budget::BudgetWindow>,
    pub failure: String,
}

/// What is recorded about the roster, for a view.
#[derive(Default)]
pub(crate) struct Recorded {
    /// Every entry, the switched-off ones too.
    pub entries: Vec<RosterEntry>,
    pub out: Vec<OutNow>,
    pub plans: Vec<PlanGroup>,
}

/// The roster judged by the machine-wide health records and the cached quota windows alone: no vendor
/// CLI is started, no quota read, no network call. Whether somebody is signed in is therefore not
/// looked at.
///
/// `health`: read the machine-wide health records; `false` when the caller found them unusable.
pub(crate) fn recorded_state(now: DateTime<Utc>, health: bool) -> Result<Recorded, String> {
    let roster = read_reviewer_roster()?;
    let mut ctx = Ctx::for_consult(
        read_codex_config(&get_codex_config_path()),
        if health {
            machine_health_consults()
        } else {
            Vec::new()
        },
        roster,
        resolve_codex_launcher("").unwrap_or_default(),
        std::env::var("OPENAI_BASE_URL").unwrap_or_default(),
        now,
    );
    ctx.no_network = true;
    let (out, plans) = ctx.recorded();
    Ok(Recorded {
        entries: ctx.roster.entries,
        out,
        plans,
    })
}

struct Walk {
    entry: Option<RosterEntry>,
    identity: Option<ReviewerIdentity>,
    skipped: Vec<(String, String, String, String)>,
}

/// The full `Select-RosterReviewer` result the consult path needs (the walk to the first
/// available entry, `-Model` narrowing, `-SkipPreflight`, the "no entry" refusals, the
/// `Considered` count and the skip records).
pub(crate) struct RosterWalk {
    pub entry: Option<RosterEntry>,
    pub identity: Option<ReviewerIdentity>,
    /// `(provider, model, engine, reason)` in roster order.
    pub skipped: Vec<(String, String, String, String)>,
    pub error: String,
    /// (0.2.16) The coordinator-lab line to print (`""` when the rule changed nothing): how many
    /// reviewers of the coordinator's lab the walk passed over, or that only they were available.
    pub note: String,
}

impl Ctx {
    /// Construct a context for the consult roster walk (its own fresh caches).
    pub(crate) fn for_consult(
        config: CodexConfig,
        consults: Vec<Value>,
        roster: Roster,
        launcher: String,
        openai_base_url: String,
        utc_now: DateTime<Utc>,
    ) -> Ctx {
        Ctx {
            config,
            consults,
            roster,
            launcher,
            openai_base_url,
            utc_now,
            // (0.2.16, F06-1) the reading forms a child may run (a `--dry-run`) read the cached
            // windows only and start no sign-in probe
            no_network: crate::budget::in_reading_child(),
            login_cache: RefCell::new(HashMap::new()),
            engine_launchers: RefCell::new(HashMap::new()),
            plan_cache: RefCell::new(HashMap::new()),
            coordinator_lab: Default::default(),
            budget_cache: RefCell::new(HashMap::new()),
        }
    }

    /// (0.2.16) Set the coordinator's lab the roster walk keeps from seating on its own
    /// ([`Ctx::coordinator_lab`]): a bare lab, or the lab with the coordinator's model.
    pub(crate) fn with_coordinator_lab(
        mut self,
        coordinator: impl Into<crate::panel::plan::CoordinatorLab>,
    ) -> Ctx {
        self.coordinator_lab = coordinator.into();
        self
    }

    /// The full roster walk (`Select-RosterReviewer`): the first entry whose preflight is
    /// available. `model` (an explicit `-Model` without `-Provider`) restricts the walk to the
    /// entries that resolve to that model; `skip_preflight` takes the first unchecked entry.
    pub(crate) fn walk_full(&self, model: &str, engine: &str, skip_preflight: bool) -> RosterWalk {
        self.walk_full_ctx(model, engine, skip_preflight, 0, "", false)
    }

    /// [`walk_full`] with a prompt token estimate (`> 0`): an entry whose `context_tokens` the
    /// brief alone would fill beyond 80% is skipped before its preflight (wave 26b, D16 b).
    /// (0.2.4, reviewer-protection) `purpose`/`spend_reserve`: an on-request entry is never seated
    /// by the walk, and a protected entry held by its reserve is skipped on a non-standing purpose
    /// without `--spend-reserve` (the standing purposes acceptance / core-contract are exempt).
    ///
    /// (0.2.16) The walk does not seat a reviewer of the coordinator's lab ([`Ctx::coordinator_lab`])
    /// on its own: such an entry is passed over (a skip record, not probed) unless `model` names the
    /// reviewer (coordinator model: or it is a senior family of the lab on a weighty `purpose`).
    /// When nothing else is available, the walk is repeated without the rule (the old behaviour) and
    /// [`RosterWalk::note`] says so.
    pub(crate) fn walk_full_ctx(
        &self,
        model: &str,
        engine: &str,
        skip_preflight: bool,
        context_estimate: i64,
        purpose: &str,
        spend_reserve: bool,
    ) -> RosterWalk {
        let off = crate::panel::plan::CoordinatorLab::default();
        let lab = if model.is_empty() && crate::panel::plan::coordinator_lab_rule_on() {
            &self.coordinator_lab
        } else {
            &off
        };
        let (mut walk, held) = self.walk_pass(
            model,
            engine,
            skip_preflight,
            context_estimate,
            purpose,
            spend_reserve,
            lab,
        );
        if held == 0 {
            return walk;
        }
        if walk.entry.is_some() {
            walk.note = crate::panel::plan::coordinator_lab_note(held, &lab.lab, "--provider");
            return walk;
        }
        // Only reviewers of the coordinator's lab are left: the old walk, said in one line.
        let (mut old, _) = self.walk_pass(
            model,
            engine,
            skip_preflight,
            context_estimate,
            purpose,
            spend_reserve,
            &off,
        );
        if old.entry.is_some() {
            old.note = crate::panel::plan::coordinator_lab_fallback_note(&lab.lab);
        }
        old
    }

    /// One pass of [`Ctx::walk_full_ctx`]; a `lab` with a lab passes over the entries it keeps out
    /// on `purpose`. The count is how many it passed over before the walk ended.
    #[allow(clippy::too_many_arguments)]
    fn walk_pass(
        &self,
        model: &str,
        engine: &str,
        skip_preflight: bool,
        context_estimate: i64,
        purpose: &str,
        spend_reserve: bool,
        lab: &crate::panel::plan::CoordinatorLab,
    ) -> (RosterWalk, usize) {
        let mut held_by_lab = 0usize;
        let mut skipped: Vec<(String, String, String, String)> = Vec::new();
        let mut listing: Vec<String> = Vec::new();
        let mut considered = 0usize;
        // (ext.c3.inactive) an inactive entry is never selected, never probed, never listed.
        for e in self.roster.active_entries() {
            let entry_engine = if e.engine.is_empty() {
                "codex"
            } else {
                &e.engine
            };
            // `-Engine X` restricts the walk to entries of that engine (`Select-RosterReviewer`).
            if !engine.is_empty() && entry_engine != engine {
                continue;
            }
            let entry_launcher = self.engine_launcher(entry_engine);
            let id = self.entry_identity(e, entry_engine, &entry_launcher);
            if !model.is_empty() && id.model != *model {
                continue;
            }
            considered += 1;
            let gates = WalkGates {
                skip_preflight,
                context_estimate,
                purpose,
                spend_reserve,
                lab,
            };
            let reason = match self.walk_gate(e, &id, entry_engine, &entry_launcher, &gates) {
                WalkGate::Pass => {
                    return (
                        RosterWalk {
                            entry: Some(e.clone()),
                            identity: Some(id),
                            skipped,
                            error: String::new(),
                            note: String::new(),
                        },
                        held_by_lab,
                    );
                }
                WalkGate::IdError(error) => {
                    return (
                        RosterWalk {
                            entry: None,
                            identity: None,
                            skipped,
                            error,
                            note: String::new(),
                        },
                        held_by_lab,
                    );
                }
                WalkGate::Lab(reason) => {
                    held_by_lab += 1;
                    reason
                }
                WalkGate::Skip(reason) => reason,
            };
            skipped.push((
                e.provider.clone(),
                id.model.clone(),
                entry_engine.to_string(),
                reason.clone(),
            ));
            listing.push(format!(
                "#{} {} ({reason})",
                e.position,
                format_reviewer_lineage(&id.provider, &id.model, entry_engine)
            ));
        }
        if considered == 0 {
            let all = self
                .roster
                .active_entries()
                .map(|e| {
                    format!(
                        "#{} {}",
                        e.position,
                        if !e.model.is_empty() {
                            format_reviewer_lineage(&e.provider, &e.model, &e.engine)
                        } else {
                            format!("{} (config model)", e.provider)
                        }
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            return (
                RosterWalk {
                    entry: None,
                    identity: None,
                    skipped,
                    error: format!(
                        "-Model {model}: no entry of the reviewer roster '{}' resolves to that model ({all}); pass -Provider <name> -Model {model} to choose a reviewer outside the roster",
                        self.roster.path
                    ),
                    note: String::new(),
                },
                held_by_lab,
            );
        }
        let error = format!(
            "no reviewer of the roster '{}' is available; nothing was started: {} (run {} for the full picture){}",
            self.roster.path,
            listing.join("; "),
            c3_core::spelling::providers_cmd(),
            self.roster.session_note()
        );
        (
            RosterWalk {
                entry: None,
                identity: None,
                skipped,
                error,
                note: String::new(),
            },
            held_by_lab,
        )
    }
}

/// (0.2.19) What one roster entry is to the standing walk ([`Ctx::walk_gate`]).
pub(crate) enum WalkGate {
    /// It would be seated.
    Pass,
    /// Passed over, with the skip reason.
    Skip(String),
    /// Passed over by the coordinator-lab rule, with the skip reason.
    Lab(String),
    /// `--skip-preflight` and its identity does not resolve: the walk ends with this error.
    IdError(String),
}

/// (0.2.19) The standing walk's inputs that every entry is judged with ([`Ctx::walk_gate`]).
pub(crate) struct WalkGates<'a> {
    pub skip_preflight: bool,
    pub context_estimate: i64,
    pub purpose: &'a str,
    pub spend_reserve: bool,
    /// The coordinator's lab the walk passes over on `purpose` (an empty lab: the rule is off).
    pub lab: &'a crate::panel::plan::CoordinatorLab,
}

/// (0.2.19) The skip reason of a stand-in whose primary is not out (it would run, or a policy - the
/// reserve, on request, a gate, the coordinator's lab, inactive - keeps it out: none of those
/// releases its stand-in). `panel_all` adds why `--panel-all` does not seat it either.
pub(crate) fn stand_in_skip_reason(primary: usize, panel_all: bool) -> String {
    let mut r =
        format!("stand-in for #{primary}; it runs when #{primary} is out (name it to run it now)");
    if panel_all {
        r.push_str("; --panel-all does not seat it beside its primary");
    }
    r
}

/// The light gate's hold reason (`Select-PanelMembers`).
fn light_hold_reason(purpose_label: &str) -> String {
    format!("light reviewer; purpose {purpose_label} is weighty - it stands in only when no entry of its label runs")
}

impl Ctx {
    /// (0.2.19) The standing walk's gates of one entry, in the walk's order: on request, the reserve
    /// hold off the standing purposes (without `--spend-reserve`), the brief too large for its context,
    /// a refused launch, the coordinator's lab, then the preflight with its plan quota - and last the
    /// stand-in rule: an entry that passes everything but stands in for a primary that is not out
    /// ([`Ctx::primary_outage`]) is passed over.
    pub(crate) fn walk_gate(
        &self,
        e: &RosterEntry,
        id: &ReviewerIdentity,
        entry_engine: &str,
        entry_launcher: &str,
        g: &WalkGates,
    ) -> WalkGate {
        // (0.2.4, reviewer-protection) an on-request entry is never seated by the walk (the bare
        // default or a -Model walk); it runs only when named exactly (--provider --model / -Require).
        // (`c3 roster session`) nor is one this session's roster leaves out
        let role = c3_core::roster::SessionRole::of_purpose(g.purpose);
        if let Some(why) = self.roster.session_out(e, role) {
            return WalkGate::Skip(why);
        }
        if e.on_request {
            return WalkGate::Skip("on request only".to_string());
        }
        // (0.2.4, reviewer-protection) a protected entry held by its reserve on a non-standing
        // purpose, without --spend-reserve, is skipped by the bare default too.
        if !g.spend_reserve && !c3_core::purpose::is_standing(g.purpose) && e.reserve_percent > 0 {
            // (F07-3) same network mode as the draw / display, so the hold cannot disagree.
            if let Some(note) =
                crate::budget::entry_reserve_hold(&self.roster, e, self.utc_now, !self.no_network)
            {
                return WalkGate::Skip(format!(
                    "{note}; kept for acceptance and core-contract (use --spend-reserve)"
                ));
            }
        }
        // (wave 26b, D16 b) skip a reviewer whose context window the brief alone would overflow.
        if g.context_estimate > 0
            && e.context_tokens > 0
            && (g.context_estimate as f64) > 0.8 * e.context_tokens as f64
        {
            return WalkGate::Skip(format!(
                "brief too large for this reviewer's context (est. {} of {} tokens)",
                g.context_estimate, e.context_tokens
            ));
        }
        let block = self.entry_launch_block(entry_engine, e);
        if !block.is_empty() {
            return WalkGate::Skip(format!("refused: {block}"));
        }
        // (0.2.16) a reviewer of the coordinator's lab is not seated by the walk on its own
        // (coordinator model: but a senior family of it may sit on a weighty purpose)
        if !g.lab.lab.is_empty() {
            let lineage = format_reviewer_lineage(&id.provider, &id.model, entry_engine);
            let member = crate::panel::plan::member_lab(e, &id.model, &lineage).0;
            if g.lab.keeps_out(&member, &id.model, g.purpose) {
                return WalkGate::Lab(crate::panel::plan::coordinator_lab_reason(
                    &g.lab.lab,
                    "--provider",
                ));
            }
        }
        if g.skip_preflight {
            if !id.error.is_empty() {
                return WalkGate::IdError(id.error.clone());
            }
        } else {
            let health = if id.resolved {
                Some(endpoint_health(
                    &self.consults,
                    &id.fingerprint,
                    self.utc_now,
                ))
            } else {
                None
            };
            let verdict =
                self.preflight(id, health.as_ref(), entry_launcher, e.auth == "none", true);
            // (wave 29b, E5) a usage limit on another route of the entry's plan
            let verdict = self.plan_verdict(verdict, e, id, true);
            if verdict.state != "available" {
                return WalkGate::Skip(verdict.reason);
            }
        }
        // (0.2.19) a stand-in runs only while its primary is out
        if let Some(p) = e.stands_in_for {
            if self.session_out_at(p, role).is_none()
                && self.primary_outage(p, g.skip_preflight).is_none()
            {
                return WalkGate::Skip(stand_in_skip_reason(p, false));
            }
        }
        WalkGate::Pass
    }

    /// Why this session's roster leaves the entry at `position` out of `role`: nothing would seat it,
    /// so its stand-in may run.
    pub(crate) fn session_out_at(
        &self,
        position: usize,
        role: c3_core::roster::SessionRole,
    ) -> Option<String> {
        let e = self
            .roster
            .entries
            .iter()
            .find(|e| e.position == position)?;
        self.roster.session_out(e, role)
    }

    /// (`c3 roster session`) `--model` is the operator's word of the moment: when only entries this
    /// session's roster leaves out resolve to `model`, they take part in this run after all. The
    /// warning to say, `None` when nothing was let in.
    pub(crate) fn let_named_model_in(
        &mut self,
        model: &str,
        engine: &str,
        purpose: &str,
    ) -> Option<String> {
        if model.is_empty() || self.roster.session.is_none() {
            return None;
        }
        let role = c3_core::roster::SessionRole::of_purpose(purpose);
        let named: Vec<usize> = self
            .roster
            .active_entries()
            .filter(|e| {
                engine.is_empty()
                    || e.engine == engine
                    || (e.engine.is_empty() && engine == "codex")
            })
            .filter(|e| self.identity_of(e).model == model)
            .map(|e| e.position)
            .collect();
        let entries = &mut self.roster.entries;
        let mut hit: Vec<&mut RosterEntry> = entries
            .iter_mut()
            .filter(|e| named.contains(&e.position))
            .collect();
        if hit.is_empty() || hit.iter().any(|e| !e.session_out[role as usize]) {
            return None;
        }
        for e in hit.iter_mut() {
            e.session_out[role as usize] = false;
        }
        Some(crate::roster_session::named_outside(&self.roster, model))
    }

    /// (0.2.19) Whether the primary at roster position `position` is OUT - the "refused or
    /// unavailable" judgement of `Select-PanelMembers`: a refused launch, or (unless
    /// `skip_preflight`) a preflight with its plan quota that is not available. An INACTIVE primary
    /// (switched off, or of an engine this build does not know) is out too: nothing would seat it.
    /// `Some(reason)` when out (its stand-in may run); `None` when it would run or a policy keeps it
    /// out (the reserve, on request, the coordinator's lab - gates applied after this judgement),
    /// which never releases its stand-in.
    pub(crate) fn primary_outage(&self, position: usize, skip_preflight: bool) -> Option<String> {
        let e = self
            .roster
            .entries
            .iter()
            .find(|e| e.position == position)?;
        if e.inactive {
            return Some(
                if e.unknown_engine {
                    "its engine is unknown to this c3"
                } else {
                    "switched off in the roster"
                }
                .to_string(),
            );
        }
        let engine = if e.engine.is_empty() {
            "codex"
        } else {
            &e.engine
        };
        let block = self.entry_launch_block(engine, e);
        if !block.is_empty() {
            return Some(format!("refused: {block}"));
        }
        if skip_preflight {
            return None;
        }
        let launcher = self.engine_launcher(engine);
        let id = self.entry_identity(e, engine, &launcher);
        let health = if id.resolved {
            Some(endpoint_health(
                &self.consults,
                &id.fingerprint,
                self.utc_now,
            ))
        } else {
            None
        };
        let verdict = self.preflight(&id, health.as_ref(), &launcher, e.auth == "none", true);
        let verdict = self.plan_verdict(verdict, e, &id, true);
        (verdict.state != "available").then_some(verdict.reason)
    }

    /// (0.2.19) One active entry, by roster position, judged by the standing walk's gates
    /// ([`Ctx::walk_gate`]); `None` when no active entry is there or `engine` filters it out.
    pub(crate) fn walk_gate_at(
        &self,
        position: i64,
        engine: &str,
        g: &WalkGates,
    ) -> Option<(RosterEntry, ReviewerIdentity, WalkGate)> {
        let e = self
            .roster
            .active_entries()
            .find(|e| e.position as i64 == position)?;
        let entry_engine = if e.engine.is_empty() {
            "codex"
        } else {
            &e.engine
        };
        if !engine.is_empty() && entry_engine != engine {
            return None;
        }
        let launcher = self.engine_launcher(entry_engine);
        let id = self.entry_identity(e, entry_engine, &launcher);
        let gate = self.walk_gate(e, &id, entry_engine, &launcher, g);
        Some((e.clone(), id, gate))
    }

    /// (0.2.19) The acceptor draw's candidates on a standing purpose: every active `acceptor` entry
    /// (of `engine` / resolving to `model` when given) that the standing walk would seat
    /// ([`Ctx::walk_gate`], the stand-in rule included), in roster order, with the skip records (walk
    /// tuple form) of the acceptors it passed over and how many of those the coordinator-lab rule held.
    pub(crate) fn acceptor_candidates(
        &self,
        model: &str,
        engine: &str,
        g: &WalkGates,
    ) -> AcceptorCandidates {
        let mut out = AcceptorCandidates::default();
        for e in self.roster.active_entries().filter(|e| e.acceptor) {
            let entry_engine = if e.engine.is_empty() {
                "codex"
            } else {
                &e.engine
            };
            if !engine.is_empty() && entry_engine != engine {
                continue;
            }
            let launcher = self.engine_launcher(entry_engine);
            let id = self.entry_identity(e, entry_engine, &launcher);
            if !model.is_empty() && id.model != *model {
                continue;
            }
            let reason = match self.walk_gate(e, &id, entry_engine, &launcher, g) {
                WalkGate::Pass => {
                    out.passed.push((e.clone(), id));
                    continue;
                }
                WalkGate::Lab(r) => {
                    out.held_by_lab += 1;
                    r
                }
                WalkGate::Skip(r) | WalkGate::IdError(r) => r,
            };
            out.skipped.push((
                e.provider.clone(),
                id.model.clone(),
                entry_engine.to_string(),
                reason,
            ));
        }
        out
    }
}

/// (0.2.19) [`Ctx::acceptor_candidates`]' result.
#[derive(Default)]
pub(crate) struct AcceptorCandidates {
    /// The acceptors the standing walk would seat, roster order, with their resolved identities.
    pub passed: Vec<(RosterEntry, ReviewerIdentity)>,
    /// `(provider, model, engine, reason)` of every acceptor passed over, roster order.
    pub skipped: Vec<(String, String, String, String)>,
    /// How many of the skipped the coordinator-lab rule held.
    pub held_by_lab: usize,
}

/// The purposes on which a weighty roster entry still joins a panel without `-PanelAll` (and a
/// light one only stands in) (`$script:WeightyPurposes`).
const WEIGHTY_PURPOSES: &[&str] = &[
    "framing",
    "decision",
    "core-contract",
    "acceptance",
    "stuck",
];

/// One row of `Select-PanelMembers`: a roster entry, its resolved identity, and whether it runs.
pub(crate) struct PanelMemberRow {
    pub entry: RosterEntry,
    pub identity: ReviewerIdentity,
    /// `run` | `skipped`.
    pub state: String,
    pub reason: String,
    /// `""` | `refused` | `unavailable` | `weighty` | `context` | `light` | `request` | `reserve` |
    /// `session` (this session's roster leaves it out) |
    /// (0.2.19) `standin` (a stand-in whose primary is not out; a `-Require` naming it re-admits it).
    pub skip_kind: String,
    /// The verdict's `until` (an unavailable entry's way back), `None` otherwise.
    pub until: Option<DateTime<FixedOffset>>,
    /// (0.4.0) the availability check reached no answer. Skip kind `unchecked`: a panel seats such a
    /// row only when it is required or no checked reviewer is left for the seat.
    pub unchecked: bool,
    /// (0.4.0) `low quota: ...` of an available verdict (a window at 80 % or more), else `""`.
    pub low_quota: String,
}

/// `Format-RequiredOutage`: `#<n> <lineage> (<reason>[; back <local>, <relative>])` - a required
/// reviewer that is not available, with its way back when the verdict knows it.
pub(crate) fn format_required_outage(m: &PanelMemberRow, now_utc: DateTime<Utc>) -> String {
    let engine = if m.entry.engine.is_empty() {
        "codex"
    } else {
        &m.entry.engine
    };
    let shown = format_reviewer_lineage(&m.identity.provider, &m.identity.model, engine);
    let mut text = format!("#{} {shown} ({}", m.entry.position, m.reason);
    if let Some(until) = m.until {
        text.push_str(&format!(
            "; back {}, {}",
            c3_core::availability::format_local_when(until, now_utc),
            c3_core::availability::format_relative_hint(until.with_timezone(&Utc) - now_utc)
        ));
    }
    text.push(')');
    text
}

/// `Select-PanelMembers`' result.
pub(crate) struct PanelSelection {
    pub members: Vec<PanelMemberRow>,
    pub error: String,
}

/// The selection inputs shared by `panel_members` and `panel_members_of`: the `-Model`/engine
/// filters, the consult `purpose`, the `-PanelAll`/`-SkipPreflight` flags and the token estimate.
/// Borrowed so callers pass without cloning.
pub(crate) struct PanelQuery<'a> {
    pub model: &'a str,
    pub engine: &'a str,
    pub purpose: &'a str,
    pub all: bool,
    pub skip_preflight: bool,
    pub estimate_tokens: i64,
    /// (0.2.4, reviewer-protection) `--spend-reserve`: do not hold a protected entry back.
    pub spend_reserve: bool,
}

impl Ctx {
    /// `Select-PanelMembers`: every roster entry with its availability state, the weighty gate,
    /// (wave 26b, D16) the context skip (`estimate_tokens`: the new prompt's estimate, 0 = none),
    /// (0.6.0) the light gate and its stand-in, and the "no eligible member" / "-Model/-Engine no
    /// entry" refusals. The caller passes `all`/`skip_preflight` for `-PanelAll`/`-SkipPreflight`.
    /// A "light" entry on a weighty purpose without `all` is held back (skip kind `light`) once it
    /// passed every other check; after the whole roster is judged it stands in - state run, reason
    /// "stands in for #<p> (<that sibling's skip reason>)" or "stands in (no other entry of label
    /// <label>)" - when no other member of its provider label (compared ordinally) runs; in roster
    /// order, so a second light entry of the label sees the first one run.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn panel_members(
        &self,
        model: &str,
        engine: &str,
        purpose: &str,
        all: bool,
        skip_preflight: bool,
        estimate_tokens: i64,
        spend_reserve: bool,
    ) -> PanelSelection {
        self.panel_members_of(
            None,
            &PanelQuery {
                model,
                engine,
                purpose,
                all,
                skip_preflight,
                estimate_tokens,
                spend_reserve,
            },
        )
    }

    /// [`panel_members`] judging only the entries at `positions` (`None`: every entry) - (wave
    /// 2e, F11-3) the single run's `-Require` check: the context keeps the FULL roster, so a plan's
    /// quota (`plan_quota`) sees every route of the plan, also one of an entry that is not required.
    pub(crate) fn panel_members_of(
        &self,
        positions: Option<&[i64]>,
        query: &PanelQuery,
    ) -> PanelSelection {
        let &PanelQuery {
            model,
            engine,
            purpose,
            all,
            skip_preflight,
            estimate_tokens,
            spend_reserve,
        } = query;
        let purpose_label = if purpose.is_empty() { "none" } else { purpose };
        let weighty_purpose = WEIGHTY_PURPOSES.contains(&purpose);
        let role = c3_core::roster::SessionRole::of_purpose(purpose);
        let mut members: Vec<PanelMemberRow> = Vec::new();
        // (ext.c3.inactive) an inactive entry never joins a panel (any purpose / -PanelAll).
        for e in self.roster.active_entries() {
            if positions.is_some_and(|p| !p.contains(&(e.position as i64))) {
                continue;
            }
            let entry_engine = if e.engine.is_empty() {
                "codex"
            } else {
                &e.engine
            };
            if !engine.is_empty() && entry_engine != engine {
                continue;
            }
            let entry_launcher = self.engine_launcher(entry_engine);
            let id = self.entry_identity(e, entry_engine, &entry_launcher);
            if !model.is_empty() && id.model != *model {
                continue;
            }
            let mut state = "run".to_string();
            let mut reason = String::new();
            let mut skip_kind = String::new();
            let mut until: Option<DateTime<FixedOffset>> = None;
            let mut unchecked = false;
            let mut unchecked_why = String::new();
            let mut low_quota = String::new();
            let health = if id.resolved {
                Some(endpoint_health(
                    &self.consults,
                    &id.fingerprint,
                    self.utc_now,
                ))
            } else {
                None
            };
            let block = self.entry_launch_block(entry_engine, e);
            // (`c3 roster session`) before every other check: nothing re-admits what this session's
            // roster leaves out, and it is not probed
            if let Some(why) = self.roster.session_out(e, role) {
                state = "skipped".into();
                reason = why;
                skip_kind = "session".into();
            } else if !block.is_empty() {
                state = "skipped".into();
                reason = format!("refused: {block}");
                skip_kind = "refused".into();
            } else if !skip_preflight {
                let verdict = self.preflight(
                    &id,
                    health.as_ref(),
                    &entry_launcher,
                    e.auth == "none",
                    true,
                );
                // (wave 29b, E5) a usage limit on another route of the entry's plan
                let verdict = self.plan_verdict(verdict, e, &id, true);
                if verdict.state == "unknown"
                    && verdict.kind == "unknown"
                    && !c3_core::spelling::plugin()
                {
                    // the gates below still judge it; without one it is held back at the end
                    unchecked = true;
                    unchecked_why = verdict.reason.clone();
                } else if verdict.state != "available" {
                    state = "skipped".into();
                    reason = verdict.reason.clone();
                    skip_kind = "unavailable".into();
                    until = verdict.until;
                } else {
                    low_quota = verdict.quota_warning.clone();
                }
            }
            // (0.2.4, reviewer-protection, F06-1) on-request and the reserve hold are judged BEFORE
            // the weighty / light gates and KEEP their own skip kinds, so a row that is on-request or
            // held is never promoted by `stand_in_light_members` and never rejoined by
            // `select_panel_routing` as a soft (weighty/light) skip. An on-request entry is never
            // seated automatically (a -Require naming it rejoins via `request`); a held protected
            // entry on a non-standing purpose refuses the run when `--require`d (`reserve` is a hard
            // outage) - unless --spend-reserve.
            // (R4) The reserve hold is judged BEFORE the on-request gate: an entry that is BOTH
            // on-request and over its protected reserve must carry the HARD `reserve` skip (which the
            // required-outage check and select_panel_routing refuse), never the soft `request` skip
            // that an exact `--require` re-admits. Checked first, `reserve` wins; a not-over or
            // --spend-reserve / standing entry falls through to `request` and may be re-admitted.
            if state == "run"
                && !spend_reserve
                && !c3_core::purpose::is_standing(purpose)
                && e.reserve_percent > 0
            {
                // (F07-3) read the windows with the same network mode the draw / display use, so the
                // hold and the draw cannot disagree about a seat.
                if let Some(note) = crate::budget::entry_reserve_hold(
                    &self.roster,
                    e,
                    self.utc_now,
                    !self.no_network,
                ) {
                    state = "skipped".into();
                    reason = format!(
                        "{note}; kept for acceptance and core-contract (use --spend-reserve)"
                    );
                    skip_kind = "reserve".into();
                }
            }
            if state == "run" && e.on_request {
                state = "skipped".into();
                reason = "on request only".into();
                skip_kind = "request".into();
            }
            if state == "run" && e.panel == "weighty" && !all && !weighty_purpose {
                state = "skipped".into();
                reason =
                    format!("weighty reviewer; purpose {purpose_label} is light (use -PanelAll)");
                skip_kind = "weighty".into();
            }
            // (wave 26b, D16) skipped before its start: the brief is too large for its context
            // window (the new prompt's estimate beyond 80% of context_tokens)
            if state == "run"
                && estimate_tokens > 0
                && e.context_tokens > 0
                && (estimate_tokens as f64) > 0.8 * e.context_tokens as f64
            {
                state = "skipped".into();
                reason = format!(
                    "brief too large for this reviewer's context (est. {estimate_tokens} of {} tokens)",
                    e.context_tokens
                );
                skip_kind = "context".into();
            }
            // (0.6.0) a light entry on a weighty purpose: held back after every other check (a
            // stand-in below needs none again)
            if state == "run" && e.panel == "light" && !all && weighty_purpose {
                state = "skipped".into();
                reason = light_hold_reason(purpose_label);
                skip_kind = "light".into();
            }
            if state == "run" && unchecked {
                state = "skipped".into();
                reason = unchecked_why;
                skip_kind = "unchecked".into();
            }
            members.push(PanelMemberRow {
                entry: e.clone(),
                identity: id,
                state,
                reason,
                skip_kind,
                until,
                unchecked,
                low_quota,
            });
        }
        // (0.2.19) a stand-in runs only while its primary is out. Not for the entries a `-Require`
        // names (`positions`): named, a stand-in runs like any entry. Before the light stand-in, so
        // a stand-in held back here never counts as a running sibling of its label.
        if positions.is_none() {
            apply_stand_in_rule(&mut members, all, weighty_purpose, purpose_label, &|p| {
                self.session_out_at(p, role)
                    .or_else(|| self.primary_outage(p, skip_preflight))
            });
        }
        stand_in_light_members(&mut members);
        let listing: Vec<String> = members
            .iter()
            .map(|m| {
                let entry_engine = if m.entry.engine.is_empty() {
                    "codex"
                } else {
                    &m.entry.engine
                };
                format!(
                    "#{} {} ({})",
                    m.entry.position,
                    format_reviewer_lineage(&m.identity.provider, &m.identity.model, entry_engine),
                    if m.state == "run" { "runs" } else { &m.reason }
                )
            })
            .collect();
        let mut error = String::new();
        if members.is_empty() {
            let all_list = self
                .roster
                .active_entries()
                .map(|e| {
                    format!(
                        "#{} {}",
                        e.position,
                        if !e.model.is_empty() {
                            format_reviewer_lineage(&e.provider, &e.model, &e.engine)
                        } else {
                            format!("{} (config model)", e.provider)
                        }
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            if !engine.is_empty() && model.is_empty() {
                error = format!(
                    "-Engine {engine}: no entry of the reviewer roster '{}' uses that engine ({all_list})",
                    self.roster.path
                );
            } else {
                error = format!(
                    "-Model {model}: no entry of the reviewer roster '{}' resolves to that model ({all_list}); pass -Provider <name> -Model {model} to choose a reviewer outside the roster",
                    self.roster.path
                );
            }
        } else if !members.iter().any(|m| m.state == "run") {
            error = format!(
                "no reviewer of the roster '{}' is available; nothing was started: {} (run {} for the full picture){}",
                self.roster.path,
                listing.join("; "),
                c3_core::spelling::providers_cmd(),
                self.roster.session_note()
            );
        }
        PanelSelection { members, error }
    }
}

/// (0.2.19) The stand-in rule over judged panel rows (`ext.c3.stands_in_for`): a row whose entry
/// stands in for a primary and that would run (or that only the light gate holds, or that this rule
/// held before) is held back - skip kind `standin`, [`stand_in_skip_reason`] - unless its primary is
/// OUT: the primary's row was skipped as `refused` or `unavailable` (or left out by this session's roster), or, when the primary has no row
/// (another engine / model, inactive), `outside(position)` says so. A released row keeps its own
/// judgement: a running one says `stands in for #<p> (<the primary's reason>)`, a light-held one is
/// left to the light stand-in. A row skipped for its own reason (unavailable, the reserve, on request,
/// a gate, its context) stays as it is - on request wins. Idempotent: `c3 router explain` applies it
/// again once the recorded availability has judged the rows.
pub(crate) fn apply_stand_in_rule(
    members: &mut [PanelMemberRow],
    all: bool,
    weighty_purpose: bool,
    purpose_label: &str,
    outside: &dyn Fn(usize) -> Option<String>,
) {
    for i in 0..members.len() {
        let Some(p) = members[i].entry.stands_in_for else {
            continue;
        };
        let kind = members[i].skip_kind.clone();
        if !(members[i].state == "run" || kind == "light" || kind == "standin") {
            continue;
        }
        let out = match members.iter().find(|m| m.entry.position == p) {
            Some(pm) => matches!(
                pm.skip_kind.as_str(),
                "refused" | "unavailable" | "unchecked" | "session"
            )
            .then(|| pm.reason.clone()),
            None => outside(p),
        };
        let m = &mut members[i];
        match out {
            None => {
                m.state = "skipped".into();
                m.skip_kind = "standin".into();
                m.reason = stand_in_skip_reason(p, all);
            }
            Some(why) if kind == "standin" => {
                // released on a second judgement: the light gate holds it as the first one did
                if m.entry.panel == "light" && !all && weighty_purpose {
                    m.skip_kind = "light".into();
                    m.reason = light_hold_reason(purpose_label);
                } else {
                    m.state = "run".into();
                    m.skip_kind = String::new();
                    m.reason = format!("stands in for #{p} ({why})");
                }
            }
            Some(why) if m.state == "run" => {
                m.reason = format!("stands in for #{p} ({why})");
            }
            Some(_) => {}
        }
    }
}

/// (0.6.0) The light stand-in (`Select-PanelMembers`, after the whole roster is judged): a
/// held-back light entry (skip kind `light`) runs when no other member of its provider label runs;
/// the first skipped sibling that is not itself a held-back light entry is named. In roster order.
pub(crate) fn stand_in_light_members(members: &mut [PanelMemberRow]) {
    for i in 0..members.len() {
        if members[i].state != "skipped" || members[i].skip_kind != "light" {
            continue;
        }
        let label = members[i].entry.provider.clone();
        let siblings: Vec<usize> = (0..members.len())
            .filter(|&j| j != i && members[j].entry.provider == label)
            .collect();
        if siblings.iter().any(|&j| members[j].state == "run") {
            continue;
        }
        let named = siblings
            .iter()
            .find(|&&j| members[j].state == "skipped" && members[j].skip_kind != "light")
            .map(|&j| (members[j].entry.position, members[j].reason.clone()));
        let reason = match named {
            Some((pos, why)) => format!("stands in for #{pos} ({why})"),
            None if siblings.is_empty() => format!("stands in (no other entry of label {label})"),
            None => format!("stands in (no other entry of label {label} runs)"),
        };
        let m = &mut members[i];
        m.state = "run".into();
        m.skip_kind = String::new();
        m.reason = reason;
    }
}

impl Ctx {
    /// `Resolve-ReviewerIdentity` of a roster entry: (0.6.0, wave 29) with its `auth` and - auth
    /// endpoint - its `endpoint` (the claude and (C3) mimo and qwen engines; every other engine
    /// ignores both).
    pub(crate) fn entry_identity(
        &self,
        e: &RosterEntry,
        engine: &str,
        launcher: &str,
    ) -> ReviewerIdentity {
        let auth = if engine == "claude" || engine == "mimo" || engine == "qwen" {
            e.auth.as_str()
        } else {
            ""
        };
        c3_core::lineage::resolve_reviewer_identity_auth(&c3_core::lineage::ReviewerIdentityQuery {
            config: &self.config,
            provider: &e.provider,
            model: &e.model,
            openai_base_url: &self.openai_base_url,
            engine,
            launcher,
            auth,
            endpoint: e.endpoint.as_ref(),
        })
    }

    /// [`Ctx::entry_identity`] with the launcher looked up (files only, nothing is started).
    pub(crate) fn identity_of(&self, e: &RosterEntry) -> ReviewerIdentity {
        let engine = if e.engine.is_empty() {
            "codex"
        } else {
            &e.engine
        };
        let launcher = self.engine_launcher(engine);
        self.entry_identity(e, engine, &launcher)
    }

    /// [`Ctx::engine_launch_block`] for one roster entry: (C3) a mimo entry's billing guard, model
    /// id and endpoint ([`mimo_entry_block`]) - and a qwen entry's ([`qwen_entry_block`]) - besides
    /// the engine-wide blocks.
    fn entry_launch_block(&self, engine: &str, e: &RosterEntry) -> String {
        if engine == "mimo" {
            return mimo_entry_block(e);
        }
        if engine == "qwen" {
            return qwen_entry_block(e);
        }
        self.engine_launch_block(engine)
    }

    fn engine_launch_block(&self, engine: &str) -> String {
        // (C3) mimo's guard is per roster entry (`mimo_entry_block`), never per engine
        if engine == "muse" {
            get_muse_launch_block()
        } else {
            String::new()
        }
    }

    fn engine_launcher(&self, engine: &str) -> String {
        if engine.is_empty() || engine == "codex" {
            return self.launcher.clone();
        }
        if let Some(l) = self.engine_launchers.borrow().get(engine) {
            return l.clone();
        }
        let l = resolve_engine_launcher(engine, "")
            .unwrap_or(None)
            .unwrap_or_default();
        self.engine_launchers
            .borrow_mut()
            .insert(engine.to_string(), l.clone());
        l
    }

    fn provider_table_ref(&self, name: &str) -> Option<&Table> {
        if self.config.exists && self.config.ok {
            let pt = provider_table(&self.config, name);
            if pt.found {
                if let Some(key) = pt.table_key {
                    return self.config.table_by_key(&key);
                }
            }
        }
        None
    }

    fn provider_credential(
        &self,
        name: &str,
        table: Option<&Table>,
        anonymous: bool,
    ) -> CredentialResult {
        let mut openai_auth = name == "openai";
        if !openai_auth {
            if let Some(t) = table {
                if let Some(e) = t.entry("requires_openai_auth") {
                    if e.supported && e.kind == "boolean" && e.value.as_deref() == Some("true") {
                        openai_auth = true;
                    }
                }
            }
        }
        if openai_auth {
            if let Some(c) = self.login_cache.borrow().get("login") {
                return c.clone();
            }
            let r = get_codex_login_status(&self.launcher, 15);
            self.login_cache
                .borrow_mut()
                .insert("login".into(), r.clone());
            return r;
        }
        let table = match table {
            Some(t) => t,
            None => return CredentialResult::unknown(format!("no [model_providers.{name}] table")),
        };
        let ek = config::get_toml_string(Some(table), "env_key");
        let bt = config::get_toml_string(Some(table), "experimental_bearer_token");
        let mut env_name = String::new();
        if ek.present && ek.reason.is_empty() {
            env_name = ek.value.trim().to_string();
        }
        if !env_name.is_empty() {
            if let Ok(v) = std::env::var(&env_name) {
                if !v.trim().is_empty() {
                    return CredentialResult::ok(format!("env {env_name} set"));
                }
            }
        }
        if bt.present && bt.reason.is_empty() && !bt.value.is_empty() {
            return CredentialResult::ok("bearer token in config");
        }
        if !env_name.is_empty() {
            return CredentialResult::missing(format!("env {env_name} not set"));
        }
        if anonymous {
            return CredentialResult::ok("declared anonymous in the roster");
        }
        CredentialResult::missing("no env_key/bearer token in the table")
    }

    /// Seed the launcher of one engine (`-EngineExe`): the consult walk and the row then use
    /// this path instead of re-resolving it (`$engineLaunchers[$engineExeEngine]`).
    pub(crate) fn seed_engine_launcher(&self, engine: &str, launcher: &str) {
        self.engine_launchers
            .borrow_mut()
            .insert(engine.to_string(), launcher.to_string());
    }

    fn engine_credential(
        &self,
        engine: &str,
        launcher: &str,
        health: Option<&EndpointHealth>,
    ) -> CredentialResult {
        let spec = match engine_spec(engine) {
            Some(s) => s,
            None => {
                return CredentialResult::unknown(format!(
                    "no credential check for engine '{engine}'"
                ))
            }
        };
        if launcher.is_empty() {
            return CredentialResult::missing(format!("{} CLI not found on PATH", spec.command));
        }
        if let Some(h) = health {
            if let Some(ru) = &h.recent_usable {
                return CredentialResult::ok(format!(
                    "signed in (usable reply {} min ago)",
                    ru.age_minutes
                ));
            }
        }
        if self.no_network && !spec.local_sign_in {
            return CredentialResult::with_detail(
                State::Unknown,
                "sign-in not checked",
                format!(
                    "not checked (launcher present; run {})",
                    c3_core::spelling::providers_cmd()
                ),
            );
        }
        if spec.local_sign_in {
            // muse/grok: a local auth-file check, deterministic (no cache needed)
            return local_engine_sign_in(engine);
        }
        // agy: `agy models`, cached per launcher
        let key = format!("engine:{engine}|{launcher}");
        if let Some(c) = self.login_cache.borrow().get(&key) {
            return c.clone();
        }
        let mut timeout = 45u64;
        if let Some(hook) = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_LOGIN_TIMEOUT") {
            if let Ok(n) = hook.trim().parse::<u64>() {
                if n > 0 {
                    timeout = n;
                }
            }
        }
        let r = get_agy_models_status(launcher, timeout);
        self.login_cache.borrow_mut().insert(key, r.clone());
        r
    }

    /// `Get-PlanQuota` (wave 29b, E5) for this context: the routes of `plan` are the resolved
    /// identities of the roster's entries that name it (one per fingerprint, the first entry's
    /// label), read as one record set over this context's consults (the machine-wide records
    /// included) at its clock. Cached per plan.
    pub(crate) fn plan_quota(&self, plan: &str) -> PlanQuota {
        if let Some(c) = self.plan_cache.borrow().get(plan) {
            return c.clone();
        }
        let mut resolved: Vec<(String, String, String)> = Vec::new();
        for e in self
            .roster
            .entries
            .iter()
            .filter(|e| e.plan == plan && !e.inactive)
        {
            let eng = if e.engine.is_empty() {
                "codex"
            } else {
                &e.engine
            };
            let lau = self.engine_launcher(eng);
            let id = self.entry_identity(e, eng, &lau);
            if id.resolved && !id.fingerprint.is_empty() {
                resolved.push((e.plan.clone(), id.fingerprint, e.provider.clone()));
            }
        }
        let routes = plan_routes(plan, &resolved);
        let pq = plan_quota(plan, &routes, &self.consults, self.utc_now);
        self.plan_cache
            .borrow_mut()
            .insert(plan.to_string(), pq.clone());
        pq
    }

    /// `Get-PlanQuotaVerdict` (wave 29b, E5): `verdict` (the entry's own) with the plan quota of
    /// `entry`'s plan applied - out when the plan is out on ANOTHER route. `roster_walk` drops
    /// the `-SkipPreflight` hint from the refusal (a direct run keeps it).
    pub(crate) fn plan_verdict(
        &self,
        verdict: PreflightVerdict,
        entry: &RosterEntry,
        id: &ReviewerIdentity,
        roster_walk: bool,
    ) -> PreflightVerdict {
        let verdict = self.recorded_limit_verdict(verdict, entry, id, roster_walk);
        // (wave 9, D4) a declared plan cap: two instant 429s mark the entry out until the cap resets
        let verdict = if !entry.plan_caps.is_empty() && id.resolved {
            let h = c3_core::health::endpoint_health(&self.consults, &id.fingerprint, self.utc_now);
            c3_core::plan::plan_cap_verdict(verdict, entry, Some(&h), self.utc_now)
        } else {
            verdict
        };
        // (0.2.16, F03-1 / W2b-2) the live quota windows of the entry's budget group
        let verdict = self.budget_verdict(verdict, entry, id);
        if entry.plan.is_empty()
            || !(verdict.state == "available"
                || (verdict.state == "unknown" && verdict.kind == "unknown"))
        {
            return verdict;
        }
        let pq = self.plan_quota(&entry.plan);
        let of_one_model =
            |q: &c3_core::health::Record| crate::budget::is_one_models_limit(entry, &q.message);
        if pq.quota.as_ref().is_some_and(of_one_model) {
            return verdict;
        }
        let own = if id.resolved {
            id.fingerprint.as_str()
        } else {
            ""
        };
        let before = verdict.clone();
        let v = plan_quota_verdict(verdict, &entry.plan, own, &id.provider, &pq, roster_walk);
        match pq.quota.as_ref().filter(|_| v.plan_quota.is_some()) {
            Some(q) => self.judged_hold(v, entry, id, q, || before),
            None => v,
        }
    }

    /// `verdict` with the usage limit recorded on `entry`'s own endpoint judged by the live windows
    /// of its budget group ([`crate::budget::judge_hold`]).
    fn recorded_limit_verdict(
        &self,
        verdict: PreflightVerdict,
        entry: &RosterEntry,
        id: &ReviewerIdentity,
        roster_walk: bool,
    ) -> PreflightVerdict {
        if verdict.state != "unavailable"
            || !matches!(verdict.kind.as_str(), "quota" | "quota-unknown-reset")
            || !id.resolved
        {
            return verdict;
        }
        let mut h = endpoint_health(&self.consults, &id.fingerprint, self.utc_now);
        // a codex window at its limit is a reading itself, no recorded refusal
        let Some(q) = h.quota.take().filter(|q| q.failure_kind != "window") else {
            return verdict;
        };
        h.quota_known = false;
        let Some(cred) = verdict.credential.clone() else {
            return verdict;
        };
        self.judged_hold(verdict, entry, id, &q, || {
            verdict_with_credential(id, Some(&h), cred, roster_walk)
        })
    }

    /// `verdict`, unavailable by the recorded limit `q`: as it is, with the time the live windows give,
    /// or - when they say the limit is over - `without` it, and a note that says so.
    fn judged_hold(
        &self,
        verdict: PreflightVerdict,
        entry: &RosterEntry,
        id: &ReviewerIdentity,
        q: &c3_core::health::Record,
        without: impl FnOnce() -> PreflightVerdict,
    ) -> PreflightVerdict {
        let Some(key) = Self::live_budget_key(entry) else {
            return verdict;
        };
        let (windows, _) = self.budget_windows(&key, entry);
        match crate::budget::judge_hold(&windows, q, self.utc_now) {
            crate::budget::Hold::Keep => verdict,
            crate::budget::Hold::Cleared(why) => {
                let mut v = without();
                if v.state == "available" {
                    v.label = label_with_notes(&v.label, &why);
                }
                v
            }
            crate::budget::Hold::Until(at, why) => {
                let until = c3_core::quota::to_local(at.fixed_offset());
                let iso = c3_core::health::format_offset_iso(until);
                let mut v = verdict;
                let on = v
                    .plan_quota
                    .as_ref()
                    .map(|p| format!("plan {} on {}: ", p.plan, p.label))
                    .unwrap_or_default();
                let what = if q.kind == "balance" {
                    "balance spent or plan refused"
                } else {
                    "usage limit"
                };
                v.kind = "quota".into();
                v.until = Some(until);
                v.reason = format!("{on}{what} until {iso} ({why})");
                v.preflight = format!("unavailable: {}", v.reason);
                v.refusal = format!(
                    "provider {} is not usable: {on}{what} (hit at {}: {}) lasts until {iso} ({why}); nothing was started (pass -SkipPreflight to launch anyway)",
                    id.provider, q.when, q.message
                );
                v.label = format!(
                    "unavailable ({}) - a real run is refused: {}",
                    v.reason, v.refusal
                );
                v
            }
        }
    }

    /// (0.2.16) The live windows of a budget group and the class of its last failed read, read
    /// once per context (`network` = this context's mode).
    fn budget_windows(
        &self,
        key: &str,
        entry: &RosterEntry,
    ) -> (Vec<crate::budget::BudgetWindow>, String) {
        if let Some(c) = self.budget_cache.borrow().get(key) {
            return c.clone();
        }
        let r = crate::budget::entry_windows_and_failure(
            &self.roster,
            entry,
            self.utc_now,
            !self.no_network,
        );
        self.budget_cache
            .borrow_mut()
            .insert(key.to_string(), r.clone());
        r
    }

    /// [`crate::budget::unspent_plans`] of the roster's active entries, each budget group once.
    fn unspent_plans(&self) -> Vec<String> {
        let mut keys: Vec<String> = Vec::new();
        let mut plans: Vec<(Vec<String>, Vec<crate::budget::BudgetWindow>)> = Vec::new();
        for e in self.roster.active_entries() {
            let key = crate::budget::budget_key(e);
            if key.is_empty() {
                continue;
            }
            let at = keys.iter().position(|k| *k == key).unwrap_or_else(|| {
                plans.push((Vec::new(), self.budget_windows(&key, e).0));
                keys.push(key);
                keys.len() - 1
            });
            if !plans[at].0.contains(&e.provider) {
                plans[at].0.push(e.provider.clone());
            }
        }
        crate::budget::unspent_plans(&plans, self.utc_now)
    }

    /// Every active entry that is out by what is recorded, and the windows of every budget group.
    /// [`recorded_state`] says what is not looked at.
    fn recorded(&self) -> (Vec<OutNow>, Vec<PlanGroup>) {
        let (mut out, mut plans): (Vec<OutNow>, Vec<PlanGroup>) = Default::default();
        for e in self.roster.active_entries() {
            let id = self.identity_of(e);
            let v = verdict_pre_credential(&id).unwrap_or_else(|| {
                let h = endpoint_health(&self.consults, &id.fingerprint, self.utc_now);
                let signed_in = CredentialResult::ok("sign-in not checked");
                let v = verdict_with_credential(&id, Some(&h), signed_in, true);
                self.plan_verdict(v, e, &id, true)
            });
            let key = crate::budget::budget_key(e);
            let (windows, failure) = if key.is_empty() {
                Default::default()
            } else {
                self.budget_windows(&key, e)
            };
            let held = crate::budget::reserve_hold(&windows, e.reserve_percent, self.utc_now);
            let gone = |kind: &str, until| OutNow {
                provider: e.provider.clone(),
                model: e.model.clone(),
                kind: kind.to_string(),
                until,
            };
            if v.state == "unavailable" {
                out.push(gone(&v.kind, v.until.map(|t| t.to_utc())));
            } else if let Some(w) = held {
                out.push(gone("reserve", Some(w.resets_at)));
            }
            // an entry without a budget group: its plan has no reading, or it names none
            let grouped = !key.is_empty();
            let key = if grouped { &key } else { &e.provider };
            match plans
                .iter_mut()
                .find(|p| p.key == *key && p.grouped == grouped)
            {
                Some(p) => p.models.push(e.model.clone()),
                None => plans.push(PlanGroup {
                    key: key.clone(),
                    grouped,
                    models: vec![e.model.clone()],
                    windows,
                    failure,
                }),
            }
        }
        (out, plans)
    }

    /// The budget group of `entry` whose live windows judge its availability: `None` for none and
    /// for the codex account (the health verdict judges those windows from the same reading).
    fn live_budget_key(entry: &RosterEntry) -> Option<String> {
        let key = crate::budget::budget_key(entry);
        (!key.is_empty() && key != "openai-account").then_some(key)
    }

    /// (0.2.16) The reason of the live window that blocks `entry` now, if one does.
    fn budget_block_reason(&self, entry: &RosterEntry) -> Option<String> {
        let key = Self::live_budget_key(entry)?;
        let (windows, _) = self.budget_windows(&key, entry);
        crate::budget::live_window_block(&windows, self.utc_now)
            .map(crate::budget::live_block_reason)
    }

    /// (0.2.16, F03-1 / W2b-2 / F02-3) `verdict` with the live quota windows of `entry`'s budget
    /// group applied, by the rule the codex windows follow: a fresh live window at 98 % or more
    /// whose reset is ahead makes an available (or not-checked) reviewer UNAVAILABLE until that
    /// reset, worded as the codex window (`5-hour window 99 % used, resets <iso>`); at 80 % or more
    /// an available verdict says `low quota: ...`. A quota read the vendor refused - a rejected key
    /// or a 429 - is said in an available verdict ([`crate::budget::fetch_failure_note`]).
    pub(crate) fn budget_verdict(
        &self,
        verdict: PreflightVerdict,
        entry: &RosterEntry,
        id: &ReviewerIdentity,
    ) -> PreflightVerdict {
        if !(verdict.state == "available"
            || (verdict.state == "unknown" && verdict.kind == "unknown"))
        {
            return verdict;
        }
        let Some(key) = Self::live_budget_key(entry) else {
            return verdict;
        };
        let (windows, failure) = self.budget_windows(&key, entry);
        let mut v = verdict;
        if let Some(w) = crate::budget::live_window_block(&windows, self.utc_now) {
            let message = crate::budget::live_block_message(w);
            let iso = crate::budget::reset_iso(w);
            v.state = "unavailable".into();
            v.kind = "quota".into();
            v.hit = Some(c3_core::quota::to_local(w.observed_at.fixed_offset()));
            v.until = Some(c3_core::quota::to_local(w.resets_at.fixed_offset()));
            v.reason = crate::budget::live_block_reason(w);
            v.preflight = format!("unavailable: {}", v.reason);
            v.refusal = format!(
                "provider {} is not usable: its {message} (observed at {}) until the window resets at {iso}; nothing was started (pass -SkipPreflight to launch anyway)",
                id.provider,
                crate::budget::observed_iso(w)
            );
            v.label = format!(
                "unavailable ({}) - a real run is refused: {}",
                v.reason, v.refusal
            );
            v.quota_warning = String::new();
            return v;
        }
        if v.state != "available" {
            return v;
        }
        let mut notes: Vec<String> = Vec::new();
        if v.quota_warning.is_empty() {
            if let Some(w) = crate::budget::live_window_low(&windows, self.utc_now) {
                let low = crate::budget::live_low_note(w, self.utc_now);
                v.quota_warning = low.clone();
                notes.push(low);
            }
        }
        if let Some(n) = crate::budget::fetch_failure_note(&failure) {
            notes.push(n);
        }
        if !notes.is_empty() {
            v.label = label_with_notes(&v.label, &notes.join("; "));
        }
        v
    }

    fn preflight(
        &self,
        id: &ReviewerIdentity,
        health: Option<&EndpointHealth>,
        launcher: &str,
        anonymous: bool,
        roster_walk: bool,
    ) -> PreflightVerdict {
        if let Some(v) = verdict_pre_credential(id) {
            return v;
        }
        let engine = if id.engine.is_empty() {
            "codex"
        } else {
            &id.engine
        };
        let cred = if engine == "http" {
            self.http_credential(id, health)
        } else if engine == "claude" {
            crate::engines::claude_auth::engine_credential(
                launcher,
                &id.auth,
                id.endpoint.as_ref(),
                health,
                self.no_network,
            )
        } else if engine == "mimo" {
            // (C3) mimo: auth login - the sign-in check (`mimo models`); auth endpoint - the
            // launcher, the key variable by NAME and `mimo --version`; never a live request. (0.2.17)
            // With the network off - `--no-network` or a reading child - nothing is started and no
            // sign-in link is made: the login row is "not checked".
            crate::engines::mimo::mimo_credential(
                launcher,
                id.endpoint.as_ref(),
                health
                    .and_then(|h| h.recent_usable.as_ref())
                    .map(|r| r.age_minutes),
                if self.no_network {
                    crate::engines::mimo::MimoCheck::NotChecked
                } else {
                    crate::engines::mimo::MimoCheck::Probe
                },
            )
        } else if engine == "qwen" {
            // (C3) qwen: auth login - the user's settings through the visitor (no process); auth
            // endpoint - the key variable by NAME; both plus `qwen --version` in C3's home; never a
            // live request. With the network off nothing is started or read.
            // (F03-7) the roster entry's own acceptance of per-token billing, for the line
            crate::engines::qwen::qwen_credential(
                launcher,
                id.endpoint.as_ref(),
                &id.model,
                self.roster
                    .entries
                    .iter()
                    .find(|e| {
                        e.engine == "qwen" && e.provider == id.provider && e.model == id.model
                    })
                    .map(|e| e.api_billing_accepted),
                health
                    .and_then(|h| h.recent_usable.as_ref())
                    .map(|r| r.age_minutes),
                if self.no_network {
                    crate::engines::qwen::QwenCheck::NotChecked
                } else {
                    crate::engines::qwen::QwenCheck::Probe
                },
            )
        } else if engine != "codex" {
            self.engine_credential(engine, launcher, health)
        } else {
            let table = self.provider_table_ref(&id.provider);
            self.provider_credential(&id.provider, table, anonymous)
        };
        verdict_with_credential(id, health, cred, roster_walk)
    }

    /// The http engine's credential check: it has no CLI to sign into; it reads its key from the
    /// environment. The verdict is `available` when the reviewer's `key_env` is set (`env <NAME>
    /// set`), else `missing` (`env <NAME> not set`). Never reads or prints the key value; a
    /// recorded usable reply on this endpoint short-circuits like the CLI engines.
    fn http_credential(
        &self,
        id: &ReviewerIdentity,
        health: Option<&EndpointHealth>,
    ) -> CredentialResult {
        if let Some(h) = health {
            if let Some(ru) = &h.recent_usable {
                return CredentialResult::ok(format!(
                    "signed in (usable reply {} min ago)",
                    ru.age_minutes
                ));
            }
        }
        let key_env = self
            .roster
            .http_reviewers
            .iter()
            .find(|hr| hr.provider == id.provider && hr.model == id.model)
            .map(|hr| hr.key_env.clone())
            .unwrap_or_else(|| c3_core::roster_ext::DEFAULT_KEY_ENV.to_string());
        match std::env::var(&key_env) {
            Ok(v) if !v.trim().is_empty() => CredentialResult::ok(format!("env {key_env} set")),
            _ => CredentialResult::missing(format!("env {key_env} not set")),
        }
    }

    /// The "would select" walk of `c3 providers`. (0.2.16) It follows the coordinator-lab rule of
    /// the consult walk: a reviewer of the coordinator's lab is passed over, unless nothing else is
    /// available. (coordinator model) It is the bare walk, so it has no purpose: the whole lab.
    fn select_roster_reviewer(&self) -> Walk {
        let off = crate::panel::plan::CoordinatorLab::default();
        let lab = if crate::panel::plan::coordinator_lab_rule_on() {
            &self.coordinator_lab
        } else {
            &off
        };
        let (walk, held) = self.select_pass(lab);
        if walk.entry.is_none() && held > 0 {
            return self.select_pass(&off).0;
        }
        walk
    }

    fn select_pass(&self, lab: &crate::panel::plan::CoordinatorLab) -> (Walk, usize) {
        let mut held = 0usize;
        let mut skipped: Vec<(String, String, String, String)> = Vec::new();
        for e in self.roster.active_entries() {
            let entry_engine = if e.engine.is_empty() {
                "codex"
            } else {
                &e.engine
            };
            let entry_launcher = self.engine_launcher(entry_engine);
            let id = self.entry_identity(e, entry_engine, &entry_launcher);
            let role = c3_core::roster::SessionRole::Reviewer;
            if let Some(why) = self.roster.session_out(e, role) {
                skipped.push((
                    e.provider.clone(),
                    id.model.clone(),
                    entry_engine.to_string(),
                    why,
                ));
                continue;
            }
            // as in the walk of a run: such an entry is taken only by name
            if e.on_request {
                skipped.push((
                    e.provider.clone(),
                    id.model.clone(),
                    entry_engine.to_string(),
                    "on request only".to_string(),
                ));
                continue;
            }
            let block = self.entry_launch_block(entry_engine, e);
            if !block.is_empty() {
                skipped.push((
                    e.provider.clone(),
                    id.model.clone(),
                    entry_engine.to_string(),
                    format!("refused: {block}"),
                ));
                continue;
            }
            if !lab.lab.is_empty() {
                let lineage = format_reviewer_lineage(&id.provider, &id.model, entry_engine);
                let member = crate::panel::plan::member_lab(e, &id.model, &lineage).0;
                if lab.keeps_out(&member, &id.model, "") {
                    held += 1;
                    skipped.push((
                        e.provider.clone(),
                        id.model.clone(),
                        entry_engine.to_string(),
                        crate::panel::plan::coordinator_lab_reason(&lab.lab, "--provider"),
                    ));
                    continue;
                }
            }
            let health = if id.resolved {
                Some(endpoint_health(
                    &self.consults,
                    &id.fingerprint,
                    self.utc_now,
                ))
            } else {
                None
            };
            let verdict = self.preflight(
                &id,
                health.as_ref(),
                &entry_launcher,
                e.auth == "none",
                true,
            );
            // (wave 29b, E5) a usage limit on another route of the entry's plan
            let verdict = self.plan_verdict(verdict, e, &id, true);
            // (0.2.19) a stand-in is selected only while its primary is out, as the walk does
            if verdict.state == "available" {
                if let Some(p) = e.stands_in_for {
                    if self.session_out_at(p, role).is_none()
                        && self.primary_outage(p, false).is_none()
                    {
                        skipped.push((
                            e.provider.clone(),
                            id.model.clone(),
                            entry_engine.to_string(),
                            stand_in_skip_reason(p, false),
                        ));
                        continue;
                    }
                }
            }
            if verdict.state == "available" {
                return (
                    Walk {
                        entry: Some(e.clone()),
                        identity: Some(id),
                        skipped,
                    },
                    held,
                );
            }
            skipped.push((
                e.provider.clone(),
                id.model.clone(),
                entry_engine.to_string(),
                verdict.reason.clone(),
            ));
        }
        (
            Walk {
                entry: None,
                identity: None,
                skipped,
            },
            held,
        )
    }

    fn roster_availability(&self) -> Vec<AvailabilityRecord> {
        struct Member {
            pos: i64,
            provider: String,
            model: String,
            engine: String,
            resolved: bool,
            fingerprint: String,
            verdict: Option<PreflightVerdict>,
            block: String,
            /// (0.2.16) out by its budget group's live window - not an endpoint outage, so it does
            /// not mark its endpoint group (the agy Gemini and Claude/GPT windows are separate).
            budget_block: bool,
        }
        let mut members: Vec<Member> = Vec::new();
        // (ext.c3.inactive) an inactive entry is not probed and not counted in availability.
        for e in self.roster.active_entries() {
            let entry_engine = if e.engine.is_empty() {
                "codex"
            } else {
                &e.engine
            };
            let entry_launcher = self.engine_launcher(entry_engine);
            let id = self.entry_identity(e, entry_engine, &entry_launcher);
            let health = if id.resolved {
                Some(endpoint_health(
                    &self.consults,
                    &id.fingerprint,
                    self.utc_now,
                ))
            } else {
                None
            };
            let block = self.entry_launch_block(entry_engine, e);
            let verdict = if block.is_empty() {
                // (wave 29b, E5) with the plan quota of the entry (Select-PanelMembers -All)
                let v = self.preflight(
                    &id,
                    health.as_ref(),
                    &entry_launcher,
                    e.auth == "none",
                    true,
                );
                Some(self.plan_verdict(v, e, &id, true))
            } else {
                None
            };
            let budget_block = verdict.as_ref().is_some_and(|v| {
                v.state == "unavailable"
                    && v.kind == "quota"
                    && self.budget_block_reason(e).as_deref() == Some(v.reason.as_str())
            });
            members.push(Member {
                pos: e.position as i64,
                provider: e.provider.clone(),
                model: id.model.clone(),
                engine: entry_engine.to_string(),
                resolved: id.resolved,
                fingerprint: id.fingerprint.clone(),
                verdict,
                block,
                budget_block,
            });
        }
        let budget_blocked: Vec<i64> = members
            .iter()
            .filter(|m| m.budget_block)
            .map(|m| m.pos)
            .collect();
        let group_input: Vec<(i64, String, bool, String)> = members
            .iter()
            .map(|m| (m.pos, m.provider.clone(), m.resolved, m.fingerprint.clone()))
            .collect();
        let eg = endpoint_groups(&group_input);
        let mut records: Vec<AvailabilityRecord> = members
            .iter()
            .map(|m| {
                convert_to_availability_record(&AvailabilityInput {
                    position: m.pos,
                    provider: &m.provider,
                    model: &m.model,
                    engine: &m.engine,
                    group: *eg.group_of.get(&m.pos).unwrap_or(&0),
                    verdict: m.verdict.as_ref(),
                    block: &m.block,
                    now_utc: self.utc_now,
                })
            })
            .collect();
        // D16: an outage recorded on the endpoint marks the whole group.
        let triggers: Vec<GroupTrigger> = records
            .iter()
            .filter(|r| {
                r.state == "out"
                    && ["auth", "quota", "quota-unknown-reset"].contains(&r.kind.as_str())
                    && !budget_blocked.contains(&r.position)
            })
            .map(|r| {
                (
                    r.group,
                    r.kind.clone(),
                    r.reason.clone(),
                    r.hit,
                    r.until,
                    r.short.clone(),
                )
            })
            .collect();
        for (group, kind, reason, hit, until, short) in triggers {
            for o in records.iter_mut() {
                if o.group == group && o.state != "out" {
                    o.state = "out".into();
                    o.kind = kind.clone();
                    o.reason = reason.clone();
                    o.hit = hit;
                    o.until = until;
                    o.short = short.clone();
                }
            }
        }
        records
    }

    fn build_codex_row(
        &self,
        name: &str,
        where_: &str,
        file_reason: &str,
        walk: &Option<Walk>,
        health_source: &str,
    ) -> (Row, RowVerdict) {
        let table_name = format!(
            "[{}]",
            config::format_toml_path(&["model_providers".into(), name.to_string()])
        );
        let (pt_found, pt_ok, pt_reason, pt_key) = if self.config.exists && self.config.ok {
            let pt = provider_table(&self.config, name);
            (pt.found, pt.ok, pt.reason, pt.table_key)
        } else {
            (false, false, String::new(), None)
        };
        let set_problem = if self.config.exists && self.config.ok {
            provider_set_problem(&self.config, name)
        } else {
            String::new()
        };
        let kind = if name == "openai" {
            "builtin"
        } else {
            "custom"
        };
        let mut endpoint = String::new();
        let mut wire = String::new();
        let mut table_state = "built in".to_string();
        let mut table_ok = true;
        let mut host = String::new();

        if pt_found {
            if pt_ok {
                let ep = provider_endpoint(
                    &self.config,
                    pt_key.as_deref().unwrap_or(""),
                    &table_name,
                    where_,
                );
                if !ep.error.is_empty() {
                    table_ok = false;
                    table_state = format!("unusable: {}", ep.error);
                } else {
                    table_state = "usable".into();
                    endpoint = if !ep.base_url.is_empty() {
                        strip_query(&ep.base_url)
                    } else {
                        "(default)".into()
                    };
                    if name == "openai" {
                        endpoint.push_str(" (user-defined table)");
                    }
                    wire = ep.wire_api;
                    host = ep.host;
                }
            } else {
                table_ok = false;
                table_state = format!("unusable: {pt_reason}");
            }
        } else if name == "openai" {
            endpoint = "builtin:openai".into();
            host = "builtin:openai".into();
            wire = "(built in)".into();
            if !self.openai_base_url.trim().is_empty() {
                if config::agreed_host(&self.openai_base_url).is_some() {
                    let (curl, chost) = config::canonical_base_url(&self.openai_base_url);
                    endpoint.push_str(&format!("+OPENAI_BASE_URL {}", strip_query(&curl)));
                    host = chost;
                } else {
                    // (F02-1) the two readings name two hosts: unusable, the value never shown
                    table_ok = false;
                    table_state = format!(
                        "unusable: the built-in provider openai is not usable - OPENAI_BASE_URL {}",
                        config::BASE_URL_SPLIT_WHY
                    );
                    host.clear();
                }
            }
        } else {
            table_ok = false;
            table_state = "unusable: the config cannot be scanned".into();
        }

        let mut effort_models = EffortModels::None;
        let mut transport = "prompt-only".to_string();
        let vocab: String;
        match caps(&host).filter(|_| !host.is_empty()) {
            Some(cap) => {
                transport = cap.schema_transport.to_string();
                vocab = cap.vocabulary.to_string();
                effort_models = match cap.models {
                    Models::Any => EffortModels::Any,
                    Models::List(l) => {
                        EffortModels::List(l.iter().map(|s| s.to_string()).collect())
                    }
                };
            }
            None => vocab = "unknown (needs -NativeEffort)".into(),
        }

        // Recorded health of this endpoint (via a health-probe identity).
        let mut health: Option<EndpointHealth> = None;
        if file_reason.is_empty() && set_problem.is_empty() && table_ok {
            let probe = resolve_reviewer_identity(
                &self.config,
                name,
                "health-probe",
                &self.openai_base_url,
                "codex",
                &self.launcher,
            );
            if probe.resolved {
                health = Some(endpoint_health(
                    &self.consults,
                    &probe.fingerprint,
                    self.utc_now,
                ));
            }
        }

        let mut cred_text;
        let verdict;
        let mut row_verdict: Option<PreflightVerdict> = None;
        if !file_reason.is_empty() {
            cred_text = "not checked (config unreadable)".to_string();
            verdict = format!("unknown (config unreadable: {file_reason})");
        } else if !set_problem.is_empty() {
            cred_text = "not checked (providers could not be established)".to_string();
            verdict = format!("unknown (the providers could not be established: {set_problem})");
        } else if !table_ok {
            cred_text = "not checked (table unusable)".to_string();
            verdict = format!("unavailable (table {table_state})");
        } else {
            let probe = resolve_reviewer_identity(
                &self.config,
                name,
                "health-probe",
                &self.openai_base_url,
                "codex",
                &self.launcher,
            );
            let anonymous = self
                .roster
                .entries
                .iter()
                .any(|e| e.provider == *name && e.auth == "none");
            let v = self.preflight(&probe, health.as_ref(), &self.launcher, anonymous, true);
            // (wave 29b, E5) the plan of the label's first codex entry that names one: a usage
            // limit on another route of that plan
            let v = match self
                .roster
                .entries
                .iter()
                .find(|e| e.provider == *name && e.engine == "codex" && !e.plan.is_empty())
            {
                Some(pe) => self.plan_verdict(v, pe, &probe, true),
                None => v,
            };
            cred_text = v
                .credential
                .as_ref()
                .map(|c| c.detail.clone())
                .unwrap_or_else(|| "not checked (identity unresolved)".into());
            verdict = format_row_verdict(&v, "codex");
            row_verdict = Some(v);
        }
        let _ = &mut cred_text;

        let rv = row_verdict.unwrap_or_else(|| synthetic_verdict(&verdict));
        let quota = quota_json(health.as_ref());
        let last_limit = health
            .as_ref()
            .and_then(|h| h.last_limit.as_ref())
            .map(limit_json);
        let last_failure = health
            .as_ref()
            .and_then(|h| h.last_failure.as_ref())
            .map(failure_json);
        let roster_positions = c3_core::roster::positions_for(&self.roster.entries, name, "codex");
        let roster_selected = walk
            .as_ref()
            .and_then(|w| w.entry.as_ref())
            .map(|e| e.provider == *name && e.engine == "codex")
            .unwrap_or(false);

        let row = Row {
            name: name.to_string(),
            engine: "codex".into(),
            kind: kind.into(),
            endpoint,
            wire_api: wire,
            table: table_state,
            credentials: cred_text,
            effort_vocabulary: vocab,
            effort_models,
            schema_transport: transport,
            last_limit,
            last_failure,
            roster_position: roster_positions.first().copied(),
            roster_positions,
            roster_selected,
            verdict,
            health_source: health_source.to_string(),
            quota,
        };
        (
            row,
            RowVerdict {
                verdict: rv,
                block: String::new(),
                engine: "codex".into(),
            },
        )
    }

    fn build_engine_row(
        &self,
        label: &str,
        engine: &str,
        walk: &Option<Walk>,
        health_source: &str,
    ) -> (Row, RowVerdict) {
        let engine_launcher = self.engine_launcher(engine);
        // (0.6.0, wave 29) the label's first entry: its model, and its auth and endpoint (claude)
        let first_entry = self
            .roster
            .entries
            .iter()
            .find(|e| e.provider == label)
            .cloned();
        let probe = match &first_entry {
            Some(e) => c3_core::lineage::resolve_reviewer_identity_auth(
                &c3_core::lineage::ReviewerIdentityQuery {
                    config: &self.config,
                    provider: label,
                    model: &e.model,
                    openai_base_url: "",
                    engine,
                    launcher: &engine_launcher,
                    auth: if engine == "claude" || engine == "mimo" || engine == "qwen" {
                        e.auth.as_str()
                    } else {
                        ""
                    },
                    endpoint: e.endpoint.as_ref(),
                },
            ),
            None => {
                resolve_reviewer_identity(&self.config, label, "", "", engine, &engine_launcher)
            }
        };
        let health = if probe.resolved {
            Some(endpoint_health(
                &self.consults,
                &probe.fingerprint,
                self.utc_now,
            ))
        } else {
            None
        };
        let v = self.preflight(&probe, health.as_ref(), &engine_launcher, false, true);
        // (wave 29b, E5) a usage limit on another route of the plan of the label's first entry
        // (0.2.16) and the live quota windows of its budget group (agy and muse have no plan)
        let v = match self.roster.entries.iter().find(|e| e.provider == label) {
            Some(first) if !first.plan.is_empty() => self.plan_verdict(v, first, &probe, true),
            Some(first) => {
                let v = self.recorded_limit_verdict(v, first, &probe, true);
                self.budget_verdict(v, first, &probe)
            }
            None => v,
        };
        let cred_text = v
            .credential
            .as_ref()
            .map(|c| c.detail.clone())
            .unwrap_or_else(|| "not checked (identity unresolved)".into());
        let mut verdict = format_row_verdict(&v, engine);
        // (C3) mimo and qwen: the billing guard and the model id of the label's first entry, as the run
        // refuses them before launch
        let launch_block = match &first_entry {
            Some(e) => self.entry_launch_block(engine, e),
            None => self.engine_launch_block(engine),
        };
        if !launch_block.is_empty() {
            verdict = format!("unavailable (refused: {launch_block})");
        }

        // caps-v1 of the engine.
        let mut engine_vocab = format!("{engine} (tier in the model id)");
        let mut engine_models = EffortModels::Any;
        let mut engine_transport = "native".to_string();
        if let Some(cap) = caps(&format!("engine:{engine}")) {
            if cap.vocabulary != "model-tier" {
                engine_vocab = cap.vocabulary.to_string();
            }
            match cap.models {
                Models::Any => engine_models = EffortModels::Any,
                Models::List(l) => {
                    engine_models = EffortModels::List(l.iter().map(|s| s.to_string()).collect())
                }
            }
            engine_transport = cap.schema_transport.to_string();
        }

        let quota = quota_json(health.as_ref());
        let last_limit = health
            .as_ref()
            .and_then(|h| h.last_limit.as_ref())
            .map(limit_json);
        let last_failure = health
            .as_ref()
            .and_then(|h| h.last_failure.as_ref())
            .map(failure_json);
        let roster_positions = c3_core::roster::positions_for(&self.roster.entries, label, engine);
        let roster_selected = walk
            .as_ref()
            .and_then(|w| w.entry.as_ref())
            .map(|e| e.provider == label && e.engine == engine)
            .unwrap_or(false);

        // The http engine has no CLI launcher: its endpoint is the API base of the reviewer's
        // roster entry (`http (<base_url>)`), not a launcher path.
        let endpoint = if engine == "http" {
            let base = self
                .roster
                .http_reviewers
                .iter()
                .find(|hr| hr.provider == label)
                .map(|hr| hr.base_url.clone())
                .unwrap_or_else(|| c3_core::roster_ext::DEFAULT_BASE_URL.to_string());
            format!("http ({base})")
        } else {
            // (wave 29b, E3) a claude endpoint row names its base URL
            let route = match &first_entry {
                Some(e)
                    if (engine == "claude" && e.auth == "endpoint")
                        || engine == "mimo"
                        || engine == "qwen" =>
                {
                    e.endpoint
                        .as_ref()
                        .map(|ep| format!(" endpoint {}", ep.base_url))
                        .unwrap_or_default()
                }
                _ => String::new(),
            };
            format!(
                "{engine}{route} ({})",
                if !engine_launcher.is_empty() {
                    engine_launcher.clone()
                } else {
                    "launcher not found".into()
                }
            )
        };

        let row = Row {
            name: label.to_string(),
            engine: engine.to_string(),
            kind: format!("engine {engine}"),
            endpoint,
            wire_api: String::new(),
            table: "n/a".into(),
            credentials: cred_text,
            effort_vocabulary: engine_vocab,
            effort_models: engine_models,
            schema_transport: engine_transport,
            last_limit,
            last_failure,
            roster_position: roster_positions.first().copied(),
            roster_positions,
            roster_selected,
            verdict,
            health_source: health_source.to_string(),
            quota,
        };
        (
            row,
            RowVerdict {
                verdict: v,
                block: launch_block,
                engine: engine.to_string(),
            },
        )
    }
}

// --------------------------------------------------------------------------- formatting

pub(crate) fn strip_query(url: &str) -> String {
    match url.find('?') {
        Some(i) => format!("{}?...", &url[..i]),
        None => url.to_string(),
    }
}

/// The provider's config table (`Runner::provider_table_ref` as a free helper for the consult
/// preflight).
pub(crate) fn resolve_provider_table<'a>(config: &'a CodexConfig, name: &str) -> Option<&'a Table> {
    if config.exists && config.ok {
        let pt = provider_table(config, name);
        if pt.found {
            if let Some(key) = pt.table_key {
                return config.table_by_key(&key);
            }
        }
    }
    None
}

/// The credential check for a codex-engine identity, for the consult preflight (no login cache).
/// Mirrors `Runner::provider_credential`: openai-auth (`openai` or `requires_openai_auth`) runs
/// `codex login status`; a third-party provider checks its `env_key` (`env X not set` when it is
/// unset), then a bearer token, then a roster-declared `auth = none`.
pub(crate) fn identity_credential(
    config: &CodexConfig,
    id: &ReviewerIdentity,
    launcher: &str,
    anonymous: bool,
    login_timeout: u64,
) -> CredentialResult {
    let name = &id.provider;
    let table = resolve_provider_table(config, name);
    let mut openai_auth = name == "openai";
    if !openai_auth {
        if let Some(t) = table {
            if let Some(e) = t.entry("requires_openai_auth") {
                if e.supported && e.kind == "boolean" && e.value.as_deref() == Some("true") {
                    openai_auth = true;
                }
            }
        }
    }
    if openai_auth {
        return get_codex_login_status(launcher, login_timeout);
    }
    let table = match table {
        Some(t) => t,
        None => return CredentialResult::unknown(format!("no [model_providers.{name}] table")),
    };
    let ek = config::get_toml_string(Some(table), "env_key");
    let bt = config::get_toml_string(Some(table), "experimental_bearer_token");
    let mut env_name = String::new();
    if ek.present && ek.reason.is_empty() {
        env_name = ek.value.trim().to_string();
    }
    if !env_name.is_empty() {
        if let Ok(v) = std::env::var(&env_name) {
            if !v.trim().is_empty() {
                return CredentialResult::ok(format!("env {env_name} set"));
            }
        }
    }
    if bt.present && bt.reason.is_empty() && !bt.value.is_empty() {
        return CredentialResult::ok("bearer token in config");
    }
    if !env_name.is_empty() {
        return CredentialResult::missing(format!("env {env_name} not set"));
    }
    if anonymous {
        return CredentialResult::ok("declared anonymous in the roster");
    }
    CredentialResult::missing("no env_key/bearer token in the table")
}

/// `Format-RowVerdict`.
fn format_row_verdict(v: &PreflightVerdict, engine: &str) -> String {
    if v.state == "available" {
        // (wave 8 = plugin wave 30) a window at 80 % or more:
        // "available (low quota: 5-hour window 84 % until 18:32)"
        if !v.quota_warning.is_empty() {
            return format!("available ({})", v.quota_warning);
        }
        return "available".into();
    }
    if v.state == "unavailable" {
        if let Some(c) = v
            .credential
            .as_ref()
            .filter(|_| v.kind == "credentials" && engine != "codex")
        {
            return format!("unavailable ({})", c.reason);
        }
        return format!("unavailable ({})", v.reason);
    }
    if v.kind == "unknown" {
        if let Some(c) = &v.credential {
            if !c.reason.is_empty() {
                return format!("unknown ({})", c.reason);
            }
        }
    }
    let reason = v.reason.strip_prefix("unknown: ").unwrap_or(&v.reason);
    format!("unknown ({reason})")
}

/// A synthetic verdict for the config-unreadable / set-problem / table-unusable rows,
/// so the no-roster availability view can render them.
fn synthetic_verdict(verdict: &str) -> PreflightVerdict {
    let state = if verdict.starts_with("unknown") {
        "unknown"
    } else {
        "unavailable"
    };
    // reason = verdict minus the `<word> (...)` wrapper
    let reason = {
        let re = regex::Regex::new(r"^\w+ \((.*)\)$").unwrap();
        re.captures(verdict)
            .map(|c| c[1].to_string())
            .unwrap_or_else(|| verdict.to_string())
    };
    PreflightVerdict {
        state: state.into(),
        preflight: String::new(),
        reason,
        refusal: String::new(),
        label: String::new(),
        kind: "config".into(),
        hit: None,
        until: None,
        credential: None,
        burst: false,
        plan_quota: None,
        quota_warning: String::new(),
    }
}

fn limit_json(r: &c3_core::health::Record) -> Value {
    json!({
        "when": r.when,
        "message": r.message,
        "retry_after": if r.retry_after_iso.is_empty() { Value::Null } else { Value::String(r.retry_after_iso.clone()) },
    })
}

fn failure_json(r: &c3_core::health::Record) -> Value {
    json!({
        "class": r.class,
        "code": r.code,
        "when": r.when,
        "message": r.message,
        "retry_after": if r.retry_after_iso.is_empty() { Value::Null } else { Value::String(r.retry_after_iso.clone()) },
    })
}

fn effort_models_json(e: &EffortModels) -> Value {
    match e {
        EffortModels::Any => json!("any"),
        EffortModels::List(l) => json!(l),
        EffortModels::None => Value::Null,
    }
}

fn effort_column(row: &Row) -> String {
    let vocab = &row.effort_vocabulary;
    match (&row.effort_models, row.engine.as_str()) {
        (EffortModels::List(l), e) if e != "codex" => {
            format!("{vocab} ({} declared models)", l.len())
        }
        (_, e) if e != "codex" => vocab.clone(),
        (EffortModels::Any, _) => format!("{vocab} (any model)"),
        (EffortModels::List(l), _) => format!("{vocab} ({} declared models)", l.len()),
        (EffortModels::None, _) => vocab.clone(),
    }
}

fn print_rows_json(rows: &[Row], outcomes: &[ReplyOutcomes]) {
    let arr: Vec<Value> = rows
        .iter()
        .map(|r| {
            // (A1) the reviewers of this row's provider, with their reply outcomes in the window.
            let reply_outcomes: Vec<Value> = outcomes
                .iter()
                .filter(|o| o.provider == r.name)
                .map(|o| o.json())
                .collect();
            json!({
                "name": r.name,
                "engine": r.engine,
                "kind": r.kind,
                "endpoint": r.endpoint,
                "wire_api": r.wire_api,
                "table": r.table,
                "credentials": r.credentials,
                "effort_vocabulary": r.effort_vocabulary,
                "effort_models": effort_models_json(&r.effort_models),
                "schema_transport": r.schema_transport,
                "last_limit": r.last_limit.clone().unwrap_or(Value::Null),
                "last_failure": r.last_failure.clone().unwrap_or(Value::Null),
                "roster_position": r.roster_position.map(Value::from).unwrap_or(Value::Null),
                "roster_positions": r.roster_positions,
                "roster_selected": r.roster_selected,
                "verdict": r.verdict,
                "health_source": r.health_source,
                "quota": r.quota.clone().unwrap_or(Value::Null),
                "reply_outcomes": reply_outcomes,
            })
        })
        .collect();
    println!(
        "{}",
        serde_json::to_string_pretty(&Value::Array(arr)).unwrap()
    );
}

/// (0.2.19, F02-2) The tail of the "would select" line for a roster that marks an active acceptor:
/// that line is the plain walk's pick, while the standing purposes draw an acceptor first - said,
/// so the walk's pick is not read as the standing one. `""` for an unmarked roster (the line as
/// before).
fn acceptor_draw_note(roster: &Roster) -> &'static str {
    if roster.active_entries().any(|e| e.acceptor) {
        "; acceptance and core-contract draw an acceptor first (c3 router explain --purpose acceptance)"
    } else {
        ""
    }
}

fn print_table(
    ctx: &Ctx,
    rows: &[Row],
    where_: &str,
    clock: &DateTime<FixedOffset>,
    health_source: &str,
    walk: &Option<Walk>,
    availability_line: &str,
) {
    let not_found = if !ctx.config.exists {
        " (not found - Codex runs on its built-in defaults)"
    } else {
        ""
    };
    println!("codex config: {where_}{not_found}");
    let read_at = clock.with_timezone(&Local).format("%Y-%m-%d %H:%M");
    println!(
        "endpoint health: {health_source}, read at {read_at} - the ledgers of THIS repository"
    );

    let with_roster = ctx.roster.exists;
    let cols: Vec<&str> = if with_roster {
        vec![
            "verdict",
            "name",
            "roster",
            "kind",
            "endpoint",
            "credentials",
            "effort",
            "limit",
            "quota",
        ]
    } else {
        vec![
            "verdict",
            "name",
            "kind",
            "endpoint",
            "credentials",
            "effort",
            "limit",
            "quota",
        ]
    };
    // header + rows as maps of col -> string
    let mut lines: Vec<HashMap<&str, String>> = Vec::new();
    let mut header = HashMap::new();
    for (k, v) in [
        ("verdict", "VERDICT"),
        ("name", "PROVIDER"),
        ("roster", "ROSTER"),
        ("kind", "KIND"),
        ("endpoint", "ENDPOINT"),
        ("credentials", "CREDENTIALS"),
        ("effort", "EFFORT"),
        ("limit", "LAST FAILURE"),
        ("quota", "QUOTA"),
    ] {
        header.insert(k, v.to_string());
    }
    lines.push(header);
    for r in rows {
        let positions: Vec<String> = ctx
            .roster
            .entries
            .iter()
            .filter(|e| e.provider == r.name && e.engine == r.engine)
            .map(|e| format!("{}{}", e.position, routing_marks(e)))
            .collect();
        let mut failure_label = String::new();
        if let Some(f) = &r.last_failure {
            failure_label = f["class"].as_str().unwrap_or("").to_string();
            if f["class"].as_str() == Some("quota") {
                if let Some(ra) = f["retry_after"].as_str() {
                    failure_label = format!("quota until {ra}");
                }
            }
        }
        let limit = match &r.last_failure {
            Some(f) => format!(
                "{failure_label}: {} - {}",
                f["when"].as_str().unwrap_or(""),
                f["message"].as_str().unwrap_or("")
            ),
            None => "-".into(),
        };
        let mut m = HashMap::new();
        m.insert("verdict", r.verdict.clone());
        m.insert("name", r.name.clone());
        m.insert(
            "roster",
            if positions.is_empty() {
                "-".into()
            } else {
                positions.join(",")
            },
        );
        m.insert("kind", r.kind.clone());
        m.insert(
            "endpoint",
            if r.endpoint.is_empty() {
                "-".into()
            } else {
                r.endpoint.clone()
            },
        );
        m.insert("credentials", r.credentials.clone());
        m.insert("effort", effort_column(r));
        m.insert("limit", limit);
        // (wave 8 = plugin wave 30) QUOTA last: the newest observed windows of the endpoint.
        // The built-in openai row keeps its live health text; every other plan with budget windows
        // (wave 9: kimi `/usages`, a snapshot) fills QUOTA in the same style.
        let mut quota_text = r
            .quota
            .as_ref()
            .and_then(|q| q["text"].as_str())
            .filter(|t| !t.is_empty())
            .map(|t| t.to_string())
            .or_else(|| {
                let group: Vec<_> = ctx
                    .roster
                    .entries
                    .iter()
                    .filter(|e| e.provider == r.name && e.engine == r.engine)
                    .cloned()
                    .collect();
                let mut keys: Vec<String> = Vec::new();
                for e in &group {
                    let k = crate::budget::budget_key(e);
                    if !k.is_empty() && !keys.contains(&k) {
                        keys.push(k);
                    }
                }
                if keys.is_empty() {
                    return None;
                }
                let mut cells: Vec<(String, String)> = Vec::new();
                for k in &keys {
                    let sub: Vec<_> = group
                        .iter()
                        .filter(|e| crate::budget::budget_key(e) == *k)
                        .cloned()
                        .collect();
                    let plan_arg = if k == "openai-account" {
                        ""
                    } else {
                        sub.first().map(|e| e.plan.as_str()).unwrap_or("")
                    };
                    // (0.2.16, F02-3) a failed live read is named (`fetch failed: auth`), and a
                    // reading kept from before it says its age, instead of an empty cell
                    let (windows, failure) = crate::budget::plan_windows_and_failure(
                        plan_arg,
                        &sub,
                        ctx.utc_now,
                        !ctx.no_network,
                    );
                    if let Some(cell) =
                        crate::budget::providers_quota_text(&windows, &failure, ctx.utc_now)
                    {
                        cells.push((k.clone(), cell));
                    }
                }
                if cells.is_empty() {
                    return None;
                }
                if cells.len() == 1 {
                    return Some(cells.into_iter().next().unwrap().1);
                }
                let joined: Vec<String> = cells
                    .into_iter()
                    .map(|(k, cell)| {
                        let tag = k
                            .split(':')
                            .nth(1)
                            .unwrap_or_else(|| k.strip_prefix("agy-").unwrap_or(&k));
                        format!("{tag}: {cell}")
                    })
                    .collect();
                Some(joined.join(" | "))
            })
            .unwrap_or_else(|| "-".to_string());
        // (0.2.4, reviewer-protection) when an active protected entry of this row's group is held by
        // its reserve, note it on the row (VERDICT stays available, like "low quota" is added).
        let mut held_notes: Vec<String> = Vec::new();
        for e in ctx.roster.entries.iter().filter(|e| {
            !e.inactive && e.provider == r.name && e.engine == r.engine && e.reserve_percent > 0
        }) {
            if let Some(note) =
                crate::budget::entry_reserve_hold(&ctx.roster, e, ctx.utc_now, !ctx.no_network)
            {
                if !held_notes.contains(&note) {
                    held_notes.push(note);
                }
            }
        }
        for held_note in held_notes {
            if quota_text == "-" {
                quota_text = format!("held (reserve): {held_note}");
            } else {
                quota_text.push_str(&format!("; held (reserve): {held_note}"));
            }
        }
        m.insert("quota", quota_text);
        lines.push(m);
    }
    let mut width: HashMap<&str, usize> = HashMap::new();
    for col in &cols {
        let w = lines
            .iter()
            .map(|l| l.get(col).map(|s| s.chars().count()).unwrap_or(0))
            .max()
            .unwrap_or(0);
        width.insert(col, w);
    }
    for l in &lines {
        let parts: Vec<String> = cols
            .iter()
            .map(|col| pad_right(l.get(col).cloned().unwrap_or_default(), width[col]))
            .collect();
        println!("{}", parts.join("  ").trim_end());
    }
    if with_roster {
        let path = &ctx.roster.path;
        if let (Some(entry), Some(id)) = (
            walk.as_ref().and_then(|w| w.entry.as_ref()),
            walk.as_ref().and_then(|w| w.identity.as_ref()),
        ) {
            let _ = entry;
            let mut line = format!(
                "roster: {path} -> would select {}",
                format_reviewer_lineage(&id.provider, &id.model, &id.engine)
            );
            let skipped = &walk.as_ref().unwrap().skipped;
            if !skipped.is_empty() {
                line.push_str(&format!(" (skipped: {})", format_roster_skips(skipped)));
            }
            line.push_str(acceptor_draw_note(&ctx.roster));
            println!("{line}");
        } else {
            let skipped = walk.as_ref().map(|w| w.skipped.clone()).unwrap_or_default();
            println!(
                "roster: {path} -> no entry is available (skipped: {})",
                format_roster_skips(&skipped)
            );
        }
    }
    let av = availability_line
        .strip_prefix("codex-consult: ")
        .unwrap_or(availability_line);
    println!("availability: {av}");
    // (ext.c3.inactive) the operator sees WHICH plans/labels are hidden (not their model names),
    // so a missing reviewer is not a mystery; agents get no provider/model names from this.
    if with_roster && !ctx.roster.inactive.is_empty() {
        println!(
            "inactive (hidden): {} - see ext.c3.inactive in {}",
            ctx.roster.inactive.join(", "),
            ctx.roster.path
        );
    }
    // (unknown-engine skip) a half-upgraded machine reading a roster written by a newer c3: the
    // entry is kept inactive rather than refusing the whole roster, and the operator sees why.
    if with_roster {
        for w in &ctx.roster.warnings {
            println!("warning: {w}");
        }
    }
}

/// (0.2.19) The routing marks of a roster entry as `c3 providers` and `c3 router explain` show them:
/// ` [acceptor]`, ` [stand-in for #<n>]`; `""` for an entry with neither.
pub(crate) fn routing_marks(e: &RosterEntry) -> String {
    let mut s = String::new();
    if e.acceptor {
        s.push_str(" [acceptor]");
    }
    if let Some(p) = e.stands_in_for {
        s.push_str(&format!(" [stand-in for #{p}]"));
    }
    s
}

fn pad_right(s: String, w: usize) -> String {
    let len = s.chars().count();
    if len >= w {
        s
    } else {
        format!("{s}{}", " ".repeat(w - len))
    }
}

fn print_short_json(
    line: &str,
    health_source: &str,
    records: &[AvailabilityRecord],
    roster: &Roster,
    outcomes: &[ReplyOutcomes],
    unspent: &[String],
    session_line: Option<&str>,
) {
    let entries: Vec<Value> = records
        .iter()
        .map(|r| {
            // (A1) this entry's reply outcomes in the ledger window (`null` when it has none).
            let ro = outcomes
                .iter()
                .find(|o| o.provider == r.provider && o.model == r.model)
                .map(|o| o.json())
                .unwrap_or(Value::Null);
            json!({
                "position": r.position,
                "provider": r.provider,
                "model": r.model,
                "engine": r.engine,
                "lineage": r.lineage,
                "group": r.group,
                "state": r.state,
                "kind": r.kind,
                "reason": r.reason,
                "short": r.short,
                "hit": r.hit.map(|h| Value::String(format_offset_iso(h))).unwrap_or(Value::Null),
                "until": r.until.map(|u| Value::String(format_offset_iso(u))).unwrap_or(Value::Null),
                "reply_outcomes": ro,
            })
        })
        .collect();
    let obj = json!({
        "line": line,
        "health_source": health_source,
        "total": records.len(),
        "available": records.iter().filter(|r| r.state == "available").count(),
        "out": records.iter().filter(|r| r.state == "out").count(),
        "not_checked": records.iter().filter(|r| r.state == "not checked").count(),
        "roster": if roster.exists { Value::String(roster.path.clone()) } else { Value::Null },
        "warnings": roster.warnings.clone(),
        "roster_session": session_line,
        "unspent": unspent,
        "entries": entries,
    });
    println!("{}", serde_json::to_string_pretty(&obj).unwrap());
}

// --------------------------------------------------------------------------- runtime helpers

/// (wave 8 = plugin wave 30) Turn on the live source of the built-in openai endpoint's quota windows
/// (the codex home's newest rollout, [`c3_core::quota::account_window`]) when the machine-wide health
/// is on (`CODEX_CONSULT_HEALTH` not `none`), as the plugin's `Get-EndpointWindow` reads it.
pub fn enable_quota_live_source() {
    let home = get_codex_home();
    let on = c3_core::health::machine_health_path(&home).is_some();
    c3_core::quota::set_live_codex_home(on.then_some(home));
}

pub(crate) fn get_codex_home() -> String {
    if let Ok(h) = std::env::var("CODEX_HOME") {
        if !h.is_empty() {
            return win_sep(h);
        }
    }
    let home = std::env::var("HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("USERPROFILE").ok().filter(|s| !s.is_empty()));
    match home {
        Some(h) => win_sep(Path::new(&h).join(".codex").to_string_lossy().to_string()),
        None => String::new(),
    }
}

/// On Windows, `Join-Path` renders `\` separators; match it so a `CODEX_HOME` given
/// with `/` still displays and compares the way the PowerShell bridge prints it.
fn win_sep(s: String) -> String {
    if cfg!(windows) {
        s.replace('/', "\\")
    } else {
        s
    }
}

pub(crate) fn get_codex_config_path() -> String {
    let home = get_codex_home();
    if home.is_empty() {
        return String::new();
    }
    Path::new(&home)
        .join("config.toml")
        .to_string_lossy()
        .to_string()
}

pub(crate) fn read_codex_config(path: &str) -> CodexConfig {
    if path.is_empty() {
        return config_not_found(path);
    }
    match c3_core::run_fs::read_bounded(path) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes).to_string();
            scan_config_text(path, &text)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => config_not_found(path),
        Err(e) => {
            let why = match e.kind() {
                std::io::ErrorKind::InvalidInput => "it is not a file".to_string(),
                _ => c3_core::one_line(&e.to_string()),
            };
            config_unreadable(
                path,
                &format!("the Codex config '{path}' could not be read: {why}"),
            )
        }
    }
}

pub(crate) fn get_consult_clock_peek() -> Result<DateTime<FixedOffset>, String> {
    let raw = std::env::var("CODEX_CONSULT_NOW").unwrap_or_default();
    if raw.trim().is_empty() {
        return Ok(Local::now().fixed_offset());
    }
    let items: Vec<&str> = raw
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    let iso = regex::Regex::new(
        r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}(:[0-9]{2})?([+-][0-9]{2}:[0-9]{2}|Z)$",
    )
    .unwrap();
    let mut parsed: Vec<DateTime<FixedOffset>> = Vec::new();
    for item in &items {
        if !iso.is_match(item) {
            return Err(malformed_now(&raw, item));
        }
        // normalize_iso adds ":00" seconds when the token omits them
        match DateTime::parse_from_rfc3339(&normalize_iso(item)) {
            Ok(dt) => parsed.push(dt),
            Err(_) => return Err(malformed_now(&raw, item)),
        }
    }
    // -Peek, first evaluation (call index 0)
    Ok(parsed[0])
}

fn normalize_iso(s: &str) -> String {
    // add ":00" seconds if absent before offset/Z
    let re = regex::Regex::new(r"^(\d{4}-\d{2}-\d{2}T\d{2}:\d{2})([+-]\d{2}:\d{2}|Z)$").unwrap();
    if let Some(c) = re.captures(s) {
        return format!("{}:00{}", &c[1], &c[2]);
    }
    s.to_string()
}

fn malformed_now(raw: &str, item: &str) -> String {
    format!("CODEX_CONSULT_NOW='{raw}' is malformed: bad token '{item}' (a test hook: ISO timestamps with an offset, e.g. 2026-09-24T13:59:59+08:00, comma-separated)")
}

pub fn resolve_repo_root(cwd: &Path) -> PathBuf {
    let out = repo_root_command(cwd).output();
    let top = match &out {
        Ok(o) if o.status.success() => Some(String::from_utf8_lossy(&o.stdout).into_owned()),
        _ => None,
    };
    repo_root_from_toplevel(cwd, top.as_deref())
}

/// The `git rev-parse --show-toplevel` of [`resolve_repo_root`], run in `cwd` with git's optional
/// locks off (`GIT_OPTIONAL_LOCKS=0`, as every other git call of the branch checks: it never
/// refreshes or locks the index).
fn repo_root_command(cwd: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(cwd)
        .args(["rev-parse", "--show-toplevel"])
        .env("GIT_OPTIONAL_LOCKS", "0");
    cmd
}

/// The repository root from `git rev-parse --show-toplevel`'s stdout (`None`: git failed): its first
/// line, canonicalised when possible (without the Windows verbatim prefix); `cwd` itself when git
/// failed or printed nothing. (`setup::branches::hook_line` runs the same query through its own,
/// deadline-bound runner.)
pub fn repo_root_from_toplevel(cwd: &Path, toplevel: Option<&str>) -> PathBuf {
    let first = toplevel
        .and_then(|s| s.lines().next())
        .unwrap_or("")
        .trim()
        .to_string();
    if first.is_empty() {
        return cwd.to_path_buf();
    }
    match std::fs::canonicalize(&first) {
        Ok(p) => dunce_simplify(p),
        Err(_) => PathBuf::from(first),
    }
}

/// The path without the Windows verbatim prefix that canonicalize adds.
pub fn dunce_simplify(p: PathBuf) -> PathBuf {
    let plain = without_verbatim(&p.to_string_lossy());
    plain.map_or(p, PathBuf::from)
}

/// `\\?\C:\x` as `C:\x`, and `\\?\UNC\server\share` as `\\server\share`: without its prefix alone a
/// share's path would be a relative one. `None`: there is no such prefix.
fn without_verbatim(path: &str) -> Option<String> {
    let rest = path.strip_prefix(r"\\?\")?;
    Some(match rest.get(..4) {
        Some(unc) if unc.eq_ignore_ascii_case(r"UNC\") => format!(r"\\{}", &rest[4..]),
        _ => rest.to_string(),
    })
}

/// The collab directory of `--collab-dir` (a relative path resolves against the repository root).
/// (0.2.5, S2 F36-4) It NEVER moves C3's project folder: a collab path inside it follows a move
/// already made, and a `.c3/...` spelling on a repository that has not moved reads the legacy path
/// ([`crate::state_dir::collab_dir`]). The default for every command; only a real consultation or
/// work start uses [`resolve_collab_root_moving`]. The result is canonical, EXCEPT (0.2.5, F60-1)
/// when a component of the path below the repository root is a link: then it is the path as named
/// from the repository root ([`crate::state_dir::linked_below_root`]), never the link's target.
pub fn resolve_collab_root(repo_root: &Path, collab_dir: &str) -> PathBuf {
    resolve_collab_root_with(repo_root, collab_dir, false)
}

/// (0.2.5, S2 F36-4) [`resolve_collab_root`] for a caller that starts a real consultation or work
/// run: a `.c3/...` collab path on a repository that still has `.eck/` makes the one-time move first
/// ([`crate::state_dir::collab_dir_moving`]).
pub fn resolve_collab_root_moving(repo_root: &Path, collab_dir: &str) -> PathBuf {
    resolve_collab_root_with(repo_root, collab_dir, true)
}

fn resolve_collab_root_with(repo_root: &Path, collab_dir: &str, may_move: bool) -> PathBuf {
    let dir = if collab_dir.is_empty() {
        ".collab"
    } else {
        collab_dir
    };
    let p = Path::new(dir);
    let joined = if p.is_absolute() {
        p.to_path_buf()
    } else {
        repo_root.join(p)
    };
    // (0.2.5, S1) a collab path inside C3's project folder follows its move from `.eck/` to `.c3/`
    let joined = if may_move {
        crate::state_dir::collab_dir_moving(repo_root, joined)
    } else {
        crate::state_dir::collab_dir(repo_root, joined)
    };
    // (0.2.5, F62-2) `.` and `..` by TEXT before anything else looks at the path - the way a
    // collab path is classified and the way `c3 work` takes it (F61-3). The file system applies
    // `..` to the TARGET of a link before it (not on Windows, whose path API resolves it by
    // text): `link/../.collab` passed the link check below as the repository's own `.collab` and
    // was then canonicalised, in the spelling it was given, to a directory beside the link's
    // target - an external anchor, followed. One spelling from here to the run start.
    let joined = crate::state_dir::lexical(&joined);
    // (0.2.5, F60-1) a link on the collab path BELOW the repository root is never resolved here.
    // Its canonical form would read as a directory outside the repository - the operator's own
    // anchor, which a run follows - and the run's records would go where a link that arrived with
    // a clone points. Kept as it is named, every run start meets the link itself and refuses it
    // (`state_dir::run_dirs`); a reader reads through it by path, as before.
    if let Some(named) = crate::state_dir::linked_below_root(repo_root, &joined) {
        return named;
    }
    // GetFullPath-like normalisation
    std::fs::canonicalize(&joined)
        .map(dunce_simplify)
        .unwrap_or(joined)
}

// ---- roster concentration warning (roster balance, wish b)

/// (roster balance) The window a concentration warning looks back over.
pub const CONCENTRATION_WINDOW_DAYS: i64 = 14;
/// (roster balance) The floor of consultations in the window below which no warning is raised.
pub const CONCENTRATION_MIN: usize = 10;
/// (roster balance) The share (per cent) above which one reviewer triggers the warning.
pub const CONCENTRATION_PCT: f64 = 50.0;

/// (roster balance) One reviewer carried more than [`CONCENTRATION_PCT`] of this repository's
/// consultations in the window.
#[derive(Debug, Clone, PartialEq)]
pub struct Concentration {
    /// `provider :: model`.
    pub reviewer: String,
    pub count: usize,
    pub total: usize,
    /// The rounded share, per cent.
    pub percent: i64,
}

impl Concentration {
    /// The one-line warning (`providers --short` and the long view print it).
    pub fn line(&self) -> String {
        format!(
            "concentration: {} answered {} of {} consultations in {} days ({} %) - name another reviewer with --provider",
            self.reviewer, self.count, self.total, CONCENTRATION_WINDOW_DAYS, self.percent
        )
    }
}

/// (roster balance) The `(reviewer, when)` pairs of recorded consultations: `provider :: model`
/// and the parsed `when`. A consult with no reviewer identity or no parseable timestamp is left out.
fn concentration_pairs(consults: &[Value]) -> Vec<(String, DateTime<FixedOffset>)> {
    let mut out = Vec::new();
    for c in consults {
        let rev = c.get("reviewer");
        let provider = rev
            .and_then(|r| r.get("provider"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let model = rev
            .and_then(|r| r.get("model"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if provider.is_empty() && model.is_empty() {
            continue;
        }
        let when = c.get("when").and_then(|v| v.as_str()).unwrap_or("");
        if let Ok(dt) = DateTime::parse_from_rfc3339(when) {
            out.push((c3_core::lineage::format_lineage(provider, model), dt));
        }
    }
    out
}

/// (roster balance) Compute the concentration warning from `(reviewer, when)` pairs and the clock:
/// a pair whose timestamp lies in `[now - CONCENTRATION_WINDOW_DAYS, now]` counts, and when at least
/// [`CONCENTRATION_MIN`] counted, a reviewer whose share is STRICTLY above [`CONCENTRATION_PCT`]
/// triggers (the top reviewer; ties broken by name for a stable result). Pure: no clock, no I/O.
fn concentration_warning(
    pairs: &[(String, DateTime<FixedOffset>)],
    now: DateTime<Utc>,
) -> Option<Concentration> {
    let cutoff = now - chrono::Duration::days(CONCENTRATION_WINDOW_DAYS);
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut total = 0usize;
    for (reviewer, when) in pairs {
        let w = when.with_timezone(&Utc);
        if w >= cutoff && w <= now {
            total += 1;
            *counts.entry(reviewer.clone()).or_insert(0) += 1;
        }
    }
    if total < CONCENTRATION_MIN {
        return None;
    }
    // the busiest reviewer (ties: the lexicographically first name, so the result is deterministic).
    let (reviewer, count) = counts
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))?;
    if (count as f64) * 100.0 > CONCENTRATION_PCT * total as f64 {
        let percent = (count as f64 * 100.0 / total as f64).round() as i64;
        Some(Concentration {
            reviewer,
            count,
            total,
            percent,
        })
    } else {
        None
    }
}

// ---- per-reviewer reply outcomes (A1)

/// (A1) One reviewer's reply outcomes over this repository's ledger window
/// ([`CONCENTRATION_WINDOW_DAYS`]): a usable reply, and (F11-12) a failed run by the KIND of reply it
/// preserved - its raw reply kept as the `.reply.json` sidecar (the bridge failed a reply that
/// exists, e.g. a tree post-check), only a salvaged Markdown `.partial.md` (a timeout, a raw run),
/// or none. Lets an operator see that a reviewer's "failures" are bridge false negatives before
/// dropping it from the roster.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReplyOutcomes {
    pub provider: String,
    pub model: String,
    pub usable: usize,
    /// Failed, the raw reply kept as the `.reply.json` sidecar.
    pub failed_sidecar: usize,
    /// Failed, only a salvaged Markdown partial kept.
    pub failed_partial: usize,
    /// Failed, no reply kept.
    pub failed_no_reply: usize,
    /// (0.2.5 D1, F11-12) Failed, a kept reply (sidecar or partial) recorded, but its file is gone
    /// (deleted since): not counted as kept.
    pub failed_gone: usize,
}

impl ReplyOutcomes {
    /// `provider :: model`.
    pub fn reviewer(&self) -> String {
        c3_core::lineage::format_lineage(&self.provider, &self.model)
    }

    /// The `--json` object. `failed_with_reply` is the failed runs that kept a reply of either kind
    /// (the sidecar or a partial).
    fn json(&self) -> Value {
        json!({
            "reviewer": self.reviewer(),
            "provider": self.provider,
            "model": self.model,
            "usable": self.usable,
            "failed_reply_json": self.failed_sidecar,
            "failed_partial": self.failed_partial,
            "failed_with_reply": self.failed_sidecar + self.failed_partial,
            "failed_no_reply": self.failed_no_reply,
            "failed_reply_gone": self.failed_gone,
        })
    }
}

/// (A1) Count each reviewer's reply outcomes from the recorded consultations whose `when` lies in
/// `[now - CONCENTRATION_WINDOW_DAYS, now]`: a usable `bridge_outcome` ([`c3_core::health::
/// is_usable_outcome`]) is usable; (F11-12) a `failed...` one is counted by the kind of reply its
/// entry records it preserved (`reply_kept`: `sidecar` / `partial` / `none`) - an older entry
/// without that record by its `reply_json` (a sidecar) or `partial_reply` (a partial), else none;
/// anything else (no outcome) is not counted. (0.2.5 D1, F11-12) A kept reply whose recorded file
/// `present` says is no longer there (`present(entry, recorded path)`) is counted as "recorded, file
/// gone", not as kept. Sorted by reviewer. Pure: no clock, no I/O of its own.
fn reply_outcomes(
    consults: &[Value],
    now: DateTime<Utc>,
    present: &dyn Fn(&Value, &str) -> bool,
) -> Vec<ReplyOutcomes> {
    let cutoff = now - chrono::Duration::days(CONCENTRATION_WINDOW_DAYS);
    let mut by: std::collections::BTreeMap<(String, String), ReplyOutcomes> =
        std::collections::BTreeMap::new();
    for c in consults {
        let rev = c.get("reviewer");
        let field = |k: &str| {
            rev.and_then(|r| r.get(k))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        };
        let (provider, model) = (field("provider"), field("model"));
        if provider.is_empty() && model.is_empty() {
            continue;
        }
        let when = c.get("when").and_then(|v| v.as_str()).unwrap_or("");
        let in_window = DateTime::parse_from_rfc3339(when)
            .map(|d| {
                let w = d.with_timezone(&Utc);
                w >= cutoff && w <= now
            })
            .unwrap_or(false);
        if !in_window {
            continue;
        }
        let outcome = c
            .get("bridge_outcome")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let text = |k: &str| c.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let kept = match c.get("reply_kept").and_then(|v| v.as_str()) {
            Some(k) => k.to_string(),
            // an older entry: the same rule the ledger now records it by
            None => crate::consult::orchestrate::reply_kept_kind(
                &text("reply_json"),
                &text("partial_reply"),
            )
            .to_string(),
        };
        let usable = c3_core::health::is_usable_outcome(outcome);
        if !usable && !outcome.starts_with("failed") {
            continue;
        }
        let e = by
            .entry((provider.clone(), model.clone()))
            .or_insert_with(|| ReplyOutcomes {
                provider,
                model,
                ..Default::default()
            });
        if usable {
            e.usable += 1;
        } else {
            // (0.2.5 D1) a kept reply counts only while its recorded file is still there
            let file = match kept.as_str() {
                "sidecar" => text("reply_json"),
                "partial" => text("partial_reply"),
                _ => String::new(),
            };
            match kept.as_str() {
                "sidecar" | "partial" if !file.is_empty() && !present(c, &file) => {
                    e.failed_gone += 1
                }
                "sidecar" => e.failed_sidecar += 1,
                "partial" => e.failed_partial += 1,
                _ => e.failed_no_reply += 1,
            }
        }
    }
    by.into_values().collect()
}

/// (0.2.5 D1, F11-12) Where each recorded consultation's task directory is, so a kept reply's
/// recorded path (relative to its task directory: `handoffs/NN-...reply.json`) can be checked:
/// every task ledger of the collab directory, by consult id.
struct KeptReplyFiles {
    task_dirs: HashMap<String, PathBuf>,
}

impl KeptReplyFiles {
    /// Read the consult ids of every task ledger under `collab_root` (nothing when unreadable).
    fn read(collab_root: &Path) -> KeptReplyFiles {
        let mut task_dirs: HashMap<String, PathBuf> = HashMap::new();
        if let Ok(rd) = std::fs::read_dir(collab_root) {
            for dir in rd.filter_map(|e| e.ok()).map(|e| e.path()) {
                let Ok(text) = c3_core::run_fs::read_bounded_text(dir.join("sessions.json")) else {
                    continue;
                };
                let Ok(data) = serde_json::from_str::<Value>(&text) else {
                    continue;
                };
                for c in data
                    .pointer("/codex/consults")
                    .and_then(|v| v.as_array())
                    .into_iter()
                    .flatten()
                {
                    if let Some(id) = c.get("consult_id").and_then(|v| v.as_str()) {
                        if !id.is_empty() {
                            task_dirs.insert(id.to_string(), dir.clone());
                        }
                    }
                }
            }
        }
        KeptReplyFiles { task_dirs }
    }

    /// Whether the recorded file `rel` of the consultation `c` is still there. A consultation whose
    /// task directory is not known (no consult id - an older entry) counts as present, as before.
    fn present(&self, c: &Value, rel: &str) -> bool {
        let Some(dir) = c
            .get("consult_id")
            .and_then(|v| v.as_str())
            .and_then(|id| self.task_dirs.get(id))
        else {
            return true;
        };
        dir.join(rel).is_file()
    }
}

/// (A1) The long view's reply-outcome block: a header and one line per reviewer (only `provider`'s
/// reviewers when it is non-empty); nothing when the window holds no consultation.
fn reply_outcome_lines(outcomes: &[ReplyOutcomes], provider: &str) -> Vec<String> {
    let shown: Vec<&ReplyOutcomes> = outcomes
        .iter()
        .filter(|o| provider.is_empty() || o.provider == provider)
        .collect();
    if shown.is_empty() {
        return Vec::new();
    }
    let mut out = vec![format!(
        "reply outcomes in {CONCENTRATION_WINDOW_DAYS} days (usable / failed, raw reply kept as .reply.json / failed, only a Markdown partial kept / failed, no reply kept / failed, kept reply recorded but its file gone):"
    )];
    for o in shown {
        out.push(format!(
            "  {}: {} / {} / {} / {} / {}",
            o.reviewer(),
            o.usable,
            o.failed_sidecar,
            o.failed_partial,
            o.failed_no_reply,
            o.failed_gone
        ));
    }
    out
}

fn count_task_ledgers(collab_root: &Path) -> usize {
    if !collab_root.is_dir() {
        return 0;
    }
    std::fs::read_dir(collab_root)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.path().is_dir() && e.path().join("sessions.json").is_file())
                .count()
        })
        .unwrap_or(0)
}

/// (wave 26b, D13) The machine-wide health file's endpoint records as synthetic consults, so a
/// repository's endpoint-health checks fold in what other repositories of the machine recorded.
/// Empty when `CODEX_CONSULT_HEALTH=none`, no file, or an unreadable one.
pub(crate) fn machine_health_consults() -> Vec<Value> {
    match c3_core::health::machine_health_path(&get_codex_home()) {
        Some(p) => c3_core::health::machine_endpoint_consults_all(&p),
        None => Vec::new(),
    }
}

/// [`read_all_task_consults`] plus the machine-wide health records (wave 26b, D13), for endpoint
/// -health decisions (a preflight or a roster walk); never for ratings/routing.
pub(crate) fn read_all_task_consults_health(collab_root: &Path) -> Vec<Value> {
    let mut all = read_all_task_consults(collab_root);
    all.extend(machine_health_consults());
    all
}

pub(crate) fn read_all_task_consults(collab_root: &Path) -> Vec<Value> {
    let mut all = Vec::new();
    if !collab_root.is_dir() {
        return all;
    }
    let rd = match std::fs::read_dir(collab_root) {
        Ok(rd) => rd,
        Err(_) => return all,
    };
    for entry in rd.filter_map(|e| e.ok()) {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let f = p.join("sessions.json");
        if !f.is_file() {
            continue;
        }
        if let Ok(text) = c3_core::run_fs::read_bounded_text(&f) {
            if let Ok(data) = serde_json::from_str::<Value>(&text) {
                if let Some(consults) = data
                    .get("codex")
                    .and_then(|c| c.get("consults"))
                    .and_then(|c| c.as_array())
                {
                    for c in consults {
                        if !c.is_null() {
                            all.push(c.clone());
                        }
                    }
                }
            }
        }
    }
    all
}

// ---- roster path + reading

fn get_roster_path() -> (String, bool, bool) {
    let p = std::env::var("CODEX_CONSULT_ROSTER").unwrap_or_default();
    let p = p.trim().to_string();
    if p.eq_ignore_ascii_case("none") {
        return (String::new(), true, true);
    }
    if !p.is_empty() {
        let path = if Path::new(&p).is_absolute() {
            p
        } else {
            std::env::current_dir()
                .unwrap_or_default()
                .join(&p)
                .to_string_lossy()
                .to_string()
        };
        return (path, true, false);
    }
    let home = get_codex_home();
    let default = if home.is_empty() {
        String::new()
    } else {
        Path::new(&home)
            .join("codex-consult-roster.json")
            .to_string_lossy()
            .to_string()
    };
    (default, false, false)
}

pub(crate) fn read_reviewer_roster() -> Result<Roster, String> {
    let (path, from_env, disabled) = get_roster_path();
    let mut r = Roster {
        path: path.clone(),
        disabled,
        ..Default::default()
    };
    if disabled {
        return Ok(r);
    }
    if !path.is_empty() && from_env && matches!(Path::new(&path).try_exists(), Ok(false)) {
        return Err(format!(
            "the reviewer roster '{path}' named by CODEX_CONSULT_ROSTER does not exist; unset CODEX_CONSULT_ROSTER to use <codex home>/codex-consult-roster.json when it exists, or set it to none for no roster."
        ));
    }
    if path.is_empty() {
        return Ok(r);
    }
    match std::fs::metadata(&path) {
        Ok(m) if m.is_file() => {}
        Ok(_) => return Err(roster_refusal(&path, "it is not a file")),
        // only a file that is not there is no roster
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(r),
        Err(e) => return Err(roster_refusal(&path, &c3_core::one_line(&e.to_string()))),
    }
    r.exists = true;
    let text = c3_core::run_fs::read_bounded_text(&path).unwrap_or_default();
    roster_from_text(&path, &text)
}

/// Where the roster lies; empty when there is none to read.
pub(crate) fn roster_path() -> PathBuf {
    PathBuf::from(get_roster_path().0)
}

/// The roster file's text as it lies there; `None`: no roster, or it cannot be read.
pub(crate) fn roster_text() -> Option<String> {
    let (path, _, disabled) = get_roster_path();
    (!disabled && !path.is_empty())
        .then(|| c3_core::run_fs::read_bounded_text(&path).ok())
        .flatten()
}

/// The roster as `text` gives it, by every rule a run applies - what [`read_reviewer_roster`] loads
/// and what an edit must still pass before it is written.
pub(crate) fn roster_from_text(path: &str, text: &str) -> Result<Roster, String> {
    if text.trim().is_empty() {
        return Err(roster_refusal(path, "it is empty or could not be read"));
    }
    let home = std::env::var("HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("USERPROFILE").ok());
    let mut validated = validate_roster(path, text, home.as_deref());
    if !validated.error.is_empty() {
        return Err(validated.error);
    }
    // (M7b-b) The C3-only `http` reviewers under the top-level `ext.c3.reviewers` extension: the
    // plugin validates `ext` as an object and ignores its content, so http reviewers live there
    // and never among the plugin-visible entries. C3 validates them and appends them AFTER the
    // plugin's entries (positions continue the numbering), so the panel and `c3 providers` — which
    // iterate `roster.entries` — see them exactly as they see the plugin's own entries.
    if let Ok(data) = serde_json::from_str::<serde_json::Value>(text) {
        match c3_core::roster_ext::parse_ext_reviewers(&data, validated.entries.len()) {
            Ok(http_reviewers) => {
                for hr in &http_reviewers {
                    validated.entries.push(hr.to_entry());
                }
                validated.http_reviewers = http_reviewers;
            }
            Err(why) => return Err(roster_refusal(path, &why)),
        }
    }
    // (0.2.19) every stands_in_for again, now over the whole roster: an http reviewer may stand in
    // for a plugin entry (or a plugin entry for an http reviewer).
    if let Err(why) = c3_core::roster::resolve_stand_ins(&mut validated.entries) {
        return Err(roster_refusal(path, &why));
    }
    // (ext.c3.inactive) Re-mark every entry now that the http reviewers are appended, so an
    // inactive plan/label that names an http route carries the flag too.
    validated.apply_inactive();
    Ok(validated)
}

// ---- launcher discovery

pub(crate) fn find_on_path(name: &str) -> Option<String> {
    let path = std::env::var_os("PATH")?;
    let has_ext = Path::new(name).extension().is_some();
    let pathext: Vec<String> = if cfg!(windows) && !has_ext {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
            .split(';')
            .map(|s| s.to_string())
            .collect()
    } else {
        vec![]
    };
    for dir in std::env::split_paths(&path) {
        let direct = dir.join(name);
        if direct.is_file() {
            return Some(direct.to_string_lossy().to_string());
        }
        for ext in &pathext {
            let cand = dir.join(format!("{name}{ext}"));
            if cand.is_file() {
                return Some(cand.to_string_lossy().to_string());
            }
        }
    }
    None
}

fn resolve_from_sources(sources: &[(String, &str)]) -> Result<Option<String>, String> {
    for (candidate, label) in sources {
        if candidate.is_empty() {
            continue;
        }
        if Path::new(candidate).exists() {
            let abs = std::fs::canonicalize(candidate)
                .map(dunce_simplify)
                .unwrap_or_else(|_| PathBuf::from(candidate));
            return Ok(Some(abs.to_string_lossy().to_string()));
        }
        if let Some(found) = find_on_path(candidate) {
            return Ok(Some(found));
        }
        return Err(format!(
            "{label} '{candidate}' is not a file and not an application on PATH."
        ));
    }
    Ok(None)
}

pub fn resolve_codex_launcher(explicit: &str) -> Result<String, String> {
    let sources = vec![
        (explicit.to_string(), "-CodexExe"),
        (
            std::env::var("CODEX_CONSULT_EXE").unwrap_or_default(),
            "CODEX_CONSULT_EXE",
        ),
    ];
    if let Some(l) = resolve_from_sources(&sources)? {
        return Ok(l);
    }
    for name in launcher_names("codex") {
        if let Some(found) = find_on_path(name) {
            return Ok(found);
        }
    }
    Ok(String::new())
}

pub(crate) fn resolve_engine_launcher(
    engine: &str,
    explicit: &str,
) -> Result<Option<String>, String> {
    if engine.is_empty() || engine == "codex" {
        return Ok(Some(resolve_codex_launcher(explicit)?));
    }
    let spec = match engine_spec(engine) {
        Some(s) => s,
        None => return Ok(None),
    };
    let sources = vec![
        (explicit.to_string(), "-EngineExe"),
        (
            std::env::var(spec.exe_env).unwrap_or_default(),
            spec.exe_env,
        ),
    ];
    if let Some(l) = resolve_from_sources(&sources)? {
        return Ok(Some(l));
    }
    for name in launcher_names(engine) {
        if let Some(found) = find_on_path(name) {
            return Ok(Some(found));
        }
    }
    for (env, rel) in install_launchers(engine) {
        if let Ok(base) = std::env::var(env) {
            if !base.trim().is_empty() {
                let cand = Path::new(&base).join(rel);
                if cand.is_file() {
                    let abs = std::fs::canonicalize(&cand)
                        .map(dunce_simplify)
                        .unwrap_or(cand);
                    return Ok(Some(abs.to_string_lossy().to_string()));
                }
            }
        }
    }
    Ok(None)
}

fn resolve_engine_exe_binding(roster: &Roster, provider: &str) -> Result<String, String> {
    let others: Vec<&str> = c3_core::lineage::ENGINE_NAMES
        .iter()
        .copied()
        .filter(|e| *e != "codex")
        .collect();
    if !provider.is_empty() {
        if let Some(pe) = find_roster_entry(roster, provider, "") {
            if pe.engine != "codex" {
                return Ok(pe.engine.clone());
            }
            return Err(format!(
                "-EngineExe: the roster entry {} for -Provider {provider} is engine codex, which takes -CodexExe",
                pe.position
            ));
        }
    }
    let mut used: Vec<String> = Vec::new();
    if roster.exists {
        for e in &roster.entries {
            if e.engine != "codex" && !used.contains(&e.engine) {
                used.push(e.engine.clone());
            }
        }
    }
    if used.len() == 1 {
        return Ok(used[0].clone());
    }
    if used.len() > 1 {
        Err(format!(
            "-EngineExe is ambiguous: the reviewer roster has entries of the engines {}; pass -Engine <{}> to name the one it launches",
            used.join(" and "),
            others.join("|")
        ))
    } else {
        Err(format!(
            "-EngineExe names the launcher of an engine other than codex: pass -Engine <{}> with it",
            others.join("|")
        ))
    }
}

/// Why the provider `provider` of `engine` is off for every launcher, or `None`. An active entry of
/// this label and engine answers it. Without one it is off when its entries are, when its name is on
/// the inactive list, and - for a provider that only the Codex config knows - when it reaches the
/// endpoint of an entry that is off: which plan pays there cannot be told, so it is not used until
/// an active entry names it. A provider whose endpoint C3 cannot read is not judged by it.
pub(crate) fn off_in_roster(
    roster: &Roster,
    config: &CodexConfig,
    provider: &str,
    engine: &str,
) -> Option<String> {
    let engine_of = |e: &RosterEntry| {
        if e.engine.is_empty() {
            "codex".to_string()
        } else {
            e.engine.clone()
        }
    };
    let engine = if engine.is_empty() { "codex" } else { engine };
    let mut listed = roster.off_as(provider).1;
    for e in &roster.entries {
        if e.provider == provider && engine_of(e) == engine {
            if !e.inactive {
                return None;
            }
            listed = true;
        }
    }
    if listed {
        return Some(format!(
            "'{provider}' is switched off in the roster (ext.c3.inactive)"
        ));
    }
    if engine == "codex" {
        off_endpoint(
            roster,
            config,
            provider,
            &codex_provider_host(config, provider),
        )
    } else {
        None
    }
}

/// Why a run of `provider` that reaches the endpoint `host` (its effective one, however it was
/// named) is off: a switched-off entry reaches it, and no active entry of this label does. `None` for
/// an unreadable host (`""`).
pub(crate) fn off_endpoint(
    roster: &Roster,
    config: &CodexConfig,
    provider: &str,
    host: &str,
) -> Option<String> {
    if host.is_empty() {
        return None;
    }
    let lab = c3_core::claude::lab_of_host(host);
    let reaches = |e: &&RosterEntry| {
        let entry_host = match (e.engine.as_str(), &e.endpoint) {
            ("" | "codex", _) => codex_provider_host(config, &e.provider),
            (_, Some(endpoint)) => endpoint.host_name.clone(),
            // the CLI's own sign-in names the host per model
            ("qwen", None) => qwen_login_host(&e.model),
            // a lab's own CLI reaches that lab's endpoint
            (own, None) => {
                return !lab.is_empty() && crate::roster_tree::engine_lab(own) == lab;
            }
        };
        entry_host.eq_ignore_ascii_case(host)
    };
    let mut on = roster.active_entries().filter(|e| e.provider == provider);
    if on.any(|e| reaches(&e)) {
        return None;
    }
    let off = roster.entries.iter().filter(|e| e.inactive).find(reaches)?;
    Some(format!(
        "'{provider}' reaches {host}, the endpoint of roster entry #{}, which is switched off, and no active entry names it",
        off.position
    ))
}

/// The host the qwen CLI's own settings name for `model`; `""` when they cannot be read or do not say
/// it plainly (and in a reading child, which never reads them).
pub(crate) fn qwen_login_host(model: &str) -> String {
    if crate::budget::in_reading_child() {
        return String::new();
    }
    crate::engines::qwen::qwen_user_settings_path()
        .and_then(|p| crate::engines::qwen::read_user_sign_in(&p))
        .ok()
        .and_then(|s| {
            let entry = c3_core::qwen::login_entry(&s, model).ok()?;
            (!entry.expands).then(|| entry.host.clone())
        })
        .unwrap_or_default()
}

/// The endpoint host of a provider table of the Codex config; `""` when it has none C3 can read (the
/// built-in `openai` among them).
fn codex_provider_host(config: &CodexConfig, provider: &str) -> String {
    let table = c3_core::config::provider_table(config, provider);
    let Some(key) = table.table_key.filter(|_| table.ok) else {
        return String::new();
    };
    let name = format!("[model_providers.{provider}]");
    c3_core::config::provider_endpoint(config, &key, &name, "config.toml").host
}

pub(crate) fn find_roster_entry<'a>(
    roster: &'a Roster,
    provider: &str,
    model: &str,
) -> Option<&'a RosterEntry> {
    if !roster.exists {
        return None;
    }
    let by_provider: Vec<&RosterEntry> = roster
        .entries
        .iter()
        .filter(|e| e.provider == provider)
        .collect();
    if by_provider.is_empty() {
        return None;
    }
    // of several candidates one that is on wins over an earlier one that is off
    let first = |of: &dyn Fn(&RosterEntry) -> bool| {
        let hits = || by_provider.iter().copied().filter(|e| of(e));
        hits().find(|e| !e.inactive).or_else(|| hits().next())
    };
    if !model.is_empty() && by_provider.len() > 1 {
        if let Some(exact) = first(&|e| e.model == model) {
            return Some(exact);
        }
    }
    first(&|_| true)
}

// ---- credential subprocess checks

/// What reading the rest of a pipe takes when the program ended right at its limit.
const LAST_READ: Duration = Duration::from_millis(250);

/// Run a program and give its exit code and output; `None`: it did not start, or did not end within
/// `timeout`, which holds for the reading of its output too.
pub(crate) fn run_with_timeout(
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Option<(i32, String, String)> {
    // .cmd / .bat launchers go through cmd.exe on Windows.
    let (prog, all_args): (String, Vec<String>) = if cfg!(windows)
        && Path::new(program)
            .extension()
            .map(|e| {
                let e = e.to_string_lossy().to_lowercase();
                e == "cmd" || e == "bat"
            })
            .unwrap_or(false)
    {
        let mut v = vec!["/c".to_string(), program.to_string()];
        v.extend(args.iter().map(|s| s.to_string()));
        ("cmd".to_string(), v)
    } else {
        (
            program.to_string(),
            args.iter().map(|s| s.to_string()).collect(),
        )
    };
    let mut cmd = Command::new(&prog);
    cmd.args(&all_args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // (wave 27 / 27b) a launcher probe (login status, models, `--version`) gets no host marker.
    crate::engines::scrub_host_markers(&mut cmd);
    let spawned_at = chrono::Utc::now();
    let mut child = cmd.spawn().ok()?;
    let out = crate::bounded::Drain::of(child.stdout.take().unwrap());
    let err = crate::bounded::Drain::of(child.stderr.take().unwrap());
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                // a helper that keeps a pipe open is left alone and holds the answer back until the
                // limit only; what lies in a pipe at the limit is still taken
                let by = (start + timeout).max(Instant::now() + LAST_READ);
                let (o, e) = (out.take(by).0, err.take(by).0);
                return Some((status.code().unwrap_or(-1), o, e));
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    // the launcher may be a script (`cmd /c x.cmd`): what it started ends with it
                    crate::bounded::stop_held_tree(child.id(), spawned_at);
                    let _ = child.kill();
                    crate::engines::subprocess::root_exited_within(&mut child, 10_000);
                    return None;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(_) => return None,
        }
    }
}

/// (0.2.16, F06-1) The sign-in of a reviewer or worker child ([`crate::budget::in_reading_child`]):
/// not checked - a child starts no sign-in probe of a vendor CLI and asks no vendor.
pub(crate) fn child_sign_in_not_checked() -> CredentialResult {
    CredentialResult::with_detail(
        State::Unknown,
        "sign-in not checked",
        "not checked (inside a C3 child: no sign-in probe)".to_string(),
    )
}

pub(crate) fn get_codex_login_status(launcher: &str, timeout_sec: u64) -> CredentialResult {
    // (0.2.16, F06-1) a child starts no `codex login status`
    if crate::budget::in_reading_child() {
        return child_sign_in_not_checked();
    }
    // (wave 27c, D4) the launcher probe never fails open. C3 scrubs the host markers from the probe
    // CHILD's environment directly, so a simulated start-info scrub failure alone
    // (`CODEX_CONSULT_TEST_PROBE_SCRUB_FAIL`) does NOT stop the probe — it still runs from a clean
    // environment (D4 F30-4). Only when the markers ALSO cannot be hidden at all
    // (`CODEX_CONSULT_TEST_HIDE_FAIL`, the transactional-hide failure) is there no safe way to start
    // the probe: it is SKIPPED and the credential is `unknown` (a real run is then refused).
    let scrub_fail = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_PROBE_SCRUB_FAIL")
        .map(|v| v.trim() == "1")
        .unwrap_or(false);
    if scrub_fail && crate::engines::host_marker_hide_failure().is_some() {
        return CredentialResult::unknown(
            "not checked - `codex login status` was skipped: the start-info block could not be scrubbed (test hook CODEX_CONSULT_TEST_PROBE_SCRUB_FAIL)",
        );
    }
    if launcher.is_empty() {
        return CredentialResult::unknown(
            "codex CLI not found, `codex login status` could not run",
        );
    }
    match run_with_timeout(
        launcher,
        &["login", "status"],
        Duration::from_secs(timeout_sec),
    ) {
        None => CredentialResult::unknown(format!(
            "`codex login status` did not finish within {timeout_sec} s"
        )),
        Some((code, out, err)) => {
            let merged = format!("{out}\n{err}");
            let lines: Vec<String> = merged
                .split(['\r', '\n'])
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect();
            let logged_in = lines.iter().find(|l| l.contains("Logged in"));
            if code == 0 {
                if let Some(li) = logged_in {
                    return CredentialResult::ok(li.clone());
                }
            }
            let first = lines
                .first()
                .cloned()
                .unwrap_or_else(|| format!("exit {code}"));
            CredentialResult::missing(first)
        }
    }
}

pub(crate) fn get_agy_models_status(launcher: &str, timeout_sec: u64) -> CredentialResult {
    if launcher.is_empty() {
        return CredentialResult::missing("agy CLI not found on PATH");
    }
    match run_with_timeout(launcher, &["models"], Duration::from_secs(timeout_sec)) {
        None => CredentialResult::unknown(format!(
            "`agy models` did not finish within {timeout_sec} s"
        )),
        Some((code, out, err)) => {
            let out_lines: Vec<&str> = out
                .split(['\r', '\n'])
                .filter(|l| !l.trim().is_empty())
                .collect();
            let merged = format!("{out}\n{err}");
            let all_lines: Vec<String> = merged
                .split(['\r', '\n'])
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect();
            let model_re = regex::Regex::new(r"^\S+\t").unwrap();
            let models = out_lines.iter().filter(|l| model_re.is_match(l)).count();
            if code == 0 && models >= 1 {
                return CredentialResult::ok(format!("signed in ({models} models)"));
            }
            let auth_re =
                regex::Regex::new(r"(?i)log ?in|sign in|signed in|\bauth|unauthenticated").unwrap();
            if let Some(al) = all_lines.iter().find(|l| auth_re.is_match(l)) {
                return CredentialResult::missing(format!("`agy models`: {al}"));
            }
            let first = all_lines
                .last()
                .cloned()
                .unwrap_or_else(|| "no output".into());
            CredentialResult::unknown(format!(
                "`agy models` exit {code} without a model list ({first})"
            ))
        }
    }
}

// ---- muse local sign-in

fn muse_auth_path() -> String {
    let h = if cfg!(windows) {
        std::env::var("USERPROFILE").ok().filter(|s| !s.is_empty())
    } else {
        std::env::var("HOME").ok().filter(|s| !s.is_empty())
    };
    let h = h.or_else(|| std::env::var("HOME").ok().filter(|s| !s.is_empty()));
    match h {
        Some(h) => Path::new(&h)
            .join(".config")
            .join("muse")
            .join("auth.json")
            .to_string_lossy()
            .to_string(),
        None => String::new(),
    }
}

pub(crate) struct MuseInfo {
    state: State,
    reason: String,
    cause: String,
    mechanism: String,
}

pub(crate) fn muse_credential_info() -> MuseInfo {
    const SHOWN: &str = "~/.config/muse/auth.json";
    let backend = std::env::var("TBH_CREDENTIAL_BACKEND")
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    let path = muse_auth_path();
    let mut info = MuseInfo {
        state: State::Unknown,
        reason: String::new(),
        cause: String::new(),
        mechanism: String::new(),
    };
    if backend != "file" {
        let b = if backend.is_empty() {
            "not set".to_string()
        } else {
            format!("'{backend}'")
        };
        info.cause = format!("TBH_CREDENTIAL_BACKEND is {b}: the keychain backend cannot be read");
        info.reason = format!("sign-in not checkable: TBH_CREDENTIAL_BACKEND is {b} (the keychain backend cannot be read; set TBH_CREDENTIAL_BACKEND=file - required on Windows - and run `muse login`)");
        return info;
    }
    if path.is_empty() {
        info.cause = "no home directory (USERPROFILE / HOME)".into();
        info.reason = "sign-in not checkable: no home directory (USERPROFILE / HOME)".into();
        return info;
    }
    if !Path::new(&path).is_file() {
        info.state = State::Missing;
        info.cause = format!("{SHOWN} does not exist");
        info.reason = format!("not signed in: {SHOWN} does not exist (run `muse login` with TBH_CREDENTIAL_BACKEND=file)");
        return info;
    }
    let text = c3_core::run_fs::read_bounded_text(&path).unwrap_or_default();
    if text.trim().is_empty() {
        info.cause = format!("{SHOWN} is empty or could not be read");
        info.reason = format!("sign-in not checkable: {SHOWN} is empty or could not be read");
        return info;
    }
    let data: Value = match serde_json::from_str::<Value>(&text) {
        Ok(v) if v.is_object() => v,
        Ok(_) => {
            info.cause = format!("{SHOWN} is not a JSON object");
            info.reason = format!("sign-in not checkable: {SHOWN} is not a JSON object");
            return info;
        }
        Err(_) => {
            info.cause = format!("{SHOWN} does not parse as JSON");
            info.reason = format!("sign-in not checkable: {SHOWN} does not parse as JSON");
            return info;
        }
    };
    let meta = data
        .get("providers")
        .filter(|p| p.is_object())
        .and_then(|p| p.get("meta"))
        .filter(|m| m.is_object());
    match meta {
        None => {
            info.state = State::Missing;
            info.cause = format!("{SHOWN} has no Meta sign-in (providers.meta)");
            info.reason = format!(
                "not signed in: {SHOWN} has no Meta sign-in (providers.meta; run `muse login`)"
            );
        }
        Some(m) => match m
            .get("mechanism")
            .and_then(|x| x.as_str())
            .filter(|s| !s.trim().is_empty())
        {
            None => {
                info.cause = format!("providers.meta in {SHOWN} names no mechanism");
                info.reason =
                    format!("sign-in not checkable: providers.meta in {SHOWN} names no mechanism");
            }
            Some(mech) => {
                info.state = State::Ok;
                let re = regex::Regex::new(r"^[A-Za-z][A-Za-z0-9_.-]{0,31}$").unwrap();
                info.mechanism = if re.is_match(mech) {
                    mech.to_string()
                } else {
                    "unrecognized".to_string()
                };
                info.reason = format!(
                    "signed in ({SHOWN}: providers.meta, mechanism {})",
                    info.mechanism
                );
            }
        },
    }
    info
}

fn get_muse_sign_in() -> CredentialResult {
    let c = muse_credential_info();
    CredentialResult::new(c.state, c.reason)
}

/// (C3) Why a mimo roster entry would be refused before launch (`""` = it would not): the billing
/// guard without `ext.c3.api_billing: "accepted"` (auth endpoint: an endpoint that is not the Xiaomi
/// MiMo Token Plan; auth login: an `ext.c3.login_provider` that is not a Token Plan one), or a model
/// id that is not a MiMo one. (A login entry without that key gets its provider from `mimo models`
/// at run time - a missing or ambiguous sign-in is the turn's refusal, not a row block.)
pub(crate) fn mimo_entry_block(e: &RosterEntry) -> String {
    let why = match e.endpoint.as_ref().filter(|_| e.auth == "endpoint") {
        Some(ep) => c3_core::mimo::billing_problem(&ep.host_name, e.api_billing_accepted, true),
        None if e.login_provider.is_empty() => String::new(),
        None => {
            c3_core::mimo::login_billing_problem(&e.login_provider, e.api_billing_accepted, true)
        }
    };
    if !why.is_empty() {
        return why.trim_end_matches('.').to_string();
    }
    let mp = c3_core::mimo::model_problem(&e.model);
    if !mp.is_empty() {
        return format!("the mimo model {mp}");
    }
    String::new()
}

/// (C3) Why a qwen roster entry would be refused before launch (`""` = it would not): a model id
/// of another shape, or the billing guard without `ext.c3.api_billing: "accepted"` - auth
/// endpoint: a host that is not one of the installed plan presets; auth login: the user's settings
/// entry for the model (read through the visitor; never in a reading child) on such a host. A login
/// entry whose settings cannot be read or define no such model is the credential's `missing`, not a
/// row block.
pub(crate) fn qwen_entry_block(e: &RosterEntry) -> String {
    let mp = c3_core::qwen::model_problem(&e.model);
    if !mp.is_empty() {
        return format!("the qwen model {mp}");
    }
    let why = match e.endpoint.as_ref().filter(|_| e.auth == "endpoint") {
        Some(ep) => c3_core::qwen::billing_problem(&ep.host_name, e.api_billing_accepted, true),
        None if crate::budget::in_reading_child() => String::new(),
        None => crate::engines::qwen::qwen_user_settings_path()
            .and_then(|p| crate::engines::qwen::read_user_sign_in(&p))
            .ok()
            .and_then(|s| {
                c3_core::qwen::login_entry(&s, &e.model).ok().map(|entry| {
                    c3_core::qwen::login_billing_problem(entry, e.api_billing_accepted, true)
                })
            })
            .unwrap_or_default(),
    };
    why.trim_end_matches('.').to_string()
}

pub(crate) fn get_muse_launch_block() -> String {
    const SHOWN: &str = "~/.config/muse/auth.json";
    for name in ["META_API_KEY", "MODEL_API_KEY"] {
        if let Ok(v) = std::env::var(name) {
            if !v.trim().is_empty() {
                return format!("{name} is set: a muse run would bill per token instead of the Muse Code subscription; unset it (the muse process would inherit it)");
            }
        }
    }
    let c = muse_credential_info();
    if c.state == State::Ok && c.mechanism == "oauth" {
        return String::new();
    }
    if !c.mechanism.is_empty() && c.mechanism != "oauth" {
        return format!("the Muse sign-in in {SHOWN} uses mechanism '{}', not oauth: a muse run would not bill the Muse Code subscription; sign in with `muse login`", c.mechanism);
    }
    let cause = if !c.cause.is_empty() {
        c.cause
    } else {
        c.reason
    };
    format!("the Muse sign-in is not established as oauth ({cause}): a muse run might bill per token instead of the Muse Code subscription; set TBH_CREDENTIAL_BACKEND=file and run `muse login`")
}

// ---- grok local sign-in

/// A local engine's sign-in check, dispatched by engine (both deterministic file reads): grok
/// reads `~/.grok/auth.json`, kimi/vibe/mcode/zcode/muse their own files; any other engine has
/// none (unknown).
pub(crate) fn local_engine_sign_in(engine: &str) -> CredentialResult {
    if engine == "grok" {
        get_grok_sign_in()
    } else if engine == "kimi" {
        get_kimi_sign_in()
    } else if engine == "vibe" {
        get_vibe_sign_in()
    } else if engine == "mcode" {
        get_mcode_sign_in()
    } else if engine == "zcode" {
        get_zcode_sign_in()
    } else if engine == "muse" {
        get_muse_sign_in()
    } else {
        // (C3) mimo has no local sign-in file: its endpoint's key variable is checked by
        // `crate::engines::mimo::mimo_credential` before this dispatch is reached (qwen likewise:
        // `crate::engines::qwen::qwen_credential`)
        CredentialResult::unknown(format!("no local sign-in check for engine '{engine}'"))
    }
}

fn parse_vibe_auth_mechanism(path: &Path, shown: &str) -> CredentialResult {
    let raw = match c3_core::run_fs::read_bounded_text(path) {
        Ok(s) => s,
        Err(_) => {
            return CredentialResult::missing(format!(
                "not signed in: {shown} missing and MISTRAL_API_KEY not set (run `vibe`)"
            ));
        }
    };
    let valid = serde_json::from_str::<serde_json::Value>(&raw)
        .ok()
        .and_then(|v| {
            v.get("mechanism")
                .and_then(|m| m.as_str())
                .map(|m| !m.trim().is_empty())
        })
        .unwrap_or(false);
    if valid {
        CredentialResult::ok(format!("signed in ({shown}) - Mistral Vibe plan"))
    } else {
        CredentialResult::missing(format!(
            "not signed in: {shown} is invalid or empty and MISTRAL_API_KEY not set (run `vibe`)"
        ))
    }
}

/// `Get-VibeSignIn`: checks `$VIBE_HOME/auth_mechanism.json` / `~/.vibe/auth_mechanism.json`
/// (browser Pro login / keyring) or non-empty `MISTRAL_API_KEY`. Never reads credential values.
fn get_vibe_sign_in() -> CredentialResult {
    if std::env::var("MISTRAL_API_KEY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
    {
        return CredentialResult::ok("signed in (env MISTRAL_API_KEY set)".to_string());
    }
    const SHOWN: &str = "~/.vibe/auth_mechanism.json";
    let vibe_home = std::env::var("VIBE_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty());
    let home_dir = if let Some(vh) = vibe_home {
        Some(vh)
    } else {
        let h = if cfg!(windows) {
            std::env::var("USERPROFILE").ok().filter(|s| !s.is_empty())
        } else {
            std::env::var("HOME").ok().filter(|s| !s.is_empty())
        }
        .or_else(|| std::env::var("HOME").ok().filter(|s| !s.is_empty()));
        h.map(|p| Path::new(&p).join(".vibe").to_string_lossy().into_owned())
    };
    let Some(dir) = home_dir else {
        return CredentialResult::unknown(
            "sign-in not checkable: no VIBE_HOME / home directory".to_string(),
        );
    };
    parse_vibe_auth_mechanism(&Path::new(&dir).join("auth_mechanism.json"), SHOWN)
}

/// `Get-VibeHarness`: `vibe <version>` from `<launcher> --version` (15 s), else
/// `vibe (version unknown)`.
pub(crate) fn get_vibe_harness(launcher: &str) -> String {
    if launcher.trim().is_empty() {
        return "vibe (version unknown)".to_string();
    }
    let mut ver = String::new();
    if let Some((code, out, err)) =
        run_with_timeout(launcher, &["--version"], Duration::from_secs(15))
    {
        if code == 0 {
            let merged = format!("{out} {err}");
            for tok in merged.split_whitespace() {
                if muse_version_token(tok) {
                    ver = tok.to_string();
                    break;
                }
            }
        }
    }
    if ver.is_empty() {
        "vibe (version unknown)".to_string()
    } else {
        format!("vibe {}", ver.trim_start_matches('v'))
    }
}

fn has_nonempty_auth_file(dir: &Path, depth: usize) -> bool {
    if depth == 0 {
        return false;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return false;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        if p.is_dir() {
            if has_nonempty_auth_file(&p, depth - 1) {
                return true;
            }
        } else if p.is_file() {
            let is_lock = p
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("lock"));
            if !is_lock && std::fs::metadata(&p).map(|m| m.len() > 0).unwrap_or(false) {
                return true;
            }
        }
    }
    false
}

pub(crate) fn parse_mcode_auth(dir: &Path, shown: &str) -> CredentialResult {
    let auth_json = dir.join("auth.json");
    if let Ok(raw) = c3_core::run_fs::read_bounded_text(&auth_json) {
        if !raw.trim().is_empty() && serde_json::from_str::<serde_json::Value>(&raw).is_ok() {
            return CredentialResult::ok(format!("signed in ({shown}/auth.json) - MiniMax Code"));
        }
    }
    let cfg_yaml = dir.join("config.yaml");
    if let Ok(raw) = c3_core::run_fs::read_bounded_text(&cfg_yaml) {
        if raw.contains("minimax_api:") {
            return CredentialResult::ok(format!("signed in ({shown}/config.yaml) - MiniMax API"));
        }
    }
    if has_nonempty_auth_file(&dir.join("auth"), 3) {
        return CredentialResult::ok(format!("signed in ({shown}/auth) - MiniMax Code"));
    }
    CredentialResult::missing(
        "not signed in: set MINIMAX_API_KEY or run `mcode login --region global`".to_string(),
    )
}

/// (0.2.16, F03-4) The sign-in verdict of a set `MINIMAX_API_KEY`: signed in, unless the last
/// MiniMax quota read that sent this key was rejected (401 / 403 / the vendor's auth code) at
/// `rejected_at` with no good read since - then the key alone is not a sign-in.
fn mcode_env_key_sign_in(rejected_at: Option<DateTime<Utc>>) -> CredentialResult {
    match rejected_at {
        None => CredentialResult::ok("signed in (env MINIMAX_API_KEY set)".to_string()),
        Some(at) => CredentialResult::missing(format!(
            "not signed in: env MINIMAX_API_KEY is set, but the MiniMax quota check rejected it at {} (auth) - fix the key, or unset it to use `mcode login --region global`",
            format_offset_iso(c3_core::quota::to_local(at.fixed_offset()))
        )),
    }
}

/// `Get-McodeSignIn`: checks `MINIMAX_API_KEY` env var (never its value) or `$MINIMAX_DATA_DIR` /
/// `~/.minimax` (`auth.json`, `config.yaml` with `minimax_api:`, or non-empty files under `auth/`).
/// (0.2.16, F03-4) A set key the last quota read rejected is not signed in.
fn get_mcode_sign_in() -> CredentialResult {
    if std::env::var("MINIMAX_API_KEY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
    {
        return mcode_env_key_sign_in(crate::budget::env_key_rejected(
            "minimax",
            "MINIMAX_API_KEY",
        ));
    }
    const SHOWN: &str = "~/.minimax";
    let dir = std::env::var("MINIMAX_DATA_DIR")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            let h = if cfg!(windows) {
                std::env::var("USERPROFILE").ok().filter(|s| !s.is_empty())
            } else {
                std::env::var("HOME").ok().filter(|s| !s.is_empty())
            }
            .or_else(|| std::env::var("HOME").ok().filter(|s| !s.is_empty()));
            h.map(|p| {
                Path::new(&p)
                    .join(".minimax")
                    .to_string_lossy()
                    .into_owned()
            })
        });
    let Some(dir) = dir else {
        return CredentialResult::unknown(
            "sign-in not checkable: no MINIMAX_DATA_DIR / home directory".to_string(),
        );
    };
    parse_mcode_auth(Path::new(&dir), SHOWN)
}

pub(crate) fn parse_zcode_credentials(path: &Path, shown: &str) -> CredentialResult {
    let raw = match c3_core::run_fs::read_bounded_text(path) {
        Ok(s) => s,
        Err(_) => {
            return CredentialResult::missing(
                "not signed in: set ZAI_API_KEY or run `zcode login zai`".to_string(),
            );
        }
    };
    let valid = serde_json::from_str::<serde_json::Value>(&raw)
        .ok()
        .and_then(|v| {
            v.as_object().map(|obj| {
                obj.keys()
                    .any(|k| k.starts_with("account-provider:") || k == "oauth:zai:access_token")
            })
        })
        .unwrap_or(false);
    if valid {
        CredentialResult::ok(format!("signed in ({shown}) - Z.ai GLM Coding Plan"))
    } else {
        CredentialResult::missing(
            "not signed in: set ZAI_API_KEY or run `zcode login zai`".to_string(),
        )
    }
}

/// `Get-ZcodeSignIn`: checks `ZAI_API_KEY` env var or `~/.zcode/v2/credentials.json` keys (never
/// credential values).
fn get_zcode_sign_in() -> CredentialResult {
    if std::env::var("ZAI_API_KEY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
    {
        return CredentialResult::ok("signed in (env ZAI_API_KEY set)".to_string());
    }
    const SHOWN: &str = "~/.zcode/v2/credentials.json";
    let base = std::env::var("ZCODE_DATA_BASE_DIR")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            if cfg!(windows) {
                std::env::var("USERPROFILE").ok().filter(|s| !s.is_empty())
            } else {
                std::env::var("HOME").ok().filter(|s| !s.is_empty())
            }
            .or_else(|| std::env::var("HOME").ok().filter(|s| !s.is_empty()))
        });
    let Some(base) = base else {
        return CredentialResult::unknown(
            "sign-in not checkable: no ZCODE_DATA_BASE_DIR / home directory".to_string(),
        );
    };
    parse_zcode_credentials(
        &Path::new(&base)
            .join(".zcode")
            .join("v2")
            .join("credentials.json"),
        SHOWN,
    )
}

/// `Get-McodeHarness`: `mcode <version>` from `<launcher> --version` (15 s), else
/// `mcode (version unknown)`.
pub(crate) fn get_mcode_harness(launcher: &str) -> String {
    if launcher.trim().is_empty() {
        return "mcode (version unknown)".to_string();
    }
    let mut ver = String::new();
    if let Some((code, out, err)) =
        run_with_timeout(launcher, &["--version"], Duration::from_secs(15))
    {
        if code == 0 {
            let merged = format!("{out} {err}");
            for tok in merged.split_whitespace() {
                if muse_version_token(tok) {
                    ver = tok.to_string();
                    break;
                }
            }
        }
    }
    if ver.is_empty() {
        "mcode (version unknown)".to_string()
    } else {
        format!("mcode {}", ver.trim_start_matches('v'))
    }
}

/// (C3) `mimo <version>` from `mimo --version` (run with C3's mimo home and the reviewer
/// environment, never the operator's own data directory), else `mimo (version unknown)`.
pub(crate) fn get_mimo_harness(launcher: &str) -> String {
    match crate::engines::mimo::mimo_version(launcher) {
        Ok(v) => format!("mimo {v}"),
        Err(_) => "mimo (version unknown)".to_string(),
    }
}

/// (C3) `qwen <version>` from `qwen --version` (run with C3's qwen home, its settings layers and
/// the reviewer environment, never the operator's own home), else `qwen (version unknown)`.
pub(crate) fn get_qwen_harness(launcher: &str) -> String {
    match crate::engines::qwen::qwen_version(launcher) {
        Ok(v) => format!("qwen {v}"),
        Err(_) => "qwen (version unknown)".to_string(),
    }
}

/// `Get-ZcodeHarness`: `zcode <version>` from `zcode --version` (wrapping `.cjs` with `node`),
/// else `zcode (version unknown)`.
pub(crate) fn get_zcode_harness(launcher: &str) -> String {
    if launcher.trim().is_empty() {
        return "zcode (version unknown)".to_string();
    }
    let (prog, argv) =
        crate::engines::zcode::resolve_zcode_command(launcher, vec!["--version".into()]);
    let refs: Vec<&str> = argv.iter().map(|s| s.as_str()).collect();
    let mut ver = String::new();
    if let Some((code, out, err)) = run_with_timeout(&prog, &refs, Duration::from_secs(15)) {
        if code == 0 {
            let merged = format!("{out} {err}");
            for tok in merged.split_whitespace() {
                if muse_version_token(tok) {
                    ver = tok.to_string();
                    break;
                }
            }
        }
    }
    if ver.is_empty() {
        "zcode (version unknown)".to_string()
    } else {
        format!("zcode {}", ver.trim_start_matches('v'))
    }
}

/// `Get-KimiSignIn`: a local check of `~/.kimi-code/credentials/` (never its contents) - kimi stores
/// its managed-oauth token there and has no `models`/`login status` probe. Signed in when the
/// directory holds at least one entry.
fn get_kimi_sign_in() -> CredentialResult {
    let Some(home) = crate::consult::effort::kimi_home() else {
        return CredentialResult::unknown(
            "sign-in not checkable: no home directory (USERPROFILE / HOME)".to_string(),
        );
    };
    let creds = home.join("credentials");
    let shown = if std::env::var_os("KIMI_CODE_HOME").is_some_and(|v| !v.is_empty()) {
        creds.display().to_string()
    } else {
        "~/.kimi-code/credentials".to_string()
    };
    let signed = creds.is_dir()
        && std::fs::read_dir(&creds)
            .map(|mut d| d.next().is_some())
            .unwrap_or(false);
    if signed {
        CredentialResult::ok(format!(
            "signed in ({shown}) - Kimi Code plan (managed oauth)"
        ))
    } else {
        CredentialResult::missing(format!(
            "not signed in: {shown} is empty or missing (run `kimi login`)"
        ))
    }
}

fn grok_auth_path() -> String {
    let h = if cfg!(windows) {
        std::env::var("USERPROFILE").ok().filter(|s| !s.is_empty())
    } else {
        std::env::var("HOME").ok().filter(|s| !s.is_empty())
    };
    let h = h.or_else(|| std::env::var("HOME").ok().filter(|s| !s.is_empty()));
    match h {
        Some(h) => Path::new(&h)
            .join(".grok")
            .join("auth.json")
            .to_string_lossy()
            .to_string(),
        None => String::new(),
    }
}

/// The credential route a grok turn would use, as the providers row / dry-run reports it (D4): the
/// SuperGrok subscription (grok.com oauth) by default, or the xAI API key when the operator opted
/// one in (`C3_GROK_ALLOW_API_KEY=1` with `XAI_API_KEY`/`GROK_CODE_XAI_API_KEY` set). The token
/// itself is never read or logged.
pub(crate) fn grok_credential_route() -> &'static str {
    let api = c3_core::engine::GROK_API_KEY_VARS.iter().any(|k| {
        std::env::var(k)
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
    });
    let allow = std::env::var(c3_core::engine::GROK_ALLOW_API_KEY_VAR)
        .map(|v| v.trim() == "1")
        .unwrap_or(false);
    if api && allow {
        "API key (XAI_API_KEY)"
    } else {
        "subscription (grok.com oauth)"
    }
}

/// `Get-GrokSignIn`: a local file check of `~/.grok/auth.json` (never its contents) plus the
/// billing route. The API-key route needs no oauth file; the subscription route needs the sign-in.
fn get_grok_sign_in() -> CredentialResult {
    const SHOWN: &str = "~/.grok/auth.json";
    let route = grok_credential_route();
    if route.starts_with("API key") {
        return CredentialResult::ok(format!("signed in ({route}); C3_GROK_ALLOW_API_KEY=1"));
    }
    let path = grok_auth_path();
    if path.is_empty() {
        return CredentialResult::unknown(
            "sign-in not checkable: no home directory (USERPROFILE / HOME)".to_string(),
        );
    }
    if Path::new(&path).is_file() {
        CredentialResult::ok(format!("signed in ({SHOWN}) - {route}"))
    } else {
        CredentialResult::missing(format!(
            "not signed in: {SHOWN} does not exist (run `grok login`)"
        ))
    }
}

/// `Get-GrokHarness`: `grok-cli <version>` from `<launcher> --version` (15 s), else
/// `grok-cli (version unknown)`.
pub(crate) fn get_grok_harness(launcher: &str) -> String {
    if launcher.trim().is_empty() {
        return "grok-cli (version unknown)".to_string();
    }
    let mut ver = String::new();
    if let Some((code, out, err)) =
        run_with_timeout(launcher, &["--version"], Duration::from_secs(15))
    {
        if code == 0 {
            let merged = format!("{out} {err}");
            for tok in merged.split_whitespace() {
                if muse_version_token(tok) {
                    ver = tok.to_string();
                    break;
                }
            }
        }
    }
    if ver.is_empty() {
        "grok-cli (version unknown)".to_string()
    } else {
        format!("grok-cli {}", ver.trim_start_matches('v'))
    }
}

/// The engine credential for the CONSULT preflight (no `-NoNetwork`; the health short-circuit
/// still applies): a recorded usable reply on this endpoint answers without a network check;
/// muse reads `auth.json`; agy runs `agy models` (45 s, or `CODEX_CONSULT_TEST_LOGIN_TIMEOUT`).
pub(crate) fn engine_consult_credential(
    id: &ReviewerIdentity,
    launcher: &str,
    health: Option<&EndpointHealth>,
    // (C3, F03-7) the run's roster entry's `ext.c3.api_billing` acceptance (`None`: no entry)
    api_billing: Option<bool>,
) -> CredentialResult {
    let engine = id.engine.as_str();
    // (0.6.0, wave 29) the claude engine: its auth's checks (`claude auth status`, the API key, the
    // endpoint's token variable)
    // (0.2.16, F06-1) a child's preflight (a `--dry-run`) starts no `auth status` / `--version`
    // probe: the `-NoNetwork` form, local checks only
    if engine == "claude" {
        return crate::engines::claude_auth::engine_credential(
            launcher,
            &id.auth,
            id.endpoint.as_ref(),
            health,
            crate::budget::in_reading_child(),
        );
    }
    // (C3) mimo: the sign-in file, or the endpoint's key variable by NAME (the run's harness
    // already ran `--version`); (0.2.17) a reading child's preflight checks no sign-in at all
    if engine == "mimo" {
        return crate::engines::mimo::mimo_credential(
            launcher,
            id.endpoint.as_ref(),
            health
                .and_then(|h| h.recent_usable.as_ref())
                .map(|r| r.age_minutes),
            if crate::budget::in_reading_child() {
                crate::engines::mimo::MimoCheck::NotChecked
            } else {
                crate::engines::mimo::MimoCheck::Local
            },
        );
    }
    // (C3) qwen: the user's settings through the visitor, or the endpoint's key variable by NAME
    // (the run's harness already ran `--version`); a reading child's preflight checks nothing
    if engine == "qwen" {
        return crate::engines::qwen::qwen_credential(
            launcher,
            id.endpoint.as_ref(),
            &id.model,
            api_billing,
            health
                .and_then(|h| h.recent_usable.as_ref())
                .map(|r| r.age_minutes),
            if crate::budget::in_reading_child() {
                crate::engines::qwen::QwenCheck::NotChecked
            } else {
                crate::engines::qwen::QwenCheck::Local
            },
        );
    }
    let spec = match engine_spec(engine) {
        Some(s) => s,
        None => {
            return CredentialResult::unknown(format!("no credential check for engine '{engine}'"))
        }
    };
    if launcher.is_empty() {
        return CredentialResult::missing(format!("{} CLI not found on PATH", spec.command));
    }
    if let Some(h) = health {
        if let Some(ru) = &h.recent_usable {
            return CredentialResult::ok(format!(
                "signed in (usable reply {} min ago)",
                ru.age_minutes
            ));
        }
    }
    if spec.local_sign_in {
        return local_engine_sign_in(engine);
    }
    // (0.2.16, F06-1) a child starts no `agy models`
    if crate::budget::in_reading_child() {
        return child_sign_in_not_checked();
    }
    let mut timeout = 45u64;
    if let Some(hook) = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_LOGIN_TIMEOUT") {
        if let Ok(n) = hook.trim().parse::<u64>() {
            if n > 0 {
                timeout = n;
            }
        }
    }
    get_agy_models_status(launcher, timeout)
}

/// `reviewer.harness` of a CLI engine run (`Get-EngineHarness`): muse reads its version from the
/// install directory (`.muse-version` / `.muse-release-info.json` / `<launcher> --version`); agy
/// has no `--version`, so its version comes from the launcher file's metadata (unavailable on a
/// `.cmd` shim, hence `(version unknown)`). `auth` / `endpoint`: the claude entry's (wave 4g,
/// F32-1: its probe environment), ignored by the other engines.
pub(crate) fn engine_harness(
    engine: &str,
    launcher: &str,
    auth: &str,
    endpoint: Option<&c3_core::claude::ClaudeEndpoint>,
) -> String {
    if engine == "muse" {
        return get_muse_harness(launcher);
    }
    if engine == "grok" {
        return get_grok_harness(launcher);
    }
    if engine == "vibe" {
        return get_vibe_harness(launcher);
    }
    if engine == "mcode" {
        return get_mcode_harness(launcher);
    }
    if engine == "zcode" {
        return get_zcode_harness(launcher);
    }
    if engine == "mimo" {
        return get_mimo_harness(launcher);
    }
    if engine == "qwen" {
        return get_qwen_harness(launcher);
    }
    // (0.6.0, wave 29) claude: `<launcher> --version` in the child environment (`Get-ClaudeHarness`);
    // (wave 4g, F32-1) in the entry's probe environment - the endpoint preflight's probe
    if engine == "claude" {
        return crate::engines::claude_auth::harness(launcher, auth, endpoint);
    }
    // agy (and any other CLI engine): the launcher file's ProductVersion, else version unknown.
    let ver = launcher_file_version(launcher);
    if !ver.trim().is_empty() {
        format!("{engine}-cli {}", ver.trim())
    } else {
        format!("{engine}-cli (version unknown)")
    }
}

/// A best-effort file version of a launcher. On Windows a `.exe` carries a ProductVersion; a
/// `.cmd`/`.bat` shim does not (so agy shims read as "version unknown", matching the plugin).
fn launcher_file_version(_launcher: &str) -> String {
    // c3 does not read PE version resources; a shim launcher has none anyway. Left empty so the
    // harness string is "<engine>-cli (version unknown)", exactly as for a `.cmd` launcher.
    String::new()
}

/// muse version regex: a semver-ish token (`1.3.0`, `9.9.9-fake`, `v2.0`), used by
/// [`get_muse_harness`].
fn muse_version_token(s: &str) -> bool {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"^v?\d+\.\d+(\.\d+)?([.-][0-9A-Za-z.-]+)?$").unwrap())
        .is_match(s)
}

/// `Get-MuseHarness` (D8): `muse-cli <version>` from `.muse-version` next to the launcher, else
/// the `version` of `.muse-release-info.json` there, else `<launcher> --version` (15 s), else
/// `muse-cli (version unknown)`.
pub(crate) fn get_muse_harness(launcher: &str) -> String {
    if launcher.trim().is_empty() {
        return "muse-cli (version unknown)".to_string();
    }
    let mut ver = String::new();
    if let Some(dir) = Path::new(launcher).parent() {
        let vf = dir.join(".muse-version");
        if vf.is_file() {
            if let Ok(text) = c3_core::run_fs::read_bounded_text(&vf) {
                let first = text
                    .split(['\r', '\n'])
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if muse_version_token(&first) {
                    ver = first;
                }
            }
        }
        if ver.is_empty() {
            let rf = dir.join(".muse-release-info.json");
            if rf.is_file() {
                if let Ok(text) = c3_core::run_fs::read_bounded_text(&rf) {
                    if let Ok(v) = serde_json::from_str::<Value>(&text) {
                        if let Some(s) = v.get("version").and_then(|x| x.as_str()) {
                            if muse_version_token(s.trim()) {
                                ver = s.trim().to_string();
                            }
                        }
                    }
                }
            }
        }
    }
    if ver.is_empty() {
        if let Some((code, out, err)) =
            run_with_timeout(launcher, &["--version"], Duration::from_secs(15))
        {
            if code == 0 {
                let merged = format!("{out} {err}");
                for tok in merged.split_whitespace() {
                    if muse_version_token(tok) {
                        ver = tok.to_string();
                        break;
                    }
                }
            }
        }
    }
    if ver.is_empty() {
        "muse-cli (version unknown)".to_string()
    } else {
        format!("muse-cli {}", ver.trim_start_matches('v'))
    }
}

#[cfg(test)]
mod mimo_entry_tests {
    use super::*;

    fn entry(json: &str) -> RosterEntry {
        let r = c3_core::roster::validate_roster("R.json", json, None);
        assert!(r.error.is_empty(), "{}", r.error);
        r.entries[0].clone()
    }

    // (C3) a mimo entry's launch block: the endpoint route's billing guard on its host, the login
    // route's on its named provider (the pay-as-you-go `xiaomi` needs the acceptance - the roster
    // already refuses it without; an entry without the key is decided at run time).
    #[test]
    fn a_mimo_entry_is_blocked_by_its_own_route() {
        let plan = entry(
            r#"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","auth":"endpoint","endpoint":{"base_url":"https://token-plan-ams.xiaomimimo.com/v1","env_key":"MIMO_API_KEY"}}]}"#,
        );
        assert_eq!(mimo_entry_block(&plan), "");
        let api = entry(
            r#"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","auth":"endpoint","endpoint":{"base_url":"https://api.xiaomimimo.com/v1","env_key":"MIMO_API_KEY"}}]}"#,
        );
        assert!(mimo_entry_block(&api).contains("api_billing"));
        let login = entry(
            r#"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro"}]}"#,
        );
        assert_eq!(mimo_entry_block(&login), "");
        let named = entry(
            r#"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","ext":{"c3":{"login_provider":"xiaomi-token-plan-sgp"}}}]}"#,
        );
        assert_eq!(mimo_entry_block(&named), "");
        let accepted = entry(
            r#"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","ext":{"c3":{"login_provider":"xiaomi","api_billing":"accepted"}}}]}"#,
        );
        assert_eq!(mimo_entry_block(&accepted), "");
        let mut forced = named.clone();
        forced.login_provider = "xiaomi".to_string();
        assert!(mimo_entry_block(&forced).contains("api_billing"));
        let mut bad_model = login.clone();
        bad_model.model = "gpt-6".to_string();
        assert!(mimo_entry_block(&bad_model).starts_with("the mimo model"));
    }

    // (C3) a qwen entry's launch block: the model id shape, and the endpoint route's billing guard
    // on its host (a plan host of the installed presets, else the acceptance).
    #[test]
    fn a_qwen_entry_is_blocked_by_its_endpoint_host_or_model() {
        let plan = entry(
            r#"{"roster_version":1,"reviewers":[{"provider":"qwen","engine":"qwen","model":"qwen4-max","auth":"endpoint","endpoint":{"base_url":"https://token-plan.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1","env_key":"ALIBABA_API_KEY"}}]}"#,
        );
        assert_eq!(qwen_entry_block(&plan), "");
        let api = entry(
            r#"{"roster_version":1,"reviewers":[{"provider":"qwen","engine":"qwen","model":"qwen4-max","auth":"endpoint","endpoint":{"base_url":"https://dashscope-intl.aliyuncs.com/compatible-mode/v1","env_key":"DASHSCOPE_API_KEY"}}]}"#,
        );
        assert!(qwen_entry_block(&api).contains("api_billing"));
        let accepted = entry(
            r#"{"roster_version":1,"reviewers":[{"provider":"qwen","engine":"qwen","model":"qwen4-max","auth":"endpoint","endpoint":{"base_url":"https://dashscope-intl.aliyuncs.com/compatible-mode/v1","env_key":"DASHSCOPE_API_KEY"},"ext":{"c3":{"api_billing":"accepted"}}}]}"#,
        );
        assert_eq!(qwen_entry_block(&accepted), "");
        let mut bad_model = plan.clone();
        bad_model.model = "qwen 4".to_string();
        assert!(qwen_entry_block(&bad_model).starts_with("the qwen model"));
    }
}

#[cfg(test)]
mod repo_root_tests {
    use super::*;

    // (R2, F12-2) The root query runs with git's optional locks off, like every other git call of
    // the branch checks; the root is the first line, else the working directory.
    #[test]
    fn a_share_has_one_spelling_with_and_without_the_verbatim_prefix() {
        for (path, plain) in [
            (r"\\?\UNC\server\share\repo", r"\\server\share\repo"),
            (r"\\?\unc\server\share", r"\\server\share"),
            (r"\\server\share\repo", r"\\server\share\repo"),
            (r"\\?\C:\Users\x", r"C:\Users\x"),
            (r"\\?\UNCLE\x", r"UNCLE\x"),
            ("/home/x", "/home/x"),
        ] {
            assert_eq!(
                dunce_simplify(PathBuf::from(path)),
                PathBuf::from(plain),
                "{path}"
            );
        }
    }

    #[test]
    fn the_repo_root_query_takes_no_optional_lock() {
        let cmd = repo_root_command(Path::new("."));
        let locks: Vec<_> = cmd
            .get_envs()
            .filter(|(k, _)| *k == "GIT_OPTIONAL_LOCKS")
            .map(|(_, v)| v.map(|v| v.to_string_lossy().to_string()))
            .collect();
        assert_eq!(locks, vec![Some("0".to_string())]);
        let cwd = Path::new("no-such-dir-c3-r2");
        assert_eq!(repo_root_from_toplevel(cwd, None), cwd);
        assert_eq!(repo_root_from_toplevel(cwd, Some("\n")), cwd);
        assert_eq!(
            repo_root_from_toplevel(cwd, Some("no-such-top-c3-r2\nx\n")),
            PathBuf::from("no-such-top-c3-r2")
        );
    }
}

#[cfg(test)]
mod concentration_tests {
    use super::*;

    fn pairs(now: DateTime<Utc>, spec: &[(&str, i64)]) -> Vec<(String, DateTime<FixedOffset>)> {
        // (reviewer, days-ago) -> a pair whose timestamp is `days` before `now`.
        spec.iter()
            .map(|(r, days)| {
                let when = (now - chrono::Duration::days(*days)).fixed_offset();
                (r.to_string(), when)
            })
            .collect()
    }

    #[test]
    fn below_the_floor_raises_nothing() {
        let now = Utc::now();
        // 9 consultations, all by one reviewer: under the 10-consultation floor -> no warning.
        let spec: Vec<(&str, i64)> = (0..9).map(|_| ("openai :: gpt-6-astra", 1)).collect();
        assert_eq!(concentration_warning(&pairs(now, &spec), now), None);
    }

    #[test]
    fn exactly_half_is_not_more_than_half() {
        let now = Utc::now();
        // 10 in the window, 5/5: the top share is exactly 50 %, not MORE than 50 % -> no warning.
        let mut spec: Vec<(&str, i64)> = Vec::new();
        for _ in 0..5 {
            spec.push(("openai :: gpt-6-astra", 1));
            spec.push(("ZAI :: glm-5.3", 1));
        }
        assert_eq!(concentration_warning(&pairs(now, &spec), now), None);
        // tip it to 6/11: now strictly above half -> a warning naming the busiest reviewer.
        spec.push(("openai :: gpt-6-astra", 1));
        let c = concentration_warning(&pairs(now, &spec), now).expect("a warning");
        assert_eq!(c.reviewer, "openai :: gpt-6-astra");
        assert_eq!((c.count, c.total), (6, 11));
        assert_eq!(c.percent, 55); // 6/11 = 54.5 % -> 55
        assert!(
            c.line()
                .starts_with("concentration: openai :: gpt-6-astra answered 6 of 11"),
            "{}",
            c.line()
        );
        assert!(c.line().ends_with("name another reviewer with --provider"));
    }

    #[test]
    fn the_window_edge_counts_in_but_not_before() {
        let now = Utc::now();
        // 9 recent by astra + 2 older than 14 days: only 9 count -> under the floor, no warning.
        let mut spec: Vec<(&str, i64)> = (0..9).map(|_| ("openai :: gpt-6-astra", 2)).collect();
        spec.push(("openai :: gpt-6-astra", 15));
        spec.push(("openai :: gpt-6-astra", 20));
        assert_eq!(concentration_warning(&pairs(now, &spec), now), None);
        // a consultation exactly AT the 14-day cutoff is in the window: 10 count -> 100 % warning.
        spec.push(("openai :: gpt-6-astra", CONCENTRATION_WINDOW_DAYS));
        let c = concentration_warning(&pairs(now, &spec), now).expect("a warning at the edge");
        assert_eq!((c.count, c.total), (10, 10));
        assert_eq!(c.percent, 100);
    }

    #[test]
    fn pairs_skip_a_consult_with_no_reviewer_or_bad_time() {
        let good = json!({"reviewer": {"provider": "openai", "model": "gpt-6-astra"}, "when": "2026-10-30T12:00:00+00:00"});
        let no_rev = json!({"when": "2026-10-30T12:00:00+00:00"});
        let bad_time = json!({"reviewer": {"provider": "openai", "model": "gpt-6-astra"}, "when": "not-a-time"});
        let got = concentration_pairs(&[good, no_rev, bad_time]);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0, "openai :: gpt-6-astra");
    }

    // (A1) the per-reviewer reply outcomes over the same ledger window.
    #[test]
    fn reply_outcomes_split_usable_failed_with_and_without_a_reply() {
        let now = Utc::now();
        let at = |days: i64| (now - chrono::Duration::days(days)).to_rfc3339();
        let c = |p: &str, m: &str, days: i64, outcome: &str, reply_json: &str| {
            json!({"reviewer": {"provider": p, "model": m}, "when": at(days),
                   "bridge_outcome": outcome, "reply_json": reply_json})
        };
        let consults = vec![
            c("gemini", "g", 1, "usable reply", "h/04.reply.json"),
            c(
                "gemini",
                "g",
                1,
                "failed: the working tree changed during the run",
                "h/05.reply.json",
            ),
            c(
                "gemini",
                "g",
                2,
                "failed: the working tree changed during the run",
                "h/06.reply.json",
            ),
            c("gemini", "g", 3, "failed: agy exit 1 - quota", ""),
            // (F11-12) a failed run that kept only a Markdown partial (no sidecar): recorded ...
            json!({"reviewer": {"provider": "gemini", "model": "g"}, "when": at(1),
                   "bridge_outcome": "failed: timeout", "reply_json": "", "reply_kept": "partial",
                   "partial_reply": "h/08.partial.md"}),
            // ... or, in an older entry, read from its partial_reply
            json!({"reviewer": {"provider": "gemini", "model": "g"}, "when": at(1),
                   "bridge_outcome": "failed: timeout", "reply_json": "",
                   "partial_reply": "h/09.partial.md"}),
            // the explicit record wins over a stale sidecar reference
            json!({"reviewer": {"provider": "gemini", "model": "g"}, "when": at(1),
                   "bridge_outcome": "failed: x", "reply_json": "h/10.reply.json",
                   "reply_kept": "none"}),
            // outside the window: not counted
            c("gemini", "g", 30, "failed: x", "h/01.reply.json"),
            c(
                "openai",
                "a",
                1,
                "usable reply (after a timeout continuation)",
                "h/07.reply.json",
            ),
            // no outcome at all: not counted (no row is made for it)
            c("meta", "m", 1, "", ""),
            // no reviewer: skipped
            json!({"when": at(1), "bridge_outcome": "usable reply"}),
        ];
        let got = reply_outcomes(&consults, now, &|_, _| true);
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!(
            got[0],
            ReplyOutcomes {
                provider: "gemini".into(),
                model: "g".into(),
                usable: 1,
                failed_sidecar: 2,
                failed_partial: 2,
                failed_no_reply: 2,
                failed_gone: 0,
            }
        );
        assert_eq!(got[1].reviewer(), "openai :: a");
        assert_eq!(got[1].usable, 1);
        let lines = reply_outcome_lines(&got, "");
        assert_eq!(
            lines[0],
            "reply outcomes in 14 days (usable / failed, raw reply kept as .reply.json / failed, only a Markdown partial kept / failed, no reply kept / failed, kept reply recorded but its file gone):"
        );
        assert_eq!(lines[1], "  gemini :: g: 1 / 2 / 2 / 2 / 0");
        assert_eq!(reply_outcome_lines(&got, "openai").len(), 2);
        assert!(reply_outcome_lines(&got, "nobody").is_empty());
        let j = got[0].json();
        assert_eq!(
            (
                &j["failed_reply_json"],
                &j["failed_partial"],
                &j["failed_with_reply"],
                &j["failed_no_reply"]
            ),
            (&json!(2), &json!(2), &json!(4), &json!(2))
        );
        // the ledger's explicit record
        assert_eq!(
            crate::consult::orchestrate::reply_kept_kind("h/1.reply.json", ""),
            "sidecar"
        );
        assert_eq!(
            crate::consult::orchestrate::reply_kept_kind("", "h/1.partial.md"),
            "partial"
        );
        assert_eq!(crate::consult::orchestrate::reply_kept_kind("", ""), "none");
    }

    // (0.2.5 D1, F11-12) A kept reply counts as kept only while its file is still there: a sidecar
    // or a partial deleted since is counted as "recorded, file gone"; the task directory of each
    // consultation is found by its consult id in the collab directory's ledgers, and an entry whose
    // directory is not known (no consult id) counts as present.
    #[test]
    fn a_kept_reply_counts_only_while_its_file_is_still_there() {
        let now = Utc::now();
        let when = (now - chrono::Duration::days(1)).to_rfc3339();
        let collab =
            std::env::temp_dir().join(format!("c3-kept-{}", uuid::Uuid::new_v4().simple()));
        let task = collab.join("t");
        std::fs::create_dir_all(task.join("handoffs")).unwrap();
        let entry = |id: &str, kept: &str, file: &str| {
            json!({"consult_id": id, "reviewer": {"provider": "gemini", "model": "g"},
                   "when": when, "bridge_outcome": "failed: x", "reply_kept": kept,
                   "reply_json": if kept == "sidecar" { file } else { "" },
                   "partial_reply": if kept == "partial" { file } else { "" }})
        };
        let consults = vec![
            entry("c-1", "sidecar", "handoffs/01-agy-reply.reply.json"),
            entry("c-2", "sidecar", "handoffs/02-agy-reply.reply.json"),
            entry("c-3", "partial", "handoffs/03-agy-reply.partial.md"),
            entry("c-4", "partial", "handoffs/04-agy-reply.partial.md"),
            // no consult id: its directory is not known - counted as before
            json!({"reviewer": {"provider": "gemini", "model": "g"}, "when": when,
                   "bridge_outcome": "failed: x", "reply_kept": "sidecar",
                   "reply_json": "handoffs/05-agy-reply.reply.json"}),
        ];
        std::fs::write(
            task.join("sessions.json"),
            json!({"codex": {"consults": consults}}).to_string(),
        )
        .unwrap();
        // 01 and 03 are still there; 02 and 04 were deleted
        std::fs::write(task.join("handoffs/01-agy-reply.reply.json"), "{}").unwrap();
        std::fs::write(task.join("handoffs/03-agy-reply.partial.md"), "p").unwrap();
        let kept = KeptReplyFiles::read(&collab);
        let got = reply_outcomes(&consults, now, &|c: &Value, rel: &str| kept.present(c, rel));
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(
            (
                got[0].failed_sidecar,
                got[0].failed_partial,
                got[0].failed_gone
            ),
            (2, 1, 2),
            "{got:?}"
        );
        assert_eq!(got[0].json()["failed_reply_gone"], 2);
        assert_eq!(got[0].json()["failed_with_reply"], 3);
        assert_eq!(
            reply_outcome_lines(&got, "")[1],
            "  gemini :: g: 0 / 2 / 1 / 0 / 2"
        );
        let _ = std::fs::remove_dir_all(&collab);
    }
}

#[cfg(test)]
mod roster_walk_tests {
    use super::*;
    use c3_core::config::scan_config_text;
    use c3_core::roster::{Roster, RosterEntry};

    fn entry(pos: usize, provider: &str, model: &str) -> RosterEntry {
        RosterEntry {
            position: pos,
            provider: provider.into(),
            model: model.into(),
            codex_config: vec![],
            auth: String::new(),
            panel: "always".into(),
            engine: "codex".into(),
            engine_declared: false,
            ..Default::default()
        }
    }

    fn roster(entries: Vec<RosterEntry>) -> Roster {
        Roster {
            exists: true,
            path: "R.json".into(),
            entries,
            ..Default::default()
        }
    }

    #[test]
    fn find_roster_entry_narrows_by_model_when_ambiguous() {
        let r = roster(vec![entry(1, "gemini", "flash"), entry(2, "gemini", "pro")]);
        // No model: the first entry of the label.
        assert_eq!(find_roster_entry(&r, "gemini", "").unwrap().model, "flash");
        // A model that a second entry names: that one.
        assert_eq!(find_roster_entry(&r, "gemini", "pro").unwrap().model, "pro");
        // A label no entry uses.
        assert!(find_roster_entry(&r, "openai", "").is_none());
    }

    #[test]
    fn walk_model_narrowing_refuses_when_no_entry_resolves_to_it() {
        // openai resolves without config/network; the only entry resolves to gpt-5.1.
        let ctx = Ctx::for_consult(
            scan_config_text("", ""),
            vec![],
            roster(vec![entry(1, "openai", "gpt-5.1")]),
            String::new(),
            String::new(),
            Utc::now(),
        );
        let w = ctx.walk_full("gpt-99", "", false);
        assert!(w.entry.is_none());
        assert!(
            w.error.starts_with(
                "-Model gpt-99: no entry of the reviewer roster 'R.json' resolves to that model"
            ),
            "got: {}",
            w.error
        );
        assert!(w.error.contains("#1 openai :: gpt-5.1"));
    }

    #[test]
    fn walk_skip_preflight_takes_first_entry_unchecked() {
        let ctx = Ctx::for_consult(
            scan_config_text("", ""),
            vec![],
            roster(vec![
                entry(1, "openai", "gpt-5.1"),
                entry(2, "openai", "gpt-6"),
            ]),
            String::new(),
            String::new(),
            Utc::now(),
        );
        let w = ctx.walk_full("", "", true);
        let e = w.entry.expect("first entry taken");
        assert_eq!(e.position, 1);
        assert!(w.skipped.is_empty());
    }

    // (0.2.19, F02-2) the "would select" line says that the standing purposes draw an acceptor
    // first - only for a roster that marks an ACTIVE acceptor; an unmarked roster's line is as before
    #[test]
    fn the_would_select_line_names_the_acceptor_draw_only_for_a_marked_roster() {
        let acceptor = |pos: usize, p: &str, inactive: bool| RosterEntry {
            acceptor: true,
            inactive,
            ..entry(pos, p, "gpt-5.1")
        };
        let note = "; acceptance and core-contract draw an acceptor first (c3 router explain --purpose acceptance)";
        let plain = roster(vec![entry(1, "a", "gpt-5.1"), entry(2, "b", "gpt-5.1")]);
        assert_eq!(acceptor_draw_note(&plain), "");
        assert_eq!(acceptor_draw_note(&Roster::default()), "");
        let only_inactive = roster(vec![entry(1, "a", "gpt-5.1"), acceptor(2, "b", true)]);
        assert_eq!(acceptor_draw_note(&only_inactive), "");
        let marked = roster(vec![entry(1, "a", "gpt-5.1"), acceptor(2, "b", false)]);
        assert_eq!(acceptor_draw_note(&marked), note);
    }

    // (ext.c3.inactive) an inactive entry is excluded from every selecting/probing/listing surface
    // while its position stays stable - the panel/providers listing never mentions it.
    #[test]
    fn an_inactive_entry_is_never_selected_probed_or_listed() {
        let inactive = |pos: usize, p: &str| RosterEntry {
            inactive: true,
            ..entry(pos, p, "gpt-5.1")
        };
        let ctx = Ctx::for_consult(
            scan_config_text("", ""),
            vec![],
            roster(vec![
                inactive(1, "byteplus-claude"),
                entry(2, "openai", "gpt-5.1"),
            ]),
            String::new(),
            String::new(),
            Utc::now(),
        );
        // the roster walk and the "would select" walk both skip the inactive entry entirely
        // (not even as a skip record) and take the first ACTIVE entry.
        let w = ctx.walk_full("", "", true);
        assert_eq!(w.entry.as_ref().map(|e| e.position), Some(2));
        assert!(w.skipped.iter().all(|s| s.0 != "byteplus-claude"));
        // select_roster_reviewer probes for real (openai may or may not be "available" without a
        // network), but it must never select the inactive entry nor list it as a skip.
        let s = ctx.select_roster_reviewer();
        assert_ne!(s.entry.as_ref().map(|e| e.position), Some(1));
        assert!(s.skipped.iter().all(|sk| sk.0 != "byteplus-claude"));
        // the panel never includes the inactive entry (any purpose / -PanelAll).
        let sel = ctx.panel_members("", "", "checkpoint", true, true, 0, false);
        assert_eq!(sel.members.len(), 1);
        assert!(sel.members.iter().all(|m| m.entry.position != 1));
        // availability (the 'N of M reviewers available' source) counts only the active one.
        let recs = ctx.roster_availability();
        assert_eq!(recs.len(), 1);
        assert!(recs.iter().all(|r| r.provider != "byteplus-claude"));
    }

    /// (wave 1b, 0.6.0 E5) Two codex routes of plan zai on two endpoints (ZAI, ZAIB) and a third
    /// provider without a plan, every entry anonymous (no credential to set); a usage limit
    /// recorded on ZAI's endpoint.
    fn plan_ctx(plan_b: &str, failure_on: &str) -> (Ctx, String, String) {
        let toml = "model = \"gpt-5.1\"\n\n[model_providers.ZAI]\nbase_url = \"https://api.z.ai/api/v1\"\nwire_api = \"responses\"\n\n[model_providers.ZAIB]\nbase_url = \"https://open.bigmodel.cn/api/v1\"\nwire_api = \"responses\"\n\n[model_providers.local]\nbase_url = \"http://localhost:8080/v1\"\nwire_api = \"responses\"\n";
        let config = scan_config_text("", toml);
        let fp = |p: &str| resolve_reviewer_identity(&config, p, "m", "", "codex", "").fingerprint;
        let (fp_a, fp_b) = (fp("ZAI"), fp("ZAIB"));
        assert!(!fp_a.is_empty() && fp_a != fp_b);
        let now = Utc::now();
        let iso = |d: DateTime<Utc>| {
            format_offset_iso(d.with_timezone(&FixedOffset::east_opt(0).unwrap()))
        };
        let failed_fp = if failure_on == "ZAI" { &fp_a } else { &fp_b };
        let consult = json!({
            "n": 1,
            "when": iso(now - chrono::Duration::minutes(10)),
            "finished_at": iso(now - chrono::Duration::minutes(9)),
            "bridge_outcome": "failed: provider error",
            "reviewer": { "provider_fingerprint": failed_fp },
            "provider_failure": {
                "class": "quota", "code": "429",
                "message": "usage limit reached for the 5 hour window",
                "when": iso(now - chrono::Duration::minutes(10)),
                "retry_after": iso(now + chrono::Duration::hours(2))
            }
        });
        let anon = |pos: usize, p: &str, plan: &str| RosterEntry {
            auth: "none".into(),
            plan: plan.into(),
            ..entry(pos, p, "m")
        };
        let ctx = Ctx::for_consult(
            config.clone(),
            vec![consult],
            roster(vec![
                anon(1, "ZAI", "zai"),
                anon(2, "ZAIB", plan_b),
                anon(3, "local", ""),
            ]),
            String::new(),
            String::new(),
            now,
        );
        (ctx, fp_a, fp_b)
    }

    #[test]
    fn a_usage_limit_on_one_route_marks_every_route_of_its_plan_out() {
        // (harness-claude E5, with two codex routes) the walk skips ZAI (its own limit) and ZAIB
        // (its plan) and selects local
        let (ctx, _, _) = plan_ctx("zai", "ZAI");
        let w = ctx.walk_full("", "", false);
        assert_eq!(w.entry.as_ref().map(|e| e.provider.as_str()), Some("local"));
        assert_eq!(w.skipped.len(), 2);
        assert!(
            w.skipped[0].3.starts_with("usage limit until "),
            "{}",
            w.skipped[0].3
        );
        assert!(
            w.skipped[1]
                .3
                .starts_with("plan zai (usage limit on ZAI until "),
            "{}",
            w.skipped[1].3
        );
        // the "would select" walk of c3 providers says the same
        let s = ctx.select_roster_reviewer();
        assert_eq!(s.entry.map(|e| e.provider), Some("local".to_string()));
        assert!(s.skipped[1]
            .3
            .starts_with("plan zai (usage limit on ZAI until "));
        // the panel skips both
        let sel = ctx.panel_members("", "", "checkpoint", false, false, 0, false);
        let states: Vec<(&str, &str)> = sel
            .members
            .iter()
            .map(|m| (m.state.as_str(), m.skip_kind.as_str()))
            .collect();
        assert_eq!(
            states,
            vec![
                ("skipped", "unavailable"),
                ("skipped", "unavailable"),
                ("run", "")
            ]
        );
        assert!(sel.members[1]
            .reason
            .starts_with("plan zai (usage limit on ZAI until "));
        // the availability view: ZAIB out through its plan
        let recs = ctx.roster_availability();
        assert_eq!(recs[1].state, "out");
        assert!(
            recs[1]
                .short
                .starts_with("plan zai (usage limit on ZAI until "),
            "{}",
            recs[1].short
        );
        assert_eq!(recs[2].state, "available");
        // a direct run of the other route is refused with the -SkipPreflight hint
        let id = resolve_reviewer_identity(&ctx.config, "ZAIB", "m", "", "codex", "");
        let v = ctx.preflight(&id, None, "", true, false);
        assert_eq!(v.state, "available");
        let v = ctx.plan_verdict(v, &ctx.roster.entries[1], &id, false);
        assert!(v
            .refusal
            .starts_with("provider ZAIB is not usable: its plan zai hit a usage limit on ZAI at "));
        assert!(v
            .refusal
            .ends_with("; nothing was started (pass -SkipPreflight to launch anyway)"));
    }

    // UNIT (wave 9, D4): two instant 429s (no window text) inside an hour on an entry that
    // declares a plan cap mark it out until the cap's reset; the same history on an entry without
    // the declaration keeps the 10-minute burst.
    #[test]
    fn two_instant_429s_on_a_capped_plan_mark_the_entry_out_until_the_reset() {
        let toml = "model = \"gpt-5.1\"

[model_providers.ALI]
base_url = \"https://ali.example/api/v1\"
wire_api = \"responses\"

[model_providers.ALIB]
base_url = \"https://alib.example/api/v1\"
wire_api = \"responses\"
";
        let config = scan_config_text("", toml);
        let fp = |p: &str| resolve_reviewer_identity(&config, p, "m", "", "codex", "").fingerprint;
        let (fp_a, fp_b) = (fp("ALI"), fp("ALIB"));
        let now = Utc::now();
        let iso = |d: DateTime<Utc>| {
            format_offset_iso(d.with_timezone(&FixedOffset::east_opt(0).unwrap()))
        };
        let hit = |n: i64, fp: &str, mins_ago: i64| {
            json!({
                "consult_id": format!("c-{n}"),
                "n": n,
                "when": iso(now - chrono::Duration::minutes(mins_ago)),
                "finished_at": iso(now - chrono::Duration::minutes(mins_ago) + chrono::Duration::seconds(1)),
                "bridge_outcome": "failed: 429 Too Many Requests",
                "reviewer": { "provider_fingerprint": fp },
                "provider_failure": {
                    "class": "quota", "code": "429", "message": "429 Too Many Requests",
                    "when": iso(now - chrono::Duration::minutes(mins_ago)), "retry_after": null
                }
            })
        };
        let consults = vec![
            hit(1, &fp_a, 35),
            hit(2, &fp_a, 5),
            hit(3, &fp_b, 35),
            hit(4, &fp_b, 5),
        ];
        let entry_of = |pos: usize, p: &str| RosterEntry {
            auth: "none".into(),
            ..entry(pos, p, "m")
        };
        let capped = RosterEntry {
            plan_caps: vec!["monthly".into()],
            reset_hint: "monthly:27T00:00+08:00".into(),
            ..entry_of(1, "ALI")
        };
        let ctx = Ctx::for_consult(
            config,
            consults,
            roster(vec![capped, entry_of(2, "ALIB")]),
            String::new(),
            String::new(),
            now,
        );
        let w = ctx.walk_full("", "", false);
        assert_eq!(w.skipped.len(), 2, "{:?}", w.skipped);
        assert!(
            w.skipped[0]
                .3
                .starts_with("plan quota: 429 twice in 30 min, no window text; retry after "),
            "{}",
            w.skipped[0].3
        );
        // the entry without the declaration: the 10-minute burst
        assert!(
            w.skipped[1].3.starts_with("burst limit (429)"),
            "{}",
            w.skipped[1].3
        );
        // the availability view says it is out until the cap's reset (the 27th, 00:00 +08:00)
        let recs = ctx.roster_availability();
        assert_eq!(recs[0].state, "out");
        assert!(recs[0].short.starts_with("until "), "{}", recs[0].short);
        assert!(recs[0].short.contains(", in "), "{}", recs[0].short);
        // a usable reply after the second hit clears the capped entry's verdict
        let mut with_ok = ctx.consults.clone();
        with_ok.push(json!({
            "n": 9, "when": iso(now - chrono::Duration::minutes(1)),
            "finished_at": iso(now), "bridge_outcome": "usable reply",
            "reviewer": { "provider_fingerprint": fp_a }
        }));
        let h = c3_core::health::endpoint_health(&with_ok, &fp_a, now);
        assert!(h.instant_429s.is_empty());
    }

    #[test]
    fn the_plan_propagates_both_ways_and_not_without_a_plan() {
        // a limit on ZAIB marks ZAI out through the plan
        let (ctx, _, _) = plan_ctx("zai", "ZAIB");
        let w = ctx.walk_full("", "", false);
        assert_eq!(w.entry.map(|e| e.provider), Some("local".to_string()));
        assert!(w.skipped[0]
            .3
            .starts_with("plan zai (usage limit on ZAIB until "));
        // ZAIB without the plan: only ZAI is out, ZAIB is selected
        let (ctx, _, _) = plan_ctx("", "ZAI");
        let w = ctx.walk_full("", "", false);
        assert_eq!(w.entry.map(|e| e.provider), Some("ZAIB".to_string()));
        // another plan: no propagation either
        let (ctx, _, _) = plan_ctx("mimo", "ZAI");
        let w = ctx.walk_full("", "", false);
        assert_eq!(w.entry.map(|e| e.provider), Some("ZAIB".to_string()));
    }

    /// A live (vendor-read) window of plan `plan`, `used` share, observed a minute ago, its reset
    /// `reset_in` ahead.
    fn live_window(
        plan: &str,
        used: f64,
        now: DateTime<Utc>,
        reset_in: chrono::Duration,
    ) -> crate::budget::BudgetWindow {
        crate::budget::BudgetWindow {
            plan: plan.into(),
            name: "5h".into(),
            used_ratio: used,
            elapsed_ratio: 0.5,
            period_secs: 18_000.0,
            resets_at: now + reset_in,
            source: "zai-quota".into(),
            observed_at: now - chrono::Duration::minutes(1),
            stale: false,
            fresh: true,
            fetch_failure: String::new(),
        }
    }

    /// Plan `zai` on ZAI (#1) and plan `zai2` on the SAME endpoint label (#2, one endpoint group),
    /// both anonymous codex routes, with `windows` seeded as the budget groups' live readings (no
    /// network, no env).
    fn budget_ctx(windows: &[(&str, Vec<crate::budget::BudgetWindow>, &str)]) -> Ctx {
        let toml = "model = \"gpt-5.1\"\n\n[model_providers.ZAI]\nbase_url = \"https://api.z.ai/api/v1\"\nwire_api = \"responses\"\n";
        let anon = |pos: usize, plan: &str| RosterEntry {
            auth: "none".into(),
            plan: plan.into(),
            ..entry(pos, "ZAI", "m")
        };
        let ctx = Ctx::for_consult(
            scan_config_text("", toml),
            vec![],
            roster(vec![anon(1, "zai"), anon(2, "zai2")]),
            String::new(),
            String::new(),
            Utc::now(),
        );
        for (key, w, failure) in windows {
            ctx.budget_cache
                .borrow_mut()
                .insert(key.to_string(), (w.clone(), failure.to_string()));
        }
        ctx
    }

    #[test]
    fn unspent_plans_are_read_per_budget_group_and_never_for_an_inactive_entry() {
        let now = Utc::now();
        let weekly = |plan: &str| crate::budget::BudgetWindow {
            name: "week".into(),
            period_secs: 7.0 * 86_400.0,
            ..live_window(plan, 0.0, now, chrono::Duration::hours(3))
        };
        let mut ctx = budget_ctx(&[
            ("zai", vec![weekly("zai")], ""),
            (
                "zai2",
                vec![live_window("zai2", 0.0, now, chrono::Duration::hours(3))],
                "",
            ),
        ]);
        let got = ctx.unspent_plans();
        assert_eq!(got.len(), 1, "the 5-hour window is none: {got:?}");
        assert!(got[0].starts_with("ZAI :: wk 0 % used, resets "), "{got:?}");
        assert_eq!(unspent_line(&got).unwrap(), format!("unspent: {}", got[0]));
        assert_eq!(unspent_line(&[]), None);
        ctx.roster.entries[0].inactive = true;
        assert!(ctx.unspent_plans().is_empty());
    }

    /// (0.2.16, F03-1 / W2b-2) A fresh live window at 98 % or more with its reset ahead makes the
    /// reviewer unavailable until that reset, worded as the codex window; 80 % adds `low quota`;
    /// a rejected quota key is said in the verdict.
    #[test]
    fn a_live_window_at_98_percent_makes_the_reviewer_unavailable() {
        let now = Utc::now();
        let ctx = budget_ctx(&[
            (
                "zai",
                vec![live_window("zai", 0.99, now, chrono::Duration::hours(2))],
                "",
            ),
            (
                "zai2",
                vec![live_window("zai2", 0.85, now, chrono::Duration::hours(2))],
                "auth",
            ),
        ]);
        let e1 = ctx.roster.entries[0].clone();
        let id = ctx.entry_identity(&e1, "codex", "");
        let mut avail = PreflightVerdict::available();
        avail.label = "available (declared anonymous in the roster)".into();
        let v = ctx.budget_verdict(avail.clone(), &e1, &id);
        assert_eq!(v.state, "unavailable");
        assert_eq!(v.kind, "quota");
        assert!(
            v.reason.starts_with("5-hour window 99 % used, resets "),
            "{}",
            v.reason
        );
        assert!(v.until.is_some() && v.hit.is_some());
        assert!(
            v.refusal.starts_with(
                "provider ZAI is not usable: its 5-hour window 99 % used (observed at "
            ) && v
                .refusal
                .ends_with("; nothing was started (pass -SkipPreflight to launch anyway)"),
            "{}",
            v.refusal
        );
        assert_eq!(
            v.label,
            format!(
                "unavailable ({}) - a real run is refused: {}",
                v.reason, v.refusal
            )
        );
        // a not-checked verdict is judged too; an unavailable one is left as it is
        let mut unknown = PreflightVerdict::available();
        unknown.state = "unknown".into();
        unknown.kind = "unknown".into();
        assert_eq!(ctx.budget_verdict(unknown, &e1, &id).state, "unavailable");
        let mut out = PreflightVerdict::available();
        out.state = "unavailable".into();
        out.kind = "auth".into();
        out.reason = "auth failed".into();
        assert_eq!(ctx.budget_verdict(out, &e1, &id).reason, "auth failed");
        // 85 %: available, with the low note and the rejected-key note
        let e2 = ctx.roster.entries[1].clone();
        let v = ctx.budget_verdict(avail, &e2, &id);
        assert_eq!(v.state, "available");
        assert!(
            v.quota_warning
                .starts_with("low quota: 5-hour window 85 % until "),
            "{}",
            v.quota_warning
        );
        assert!(
            v.label.starts_with(
                "available (declared anonymous in the roster; low quota: 5-hour window 85 % until "
            ) && v
                .label
                .ends_with("; quota check: the key was rejected (401/403) - check the sign-in)"),
            "{}",
            v.label
        );
        // the walk skips #1 with that reason and seats #2
        let w = ctx.walk_full("", "", false);
        assert_eq!(w.entry.as_ref().map(|e| e.position), Some(2));
        assert!(w.skipped[0]
            .3
            .starts_with("5-hour window 99 % used, resets "));
    }

    /// (0.2.16) A live-window block is not an endpoint outage: it does not mark the rest of its
    /// endpoint group out (agy's Gemini and Claude/GPT windows are separate, one endpoint).
    #[test]
    fn a_live_window_block_does_not_mark_its_endpoint_group_out() {
        let now = Utc::now();
        let ctx = budget_ctx(&[(
            "zai",
            vec![live_window("zai", 1.0, now, chrono::Duration::hours(1))],
            "",
        )]);
        let recs = ctx.roster_availability();
        assert_eq!(recs.len(), 2);
        assert_eq!(recs[0].state, "out");
        assert_eq!(recs[0].kind, "quota");
        assert_eq!(recs[0].group, recs[1].group, "one endpoint group");
        assert_eq!(recs[1].state, "available", "{:?}", recs[1]);
    }

    /// (0.2.16) The walk does not seat a reviewer of the coordinator's lab on its own: it passes
    /// over it (one line says how many), falls back when nothing else is left, and a --model walk
    /// names its reviewer.
    #[test]
    fn the_walk_passes_over_the_coordinators_lab() {
        let mk = || {
            Ctx::for_consult(
                scan_config_text("", ""),
                vec![],
                roster(vec![
                    entry(1, "openai", "gpt-5.1"),
                    entry(2, "openai", "glm-5.3"),
                ]),
                String::new(),
                String::new(),
                Utc::now(),
            )
        };
        let w = mk().with_coordinator_lab("openai").walk_full("", "", true);
        assert_eq!(w.entry.as_ref().map(|e| e.position), Some(2));
        assert_eq!(
            w.note,
            "1 reviewer(s) of the coordinator's lab (openai) not seated; name one with --provider"
        );
        assert_eq!(
            w.skipped[0].3,
            "coordinator's lab (openai) - name it with --provider"
        );
        // the lab behind the seat: nothing passed over, nothing said
        let w = mk().with_coordinator_lab("zhipu").walk_full("", "", true);
        assert_eq!(w.entry.as_ref().map(|e| e.position), Some(1));
        assert!(w.note.is_empty() && w.skipped.is_empty());
        // only the coordinator's lab: the old walk, said in one line
        let only = Ctx::for_consult(
            scan_config_text("", ""),
            vec![],
            roster(vec![
                entry(1, "openai", "gpt-5.1"),
                entry(2, "openai", "gpt-6"),
            ]),
            String::new(),
            String::new(),
            Utc::now(),
        )
        .with_coordinator_lab("openai");
        let w = only.walk_full("", "", true);
        assert_eq!(w.entry.as_ref().map(|e| e.position), Some(1));
        assert!(
            w.note
                .starts_with("only reviewers of the coordinator's lab (openai)"),
            "{}",
            w.note
        );
        assert!(w.skipped.is_empty());
        // a --model walk names its reviewer: the rule is off
        let w = mk()
            .with_coordinator_lab("openai")
            .walk_full("gpt-5.1", "", true);
        assert_eq!(w.entry.as_ref().map(|e| e.position), Some(1));
        assert!(w.note.is_empty());
        // no lab (every test context, a host without one): the old walk
        let w = mk().walk_full("", "", true);
        assert_eq!(w.entry.as_ref().map(|e| e.position), Some(1));
    }

    /// (coordinator model) The walk under a Sol coordinator: on a weighty purpose Astra (the senior
    /// family) is seated and another Sol passed over; on diff-review the whole lab is; an on-request
    /// Astra stays out whatever the ladder says (the ladder never overrides another gate).
    #[test]
    fn the_walk_lets_only_a_senior_family_of_the_lab_sit_on_a_weighty_purpose() {
        let mk = |astra_on_request: bool| {
            let mut astra = entry(2, "openai", "gpt-6.3-astra");
            astra.on_request = astra_on_request;
            Ctx::for_consult(
                scan_config_text("", ""),
                vec![],
                roster(vec![
                    entry(1, "openai-sol", "gpt-6.2-sol-high"),
                    astra,
                    entry(3, "openai", "glm-5.3"),
                ]),
                String::new(),
                String::new(),
                Utc::now(),
            )
            .with_coordinator_lab(crate::panel::plan::CoordinatorLab {
                lab: "openai".into(),
                model: Some("gpt-6.2-sol".into()),
            })
        };
        let w = mk(false).walk_full_ctx("", "", true, 0, "acceptance", false);
        assert_eq!(w.entry.as_ref().map(|e| e.position), Some(2));
        assert_eq!(
            w.note,
            "1 reviewer(s) of the coordinator's lab (openai) not seated; name one with --provider"
        );
        let w = mk(false).walk_full_ctx("", "", true, 0, "diff-review", false);
        assert_eq!(w.entry.as_ref().map(|e| e.position), Some(3));
        assert!(w.note.starts_with("2 reviewer(s)"), "{}", w.note);
        let w = mk(true).walk_full_ctx("", "", true, 0, "acceptance", false);
        assert_eq!(w.entry.as_ref().map(|e| e.position), Some(3));
        assert_eq!(w.skipped[1].3, "on request only");
    }

    /// (0.2.19) A stand-in (#1, `local`) for a primary (#2, `ZAI`), both anonymous codex routes
    /// without a plan; a usage limit recorded on ZAI's endpoint when `primary_out`. `tweak` adjusts
    /// the two entries (stand-in, primary).
    fn standin_ctx(primary_out: bool, tweak: impl Fn(&mut RosterEntry, &mut RosterEntry)) -> Ctx {
        let toml = "model = \"gpt-5.1\"\n\n[model_providers.ZAI]\nbase_url = \"https://api.z.ai/api/v1\"\nwire_api = \"responses\"\n\n[model_providers.local]\nbase_url = \"http://localhost:8080/v1\"\nwire_api = \"responses\"\n";
        let config = scan_config_text("", toml);
        let fp = resolve_reviewer_identity(&config, "ZAI", "m", "", "codex", "").fingerprint;
        let now = Utc::now();
        let iso = |d: DateTime<Utc>| {
            format_offset_iso(d.with_timezone(&FixedOffset::east_opt(0).unwrap()))
        };
        let consults = if primary_out {
            vec![json!({
                "n": 1,
                "when": iso(now - chrono::Duration::minutes(10)),
                "finished_at": iso(now - chrono::Duration::minutes(9)),
                "bridge_outcome": "failed: provider error",
                "reviewer": { "provider_fingerprint": fp },
                "provider_failure": {
                    "class": "quota", "code": "429",
                    "message": "usage limit reached for the 5 hour window",
                    "when": iso(now - chrono::Duration::minutes(10)),
                    "retry_after": iso(now + chrono::Duration::hours(2))
                }
            })]
        } else {
            vec![]
        };
        let mut stand_in = RosterEntry {
            auth: "none".into(),
            stands_in_for: Some(2),
            stands_in_for_matcher: "ZAI".into(),
            ..entry(1, "local", "m")
        };
        let mut primary = RosterEntry {
            auth: "none".into(),
            ..entry(2, "ZAI", "m")
        };
        tweak(&mut stand_in, &mut primary);
        Ctx::for_consult(
            config,
            consults,
            roster(vec![stand_in, primary]),
            String::new(),
            String::new(),
            now,
        )
    }

    const STANDIN_REASON: &str = "stand-in for #2; it runs when #2 is out (name it to run it now)";

    #[test]
    fn a_stand_in_is_skipped_while_its_primary_would_run() {
        let ctx = standin_ctx(false, |_, _| {});
        // the standing walk passes over the stand-in and takes its primary
        let w = ctx.walk_full("", "", false);
        assert_eq!(w.entry.as_ref().map(|e| e.position), Some(2));
        assert_eq!(w.skipped.len(), 1);
        assert_eq!(w.skipped[0].3, STANDIN_REASON);
        // the "would select" walk of c3 providers says the same
        let s = ctx.select_roster_reviewer();
        assert_eq!(s.entry.as_ref().map(|e| e.position), Some(2));
        assert_eq!(s.skipped[0].3, STANDIN_REASON);
        // the panel holds it back with the soft kind a --require re-admits
        let sel = ctx.panel_members("", "", "checkpoint", false, false, 0, false);
        let rows: Vec<(&str, &str)> = sel
            .members
            .iter()
            .map(|m| (m.state.as_str(), m.skip_kind.as_str()))
            .collect();
        assert_eq!(rows, vec![("skipped", "standin"), ("run", "")]);
        assert_eq!(sel.members[0].reason, STANDIN_REASON);
        // --panel-all does not seat it beside its running primary, and says so
        let sel = ctx.panel_members("", "", "checkpoint", true, false, 0, false);
        assert_eq!(sel.members[0].skip_kind, "standin");
        assert_eq!(
            sel.members[0].reason,
            format!("{STANDIN_REASON}; --panel-all does not seat it beside its primary")
        );
        // the marks c3 providers and c3 router explain show
        assert_eq!(routing_marks(&ctx.roster.entries[0]), " [stand-in for #2]");
        assert_eq!(routing_marks(&ctx.roster.entries[1]), "");
    }

    #[test]
    fn a_stand_in_runs_when_its_primary_is_out_by_quota() {
        let ctx = standin_ctx(true, |_, _| {});
        let w = ctx.walk_full("", "", false);
        assert_eq!(w.entry.as_ref().map(|e| e.position), Some(1));
        assert!(w.skipped.is_empty());
        let sel = ctx.panel_members("", "", "checkpoint", false, false, 0, false);
        assert_eq!(sel.members[0].state, "run");
        assert!(
            sel.members[0]
                .reason
                .starts_with("stands in for #2 (usage limit until "),
            "{}",
            sel.members[0].reason
        );
        assert_eq!(
            (
                sel.members[1].state.as_str(),
                sel.members[1].skip_kind.as_str()
            ),
            ("skipped", "unavailable")
        );
    }

    #[test]
    fn a_policy_hold_of_the_primary_does_not_release_its_stand_in() {
        // on request: the panel holds the primary back, the walk passes over it - and the stand-in
        // stays out, so the walk finds nobody
        let ctx = standin_ctx(false, |_, p| p.on_request = true);
        let sel = ctx.panel_members("", "", "checkpoint", false, false, 0, false);
        assert_eq!(sel.members[1].skip_kind, "request");
        assert_eq!(sel.members[0].skip_kind, "standin");
        assert!(ctx.walk_full("", "", false).entry.is_none());
        // "would select" passes over it as the walk does
        let shown = ctx.select_roster_reviewer();
        let why = |r: &str| shown.skipped.iter().any(|s| s.3 == r);
        assert!(why("on request only"), "{:?}", shown.skipped);
        // the reserve and every other policy kind: the rule over judged rows keeps it out
        let ctx = standin_ctx(false, |_, _| {});
        let mut sel = ctx.panel_members("", "", "checkpoint", false, false, 0, false);
        for kind in ["reserve", "weighty", "light", "request", "coordinator-lab"] {
            sel.members[1].state = "skipped".into();
            sel.members[1].skip_kind = kind.into();
            sel.members[1].reason = format!("held: {kind}");
            apply_stand_in_rule(&mut sel.members, false, false, "checkpoint", &|_| None);
            assert_eq!(sel.members[0].skip_kind, "standin", "{kind}");
            assert_eq!(sel.members[0].reason, STANDIN_REASON, "{kind}");
        }
        // refused / unavailable release it (the re-judgement c3 router explain runs)
        sel.members[1].skip_kind = "unavailable".into();
        sel.members[1].reason = "usage limit until later".into();
        apply_stand_in_rule(&mut sel.members, false, false, "checkpoint", &|_| None);
        assert_eq!(sel.members[0].state, "run");
        assert_eq!(
            sel.members[0].reason,
            "stands in for #2 (usage limit until later)"
        );
    }

    #[test]
    fn an_active_entry_of_a_label_wins_and_a_plan_that_is_off_is_not_its_label() {
        let load = |t: &str| roster_from_text("r.json", t).unwrap();
        let mut r = load(
            r#"{"roster_version":1,"reviewers":[
                {"provider":"dup","model":"m1","plan":"one"},
                {"provider":"dup","model":"m2","plan":"two"}
            ],"ext":{"c3":{"inactive":["one"]}}}"#,
        );
        r.exists = true;
        let position = |m: &str| find_roster_entry(&r, "dup", m).unwrap().position;
        assert_eq!(position(""), 2);
        assert_eq!(position("m2"), 2);
        assert_eq!(position("m1"), 1, "the named model is off");
        assert_eq!(position("other"), 2);

        // `nn` is off as a plan and on as a label
        let text = r#"{"roster_version":1,"reviewers":[
                {"provider":"zcode","engine":"zcode","model":"glm-5.4","plan":"nn"},
                {"provider":"nn","engine":"claude","model":"opus"}
            ],"ext":{"c3":{"inactive":["nn"],"inactive_meta":{"nn":{"plan":{}}}}}}"#;
        let config = scan_config_text(
            "config.toml",
            "[model_providers.nn]\nbase_url = \"https://example.com/v1\"\nwire_api = \"responses\"\n",
        );
        assert_eq!(off_in_roster(&load(text), &config, "nn", "codex"), None);
        let label = text.replace(r#"{"plan":{}}"#, r#"{"label":{}}"#);
        assert!(off_in_roster(&load(&label), &config, "nn", "codex").is_some());
    }

    // A primary that was switched off is out: walk, "would select" and panel seat its stand-in. (The
    // test above holds the other half: a policy that keeps an active primary out releases nobody.)
    #[test]
    fn an_inactive_primary_releases_its_stand_in() {
        let ctx = standin_ctx(false, |_, p| p.inactive = true);
        let w = ctx.walk_full("", "", false);
        assert_eq!(w.entry.as_ref().map(|e| e.position), Some(1));
        let s = ctx.select_roster_reviewer();
        assert_eq!(s.entry.as_ref().map(|e| e.position), Some(1));
        let sel = ctx.panel_members("", "", "checkpoint", false, false, 0, false);
        assert_eq!(sel.members.len(), 1, "the inactive primary has no row");
        assert_eq!(sel.members[0].state, "run");
        assert_eq!(
            sel.members[0].reason,
            "stands in for #2 (switched off in the roster)"
        );
        // off AND on request: off decides
        let ctx = standin_ctx(false, |_, p| {
            p.inactive = true;
            p.on_request = true;
        });
        assert_eq!(
            ctx.walk_full("", "", true)
                .entry
                .as_ref()
                .map(|e| e.position),
            Some(1)
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_probe_that_ran_out_of_time_takes_what_it_started_along() {
        let d = std::env::temp_dir().join(format!("c3-probe-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("pid");
        let script = format!("sleep 60 & echo $! > '{}'; wait", file.display());
        let limit = Duration::from_millis(1500);
        assert_eq!(run_with_timeout("/bin/sh", &["-c", &script], limit), None);
        let pid: u32 = std::fs::read_to_string(&file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let gone = || {
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
            stat.is_empty() || stat.contains(") Z ")
        };
        let until = Instant::now() + Duration::from_secs(5);
        while !gone() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(gone(), "{pid} still runs");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A launcher that started a helper and ended: the helper keeps both pipes open. The answer comes at
    /// the limit at the latest, and the helper is let alone.
    #[cfg(unix)]
    #[test]
    fn a_helper_that_outlives_its_launcher_does_not_hold_the_answer() {
        let limit = Duration::from_millis(1500);
        let began = Instant::now();
        let ran = run_with_timeout(
            "/bin/sh",
            &["-c", "sleep 20 & echo $!; echo why >&2; exit 3"],
            limit,
        );
        let took = began.elapsed();
        let (code, out, err) = ran.unwrap();
        let pid = out.trim().to_string();
        let helper = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        let _ = Command::new("kill").arg(&pid).status();
        assert!(took < Duration::from_secs(10), "{took:?}");
        assert_eq!((code, err.as_str()), (3, "why\n"));
        assert!(!helper.is_empty() && !helper.contains(") Z "), "{helper}");
    }

    /// Only a config that is not there is no config: here a file stands where its folder should be.
    #[cfg(unix)]
    #[test]
    fn a_codex_config_that_cannot_be_reached_is_not_a_missing_one() {
        let d = std::env::temp_dir().join(format!("c3-cfg-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("plain"), "x").unwrap();
        let read = |p: &str| read_codex_config(&d.join(p).to_string_lossy());
        assert!(!read("config.toml").exists);
        let c = read("plain/config.toml");
        assert!(
            c.exists && !c.ok && c.reason.contains("could not be read"),
            "{}",
            c.reason
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_on_request_stand_in_is_never_released() {
        let ctx = standin_ctx(true, |s, _| s.on_request = true);
        let sel = ctx.panel_members("", "", "checkpoint", false, false, 0, false);
        assert_eq!(
            (
                sel.members[0].skip_kind.as_str(),
                sel.members[0].reason.as_str()
            ),
            ("request", "on request only")
        );
        let w = ctx.walk_full("", "", false);
        assert!(w.entry.is_none());
        assert_eq!(w.skipped[0].3, "on request only");
    }

    #[test]
    fn a_named_stand_in_runs() {
        // a single run's --require names the stand-in: the rule is off for the named positions
        let ctx = standin_ctx(false, |_, _| {});
        let q = PanelQuery {
            model: "",
            engine: "",
            purpose: "checkpoint",
            all: true,
            skip_preflight: false,
            estimate_tokens: 0,
            spend_reserve: false,
        };
        let sel = ctx.panel_members_of(Some(&[1]), &q);
        assert_eq!(sel.members.len(), 1);
        assert_eq!(sel.members[0].state, "run");
        // --provider / --model names it exactly: the direct path finds it
        assert_eq!(
            find_roster_entry(&ctx.roster, "local", "m").map(|e| e.position),
            Some(1)
        );
    }

    /// (0.2.16, F03-4) A set MINIMAX_API_KEY is not signed in once the quota check rejected it.
    #[test]
    fn a_rejected_minimax_key_is_not_a_sign_in() {
        let ok = mcode_env_key_sign_in(None);
        assert_eq!(ok.state, State::Ok);
        assert_eq!(ok.reason, "signed in (env MINIMAX_API_KEY set)");
        let at = DateTime::parse_from_rfc3339("2026-12-08T10:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let r = mcode_env_key_sign_in(Some(at));
        assert_eq!(r.state, State::Missing);
        assert!(
            r.reason.starts_with("not signed in: env MINIMAX_API_KEY is set, but the MiniMax quota check rejected it at 2026-12-08T")
                && r.reason.contains("(auth) - fix the key"),
            "{}",
            r.reason
        );
    }

    fn weighted(pos: usize, provider: &str, model: &str, panel: &str, ctx: i64) -> RosterEntry {
        RosterEntry {
            panel: panel.into(),
            context_tokens: ctx,
            ..entry(pos, provider, model)
        }
    }

    /// The `harness-panel` LIGHT roster: #1 the weighty reviewer of the label (a small window), #2
    /// its light sibling, #3 another label. Preflight skipped (no config, no network).
    fn light_ctx(entries: Vec<RosterEntry>) -> Ctx {
        Ctx::for_consult(
            scan_config_text("", ""),
            vec![],
            roster(entries),
            String::new(),
            String::new(),
            Utc::now(),
        )
    }

    fn plan(sel: &PanelSelection) -> Vec<String> {
        sel.members
            .iter()
            .map(|m| format!("#{} {} {}", m.entry.position, m.state, m.reason))
            .collect()
    }

    const STAND_REASON: &str =
        "light reviewer; purpose acceptance is weighty - it stands in only when no entry of its label runs";

    #[test]
    fn panel_light_joins_light_purposes_and_stands_in_on_weighty_ones() {
        let ctx = light_ctx(vec![
            weighted(1, "ZAI", "glm-5.3", "weighty", 32000),
            weighted(2, "ZAI", "glm-5.3-flash", "light", 0),
            entry(3, "openai", "gpt-5.1"),
        ]);
        // a checkpoint: the light entry runs, its weighty sibling is held back
        let sel = ctx.panel_members("", "", "checkpoint", false, true, 0, false);
        assert_eq!(
            plan(&sel),
            vec![
                "#1 skipped weighty reviewer; purpose checkpoint is light (use -PanelAll)",
                "#2 run ",
                "#3 run ",
            ]
        );
        // an acceptance: the weighty sibling runs, the light one is held back
        let sel = ctx.panel_members("", "", "acceptance", false, true, 0, false);
        assert_eq!(
            plan(&sel),
            vec![
                "#1 run ".to_string(),
                format!("#2 skipped {STAND_REASON}"),
                "#3 run ".to_string(),
            ]
        );
        assert_eq!(sel.members[1].skip_kind, "light");
        // the weighty sibling skipped for its context window: the light entry stands in for it
        let ctx_reason = "brief too large for this reviewer's context (est. 30001 of 32000 tokens)";
        let sel = ctx.panel_members("", "", "acceptance", false, true, 30001, false);
        assert_eq!(
            plan(&sel),
            vec![
                format!("#1 skipped {ctx_reason}"),
                format!("#2 run stands in for #1 ({ctx_reason})"),
                "#3 run ".to_string(),
            ]
        );
        assert_eq!(sel.members[0].skip_kind, "context");
        assert_eq!(sel.members[1].skip_kind, "");
        // -PanelAll: every entry, the light one too
        let sel = ctx.panel_members("", "", "acceptance", true, true, 0, false);
        assert!(
            sel.members.iter().all(|m| m.state == "run"),
            "{:?}",
            plan(&sel)
        );
    }

    // (0.2.4, F06-1) an on-request entry is judged BEFORE the light gate, so a light on-request
    // entry on a weighty purpose keeps skip kind `request` and is NEVER promoted as a stand-in
    // (even when it is the only entry of its label and no sibling runs).
    #[test]
    fn a_light_on_request_entry_is_not_seated_as_a_stand_in() {
        let ctx = light_ctx(vec![
            entry(1, "openai", "gpt-5.1"),
            RosterEntry {
                on_request: true,
                ..weighted(2, "ZAIB", "glm-5.3-flash", "light", 0)
            },
        ]);
        // acceptance is weighty: #2 would stand in (light, no sibling) - but on-request stops it.
        let sel = ctx.panel_members("", "", "acceptance", false, true, 0, false);
        assert_eq!(sel.members[1].state, "skipped");
        assert_eq!(sel.members[1].skip_kind, "request");
        assert_eq!(sel.members[1].reason, "on request only");
        // -PanelAll does not seat it either.
        let sel = ctx.panel_members("", "", "acceptance", true, true, 0, false);
        assert_eq!(sel.members[1].state, "skipped");
        assert_eq!(sel.members[1].skip_kind, "request");
    }

    #[test]
    fn panel_light_stand_in_without_a_sibling_and_the_second_light_entry() {
        let ctx = light_ctx(vec![
            entry(1, "openai", "gpt-5.1"),
            weighted(2, "mimo", "mimo-v2.6-pro", "light", 0),
        ]);
        let sel = ctx.panel_members("", "", "decision", false, true, 0, false);
        assert_eq!(
            plan(&sel),
            vec!["#1 run ", "#2 run stands in (no other entry of label mimo)",]
        );
        // two light entries of one label on a weighty purpose: the first stands in, the second
        // sees it run and stays held back
        let ctx = light_ctx(vec![
            weighted(1, "mimo", "mimo-a", "light", 0),
            weighted(2, "mimo", "mimo-b", "light", 0),
        ]);
        let sel = ctx.panel_members("", "", "stuck", false, true, 0, false);
        assert_eq!(sel.members[0].state, "run");
        assert_eq!(
            sel.members[0].reason,
            "stands in (no other entry of label mimo runs)"
        );
        assert_eq!(sel.members[1].state, "skipped");
        assert_eq!(sel.members[1].skip_kind, "light");
        assert!(sel.error.is_empty());
    }
}

#[cfg(test)]
mod vibe_sign_in_tests {
    use super::*;

    #[test]
    fn auth_mechanism_requires_valid_json_with_mechanism() {
        let dir = std::env::temp_dir().join(format!(
            "c3-vibe-auth-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("auth_mechanism.json");

        std::fs::write(&p, "").unwrap();
        assert_eq!(
            parse_vibe_auth_mechanism(&p, "~/.vibe/auth_mechanism.json").state,
            c3_core::credential::State::Missing
        );

        std::fs::write(&p, "{bad json").unwrap();
        assert_eq!(
            parse_vibe_auth_mechanism(&p, "~/.vibe/auth_mechanism.json").state,
            c3_core::credential::State::Missing
        );

        std::fs::write(&p, r#"{"version":1,"mechanism":""}"#).unwrap();
        assert_eq!(
            parse_vibe_auth_mechanism(&p, "~/.vibe/auth_mechanism.json").state,
            c3_core::credential::State::Missing
        );

        std::fs::write(
            &p,
            r#"{"version":1,"mechanism":"api_key","source":"explicit"}"#,
        )
        .unwrap();
        assert_eq!(
            parse_vibe_auth_mechanism(&p, "~/.vibe/auth_mechanism.json").state,
            c3_core::credential::State::Ok
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod mcode_zcode_sign_in_tests {
    use super::*;

    #[test]
    fn mcode_auth_checks_auth_json_config_yaml_and_auth_dir() {
        let dir = std::env::temp_dir().join(format!(
            "c3-mcode-auth-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(dir.join("auth").join("prod")).unwrap();
        std::fs::write(dir.join("auth").join("auth.lock"), "").unwrap();
        assert_eq!(
            parse_mcode_auth(&dir, "~/.minimax").state,
            c3_core::credential::State::Missing
        );

        std::fs::write(
            dir.join("config.yaml"),
            "minimax_api:\n  apiKey: \"${MINIMAX_API_KEY}\"\n",
        )
        .unwrap();
        assert_eq!(
            parse_mcode_auth(&dir, "~/.minimax").state,
            c3_core::credential::State::Ok
        );
        std::fs::remove_file(dir.join("config.yaml")).unwrap();

        std::fs::write(dir.join("auth.json"), r#"{"token":"x"}"#).unwrap();
        assert_eq!(
            parse_mcode_auth(&dir, "~/.minimax").state,
            c3_core::credential::State::Ok
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn zcode_credentials_checks_account_or_oauth_keys() {
        let dir = std::env::temp_dir().join(format!(
            "c3-zcode-auth-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("credentials.json");

        assert_eq!(
            parse_zcode_credentials(&p, "~/.zcode/v2/credentials.json").state,
            c3_core::credential::State::Missing
        );
        std::fs::write(&p, "{}").unwrap();
        assert_eq!(
            parse_zcode_credentials(&p, "~/.zcode/v2/credentials.json").state,
            c3_core::credential::State::Missing
        );
        std::fs::write(&p, r#"{"oauth:zai:access_token":"opaque"}"#).unwrap();
        assert_eq!(
            parse_zcode_credentials(&p, "~/.zcode/v2/credentials.json").state,
            c3_core::credential::State::Ok
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}

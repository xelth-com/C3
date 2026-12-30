//! Each worker's own record and the adaptive tiering advisor (`c3 work --record`, formerly `--arena`,
//! and `--recommend`).
//!
//! No ranking: an arena rests on equal input, and every worker had other tasks. A run that ended
//! without a result is no failure of the worker (`push_kind`): whoever gave no answer did not take part.
//!
//! Strictly passive: reads ONLY existing `.collab/<task>/work/*/run.json` records and local
//! health/quota state — zero extra LLM runs, zero network calls, zero subprocess launches.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use c3_core::roster::{Roster, RosterEntry};

use super::engines::WorkerEngine;
use super::isolate::LedgerMarks;
use super::record::{ended_with_result, read_record, run_dirs, RunRecord};

const REWORK_ESCALATION_THRESHOLD: f64 = 0.45;
const MIN_EVALUATED_FOR_ESCALATION: usize = 3;
const SURVIVAL_ESCALATION_THRESHOLD: f64 = 0.50;
const MIN_SURVIVAL_FOR_ESCALATION: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkerTier {
    NearFree,
    Economy,
    Frontier,
}

impl WorkerTier {
    pub fn as_str(&self) -> &'static str {
        match self {
            WorkerTier::NearFree => "near_free",
            WorkerTier::Economy => "economy",
            WorkerTier::Frontier => "frontier",
        }
    }
}

/// Deterministic cost-tier classification for a roster worker entry.
pub fn classify_tier(entry: &RosterEntry) -> WorkerTier {
    let prov = entry.provider.to_ascii_lowercase();
    let eng = entry.engine.to_ascii_lowercase();
    let model = entry.model.to_ascii_lowercase();

    if prov == "meta"
        || prov == "xiaomi"
        || eng == "mimo"
        || model.contains("free")
        || model.contains("flash-lite")
        || model.contains("spark")
    {
        return WorkerTier::NearFree;
    }
    if prov == "openai"
        || prov == "anthropic"
        || model.contains("opus")
        || model.contains("gpt-6")
        || model.contains("sonnet")
    {
        return WorkerTier::Frontier;
    }
    WorkerTier::Economy
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TaskKindStats {
    pub evaluated_runs: usize,
    #[serde(default)]
    pub no_answer: usize,
    pub effective_rework_rate: f64,
    pub survival_samples: usize,
    pub mean_survival_ratio: Option<f64>,
    pub tampered: usize,
}

/// How many runs the coordinator marked with each step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MarkCounts {
    pub as_asked: usize,
    pub corrected: usize,
    pub redone: usize,
}

impl MarkCounts {
    fn add(&mut self, mark: &str) {
        match mark {
            "as_asked" => self.as_asked += 1,
            "corrected" => self.corrected += 1,
            "redone" => self.redone += 1,
            _ => {}
        }
    }

    /// `2 as asked, 1 corrected, 0 redone`; `-` when no run is marked.
    pub fn text(&self) -> String {
        if *self == MarkCounts::default() {
            return "-".to_string();
        }
        format!(
            "{} as asked, {} corrected, {} redone",
            self.as_asked, self.corrected, self.redone
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ArenaModelStats {
    pub provider: String,
    pub model: String,
    pub engine: String,
    pub total_runs: usize,
    pub evaluated_runs: usize,
    /// Runs that ended without a result and delivered nothing to judge.
    #[serde(default)]
    pub no_answer: usize,
    pub applied: usize,
    pub reverted: usize,
    pub discarded: usize,
    pub tampered: usize,
    pub check_passed: usize,
    pub check_failed: usize,
    pub self_fix_total: usize,
    pub effective_rework_rate: f64,
    pub survival_samples: usize,
    pub mean_survival_ratio: Option<f64>,
    pub mean_wall_sec: Option<f64>,
    /// The coordinator's marks (`c3 work --mark`). Shown, never read by `--recommend`.
    #[serde(default)]
    pub marks: MarkCounts,
    pub by_task_kind: BTreeMap<String, TaskKindStats>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ArenaReport {
    pub scope_task: Option<String>,
    pub task_kind_filter: Option<String>,
    pub total_runs: usize,
    pub models: Vec<ArenaModelStats>,
}

#[derive(Default)]
struct KindAccum {
    evaluated_runs: usize,
    no_answer: usize,
    rework_runs: usize,
    reverted: usize,
    discarded: usize,
    check_failed: usize,
    tampered: usize,
    survival_sum: f64,
    survival_samples: usize,
}

impl KindAccum {
    fn rework_rate(&self) -> f64 {
        (self.rework_runs as f64 / self.evaluated_runs.max(1) as f64).min(1.0)
    }

    fn mean_survival(&self) -> Option<f64> {
        (self.survival_samples > 0).then(|| self.survival_sum / self.survival_samples as f64)
    }

    fn into_stats(self) -> TaskKindStats {
        let rate = self.rework_rate();
        let mean_surv = self.mean_survival();
        TaskKindStats {
            evaluated_runs: self.evaluated_runs,
            no_answer: self.no_answer,
            effective_rework_rate: rate,
            survival_samples: self.survival_samples,
            mean_survival_ratio: mean_surv,
            tampered: self.tampered,
        }
    }
}

#[derive(Default)]
struct ModelAccum {
    engine: String,
    total_runs: usize,
    applied: usize,
    self_fix_total: usize,
    check_passed: usize,
    wall_ms_sum: u64,
    wall_samples: usize,
    marks: MarkCounts,
    overall: KindAccum,
    by_kind: BTreeMap<String, KindAccum>,
}

fn is_within_tamper_window(rec: &RunRecord) -> bool {
    let ts = rec
        .ended
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let s = rec.started.trim();
            (!s.is_empty()).then_some(s)
        });
    let Some(raw) = ts else {
        return true;
    };
    let Ok(dt) = DateTime::parse_from_rfc3339(raw) else {
        return true;
    };
    Utc::now().signed_duration_since(dt.with_timezone(&Utc)) <= chrono::Duration::days(30)
}

fn push_kind(acc: &mut KindAccum, rec: &RunRecord) {
    let arena = rec.arena.as_ref();
    let is_discarded =
        rec.apply_state == "discarded" || arena.is_some_and(|a| a.apply_state == "discarded");
    let is_reverted = rec.apply_state == "reverted"
        || arena.is_some_and(|a| a.apply_state == "reverted" || a.revert_count > 0);
    let is_applied =
        rec.apply_state == "applied" || arena.is_some_and(|a| a.apply_state == "applied");
    let operator_discard = arena.is_some_and(|a| a.discard_reason.eq_ignore_ascii_case("operator"));
    // (own-changes) The operator confirmed the changes in the checkout as their own and the run was
    // applied: it counts like any other applied run.
    let confirmed_own = rec.changes_confirmed() && (is_applied || is_reverted);
    let raw_tampered = !confirmed_own
        && (rec.tampered
            || arena.is_some_and(|a| a.discard_reason.eq_ignore_ascii_case("tampered")));
    let tampered_by_worker = raw_tampered && !operator_discard;
    // the escalation forgets a tampered tree after a month, the judgment of the run does not
    let is_tampered = tampered_by_worker && is_within_tamper_window(rec);
    // A changed live tree turns a check that went through into a failed one. When the operator says the
    // change was theirs, the check's own result counts.
    let only_the_tree_changed = operator_discard
        && rec.tampered
        && rec.check.as_ref().is_some_and(|c| {
            c.exit_code == Some(0) && !c.weakened_tests && (c.passed || c.stop_reason == "tampered")
        });
    let is_check_failed = !only_the_tree_changed
        && (rec.check.as_ref().is_some_and(|c| !c.passed)
            || arena.and_then(|a| a.check_passed) == Some(false)
            || rec.status == "check_failed");
    let has_result = ended_with_result(&rec.status);
    // Of these, the runs that are over and gave no answer: a provider's outage, a lost connection, a
    // time limit, a record C3 could not write, a quota past its resumes or put away. The worker did not
    // take part. (Not counted at all: a live run, a parked one, a launch C3 refused.)
    let no_answer = match rec.status.as_str() {
        "died" | "timeout" | "exhausted" | "artifact_error" => true,
        "quota" | "waiting_quota" => {
            is_discarded || rec.quota.as_ref().is_some_and(|q| q.exhausted)
        }
        _ => false,
    };
    // What such a run did leave behind still counts once somebody judged it: a check that ran and
    // failed, a revert, a tampered tree, a discard whose reason is the work itself. "Superseded" is
    // only how a run that brought nothing is put away.
    let work_was_judged_bad = is_reverted || is_check_failed || (no_answer && tampered_by_worker);
    let discard_blames_the_work = is_discarded
        && !operator_discard
        && (has_result
            || arena.is_some_and(|a| {
                ["bad_code", "check_failed", "out_of_scope", "tampered"]
                    .iter()
                    .any(|r| a.discard_reason.eq_ignore_ascii_case(r))
            }));
    // A run the operator discarded for a reason of their own says nothing about the worker, good or
    // bad, unless its work had failed by itself.
    let is_rework_run = work_was_judged_bad || discard_blames_the_work;
    let is_evaluated = is_rework_run || (!operator_discard && (rec.status == "done" || is_applied));

    if is_evaluated {
        acc.evaluated_runs += 1;
        if is_rework_run {
            acc.rework_runs += 1;
        }
    } else if no_answer {
        acc.no_answer += 1;
    }
    if is_reverted {
        acc.reverted += 1;
    }
    if is_discarded {
        acc.discarded += 1;
    }
    if is_check_failed {
        acc.check_failed += 1;
    }
    if is_tampered {
        acc.tampered += 1;
    }
    if let Some(surv) = arena.and_then(|a| a.survival_ratio) {
        acc.survival_sum += surv;
        acc.survival_samples += 1;
    }
}

fn collect_task_work_roots(
    collab_root: &Path,
    task_filter: Option<&str>,
) -> Result<Vec<std::path::PathBuf>, String> {
    if let Some(task) = task_filter.map(str::trim).filter(|s| !s.is_empty()) {
        if !c3_core::task_slug::is_slug(task) {
            return Err(format!("invalid task slug `{task}`"));
        }
        let work = collab_root.join(task).join("work");
        if work.is_dir() {
            return Ok(vec![work]);
        }
        return Ok(Vec::new());
    }
    let Ok(entries) = std::fs::read_dir(collab_root) else {
        return Ok(Vec::new());
    };
    let mut roots = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name_s = name.to_string_lossy();
        if path.is_dir() && !name_s.starts_with('.') {
            let work = path.join("work");
            if work.is_dir() {
                roots.push(work);
            }
        }
    }
    roots.sort();
    Ok(roots)
}

/// Aggregate historical worker metrics passively from `<collab>/<task>/work/*/run.json`.
pub fn aggregate_arena(
    collab_root: &Path,
    task_filter: Option<&str>,
    task_kind_filter: Option<&str>,
) -> Result<ArenaReport, String> {
    let marks = LedgerMarks::default();
    aggregate_with_marks(collab_root, task_filter, task_kind_filter, &marks)
}

/// [`aggregate_arena`], with the marks of the trusted ledger for runs whose `run.json` lacks one.
pub(crate) fn aggregate_with_marks(
    collab_root: &Path,
    task_filter: Option<&str>,
    task_kind_filter: Option<&str>,
    marks: &LedgerMarks,
) -> Result<ArenaReport, String> {
    let scope_task = task_filter
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let kind_filter = task_kind_filter
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase());

    let work_roots = collect_task_work_roots(collab_root, scope_task.as_deref())?;
    let mut map: BTreeMap<(String, String), ModelAccum> = BTreeMap::new();
    let mut total_runs = 0usize;

    for wr in work_roots {
        let Ok(dirs) = run_dirs(&wr) else {
            continue;
        };
        for (_, dir) in dirs {
            let Ok(Some(mut rec)) = read_record(&dir) else {
                continue;
            };
            let named = |p: Option<&Path>| {
                p.and_then(Path::file_name)
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            };
            marks.fill(&named(wr.parent()), &named(Some(dir.as_path())), &mut rec);
            let rec_kind = rec
                .arena
                .as_ref()
                .map(|a| a.task_kind.trim().to_ascii_lowercase())
                .unwrap_or_default();
            if let Some(want_kind) = kind_filter.as_deref() {
                if rec_kind != want_kind {
                    continue;
                }
            }
            total_runs += 1;
            let key = (rec.provider.clone(), rec.model.clone());
            let entry = map.entry(key).or_default();
            if entry.engine.is_empty() && !rec.engine.is_empty() {
                entry.engine = rec.engine.clone();
            }
            entry.total_runs += 1;

            let arena = rec.arena.as_ref();
            if rec.apply_state == "applied" || arena.is_some_and(|a| a.apply_state == "applied") {
                entry.applied += 1;
            }
            if rec.check.as_ref().is_some_and(|c| c.passed)
                || arena.and_then(|a| a.check_passed) == Some(true)
            {
                entry.check_passed += 1;
            }
            let sfx = rec
                .check
                .as_ref()
                .map(|c| c.self_fix_attempts as usize)
                .or_else(|| arena.map(|a| a.self_fix_used as usize))
                .unwrap_or(0);
            entry.self_fix_total += sfx;
            if let Some(w) = arena.map(|a| a.wall_ms).filter(|&ms| ms > 0) {
                entry.wall_ms_sum += w;
                entry.wall_samples += 1;
            }

            if let Some(m) = &rec.coordinator_mark {
                entry.marks.add(&m.mark);
            }

            push_kind(&mut entry.overall, &rec);
            if !rec_kind.is_empty() {
                let ka = entry.by_kind.entry(rec_kind).or_default();
                push_kind(ka, &rec);
            }
        }
    }

    let models = map
        .into_iter()
        .map(|((provider, model), acc)| {
            let rework_rate = acc.overall.rework_rate();
            let mean_surv = acc.overall.mean_survival();
            let mean_wall_sec = (acc.wall_samples > 0)
                .then(|| (acc.wall_ms_sum as f64 / acc.wall_samples as f64) / 1000.0);
            let by_task_kind = acc
                .by_kind
                .into_iter()
                .map(|(k, ka)| (k, ka.into_stats()))
                .collect();
            ArenaModelStats {
                provider,
                model,
                engine: acc.engine,
                total_runs: acc.total_runs,
                evaluated_runs: acc.overall.evaluated_runs,
                no_answer: acc.overall.no_answer,
                applied: acc.applied,
                reverted: acc.overall.reverted,
                discarded: acc.overall.discarded,
                tampered: acc.overall.tampered,
                check_passed: acc.check_passed,
                check_failed: acc.overall.check_failed,
                self_fix_total: acc.self_fix_total,
                effective_rework_rate: rework_rate,
                survival_samples: acc.overall.survival_samples,
                mean_survival_ratio: mean_surv,
                mean_wall_sec,
                marks: acc.marks,
                by_task_kind,
            }
        })
        .collect();

    Ok(ArenaReport {
        scope_task,
        task_kind_filter: kind_filter,
        total_runs,
        models,
    })
}

/// Passively detect providers currently `OUT` (auth/quota cooldown/active quota work run) from
/// existing local health journals and `run.json` records (zero network or subprocess calls).
pub fn passive_out_providers(collab_root: &Path, roster: &Roster) -> HashSet<String> {
    let mut out = HashSet::new();
    let consults = crate::providers::read_all_task_consults_health(collab_root);
    let config_path = crate::providers::get_codex_config_path();
    let config = crate::providers::read_codex_config(&config_path);
    let now = Utc::now();

    for e in roster.active_entries() {
        let id = c3_core::lineage::resolve_reviewer_identity_auth(
            &c3_core::lineage::ReviewerIdentityQuery {
                config: &config,
                provider: &e.provider,
                model: &e.model,
                openai_base_url: "",
                engine: &e.engine,
                launcher: "",
                auth: &e.auth,
                endpoint: e.endpoint.as_ref(),
            },
        );
        if id.fingerprint.is_empty() {
            continue;
        }
        let h = c3_core::health::endpoint_health(&consults, &id.fingerprint, now);
        if h.auth.is_some()
            || h.quota.is_some()
            || h.models_unsupported.iter().any(|r| r.model == e.model)
        {
            out.insert(e.provider.clone());
        }
    }

    // Also mark any provider that has a work run currently parked in quota/waiting_quota whose
    // `resume_at` instant is still in the future.
    if let Ok(roots) = collect_task_work_roots(collab_root, None) {
        for wr in roots {
            let Ok(dirs) = run_dirs(&wr) else {
                continue;
            };
            for (_, dir) in dirs {
                let Ok(Some(rec)) = read_record(&dir) else {
                    continue;
                };
                if matches!(rec.status.as_str(), "quota" | "waiting_quota") {
                    if let Some(q) = &rec.quota {
                        if let Ok(ts) = DateTime::parse_from_rfc3339(&q.resume_at) {
                            if ts.with_timezone(&Utc) > now {
                                out.insert(rec.provider);
                            }
                        }
                    }
                }
            }
        }
    }

    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EscalationNote {
    pub provider: String,
    pub model: String,
    pub tier: WorkerTier,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidateScore {
    pub provider: String,
    pub model: String,
    pub engine: String,
    pub tier: WorkerTier,
    pub requires_isolate: bool,
    pub launch_requirement: String,
    /// `selected` | `escalated` | `out` | `eligible`
    pub status: String,
    pub evaluated_runs: usize,
    /// Runs that ended without an answer, of the same task kind as `evaluated_runs`.
    #[serde(default)]
    pub no_answer: usize,
    pub effective_rework_rate: f64,
    pub mean_survival_ratio: Option<f64>,
    pub tampered: usize,
    /// The long quota window of the worker's plan that breaks a tie within its tier, as read:
    /// `wk 3 % used, resets Mon 19:00`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowance: Option<String>,
    pub reason: String,
}

/// What of a worker's plan would expire unused ([`crate::budget::expiring_window`]).
#[derive(Debug, Clone, PartialEq)]
pub struct SpareAllowance {
    pub resets_at: DateTime<Utc>,
    pub used_ratio: f64,
    pub text: String,
}

/// The [`SpareAllowance`] of one roster entry from what is recorded locally (the last readings of
/// `c3 providers`, the codex rollouts): no network, no subprocess.
pub fn recorded_spare(
    roster: &Roster,
    entry: &RosterEntry,
    now: DateTime<Utc>,
) -> Option<SpareAllowance> {
    let windows = crate::budget::entry_windows(roster, entry, now, false);
    crate::budget::expiring_window(&windows, now).map(|w| SpareAllowance {
        resets_at: w.resets_at,
        used_ratio: w.used_ratio,
        text: crate::budget::spare_window_text(w, now),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recommendation {
    pub task_kind: Option<String>,
    pub chosen: Option<CandidateScore>,
    pub reason: String,
    pub escalated_from: Vec<EscalationNote>,
    pub candidates: Vec<CandidateScore>,
}

fn effective_stats_for_candidate(
    stats: Option<&ArenaModelStats>,
    task_kind_filter: Option<&str>,
) -> (usize, f64, usize, Option<f64>, usize, usize) {
    let Some(s) = stats else {
        return (0, 0.0, 0, None, 0, 0);
    };
    if let Some(k) = task_kind_filter {
        if let Some(ks) = s.by_task_kind.get(k) {
            if ks.evaluated_runs >= MIN_EVALUATED_FOR_ESCALATION || ks.tampered > 0 {
                return (
                    ks.evaluated_runs,
                    ks.effective_rework_rate,
                    ks.survival_samples,
                    ks.mean_survival_ratio,
                    ks.tampered,
                    ks.no_answer,
                );
            }
        }
    }
    (
        s.evaluated_runs,
        s.effective_rework_rate,
        s.survival_samples,
        s.mean_survival_ratio,
        s.tampered,
        s.no_answer,
    )
}

fn escalation_reason(
    evaluated: usize,
    rework_rate: f64,
    survival_samples: usize,
    mean_survival: Option<f64>,
    tampered: usize,
) -> Option<String> {
    if tampered > 0 {
        return Some(format!(
            "tampered worktree/live-tree detected ({tampered} run(s))"
        ));
    }
    if evaluated >= MIN_EVALUATED_FOR_ESCALATION && rework_rate >= REWORK_ESCALATION_THRESHOLD {
        return Some(format!(
            "high rework rate {:.0}% across {evaluated} runs",
            rework_rate * 100.0
        ));
    }
    if survival_samples >= MIN_SURVIVAL_FOR_ESCALATION {
        if let Some(ms) = mean_survival {
            if ms < SURVIVAL_ESCALATION_THRESHOLD {
                return Some(format!(
                    "low finish survival ratio {:.0}% across {survival_samples} runs",
                    ms * 100.0
                ));
            }
        }
    }
    None
}

/// Whether `c3 work` can start a worker through `e`: a worker engine with the role; qwen only on the
/// CLI's own sign-in.
fn can_work(e: &RosterEntry) -> bool {
    WorkerEngine::parse(&e.engine).is_some_and(|w| w != WorkerEngine::Qwen || e.endpoint.is_none())
        && e.roles.iter().any(|r| r == "worker")
}

/// Recommend the cheapest healthy worker that has not hit anti-junk auto-escalation thresholds.
/// Within one tier the worker whose allowance (`spare`) resets first goes first, at the same reset the
/// one with the most left; workers without one keep the roster's order behind them.
pub fn recommend_worker(
    collab_root: &Path,
    task_filter: Option<&str>,
    task_kind_filter: Option<&str>,
    roster: &Roster,
    out_providers: &HashSet<String>,
    spare: &dyn Fn(&RosterEntry) -> Option<SpareAllowance>,
) -> Result<Recommendation, String> {
    let kind_norm = task_kind_filter
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase());
    let report = aggregate_arena(collab_root, task_filter, None)?;
    let stats_by_key: BTreeMap<(&str, &str), &ArenaModelStats> = report
        .models
        .iter()
        .map(|m| ((m.provider.as_str(), m.model.as_str()), m))
        .collect();

    // whom this session's roster leaves out of `c3 work` is no candidate, nor who is taken only by name
    let out = |e: &RosterEntry| {
        e.on_request || e.session_out[c3_core::roster::SessionRole::Worker as usize]
    };
    let mut worker_entries: Vec<(WorkerTier, Option<SpareAllowance>, &RosterEntry)> = roster
        .active_entries()
        .filter(|e| can_work(e) && !out(e))
        .map(|e| (classify_tier(e), spare(e), e))
        .collect();
    // a stable sort: whoever is equal keeps the roster's order
    worker_entries.sort_by(|(tier_a, a, _), (tier_b, b, _)| {
        tier_a.cmp(tier_b).then_with(|| match (a, b) {
            (Some(a), Some(b)) => a
                .resets_at
                .cmp(&b.resets_at)
                .then(a.used_ratio.total_cmp(&b.used_ratio)),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        })
    });
    // Whether a worker would have been taken without the tie-breaker: a healthy one of the same tier
    // stands before `chosen` in the roster. Only then the allowance is the reason.
    let goes_before = |tier: WorkerTier, chosen: &RosterEntry| {
        roster
            .active_entries()
            .take_while(|e| !std::ptr::eq(*e, chosen))
            .any(|e| {
                let stats = stats_by_key
                    .get(&(e.provider.as_str(), e.model.as_str()))
                    .copied();
                let (evaluated, rework, samples, survival, tampered, _) =
                    effective_stats_for_candidate(stats, kind_norm.as_deref());
                classify_tier(e) == tier
                    && can_work(e)
                    && !out(e)
                    && !out_providers.contains(&e.provider)
                    && escalation_reason(evaluated, rework, samples, survival, tampered).is_none()
            })
    };

    let mut escalated_from = Vec::new();
    let mut candidates = Vec::with_capacity(worker_entries.len());
    let mut chosen: Option<CandidateScore> = None;

    for (tier, spare, entry) in &worker_entries {
        let (tier, entry) = (*tier, *entry);
        let allowance = spare.as_ref().map(|s| s.text.clone());
        let stats = stats_by_key
            .get(&(entry.provider.as_str(), entry.model.as_str()))
            .copied();
        let (evaluated, rework_rate, survival_samples, mean_survival, tampered, no_answer) =
            effective_stats_for_candidate(stats, kind_norm.as_deref());
        let eng_opt = WorkerEngine::parse(&entry.engine);
        let requires_isolate = eng_opt.is_some_and(|w| w.requires_isolation_or_unrestricted());
        let launch_requirement = eng_opt
            .map(|w| w.launch_requirement().to_string())
            .unwrap_or_else(|| "none".to_string());

        if out_providers.contains(&entry.provider) {
            candidates.push(CandidateScore {
                provider: entry.provider.clone(),
                model: entry.model.clone(),
                engine: entry.engine.clone(),
                tier,
                requires_isolate,
                launch_requirement: launch_requirement.clone(),
                status: "out".to_string(),
                evaluated_runs: evaluated,
                no_answer,
                effective_rework_rate: rework_rate,
                mean_survival_ratio: mean_survival,
                tampered,
                allowance: allowance.clone(),
                reason: "provider currently OUT on cooldown/quota".to_string(),
            });
            continue;
        }

        if chosen.is_none() {
            if let Some(esc_why) = escalation_reason(
                evaluated,
                rework_rate,
                survival_samples,
                mean_survival,
                tampered,
            ) {
                escalated_from.push(EscalationNote {
                    provider: entry.provider.clone(),
                    model: entry.model.clone(),
                    tier,
                    reason: esc_why.clone(),
                });
                candidates.push(CandidateScore {
                    provider: entry.provider.clone(),
                    model: entry.model.clone(),
                    engine: entry.engine.clone(),
                    tier,
                    requires_isolate,
                    launch_requirement: launch_requirement.clone(),
                    status: "escalated".to_string(),
                    evaluated_runs: evaluated,
                    no_answer,
                    effective_rework_rate: rework_rate,
                    mean_survival_ratio: mean_survival,
                    tampered,
                    allowance: allowance.clone(),
                    reason: esc_why,
                });
                continue;
            }
            let why = if evaluated == 0 && no_answer > 0 {
                format!(
                    "cheapest healthy {} worker (no judged run; {no_answer} ended without an answer)",
                    tier.as_str()
                )
            } else if evaluated == 0 {
                format!(
                    "cheapest healthy {} worker (no rework history)",
                    tier.as_str()
                )
            } else {
                format!(
                    "cheapest healthy {} worker ({:.0}% rework across {evaluated} runs)",
                    tier.as_str(),
                    rework_rate * 100.0
                )
            };
            let why = match &allowance {
                Some(a) if goes_before(tier, entry) => format!(
                    "{why}; taken before the other healthy workers of its tier because its allowance would expire soonest: {a}"
                ),
                _ => why,
            };
            let sel = CandidateScore {
                provider: entry.provider.clone(),
                model: entry.model.clone(),
                engine: entry.engine.clone(),
                tier,
                requires_isolate,
                launch_requirement: launch_requirement.clone(),
                status: "selected".to_string(),
                evaluated_runs: evaluated,
                no_answer,
                effective_rework_rate: rework_rate,
                mean_survival_ratio: mean_survival,
                tampered,
                allowance: allowance.clone(),
                reason: why,
            };
            chosen = Some(sel.clone());
            candidates.push(sel);
        } else {
            candidates.push(CandidateScore {
                provider: entry.provider.clone(),
                model: entry.model.clone(),
                engine: entry.engine.clone(),
                tier,
                requires_isolate,
                launch_requirement: launch_requirement.clone(),
                status: "eligible".to_string(),
                evaluated_runs: evaluated,
                no_answer,
                effective_rework_rate: rework_rate,
                mean_survival_ratio: mean_survival,
                tampered,
                allowance: allowance.clone(),
                reason: "healthy standby candidate".to_string(),
            });
        }
    }

    // Fallback: if all healthy candidates had non-tampered escalations, pick highest-tier healthy
    // non-tampered candidate rather than returning nothing.
    if chosen.is_none() {
        let usable = |c: &CandidateScore| c.status != "out" && c.tampered == 0;
        if let Some(last) = candidates.iter().rposition(usable) {
            // the same tie-breaker among the strongest: the first one with an allowance
            let tier = candidates[last].tier;
            let fb_idx = candidates
                .iter()
                .position(|c| usable(c) && c.tier == tier && c.allowance.is_some())
                .unwrap_or(last);
            candidates[fb_idx].status = "selected".to_string();
            candidates[fb_idx].reason =
                "fallback to strongest non-tampered healthy worker after escalation".to_string();
            chosen = Some(candidates[fb_idx].clone());
        }
    }

    let summary_reason = match &chosen {
        Some(c) if escalated_from.is_empty() => {
            format!("{} ({}) — {}", c.provider, c.tier.as_str(), c.reason)
        }
        Some(c) => format!(
            "escalated past {} candidate(s) to {} ({}) — {}",
            escalated_from.len(),
            c.provider,
            c.tier.as_str(),
            c.reason
        ),
        None => "no healthy worker candidate available in roster".to_string(),
    };

    Ok(Recommendation {
        task_kind: kind_norm,
        chosen,
        reason: summary_reason,
        escalated_from,
        candidates,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::work::record::{CheckRecord, WorkArenaRecord};

    fn no_spare(_: &RosterEntry) -> Option<SpareAllowance> {
        None
    }

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!(
            "c3-arena-test-{tag}-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[allow(clippy::too_many_arguments)]
    fn seed_run(
        collab: &Path,
        task: &str,
        id: &str,
        provider: &str,
        model: &str,
        engine: &str,
        apply_state: &str,
        check_passed: Option<bool>,
        survival: Option<f64>,
        tampered: bool,
        task_kind: &str,
    ) {
        let dir = collab.join(task).join("work").join(id);
        std::fs::create_dir_all(&dir).unwrap();
        let rec = RunRecord {
            id: id.into(),
            task: task.into(),
            provider: provider.into(),
            model: model.into(),
            engine: engine.into(),
            status: "done".into(),
            apply_state: apply_state.into(),
            tampered,
            check: check_passed.map(|p| CheckRecord {
                command: "cargo test".into(),
                baseline_red: false,
                passed: p,
                self_fix_attempts: u32::from(!p),
                stop_reason: String::new(),
                ..Default::default()
            }),
            arena: Some(WorkArenaRecord {
                task_kind: task_kind.into(),
                isolated: true,
                apply_state: apply_state.into(),
                discard_reason: if tampered {
                    "tampered".into()
                } else {
                    String::new()
                },
                wall_ms: 2000,
                check_passed,
                survival_ratio: survival,
                ..Default::default()
            }),
            ..Default::default()
        };
        crate::work::record::write_record(&dir, &rec).unwrap();
    }

    fn entry(provider: &str, engine: &str, model: &str) -> RosterEntry {
        RosterEntry {
            provider: provider.into(),
            engine: engine.into(),
            model: model.into(),
            roles: vec!["worker".into()],
            ..Default::default()
        }
    }

    #[test]
    fn aggregate_arena_computes_rework_survival_and_tamper() {
        let collab = temp_dir("agg");
        seed_run(
            &collab,
            "t1",
            "01-m",
            "meta",
            "muse-spark",
            "muse",
            "applied",
            Some(true),
            Some(1.0),
            false,
            "feature",
        );
        seed_run(
            &collab,
            "t1",
            "02-m",
            "meta",
            "muse-spark",
            "muse",
            "reverted",
            Some(false),
            Some(0.2),
            false,
            "feature",
        );
        seed_run(
            &collab,
            "t1",
            "03-m",
            "meta",
            "muse-spark",
            "muse",
            "discarded",
            Some(true),
            None,
            true,
            "bugfix",
        );

        let rep = aggregate_arena(&collab, None, None).unwrap();
        assert_eq!(rep.total_runs, 3);
        let m = &rep.models[0];
        assert_eq!(m.evaluated_runs, 3);
        assert_eq!(m.applied, 1);
        assert_eq!(m.reverted, 1);
        assert_eq!(m.discarded, 1);
        assert_eq!(m.tampered, 1);
        assert_eq!(m.check_failed, 1);
        assert!((m.effective_rework_rate - (2.0 / 3.0)).abs() < 1e-6);
        assert!((m.mean_survival_ratio.unwrap() - 0.6).abs() < 1e-6);
        let _ = std::fs::remove_dir_all(&collab);
    }

    #[test]
    fn recommend_picks_cheapest_filters_out_and_escalates_on_all_triggers() {
        let roster = Roster {
            entries: vec![
                entry("meta", "muse", "muse-spark"),
                entry("xiaomi", "mimo", "mimo-v2.6-pro"),
                entry("zai", "zcode", "glm-5.4"),
                entry("openai", "codex", "gpt-6.1-sol"),
            ],
            ..Default::default()
        };

        // 1. Empty history -> picks cheapest NearFree (`meta`), skips OUT if marked
        let collab_clean = temp_dir("clean");
        let rec1 = recommend_worker(
            &collab_clean,
            None,
            None,
            &roster,
            &HashSet::new(),
            &no_spare,
        )
        .unwrap();
        assert_eq!(rec1.chosen.as_ref().unwrap().provider, "meta");
        let mut out = HashSet::new();
        out.insert("meta".to_string());
        let rec2 = recommend_worker(&collab_clean, None, None, &roster, &out, &no_spare).unwrap();
        assert_eq!(rec2.chosen.as_ref().unwrap().provider, "xiaomi");
        // one taken only by name is never the recommendation
        let mut by_name = roster.clone();
        by_name.entries[0].on_request = true;
        let none = HashSet::new();
        let rec = recommend_worker(&collab_clean, None, None, &by_name, &none, &no_spare).unwrap();
        assert_eq!(rec.chosen.as_ref().unwrap().provider, "xiaomi");
        let _ = std::fs::remove_dir_all(&collab_clean);

        // 2. Escalate past high rework (>= 0.45) and low survival (< 0.50) and tampered (> 0)
        let collab_esc = temp_dir("esc");
        // meta: 3 runs, 2 reverted -> 66% rework
        seed_run(
            &collab_esc,
            "t1",
            "01-meta",
            "meta",
            "muse-spark",
            "muse",
            "applied",
            Some(true),
            Some(0.9),
            false,
            "feature",
        );
        seed_run(
            &collab_esc,
            "t1",
            "02-meta",
            "meta",
            "muse-spark",
            "muse",
            "reverted",
            Some(true),
            Some(0.9),
            false,
            "feature",
        );
        seed_run(
            &collab_esc,
            "t1",
            "03-meta",
            "meta",
            "muse-spark",
            "muse",
            "reverted",
            Some(true),
            Some(0.9),
            false,
            "feature",
        );
        // xiaomi: 1 run tampered
        seed_run(
            &collab_esc,
            "t1",
            "04-mimo",
            "xiaomi",
            "mimo-v2.6-pro",
            "mimo",
            "discarded",
            None,
            None,
            true,
            "feature",
        );
        // zai: 3 runs applied, but survival mean = 0.30 (< 0.50)
        seed_run(
            &collab_esc,
            "t1",
            "05-zai",
            "zai",
            "glm-5.4",
            "zcode",
            "applied",
            Some(true),
            Some(0.3),
            false,
            "feature",
        );
        seed_run(
            &collab_esc,
            "t1",
            "06-zai",
            "zai",
            "glm-5.4",
            "zcode",
            "applied",
            Some(true),
            Some(0.3),
            false,
            "feature",
        );
        seed_run(
            &collab_esc,
            "t1",
            "07-zai",
            "zai",
            "glm-5.4",
            "zcode",
            "applied",
            Some(true),
            Some(0.3),
            false,
            "feature",
        );

        let rec_esc = recommend_worker(
            &collab_esc,
            None,
            Some("feature"),
            &roster,
            &HashSet::new(),
            &no_spare,
        )
        .unwrap();
        assert_eq!(rec_esc.chosen.as_ref().unwrap().provider, "openai");
        assert_eq!(rec_esc.escalated_from.len(), 3);
        let _ = std::fs::remove_dir_all(&collab_esc);
    }

    #[test]
    fn the_marks_are_counted_and_recommend_ignores_them() {
        let collab = temp_dir("marks");
        let worker = |id: &str, provider: &str, model: &str| {
            seed_run(
                &collab,
                "t1",
                id,
                provider,
                model,
                "zcode",
                "applied",
                Some(true),
                None,
                false,
                "feature",
            )
        };
        for id in ["01-a", "02-a", "03-a", "04-a"] {
            worker(id, "zai", "glm-5.4");
        }
        let roster = Roster {
            entries: vec![
                entry("zai", "zcode", "glm-5.4"),
                entry("minimax", "mcode", "MiniMax-M4"),
            ],
            ..Default::default()
        };
        let advice = || {
            let r = recommend_worker(&collab, None, None, &roster, &HashSet::new(), &no_spare);
            serde_json::to_string(&r.unwrap()).unwrap()
        };
        let before = advice();
        assert_eq!(
            aggregate_arena(&collab, None, None).unwrap().models[0]
                .marks
                .text(),
            "-"
        );
        for (id, step) in [
            ("01-a", "redone"),
            ("02-a", "redone"),
            ("03-a", "corrected"),
        ] {
            let dir = collab.join("t1").join("work").join(id);
            let mut rec = read_record(&dir).unwrap().unwrap();
            rec.coordinator_mark = Some(crate::work::record::CoordinatorMark {
                mark: step.into(),
                reason: "x".into(),
                ..Default::default()
            });
            crate::work::record::write_record(&dir, &rec).unwrap();
        }
        let m = aggregate_arena(&collab, None, None).unwrap().models[0].clone();
        assert_eq!(m.marks.text(), "0 as asked, 1 corrected, 2 redone");
        assert_eq!(
            m.effective_rework_rate, 0.0,
            "the facts alone make the rate"
        );
        assert_eq!(advice(), before);
        let _ = std::fs::remove_dir_all(&collab);
    }

    #[test]
    fn an_allowance_that_expires_breaks_a_tie_only_within_a_tier() {
        let collab = temp_dir("spare");
        let now = Utc::now();
        let spare_of = |used: f64, hours: i64| SpareAllowance {
            resets_at: now + chrono::Duration::hours(hours),
            used_ratio: used,
            text: format!("wk {} % used, resets in {hours}h", used * 100.0),
        };
        let agy = |model: &str| entry("anthropic-agy", "agy", model);
        let roster = Roster {
            entries: vec![
                entry("openai", "codex", "gpt-6.2-sol"),
                agy("claude-opus-5-5-high"),
                entry("other-agy", "agy", "claude-sonnet-5-5-high"),
            ],
            ..Default::default()
        };
        let pick = |roster: &Roster,
                    out: &[&str],
                    spare: &dyn Fn(&RosterEntry) -> Option<SpareAllowance>| {
            let out: HashSet<String> = out.iter().map(|s| s.to_string()).collect();
            recommend_worker(&collab, None, None, roster, &out, spare).unwrap()
        };
        // nothing read: the roster's order, and no word of an allowance
        let r = pick(&roster, &[], &no_spare);
        assert_eq!(r.chosen.as_ref().unwrap().provider, "openai");
        assert!(!r.reason.contains("allowance"), "{}", r.reason);
        // the one that resets first, with the reason
        let by_reset = |e: &RosterEntry| match e.provider.as_str() {
            "openai" => Some(spare_of(0.1, 90)),
            "anthropic-agy" => Some(spare_of(0.4, 5)),
            _ => None,
        };
        let r = pick(&roster, &[], &by_reset);
        assert_eq!(r.chosen.as_ref().unwrap().provider, "anthropic-agy");
        assert!(
            r.reason.ends_with(
                "taken before the other healthy workers of its tier because its allowance would expire soonest: wk 40 % used, resets in 5h"
            ),
            "{}",
            r.reason
        );
        // at the same reset the one with the most left
        let same_reset = |e: &RosterEntry| match e.provider.as_str() {
            "anthropic-agy" => Some(spare_of(0.4, 5)),
            "other-agy" => Some(spare_of(0.1, 5)),
            _ => None,
        };
        assert_eq!(
            pick(&roster, &[], &same_reset).chosen.unwrap().provider,
            "other-agy"
        );
        // a worker that is out stays out
        assert_eq!(
            pick(&roster, &["anthropic-agy"], &by_reset)
                .chosen
                .unwrap()
                .provider,
            "openai"
        );
        // a cheaper tier goes first whatever would expire in a dearer one
        let mut cheaper = roster.clone();
        cheaper.entries.push(entry("zai", "zcode", "glm-5.4"));
        assert_eq!(
            pick(&cheaper, &[], &by_reset).chosen.unwrap().provider,
            "zai"
        );
        // a worker passed over for its rework is not taken for its allowance
        for i in 1..=3 {
            seed_run(
                &collab,
                "t1",
                &format!("0{i}-a"),
                "anthropic-agy",
                "claude-opus-5-5-high",
                "agy",
                "reverted",
                None,
                None,
                false,
                "feature",
            );
        }
        let r = pick(&roster, &[], &by_reset);
        assert_eq!(r.chosen.as_ref().unwrap().provider, "openai");
        assert_eq!(r.escalated_from.len(), 1);
        assert!(!r.reason.contains("allowance"), "{}", r.reason);
        // the allowance is named only where it is the reason: not when the worker would have been
        // taken anyway, because it is the first in the roster or the ones before it are not healthy
        let last = |e: &RosterEntry| (e.provider == "other-agy").then(|| spare_of(0.1, 5));
        let r = pick(&roster, &["openai"], &last);
        assert_eq!(r.chosen.as_ref().unwrap().provider, "other-agy");
        assert!(!r.reason.contains("allowance"), "{}", r.reason);
        assert!(r.chosen.unwrap().allowance.is_some(), "still in the JSON");
        let r = pick(&roster, &[], &last);
        assert_eq!(r.chosen.as_ref().unwrap().provider, "other-agy");
        assert!(
            r.reason.contains("allowance"),
            "openai was before it: {}",
            r.reason
        );
        let first = |e: &RosterEntry| (e.provider == "openai").then(|| spare_of(0.1, 5));
        let r = pick(&roster, &[], &first);
        assert_eq!(r.chosen.as_ref().unwrap().provider, "openai");
        assert!(!r.reason.contains("allowance"), "{}", r.reason);
        let _ = std::fs::remove_dir_all(&collab);
    }

    #[test]
    fn a_timeout_is_no_rework_roleless_entries_are_left_out_and_old_tamper_decays() {
        let roleless = RosterEntry {
            provider: "meta".into(),
            engine: "muse".into(),
            model: "muse-spark".into(),
            roles: Vec::new(),
            ..Default::default()
        };
        let mut roster = Roster {
            entries: vec![
                roleless,
                entry("xiaomi", "mimo", "mimo-v2.6-pro"),
                entry("openai", "codex", "gpt-6.1-sol"),
            ],
            ..Default::default()
        };

        let collab = temp_dir("decay");
        // Roleless `meta` must be excluded completely from worker recommendations.
        let clean =
            recommend_worker(&collab, None, None, &roster, &HashSet::new(), &no_spare).unwrap();
        assert_eq!(clean.chosen.as_ref().unwrap().provider, "xiaomi");
        assert!(clean.chosen.as_ref().unwrap().requires_isolate);
        assert_eq!(
            clean.chosen.as_ref().unwrap().launch_requirement,
            "isolate_or_unrestricted"
        );
        assert!(clean.candidates.iter().all(|c| c.provider != "meta"));

        // Verify Muse alone reports launch_requirement="unrestricted" and requires_isolate=false (`F07-19`).
        let muse_only = Roster {
            entries: vec![entry("meta", "muse", "muse-spark")],
            ..Default::default()
        };
        let muse_rec =
            recommend_worker(&collab, None, None, &muse_only, &HashSet::new(), &no_spare).unwrap();
        assert_eq!(muse_rec.chosen.as_ref().unwrap().provider, "meta");
        assert!(!muse_rec.chosen.as_ref().unwrap().requires_isolate);
        assert_eq!(
            muse_rec.chosen.as_ref().unwrap().launch_requirement,
            "unrestricted"
        );

        // Old (>30d) tampered run + operator-discarded tampered run do not escalate `xiaomi`.
        for (id, reason, days_ago) in [("01-old", "tampered", 31), ("02-op", "operator", 1)] {
            let dir = collab.join("t1").join("work").join(id);
            std::fs::create_dir_all(&dir).unwrap();
            let rec = RunRecord {
                id: id.into(),
                task: "t1".into(),
                provider: "xiaomi".into(),
                model: "mimo-v2.6-pro".into(),
                engine: "mimo".into(),
                status: "done".into(),
                ended: Some((Utc::now() - chrono::Duration::days(days_ago)).to_rfc3339()),
                apply_state: "discarded".into(),
                tampered: true,
                arena: Some(WorkArenaRecord {
                    task_kind: "bugfix".into(),
                    isolated: true,
                    apply_state: "discarded".into(),
                    discard_reason: reason.into(),
                    ..Default::default()
                }),
                ..Default::default()
            };
            crate::work::record::write_record(&dir, &rec).unwrap();
        }
        let after_old_tamper = recommend_worker(
            &collab,
            None,
            Some("bugfix"),
            &roster,
            &HashSet::new(),
            &no_spare,
        )
        .unwrap();
        assert_eq!(after_old_tamper.chosen.as_ref().unwrap().provider, "xiaomi");

        // Operator discards are no rework however many there are (F03-2); a run that had failed by
        // itself still counts.
        let check = |exit_code: i32| {
            Some(crate::work::record::CheckRecord {
                exit_code: Some(exit_code),
                stop_reason: "tampered".into(),
                ..Default::default()
            })
        };
        for (id, status, check) in [
            ("03-op", "done", None),
            ("04-op", "done", None),
            ("05-op", "done", None),
            ("06-op", "timeout", None),
            // (F06-2) the check itself went through, only the operator's edit made it a failure
            ("07-op", "check_failed", check(0)),
            ("08-op", "check_failed", check(0)),
            ("09-op", "check_failed", check(0)),
            ("10-op", "check_failed", check(1)),
        ] {
            let dir = collab.join("t3").join("work").join(id);
            std::fs::create_dir_all(&dir).unwrap();
            let rec = RunRecord {
                id: id.into(),
                task: "t3".into(),
                provider: "xiaomi".into(),
                model: "mimo-v2.6-pro".into(),
                engine: "mimo".into(),
                status: status.into(),
                check,
                ended: Some(Utc::now().to_rfc3339()),
                apply_state: "discarded".into(),
                tampered: true,
                arena: Some(WorkArenaRecord {
                    task_kind: "docs".into(),
                    isolated: true,
                    apply_state: "discarded".into(),
                    discard_reason: "operator".into(),
                    check_passed: (status == "check_failed").then_some(false),
                    ..Default::default()
                }),
                ..Default::default()
            };
            crate::work::record::write_record(&dir, &rec).unwrap();
        }
        let after_operator = recommend_worker(
            &collab,
            Some("t3"),
            Some("docs"),
            &roster,
            &HashSet::new(),
            &no_spare,
        )
        .unwrap();
        assert_eq!(after_operator.chosen.as_ref().unwrap().provider, "xiaomi");
        let report = aggregate_arena(&collab, Some("t3"), None).unwrap();
        assert_eq!(report.models[0].discarded, 8);
        assert_eq!(report.models[0].evaluated_runs, 1, "the red check");
        assert_eq!(report.models[0].no_answer, 1, "the timeout");
        assert_eq!(report.models[0].tampered, 0);

        // 3 `timeout` runs without a result: the worker did not take part, so it is no rework and the
        // cheapest worker is still recommended.
        roster.entries.push(entry("zai", "zcode", "glm-5.4"));
        for idx in 1..=3 {
            let id = format!("0{idx}-to");
            let dir = collab.join("t2").join("work").join(&id);
            std::fs::create_dir_all(&dir).unwrap();
            let rec = RunRecord {
                id,
                task: "t2".into(),
                provider: "xiaomi".into(),
                model: "mimo-v2.6-pro".into(),
                engine: "mimo".into(),
                status: "timeout".into(),
                arena: Some(WorkArenaRecord {
                    task_kind: "feature".into(),
                    isolated: true,
                    ..Default::default()
                }),
                ..Default::default()
            };
            crate::work::record::write_record(&dir, &rec).unwrap();
        }
        let after_timeouts = recommend_worker(
            &collab,
            None,
            Some("feature"),
            &roster,
            &HashSet::new(),
            &no_spare,
        )
        .unwrap();
        let chosen = after_timeouts.chosen.as_ref().unwrap();
        assert_eq!(chosen.provider, "xiaomi");
        let only_these = recommend_worker(
            &collab,
            Some("t2"),
            None,
            &roster,
            &HashSet::new(),
            &no_spare,
        )
        .unwrap();
        let reason = &only_these.chosen.as_ref().unwrap().reason;
        assert!(reason.contains("3 ended without an answer"), "{reason}");
        let report = aggregate_arena(&collab, Some("t2"), None).unwrap();
        assert_eq!(report.models[0].total_runs, 3);
        assert_eq!(report.models[0].evaluated_runs, 0);
        assert_eq!(report.models[0].no_answer, 3);
        assert_eq!(report.models[0].by_task_kind["feature"].no_answer, 3);

        let _ = std::fs::remove_dir_all(&collab);
    }

    /// One run each: how a run that ended without a result is counted, as (judged, rework, no answer).
    #[test]
    fn a_run_without_a_result_counts_only_by_what_it_left_behind() {
        let red = CheckRecord {
            exit_code: Some(1),
            ..Default::default()
        };
        let quota = |exhausted| crate::work::record::Quota {
            exhausted,
            ..Default::default()
        };
        let base = |status: &str, reason: &str| RunRecord {
            status: status.into(),
            ended: Some(Utc::now().to_rfc3339()),
            apply_state: if reason.is_empty() { "" } else { "discarded" }.into(),
            arena: Some(WorkArenaRecord {
                discard_reason: reason.into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let counts = |rec: &RunRecord| {
            let mut acc = KindAccum::default();
            push_kind(&mut acc, rec);
            (acc.evaluated_runs, acc.rework_runs, acc.no_answer)
        };
        for status in ["died", "timeout", "exhausted", "artifact_error"] {
            assert_eq!(counts(&base(status, "")), (0, 0, 1), "{status}");
            for reason in ["operator", "superseded"] {
                assert_eq!(
                    counts(&base(status, reason)),
                    (0, 0, 1),
                    "{status} {reason}"
                );
            }
            for reason in ["bad_code", "check_failed", "out_of_scope"] {
                assert_eq!(
                    counts(&base(status, reason)),
                    (1, 1, 0),
                    "{status} {reason}"
                );
            }
            let mut checked = base(status, "superseded");
            checked.check = Some(red.clone());
            assert_eq!(counts(&checked), (1, 1, 0), "{status}, a red check");
            let mut reverted = base(status, "");
            reverted.apply_state = "reverted".into();
            assert_eq!(counts(&reverted), (1, 1, 0), "{status}, reverted");
            let mut tampered = base(status, "tampered");
            tampered.tampered = true;
            assert_eq!(counts(&tampered), (1, 1, 0), "{status}, tampered");
            tampered.ended = Some((Utc::now() - chrono::Duration::days(31)).to_rfc3339());
            assert_eq!(counts(&tampered), (1, 1, 0), "{status}, tampered, old");
            let mut applied = base(status, "");
            applied.apply_state = "applied".into();
            assert_eq!(counts(&applied), (1, 0, 0), "{status}, applied");
        }
        // parked on a quota: not over yet; past its resumes or put away: no answer
        let mut parked = base("quota", "");
        parked.quota = Some(quota(false));
        assert_eq!(counts(&parked), (0, 0, 0));
        parked.quota = Some(quota(true));
        assert_eq!(counts(&parked), (0, 0, 1));
        assert_eq!(counts(&base("quota", "superseded")), (0, 0, 1));
        // ...also while its alarm slept (a discard leaves that state as it is)
        assert_eq!(counts(&base("waiting_quota", "")), (0, 0, 0));
        assert_eq!(counts(&base("waiting_quota", "superseded")), (0, 0, 1));
        assert_eq!(counts(&base("waiting_quota", "bad_code")), (1, 1, 0));
        // a state this version does not know blames nobody by itself
        assert_eq!(counts(&base("some_later_state", "superseded")), (0, 0, 0));
        assert_eq!(counts(&base("running", "")), (0, 0, 0));
        // no worker ran: tidying it up is nothing, a judgment of its work still counts
        assert_eq!(counts(&base("refused", "")), (0, 0, 0));
        assert_eq!(counts(&base("refused", "superseded")), (0, 0, 0));
        assert_eq!(counts(&base("refused", "bad_code")), (1, 1, 0));
        assert_eq!(counts(&base("refused", "tampered")), (1, 1, 0));
        // a finished run as before
        assert_eq!(counts(&base("done", "")), (1, 0, 0));
        assert_eq!(counts(&base("done", "superseded")), (1, 1, 0));
        assert_eq!(counts(&base("done", "operator")), (0, 0, 0));
    }
}

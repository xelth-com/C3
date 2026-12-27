//! The arena, stage 1: which consultations make a case, the duels of a case and the rating.
//!
//! Pure functions over plain structs (the hub reads the same cases later). Reading the files and
//! the identity of a model (which player a model is, whose family the coordinator's is) stay in the
//! `c3` crate; it answers through [`Identity`].
//!
//! The rules (`.collab/arena/design.md`):
//! - the unit is one proven blocker or major problem in one case (same prompt, same tree);
//! - who named it beats everyone in the case who did not; named by both, a draw at a quarter of the
//!   weight; a refuted blocker/major claim loses to everyone who did not name it at all (who named
//!   it as minor or note takes no part in that unit);
//! - only an entry of the findings list counts as named, whatever severity its author gave it;
//! - a severity counts only once the judge confirmed it (`judged`);
//! - any number of models can take part in one case; it is counted for every pair of them, at most one
//!   duel per pair, split by share;
//! - a model is not scored in the runs it judges or coordinates; everyone starts equal;
//! - records made before this version never count: a case counts only when one of its findings
//!   was created by a consultation that writes `by_model`; a rejection counts only with `by_model`.
//!
//! Stage 2 (`.collab/arena/stage2-contract.md`): a case names its content ([`Case::digest`]) and
//! the time of its newest decision ([`Case::decided`]); [`case_vote`] is what a vote says of it.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::findings::{canonical_of, Finding, FindingStatus};
use crate::ledger::Coordinator;

/// The rating everyone starts at, and the fixed player each one draws once against.
pub const START: f64 = 1500.0;
/// Resamples of the cases for the range.
pub const RESAMPLES: usize = 200;
/// The seed of the resampling: the same records give the same numbers.
pub const SEED: &str = "c3-arena-1";
/// A model stays provisional below this many cases.
pub const MIN_CASES: usize = 10;
/// A model stays provisional while its range is wider than this.
pub const MAX_RANGE: i64 = 200;

/// The content key of a case within its task: purpose, brief, tree, base commit, diff.
pub type CaseKey = (String, String, String, String, String);

/// One consultation as the arena reads it from the ledger (`sessions.json` -> `codex.consults[]`).
#[derive(Debug, Clone, Default)]
pub struct ReplyRecord {
    pub n: i64,
    /// The consultation's id (`consult_id`): with `n` the order of a case's replies (E2).
    pub consult_id: String,
    pub purpose: String,
    pub provider: String,
    pub model: String,
    pub brief_sha256: String,
    pub tree_sha256: String,
    pub base_commit: String,
    pub diff_sha256: String,
    pub structured: bool,
    pub verdict: String,
    /// How the consultation ended (`bridge_outcome`): `usable reply`, or `failed: <why>`. Empty in
    /// entries that do not say.
    pub outcome: String,
    pub brief_changed: bool,
    pub tree_changed: bool,
    pub finding_ids: Vec<String>,
    pub coordinator: Option<Coordinator>,
    /// When the consultation ended (`finished_at`, else `when`): the newest of its times.
    pub when: String,
}

impl ReplyRecord {
    /// Read one ledger entry. A member that is missing or of another type reads as empty. The
    /// model is the one that ran ([`reply_model`]). (Ruling R25: this is stage 1's reading; the
    /// votes digest section 8's text of the raw values, and where the two read one member
    /// differently each keeps its own.)
    pub fn from_value(v: &Value) -> ReplyRecord {
        let s = |v: Option<&Value>| match v {
            Some(Value::String(s)) => s.trim().to_string(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        };
        let b = |v: Option<&Value>| v.and_then(Value::as_bool).unwrap_or(false);
        let reviewer = v.get("reviewer");
        let model = reply_model(v);
        let when = [s(v.get("finished_at")), s(v.get("when"))]
            .into_iter()
            .filter_map(|t| instant(&t))
            .max()
            .map(time_text)
            .unwrap_or_default();
        ReplyRecord {
            n: v.get("n").and_then(Value::as_i64).unwrap_or(0),
            consult_id: s(v.get("consult_id")),
            purpose: s(v.get("purpose")),
            provider: s(reviewer.and_then(|r| r.get("provider"))),
            model,
            brief_sha256: s(v.get("brief_sha256")),
            tree_sha256: s(v.get("tree_sha256")),
            base_commit: s(v.get("base_commit")),
            diff_sha256: s(v.get("diff").and_then(|d| d.get("sha256"))),
            structured: b(v.get("structured")),
            verdict: s(v.get("verdict")),
            outcome: s(v.get("bridge_outcome")),
            brief_changed: b(v.get("brief_changed_during_review")),
            tree_changed: b(v.get("tree_changed_during_review")),
            finding_ids: match v.get("finding_ids") {
                Some(Value::Array(a)) => a
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect(),
                _ => Vec::new(),
            },
            coordinator: v
                .get("coordinator")
                .filter(|c| c.is_object())
                .and_then(|c| serde_json::from_value(c.clone()).ok()),
            when,
        }
    }

    /// Whether this reply can take part in a case: a structured reply (a findings list, empty or
    /// not, and a verdict) of a known brief and tree, neither changed during the review, of a
    /// known model. A run that failed did not take part, whatever else its entry carries.
    pub fn eligible(&self) -> bool {
        self.structured
            && !self.outcome.starts_with("failed")
            && !self.verdict.is_empty()
            && !self.brief_changed
            && !self.tree_changed
            && !self.brief_sha256.is_empty()
            && !self.tree_sha256.is_empty()
            && !self.model.is_empty()
    }

    /// The case this reply belongs to within its task: purpose, brief, tree, base commit, diff.
    pub fn case_key(&self) -> CaseKey {
        (
            self.purpose.clone(),
            self.brief_sha256.clone(),
            self.tree_sha256.clone(),
            self.base_commit.clone(),
            self.diff_sha256.clone(),
        )
    }
}

/// The model that ran a consultation: the id the engine's stream named (`engine_run.model_resolved`,
/// the claude engine's: an alias such as `opus` floats, the id it resolved to does not), else the
/// reviewer's model, else the entry's.
pub fn reply_model(v: &Value) -> String {
    let s = |v: Option<&Value>| match v {
        Some(Value::String(s)) => s.trim().to_string(),
        _ => String::new(),
    };
    let ran = s(v.get("engine_run").and_then(|e| e.get("model_resolved")));
    if !ran.is_empty() {
        return ran;
    }
    let model = s(v.get("reviewer").and_then(|r| r.get("model")));
    if !model.is_empty() {
        return model;
    }
    s(v.get("model"))
}

/// A time C3 writes (RFC 3339) as an instant; `None` when it does not parse.
fn instant(t: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(t.trim())
        .ok()
        .map(|d| d.with_timezone(&Utc))
}

/// An instant as the arena keeps it: UTC, milliseconds, `Z` (the texts sort as the times do).
fn time_text(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// Whether time `a` is newer than time `b` (both as [`Case::decided`] spells them): a time is newer
/// than no time; no time (or one that does not parse) is newer than nothing.
pub fn newer(a: &str, b: &str) -> bool {
    match (instant(a), instant(b)) {
        (Some(x), Some(y)) => x > y,
        (Some(_), None) => true,
        _ => false,
    }
}

/// The content key of a case as one digest (lowercase hex SHA-256): the task and the case key
/// (purpose, brief, tree, base commit, diff), each with its length before it. It names the content,
/// not a folder: two worktrees of one project give one digest.
pub fn content_digest(task: &str, key: &CaseKey) -> String {
    let mut h = Sha256::new();
    h.update(b"c3-arena-case-v1\n");
    for f in [task, &key.0, &key.1, &key.2, &key.3, &key.4] {
        h.update((f.len() as u64).to_be_bytes());
        h.update(f.as_bytes());
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// How far the decisions on one finding go: the events of its history that were seen (K2), and - as
/// information only - the newest time of its history and the number of its events.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    pub when: String,
    pub events: usize,
    /// One id per history event seen ([`event_id`]). Copies of the records that went different ways
    /// are told apart by it, whatever their times say.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub seen: BTreeSet<String>,
}

/// The id of one history event: the first 16 hex digits of the SHA-256 over its stable members, each
/// on its own line - `when`, the status as it is serialized, `by_model`, `severity`, `same_as` (an
/// absent one empty) and `note`. What goes into it must never change: a change makes every recorded
/// case stand behind every read for good.
pub fn event_id(e: &crate::findings::HistoryEvent) -> String {
    let members = [
        e.when.as_str(),
        e.status.as_str(),
        e.by_model.as_deref().unwrap_or(""),
        e.severity.as_deref().unwrap_or(""),
        e.same_as.as_deref().unwrap_or(""),
        e.note.as_str(),
    ];
    let digest = Sha256::digest(members.join("\n").as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

impl Mark {
    /// The mark of a finding as it is now.
    pub fn of(f: &Finding) -> Mark {
        let times = f.history.iter().map(|e| e.when.as_str());
        let judged = f.judged.iter().map(|j| j.when.as_str());
        Mark {
            when: newest(times.chain(judged)),
            events: f.history.len(),
            seen: f.history.iter().map(event_id).collect(),
        }
    }

    /// Whether `other` knows more of the finding than this one: it has seen an event this one has
    /// not. No time decides it - a later event of another kind in a copy that missed an earlier one
    /// does not make that copy newer.
    pub fn older_than(&self, other: &Mark) -> bool {
        !other.seen.is_subset(&self.seen)
    }

    /// What two marks of a finding have seen together: every event of both, the newer time and the
    /// larger count.
    pub fn joined(&self, other: &Mark) -> Mark {
        Mark {
            when: if newer(&other.when, &self.when) {
                other.when.clone()
            } else {
                self.when.clone()
            },
            events: self.events.max(other.events),
            seen: self.seen.union(&other.seen).cloned().collect(),
        }
    }
}

/// [`Mark`]s by finding id.
pub type Marks = BTreeMap<String, Mark>;

/// The newest of some times, as [`Case::decided`] spells it; empty when none parses.
fn newest<'a>(times: impl Iterator<Item = &'a str>) -> String {
    times
        .filter_map(instant)
        .max()
        .map(time_text)
        .unwrap_or_default()
}

/// The findings a group of replies uses (section 1, "evidence"), as indexes into `findings`,
/// ascending: every finding a reply names ([`find`]), and every finding that any history event of
/// a used finding ever linked it to ([`Finding::links_named`]) - also a link that was cut later.
/// The stored `same_as` member takes no part: the history wins.
pub fn used_finding_indexes(group: &[&ReplyRecord], findings: &[Finding]) -> Vec<usize> {
    let mut used: BTreeSet<usize> = BTreeSet::new();
    let mut next: Vec<usize> = group
        .iter()
        .flat_map(|r| r.finding_ids.iter())
        .filter_map(|fid| find_index(findings, fid))
        .collect();
    while let Some(i) = next.pop() {
        if !used.insert(i) {
            continue; // a known one: its links were followed (or go round)
        }
        if let Some(f) = findings.get(i) {
            next.extend(f.links_named().filter_map(|id| find_index(findings, id)));
        }
    }
    used.into_iter().collect()
}

/// The findings a group of replies uses ([`used_finding_indexes`]), sorted by id.
fn used_findings<'a>(group: &[&ReplyRecord], findings: &'a [Finding]) -> Vec<&'a Finding> {
    let mut out: BTreeMap<&str, &Finding> = BTreeMap::new();
    for f in used_finding_indexes(group, findings)
        .into_iter()
        .filter_map(|i| findings.get(i))
    {
        out.entry(f.id.as_str()).or_insert(f);
    }
    out.into_values().collect()
}

/// What a group's outcome rests on: the [`Mark`] of every finding it uses, links included.
fn marks_of(group: &[&ReplyRecord], findings: &[Finding]) -> Marks {
    used_findings(group, findings)
        .into_iter()
        .map(|f| (f.id.clone(), Mark::of(f)))
        .collect()
}

/// The newest decision of a group of replies: the newest judgment and history event of the
/// findings it uses that the coordinator wrote. A reply (its own time, the creation of its
/// findings) decides nothing. Empty when there is none.
fn decided_of(group: &[&ReplyRecord], findings: &[Finding]) -> String {
    let used = used_findings(group, findings);
    newest(used.iter().flat_map(|f| {
        let events = f.history.iter().filter(|e| e.by == "coordinator");
        events
            .map(|e| e.when.as_str())
            .chain(f.judged.iter().map(|j| j.when.as_str()))
    }))
}

/// The player key of a model: [`crate::host::model_key`] (case, `[1m]` and one effort word
/// dropped) of its last `/` segment, with `.` and `_` read as `-`, so `deepseek-v4.1-flash` on one
/// plan and `deepseek-v4-1-flash` on another are one player. The same function as the `c3`
/// crate's `arena::player_key` (which its `LocalIdentity` answers with); the votes count a case's
/// players by it ((E8)) and name a player by it (ruling R22).
pub fn player_key(model: &str) -> String {
    let m = model.trim();
    let last = m.rsplit_once('/').map_or(m, |(_, l)| l);
    crate::host::model_key(last).replace(['.', '_'], "-")
}

/// The identity of models, answered by the caller (the `c3` crate knows the labs and families).
pub trait Identity {
    /// The player a model is: `(key, name)`. One key per model whatever plan or engine carried it;
    /// `name` is how it is shown. An empty key: not a player.
    fn player(&self, provider: &str, model: &str) -> (String, String);
    /// Whether a reply's model is left out of a case: it is the model (by family) of one of the
    /// case's `coordinators` or of one of its `judges` (`by_model`), or, where a coordinator's model
    /// is unknown, of that coordinator's lab.
    fn left_out(
        &self,
        provider: &str,
        model: &str,
        coordinators: &[Coordinator],
        judges: &[String],
    ) -> bool;
}

/// One player of a case and what it named there (canonical finding ids).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CasePlayer {
    /// How the player is shown (one name per player across cases: [`unify_names`]).
    pub model: String,
    /// The player's identity ([`Identity::player`]); empty: `model` is the identity.
    #[serde(skip)]
    pub key: String,
    /// The reply number that counts for it.
    pub n: i64,
    /// The reply that counts for it: its index in the replies [`task_cases`] was given (two
    /// replies may share an `n`, E2).
    #[serde(skip)]
    pub reply: usize,
    /// Proven problems it named.
    pub proven: BTreeSet<String>,
    /// Refuted blocker/major claims it made.
    pub refuted: BTreeSet<String>,
    /// Refuted findings it named only as minor or note: it takes no part in those units.
    pub named_lower: BTreeSet<String>,
}

/// One case: the consultations of one task on the same prompt and tree.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Case {
    pub task: String,
    pub purpose: String,
    /// The reply numbers of the case's consultations.
    pub replies: Vec<i64>,
    /// The players, sorted by name.
    pub players: Vec<CasePlayer>,
    /// The models left out (the coordinator's or the judge's), sorted.
    pub left_out: Vec<String>,
    /// The digest of the case's content key ([`content_digest`]); local only.
    #[serde(skip)]
    pub digest: String,
    /// The time of its newest decision (see `decided_of`); empty when none is known.
    #[serde(skip)]
    pub decided: String,
    /// How far the decisions on the findings it uses go (see `marks_of`).
    #[serde(skip)]
    pub marks: Marks,
}

/// A group of replies read that makes no counted case (no case at all, or a case without a duel):
/// what a withdrawal is told from "not read" by.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupSeen {
    pub digest: String,
    pub decided: String,
    pub marks: Marks,
}

impl Case {
    /// The sort key of a case: task, then its first reply.
    fn order(&self) -> (String, i64) {
        (
            self.task.clone(),
            self.replies.first().copied().unwrap_or(0),
        )
    }
}

/// What the cases of one task say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskCases {
    /// Every case with two players or more (counted or not).
    pub cases: Vec<Case>,
    /// Canonical finding ids a player claimed blocker or major whose severity nobody judged yet
    /// (and that are not rejected), sorted. Older cases add none.
    pub waiting: Vec<String>,
    /// Groups of two players or more left out as older cases: they have findings, but none was
    /// created by a consultation that writes `by_model`.
    pub older: usize,
    /// Every group read that is no counted case: no case at all, or a case without a duel.
    pub not_counted: Vec<GroupSeen>,
}

/// The finding `id` names: exact, else any case.
fn find<'a>(findings: &'a [Finding], id: &str) -> Option<&'a Finding> {
    find_index(findings, id).and_then(|i| findings.get(i))
}

/// The index of the finding `id` names: exact, else any case (the first such finding).
fn find_index(findings: &[Finding], id: &str) -> Option<usize> {
    findings
        .iter()
        .position(|f| f.id == id)
        .or_else(|| findings.iter().position(|f| f.id.eq_ignore_ascii_case(id)))
}

/// The groups of eligible replies of one task (section 1, "case"): replies with equal purpose,
/// brief, tree, base commit and diff, by their content key; each group's replies as indexes into
/// `replies`, in the order (`n`, `consult_id`) - (E2): two replies with one `n` (copies that were
/// joined) stand in one order in every copy. Replies equal in both keep the file's order.
pub fn case_groups(replies: &[ReplyRecord]) -> Vec<(CaseKey, Vec<usize>)> {
    let mut groups: BTreeMap<CaseKey, Vec<usize>> = BTreeMap::new();
    for (i, r) in replies.iter().enumerate().filter(|(_, r)| r.eligible()) {
        groups.entry(r.case_key()).or_default().push(i);
    }
    groups
        .into_iter()
        .map(|(key, mut group)| {
            group.sort_by(|&a, &b| {
                let (a, b) = (&replies[a], &replies[b]);
                a.n.cmp(&b.n).then_with(|| a.consult_id.cmp(&b.consult_id))
            });
            (key, group)
        })
        .collect()
}

/// A proven problem: the canonical finding is judged blocker or major and not rejected
/// (`wontfix` and `superseded` may still be proven: the problem was real).
fn proven(c: &Finding) -> bool {
    c.judged_major() && *c.status() != FindingStatus::Rejected
}

/// A rejected finding with a rejection, since it last had another status, that carries evidence and was
/// written by this version (`by_model` present: the clean sheet).
fn refuted(c: &Finding) -> bool {
    c.refutation().is_some()
}

/// The cases of one task: replies grouped by purpose, brief, tree, base commit and diff
/// ([`case_groups`], taken in the order (`n`, `consult_id`)); players are distinct models (the
/// first reply of a model counts), the coordinator's and the judge's models left out; fewer than
/// two players make no case. Every finding is read as its history says ([`Finding::replayed`]:
/// status, judged severity and link replayed from the events, the history winning over the
/// stored members), and a case uses every finding any event of a used finding ever linked to
/// ([`used_finding_indexes`]).
pub fn task_cases(
    task: &str,
    replies: &[ReplyRecord],
    findings: &[Finding],
    id: &dyn Identity,
) -> TaskCases {
    let replayed: Vec<Finding> = findings.iter().map(Finding::replayed).collect();
    let findings = replayed.as_slice();
    let mut out = TaskCases::default();
    let mut waiting: BTreeSet<String> = BTreeSet::new();
    for (key, indexes) in case_groups(replies) {
        let group: Vec<&ReplyRecord> = indexes.iter().map(|&i| &replies[i]).collect();
        let seen = GroupSeen {
            digest: content_digest(task, &key),
            decided: decided_of(&group, findings),
            marks: marks_of(&group, findings),
        };
        // the coordinators of the case and the judges of every finding used in it
        let mut coordinators: Vec<Coordinator> = Vec::new();
        let mut judges: BTreeSet<String> = BTreeSet::new();
        for r in &group {
            if let Some(c) = &r.coordinator {
                let seen = coordinators.iter().any(|k| {
                    k.provider == c.provider
                        && k.model == c.model
                        && k.host == c.host
                        && k.source == c.source
                });
                if !seen {
                    coordinators.push(c.clone());
                }
            }
            for fid in &r.finding_ids {
                if let Some(c) = canonical_of(findings, fid) {
                    if let Some(j) = &c.judged {
                        judges.insert(j.by_model.trim().to_string());
                    }
                    for e in c.rejections().filter(|e| !e.evidence.trim().is_empty()) {
                        judges.insert(e.by_model.clone().unwrap_or_default().trim().to_string());
                    }
                }
            }
        }
        judges.remove("");
        let judges: Vec<String> = judges.into_iter().collect();

        let mut seen_keys: BTreeSet<String> = BTreeSet::new();
        let mut players: Vec<CasePlayer> = Vec::new();
        let mut left_out: BTreeSet<String> = BTreeSet::new();
        let mut used: Vec<&ReplyRecord> = Vec::new();
        for (&index, r) in indexes.iter().zip(&group) {
            let (pkey, name) = id.player(&r.provider, &r.model);
            if pkey.is_empty() || !seen_keys.insert(pkey.clone()) {
                continue;
            }
            if id.left_out(&r.provider, &r.model, &coordinators, &judges) {
                left_out.insert(name);
                continue;
            }
            let mut p = CasePlayer {
                model: name,
                key: pkey,
                n: r.n,
                reply: index,
                ..Default::default()
            };
            for own in r.finding_ids.iter().filter_map(|fid| find(findings, fid)) {
                let Some(c) = canonical_of(findings, &own.id) else {
                    continue;
                };
                if proven(c) {
                    p.proven.insert(c.id.clone());
                } else if refuted(c) {
                    if own.claims_major() {
                        p.refuted.insert(c.id.clone());
                    } else {
                        p.named_lower.insert(c.id.clone());
                    }
                }
            }
            // named both as a claim and lower: it made the claim
            p.named_lower = p.named_lower.difference(&p.refuted).cloned().collect();
            players.push(p);
            used.push(r);
        }
        if players.len() < 2 {
            out.not_counted.push(seen);
            continue;
        }
        // the clean sheet: one finding of the players created by a consultation that writes
        // `by_model`; players without findings make no case, players with only older findings an
        // older case
        let mut own_findings = used
            .iter()
            .flat_map(|r| r.finding_ids.iter())
            .filter_map(|fid| find(findings, fid))
            .peekable();
        if own_findings.peek().is_none() {
            out.not_counted.push(seen);
            continue;
        }
        if !own_findings.any(Finding::created_with_by_model) {
            out.older += 1;
            out.not_counted.push(seen);
            continue;
        }
        // a claimed blocker/major whose canonical finding nobody judged (nor rejected) waits
        for own in used
            .iter()
            .flat_map(|r| r.finding_ids.iter())
            .filter_map(|fid| find(findings, fid))
            .filter(|f| f.claims_major())
        {
            if let Some(c) = canonical_of(findings, &own.id) {
                if c.judged.is_none() && *c.status() != FindingStatus::Rejected {
                    waiting.insert(c.id.clone());
                }
            }
        }
        players.sort_by(|a, b| a.model.cmp(&b.model).then(a.n.cmp(&b.n)));
        let case = Case {
            task: task.to_string(),
            purpose: key.0.clone(),
            replies: group.iter().map(|r| r.n).collect(),
            players,
            left_out: left_out.into_iter().collect(),
            digest: seen.digest.clone(),
            decided: seen.decided.clone(),
            marks: seen.marks.clone(),
        };
        if case_duels(&case).is_empty() {
            out.not_counted.push(seen);
        }
        out.cases.push(case);
    }
    out.cases.sort_by_key(Case::order);
    out.waiting = waiting.into_iter().collect();
    out
}

/// The counts behind one duel: `a` units of the first player, `b` of the second, `shared`
/// proven problems both named.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct DuelCounts {
    pub a: usize,
    pub b: usize,
    pub shared: usize,
}

/// One duel of a case: `score_a` is the first player's share, `weight` 1 (a decided duel) or 1/4
/// (a draw of shared problems only), in a case of `k` players divided by `k - 1` ([`case_duels`]).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Duel {
    pub a: String,
    pub b: String,
    pub weight: f64,
    pub score_a: f64,
    pub counts: DuelCounts,
}

/// The counts of a pair: `A` = proven problems only `a` named + refuted claims `b` made that `a`
/// did not name at all; `B` the mirror; `S` = proven problems both named. A refuted claim both
/// made counts for nobody; one named as minor or note by the other counts for nobody either.
pub fn duel_counts(a: &CasePlayer, b: &CasePlayer) -> DuelCounts {
    let only = |x: &BTreeSet<String>, y: &BTreeSet<String>| x.difference(y).count();
    let refuted_against = |claimant: &CasePlayer, other: &CasePlayer| {
        claimant
            .refuted
            .iter()
            .filter(|id| !other.refuted.contains(*id) && !other.named_lower.contains(*id))
            .count()
    };
    DuelCounts {
        a: only(&a.proven, &b.proven) + refuted_against(b, a),
        b: only(&b.proven, &a.proven) + refuted_against(a, b),
        shared: a.proven.intersection(&b.proven).count(),
    }
}

/// The duel of a pair, if any: `A + B > 0` one duel of weight 1, score of `a` =
/// `(A + S/8) / (A + B + S/4)`; `A + B = 0` and `S > 0` a draw of weight 1/4; else none.
pub fn duel(a: &CasePlayer, b: &CasePlayer) -> Option<Duel> {
    let c = duel_counts(a, b);
    let (aa, bb, s) = (c.a as f64, c.b as f64, c.shared as f64);
    let (weight, score_a) = if c.a + c.b > 0 {
        (1.0, (aa + s / 8.0) / (aa + bb + s / 4.0))
    } else if c.shared > 0 {
        (0.25, 0.5)
    } else {
        return None;
    };
    Some(Duel {
        a: a.model.clone(),
        b: b.model.clone(),
        weight,
        score_a,
        counts: c,
    })
}

/// Every duel of a case, one per pair of players (players taken in name order). A case weighs at
/// most one game per player however many models read it: with `k` players each duel weighs `1 / (k - 1)` of
/// its own weight (operator, 2026-12-16), or one case with ten models would count like 45 cases
/// with two.
pub fn case_duels(case: &Case) -> Vec<Duel> {
    let mut players: Vec<&CasePlayer> = case.players.iter().collect();
    players.sort_by(|a, b| a.model.cmp(&b.model));
    let share = 1.0 / (players.len().max(2) - 1) as f64;
    let mut out = Vec::new();
    for i in 0..players.len() {
        for j in i + 1..players.len() {
            if let Some(mut d) = duel(players[i], players[j]) {
                d.weight *= share;
                out.push(d);
            }
        }
    }
    out
}

/// One player of a case as a vote names it: the numbers of the units it proved, lost, named lower.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VotePlayer {
    /// The reply number that counts for it ([`CasePlayer::n`]).
    pub n: i64,
    /// The reply that counts for it ([`CasePlayer::reply`]).
    pub reply: usize,
    /// How it is shown ([`CasePlayer::model`]).
    pub model: String,
    pub proven: Vec<u32>,
    pub lost: Vec<u32>,
    pub lower: Vec<u32>,
}

/// What a vote says of a case (the payload's `units` and `players`, before the caller names each
/// player by the hub's key).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CaseVote {
    pub units: u32,
    /// In the case's order of players.
    pub players: Vec<VotePlayer>,
}

/// The vote of a case, only when it has a duel: its units are the problems a player claimed (proven
/// or refuted claims; a refuted finding nobody claimed blocker or major is no unit), numbered from 1
/// in the sorted order of their canonical ids; each player's lists name those numbers, sorted.
pub fn case_vote(case: &Case) -> Option<CaseVote> {
    if case_duels(case).is_empty() {
        return None;
    }
    let units: BTreeSet<&String> = case
        .players
        .iter()
        .flat_map(|p| p.proven.iter().chain(p.refuted.iter()))
        .collect();
    let number: BTreeMap<&str, u32> = units
        .iter()
        .enumerate()
        .map(|(i, u)| (u.as_str(), i as u32 + 1))
        .collect();
    let numbers = |ids: &BTreeSet<String>| -> Vec<u32> {
        let mut v: Vec<u32> = ids
            .iter()
            .filter_map(|id| number.get(id.as_str()).copied())
            .collect();
        v.sort_unstable();
        v
    };
    Some(CaseVote {
        units: units.len() as u32,
        players: case
            .players
            .iter()
            .map(|p| VotePlayer {
                n: p.n,
                reply: p.reply,
                model: p.model.clone(),
                proven: numbers(&p.proven),
                lost: numbers(&p.refuted),
                lower: numbers(&p.named_lower),
            })
            .collect(),
    })
}

/// Bradley-Terry with fractional results, fitted by the MM iteration, plus one virtual draw of
/// weight 1 per player against a fixed player at [`START`]. Returns each player's rating on the
/// Elo scale (400 points = 10:1), in the order of `players`.
pub fn fit(players: &[String], duels: &[Duel]) -> Vec<f64> {
    let n = players.len();
    let index: BTreeMap<&str, usize> = players
        .iter()
        .enumerate()
        .map(|(i, p)| (p.as_str(), i))
        .collect();
    // the virtual draw: half a win against the fixed player
    let mut wins = vec![0.5f64; n];
    let mut pairs: BTreeMap<(usize, usize), f64> = BTreeMap::new();
    for d in duels {
        let (Some(&i), Some(&j)) = (index.get(d.a.as_str()), index.get(d.b.as_str())) else {
            continue;
        };
        if i == j {
            continue;
        }
        wins[i] += d.weight * d.score_a;
        wins[j] += d.weight * (1.0 - d.score_a);
        *pairs.entry((i.min(j), i.max(j))).or_insert(0.0) += d.weight;
    }
    let mut p = vec![1.0f64; n];
    for _ in 0..100_000 {
        // the fixed player has strength 1 and meets everyone once
        let mut denom: Vec<f64> = p.iter().map(|pi| 1.0 / (pi + 1.0)).collect();
        for (&(i, j), &w) in &pairs {
            let t = w / (p[i] + p[j]);
            denom[i] += t;
            denom[j] += t;
        }
        let next: Vec<f64> = (0..n).map(|i| wins[i] / denom[i]).collect();
        let change = (0..n)
            .map(|i| (next[i].ln() - p[i].ln()).abs())
            .fold(0.0f64, f64::max);
        p = next;
        if change < 1e-12 {
            break;
        }
    }
    p.iter().map(|pi| START + 400.0 * pi.log10()).collect()
}

/// One model's line of the table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Standing {
    pub model: String,
    pub rating: i64,
    /// The range: 90 % of the resamples of the cases.
    pub low: i64,
    pub high: i64,
    /// Cases in which it had a duel.
    pub cases: usize,
    /// Proven problems it alone named in a case.
    pub found_alone: usize,
    /// Proven problems others named in a case and it did not.
    pub missed: usize,
    /// Proven problems it named together with another player.
    pub shared: usize,
    /// Refuted blocker/major claims it made.
    pub refuted: usize,
    pub provisional: bool,
}

/// One name per player across cases: a player takes the smallest name its identity has in any
/// case (one model spelled two ways on two plans is one row of the table). The players of each
/// case stay sorted by name.
pub fn unify_names(cases: &mut [Case]) {
    fn key(p: &CasePlayer) -> &str {
        if p.key.is_empty() {
            &p.model
        } else {
            &p.key
        }
    }
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for p in cases.iter().flat_map(|c| c.players.iter()) {
        let n = names
            .entry(key(p).to_string())
            .or_insert_with(|| p.model.clone());
        if p.model < *n {
            *n = p.model.clone();
        }
    }
    for c in cases.iter_mut() {
        for p in &mut c.players {
            if let Some(n) = names.get(key(p)) {
                p.model = n.clone();
            }
        }
        c.players
            .sort_by(|a, b| a.model.cmp(&b.model).then(a.n.cmp(&b.n)));
    }
}

/// The `k`-th resampled case index of resample `r` (of `m` cases): SHA-256 of the seed and the two
/// counters, its first 8 bytes taken modulo `m`.
fn draw(seed: &str, r: usize, k: usize, m: usize) -> usize {
    let h = Sha256::digest(format!("{seed}:{r}:{k}").as_bytes());
    let mut b = [0u8; 8];
    b.copy_from_slice(&h[..8]);
    (u64::from_be_bytes(b) % m as u64) as usize
}

/// The table: every model with a duel, its rating, range and counts, sorted by rating (rounded),
/// then by name. The cases are put in task and reply order first and the players by name, so
/// the same records give the same numbers whatever order they come in.
pub fn standings(cases: &[Case], seed: &str) -> Vec<Standing> {
    let mut cases: Vec<Case> = cases.to_vec();
    unify_names(&mut cases);
    cases.sort_by_key(|c| c.order());
    let per_case: Vec<Vec<Duel>> = cases.iter().map(case_duels).collect();

    let mut stats: BTreeMap<String, Standing> = BTreeMap::new();
    for (case, duels) in cases.iter().zip(&per_case) {
        if duels.is_empty() {
            continue;
        }
        for p in &case.players {
            if !duels.iter().any(|d| d.a == p.model || d.b == p.model) {
                continue;
            }
            let others: BTreeSet<&String> = case
                .players
                .iter()
                .filter(|o| o.model != p.model)
                .flat_map(|o| o.proven.iter())
                .collect();
            let s = stats.entry(p.model.clone()).or_insert_with(|| Standing {
                model: p.model.clone(),
                rating: 0,
                low: 0,
                high: 0,
                cases: 0,
                found_alone: 0,
                missed: 0,
                shared: 0,
                refuted: 0,
                provisional: true,
            });
            s.cases += 1;
            s.found_alone += p.proven.iter().filter(|x| !others.contains(x)).count();
            s.shared += p.proven.iter().filter(|x| others.contains(x)).count();
            s.missed += others.iter().filter(|x| !p.proven.contains(**x)).count();
            s.refuted += p.refuted.len();
        }
    }
    let players: Vec<String> = stats.keys().cloned().collect();
    if players.is_empty() {
        return Vec::new();
    }
    let all: Vec<Duel> = per_case.iter().flatten().cloned().collect();
    let ratings = fit(&players, &all);

    // the range: the cases resampled with replacement
    let m = per_case.len();
    let mut samples: Vec<Vec<f64>> = vec![Vec::with_capacity(RESAMPLES); players.len()];
    for r in 0..RESAMPLES {
        let mut duels: Vec<Duel> = Vec::new();
        for k in 0..m {
            duels.extend(per_case[draw(seed, r, k, m)].iter().cloned());
        }
        for (i, x) in fit(&players, &duels).into_iter().enumerate() {
            samples[i].push(x);
        }
    }
    let lo_at = (RESAMPLES * 5).div_ceil(100) - 1;
    let hi_at = (RESAMPLES * 95).div_ceil(100) - 1;
    let mut out: Vec<Standing> = players
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let mut s = stats.remove(name).expect("a player of the table");
            let mut xs = samples[i].clone();
            xs.sort_by(f64::total_cmp);
            s.rating = ratings[i].round() as i64;
            s.low = xs[lo_at].round() as i64;
            s.high = xs[hi_at].round() as i64;
            s.provisional = s.cases < MIN_CASES || s.high - s.low > MAX_RANGE;
            s
        })
        .collect();
    out.sort_by(|a, b| b.rating.cmp(&a.rating).then(a.model.cmp(&b.model)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::findings::Judged;
    use serde_json::json;

    /// Models are players by their lowercased id; the coordinator's model (exactly) is left out,
    /// and with no model known, every model that starts with the coordinator's provider.
    struct Plain;
    impl Identity for Plain {
        fn player(&self, _provider: &str, model: &str) -> (String, String) {
            let k = model.trim().to_lowercase();
            (k.clone(), k)
        }
        fn left_out(&self, _p: &str, model: &str, cs: &[Coordinator], judges: &[String]) -> bool {
            let m = model.to_lowercase();
            cs.iter().any(|c| match &c.model {
                Some(own) => own.to_lowercase() == m,
                None => c
                    .provider
                    .as_deref()
                    .is_some_and(|p| m.starts_with(&p.to_lowercase())),
            }) || judges.iter().any(|j| j.to_lowercase() == m)
        }
    }

    /// A finding created by a consultation that writes `by_model` (empty: coordinator unknown).
    fn finding(id: &str, severity: &str) -> Finding {
        serde_json::from_value(json!({
            "id": id, "status": "proposed", "severity": severity,
            "history": [{"when": "t", "status": "proposed", "by": "codex-consult", "by_model": ""}]
        }))
        .unwrap()
    }

    /// A finding created before the arena: its creation event has no `by_model`.
    fn old_finding(id: &str, severity: &str) -> Finding {
        serde_json::from_value(json!({
            "id": id, "status": "proposed", "severity": severity,
            "history": [{"when": "t", "status": "proposed", "by": "codex-consult"}]
        }))
        .unwrap()
    }

    fn judge(f: &mut Finding, severity: &str) {
        f.judge_severity(
            Judged {
                severity: severity.into(),
                evidence: "ran the test".into(),
                when: "t".into(),
                by_model: "claude-fable-5-2".into(),
                ..Default::default()
            },
            "",
            "coordinator",
        );
    }

    fn reject(f: &mut Finding, evidence: &str, by_model: Option<&str>) {
        f.set_status(FindingStatus::Rejected, "not real", evidence, "t", "me")
            .unwrap();
        f.history.last_mut().unwrap().by_model = by_model.map(str::to_string);
    }

    /// Link `f` to `to` as `c3 findings` does: by an event (the stored `same_as` alone counts for
    /// nothing, R21 - the history wins).
    fn link_to(f: &mut Finding, to: &str) {
        f.link(
            Some(to.into()),
            "",
            "coordinator",
            Judged {
                when: "t".into(),
                by_model: "claude-fable-5-2".into(),
                ..Default::default()
            },
        );
    }

    fn reply(n: i64, model: &str, ids: &[&str], verdict: &str) -> ReplyRecord {
        ReplyRecord {
            n,
            purpose: "acceptance".into(),
            provider: "p".into(),
            model: model.into(),
            brief_sha256: "b".into(),
            tree_sha256: "t".into(),
            base_commit: "c".into(),
            diff_sha256: String::new(),
            structured: true,
            verdict: verdict.into(),
            finding_ids: ids.iter().map(|s| s.to_string()).collect(),
            coordinator: Some(Coordinator {
                provider: Some("anthropic".into()),
                model: Some("claude-fable-5-2".into()),
                host: "claude-code".into(),
                source: "explicit".into(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    /// Whoever broke off gave no answer: that is no defeat, and no part in a case.
    #[test]
    fn a_failed_run_plays_no_part_even_with_a_verdict() {
        let entry = |outcome: serde_json::Value| {
            ReplyRecord::from_value(&json!({
                "n": 1, "purpose": "acceptance", "structured": true, "verdict": "HOLD",
                "brief_sha256": "b", "tree_sha256": "t", "finding_ids": ["F01-1"],
                "bridge_outcome": outcome, "reviewer": {"provider": "p", "model": "m"},
            }))
        };
        assert!(entry(json!("usable reply")).eligible());
        assert!(entry(json!(null)).eligible(), "an entry that does not say");
        for failed in [
            "failed: usage limit",
            "failed: timeout after 900 s",
            "failed: transport",
        ] {
            assert!(!entry(json!(failed)).eligible(), "{failed}");
        }
        // beside an answer it is not in the group either
        let mut failed = reply(2, "b", &[], "ACCEPT");
        failed.outcome = "failed: quota (usage limit reached)".into();
        let groups = case_groups(&[reply(1, "a", &[], "ACCEPT"), failed]);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].1, [0]);
    }

    fn player(model: &str, proven: &[&str], refuted: &[&str]) -> CasePlayer {
        CasePlayer {
            model: model.into(),
            key: String::new(),
            n: 1,
            reply: 0,
            proven: proven.iter().map(|s| s.to_string()).collect(),
            refuted: refuted.iter().map(|s| s.to_string()).collect(),
            named_lower: BTreeSet::new(),
        }
    }

    // The model case: Neon ACCEPT with two notes, Astra HOLD with one blocker and two majors,
    // judged blocker, major, major, nothing linked: Astra wins one duel 100:0.
    #[test]
    fn the_model_case() {
        let mut fs = vec![
            finding("F02-1", "note"),
            finding("F02-2", "note"),
            finding("F03-1", "blocker"),
            finding("F03-2", "major"),
            finding("F03-3", "major"),
        ];
        judge(&mut fs[2], "blocker");
        judge(&mut fs[3], "major");
        judge(&mut fs[4], "major");
        let replies = [
            reply(1, "gemini-4-neon", &["F02-1", "F02-2"], "ACCEPT"),
            reply(2, "gpt-6.3-astra", &["F03-1", "F03-2", "F03-3"], "HOLD"),
        ];
        let t = task_cases("t", &replies, &fs, &Plain);
        assert_eq!(t.cases.len(), 1);
        let duels = case_duels(&t.cases[0]);
        assert_eq!(duels.len(), 1);
        let d = &duels[0];
        assert_eq!(
            (d.a.as_str(), d.b.as_str()),
            ("gemini-4-neon", "gpt-6.3-astra")
        );
        assert_eq!(d.weight, 1.0);
        assert_eq!(d.score_a, 0.0);
        assert_eq!(
            d.counts,
            DuelCounts {
                a: 0,
                b: 3,
                shared: 0
            }
        );
        assert!(t.waiting.is_empty());
        let table = standings(&t.cases, SEED);
        assert_eq!(table[0].model, "gpt-6.3-astra");
        assert!(table[0].rating > START as i64 && table[1].rating < START as i64);
        assert_eq!(table[0].found_alone, 3);
        assert_eq!(table[1].missed, 3);
        assert!(table[0].provisional);
    }

    // Both HOLD, one finding against three, the one shared: A = 2, B = 0, S = 1.
    #[test]
    fn one_against_three_with_one_shared() {
        let mut fs = vec![
            finding("F02-1", "major"),
            finding("F02-2", "major"),
            finding("F02-3", "blocker"),
            finding("F03-1", "minor"),
        ];
        for f in fs.iter_mut().take(3) {
            judge(f, "major");
        }
        link_to(&mut fs[3], "F02-2");
        let replies = [
            reply(1, "a-model", &["F02-1", "F02-2", "F02-3"], "HOLD"),
            reply(2, "b-model", &["F03-1"], "HOLD"),
        ];
        let t = task_cases("t", &replies, &fs, &Plain);
        let d = &case_duels(&t.cases[0])[0];
        assert_eq!(
            d.counts,
            DuelCounts {
                a: 2,
                b: 0,
                shared: 1
            }
        );
        assert_eq!(d.score_a, (2.0 + 1.0 / 8.0) / (2.0 + 0.25));
        // 3 against 1 is 75:25
        let d = duel(
            &player("x", &["1", "2", "3"], &[]),
            &player("y", &["4"], &[]),
        )
        .unwrap();
        assert_eq!(d.score_a, 0.75);
        // shared only: a draw at a quarter of the weight
        let d = duel(&player("x", &["1"], &[]), &player("y", &["1"], &[])).unwrap();
        assert_eq!((d.weight, d.score_a), (0.25, 0.5));
        assert!(duel(&player("x", &[], &[]), &player("y", &[], &[])).is_none());
    }

    // Four models on one prompt: every pair of them has its duel, six in all.
    #[test]
    fn four_models_in_one_case_are_counted_pair_by_pair() {
        let mut fs = vec![
            finding("F01-1", "blocker"),
            finding("F01-2", "major"),
            finding("F02-1", "major"),
            finding("F04-1", "major"),
        ];
        judge(&mut fs[0], "blocker");
        judge(&mut fs[1], "major");
        link_to(&mut fs[2], "F01-1");
        reject(&mut fs[3], "ran it", Some("claude-fable-5-2"));
        let replies = [
            reply(1, "a", &["F01-1", "F01-2"], "HOLD"),
            reply(2, "b", &["F02-1"], "HOLD"),
            reply(3, "c", &[], "ACCEPT"),
            reply(4, "d", &["F04-1"], "HOLD"),
        ];
        let t = task_cases("t", &replies, &fs, &Plain);
        assert_eq!(t.cases.len(), 1);
        let got: Vec<(String, f64)> = case_duels(&t.cases[0])
            .iter()
            .map(|d| (format!("{}-{}", d.a, d.b), d.score_a))
            .collect();
        let want = [
            ("a-b", 1.125 / 1.25), // one alone, one shared
            ("a-c", 1.0),
            ("a-d", 1.0),
            ("b-c", 1.0),
            ("b-d", 1.0),
            ("c-d", 1.0), // only the refuted claim of d
        ];
        assert_eq!(got, want.map(|(p, s)| (p.to_string(), s)).to_vec());
        // one game per player: each of the three duels of a model weighs a third
        assert!(case_duels(&t.cases[0])
            .iter()
            .all(|d| (d.weight - 1.0 / 3.0).abs() < 1e-12));
        let order: Vec<String> = standings(&t.cases, SEED)
            .into_iter()
            .map(|s| s.model)
            .collect();
        assert_eq!(order, ["a", "b", "c", "d"]);
    }

    // A major settled as minor: no unit. An unjudged blocker: waits, no unit.
    #[test]
    fn a_minor_settlement_and_an_unjudged_blocker_are_no_unit() {
        let mut fs = vec![finding("F02-1", "major"), finding("F03-1", "blocker")];
        judge(&mut fs[0], "minor");
        let replies = [
            reply(1, "a-model", &["F02-1"], "HOLD"),
            reply(2, "b-model", &["F03-1"], "HOLD"),
        ];
        let t = task_cases("t", &replies, &fs, &Plain);
        assert_eq!(t.cases.len(), 1);
        assert!(case_duels(&t.cases[0]).is_empty(), "the case says nothing");
        assert_eq!(t.waiting, vec!["F03-1".to_string()]);
        assert!(standings(&t.cases, SEED).is_empty());
    }

    // A refuted blocker: lost to the other player. A refuted claim both made: nothing.
    #[test]
    fn refuted_claims() {
        let mut fs = vec![
            finding("F02-1", "blocker"),
            finding("F03-1", "note"),
            finding("F03-2", "major"),
        ];
        reject(&mut fs[0], "ran it: no crash", Some(""));
        let replies = [
            reply(1, "a-model", &["F02-1"], "HOLD"),
            reply(2, "b-model", &["F03-1"], "ACCEPT"),
        ];
        let t = task_cases("t", &replies, &fs, &Plain);
        let d = &case_duels(&t.cases[0])[0];
        assert_eq!(
            d.counts,
            DuelCounts {
                a: 0,
                b: 1,
                shared: 0
            }
        );
        assert_eq!(d.score_a, 0.0);

        // both claimed it major, it was refuted: nothing
        link_to(&mut fs[2], "F02-1");
        let replies = [
            reply(1, "a-model", &["F02-1"], "HOLD"),
            reply(2, "b-model", &["F03-2"], "HOLD"),
        ];
        let t = task_cases("t", &replies, &fs, &Plain);
        assert!(case_duels(&t.cases[0]).is_empty());

        // a rejection without evidence, or one written before this version, refutes nothing
        let mut fs = vec![finding("F02-1", "blocker"), finding("F03-1", "note")];
        reject(&mut fs[0], "", Some("m"));
        let replies = [
            reply(1, "a-model", &["F02-1"], "HOLD"),
            reply(2, "b-model", &["F03-1"], "ACCEPT"),
        ];
        assert!(case_duels(&task_cases("t", &replies, &fs, &Plain).cases[0]).is_empty());
        let mut fs = vec![finding("F02-1", "blocker"), finding("F03-1", "note")];
        reject(&mut fs[0], "ran it", None);
        assert!(case_duels(&task_cases("t", &replies, &fs, &Plain).cases[0]).is_empty());
    }

    // A severity judgment on a rejected finding is not its rejection; a second rejection without
    // evidence does not hide the first one with it (F03-3); a reopened and judged finding is
    // proven, the old rejection is gone (F03-1).
    #[test]
    fn the_rejection_is_not_a_later_judgment() {
        let mut f = finding("F02-1", "blocker");
        reject(&mut f, "", Some("m"));
        judge(&mut f, "minor");
        assert_eq!(f.history.len(), 3);
        assert_eq!(f.history[2].status, FindingStatus::Rejected);
        assert_eq!(f.history[2].note, "severity judged: minor");
        assert!(!refuted(&f));

        let mut fs = vec![finding("F02-1", "blocker")];
        reject(&mut fs[0], "ran it: no crash", Some("m"));
        reject(&mut fs[0], "", Some("m"));
        let replies = [
            reply(1, "a-model", &["F02-1"], "HOLD"),
            reply(2, "b-model", &[], "ACCEPT"),
        ];
        let t = task_cases("t", &replies, &fs, &Plain);
        assert_eq!(case_duels(&t.cases[0])[0].counts.b, 1);

        fs[0]
            .set_status(FindingStatus::Proposed, "open again", "", "t", "me")
            .unwrap();
        let t = task_cases("t", &replies, &fs, &Plain);
        assert!(case_duels(&t.cases[0]).is_empty());
        assert_eq!(t.waiting, ["F02-1"]);
        judge(&mut fs[0], "blocker");
        let t = task_cases("t", &replies, &fs, &Plain);
        let d = &case_duels(&t.cases[0])[0];
        assert_eq!((d.counts.a, d.counts.b), (1, 0));
    }

    // F02-2: the clean-sheet marker counts only on findings of replies that became players: a
    // later reply of the same model plays no part and cannot open an older case.
    #[test]
    fn the_marker_of_a_reply_that_plays_no_part_opens_nothing() {
        let mut fs = vec![old_finding("F02-1", "blocker"), finding("F04-1", "major")];
        judge(&mut fs[0], "blocker");
        let replies = [
            reply(1, "a-model", &["F02-1"], "HOLD"),
            reply(2, "b-model", &[], "ACCEPT"),
            reply(3, "a-model", &["F04-1"], "HOLD"),
        ];
        let t = task_cases("t", &replies, &fs, &Plain);
        assert!(t.cases.is_empty());
        assert_eq!(t.older, 1);
        assert!(t.waiting.is_empty());
        // only that reply has a finding: no case, not older either
        let replies = [
            reply(1, "a-model", &[], "ACCEPT"),
            reply(2, "b-model", &[], "ACCEPT"),
            reply(3, "a-model", &["F04-1"], "HOLD"),
        ];
        let t = task_cases("t", &replies, &fs, &Plain);
        assert_eq!((t.cases.len(), t.older), (0, 0));
    }

    // F02-3: two players who named the two ends of a stored cycle named one problem.
    /// Ruling R38: stage 1 reads the history; the local table's loader gives an older finding its
    /// stored link back first, which moves neither the case's time nor its judges.
    #[test]
    fn a_link_no_event_names_counts_for_the_local_table_only() {
        let mut fs = vec![finding("F02-1", "major"), finding("F03-1", "major")];
        judge(&mut fs[0], "major");
        fs[1].same_as = Some(" F02-1 ".into());
        let replies = [
            reply(1, "a-model", &["F02-1"], "HOLD"),
            reply(2, "b-model", &["F03-1"], "HOLD"),
        ];
        let shared = |fs: &[Finding]| {
            let t = task_cases("t", &replies, fs, &Plain);
            let c = &t.cases[0];
            (case_duels(c)[0].counts.shared, c.decided.clone())
        };
        let (strict, when) = shared(&fs);
        assert_eq!(strict, 0);
        let local: Vec<Finding> = fs
            .iter()
            .cloned()
            .map(Finding::with_unrecorded_link)
            .collect();
        assert_eq!(shared(&local), (1, when));
        // a finding whose history speaks of links keeps what it says, a cut one too
        let mut cut = finding("F04-1", "major");
        link_to(&mut cut, "F02-1");
        cut.link(None, "", "coordinator", Judged::default());
        cut.same_as = Some("F02-1".into());
        let n = cut.history.len();
        assert_eq!(cut.with_unrecorded_link().history.len(), n);
    }

    #[test]
    fn a_stored_cycle_is_one_problem() {
        let mut fs = vec![finding("F06-1", "major"), finding("F06-2", "major")];
        link_to(&mut fs[0], "F06-2");
        link_to(&mut fs[1], "F06-1");
        judge(&mut fs[0], "major");
        let replies = [
            reply(1, "a-model", &["F06-1"], "HOLD"),
            reply(2, "b-model", &["F06-2"], "HOLD"),
        ];
        let t = task_cases("t", &replies, &fs, &Plain);
        let d = &case_duels(&t.cases[0])[0];
        assert_eq!(
            d.counts,
            DuelCounts {
                a: 0,
                b: 0,
                shared: 1
            }
        );
        assert_eq!(d.weight, 0.25);
    }

    // The coordinator's own model in the panel: not a player. Coordinator unknown: its lab out.
    #[test]
    fn the_coordinators_model_is_left_out() {
        let fs = vec![finding("F02-1", "major")];
        let replies = [
            reply(1, "claude-fable-5-2", &[], "ACCEPT"),
            reply(2, "a-model", &["F02-1"], "HOLD"),
            reply(3, "b-model", &[], "ACCEPT"),
        ];
        let t = task_cases("t", &replies, &fs, &Plain);
        let names: Vec<&str> = t.cases[0]
            .players
            .iter()
            .map(|p| p.model.as_str())
            .collect();
        assert_eq!(names, ["a-model", "b-model"]);
        assert_eq!(t.cases[0].left_out, ["claude-fable-5-2"]);

        // only the coordinator's lab is known: every model of it goes
        let mut replies = replies.to_vec();
        replies.push(reply(4, "claude-opus-5-5", &[], "ACCEPT"));
        for r in &mut replies {
            r.coordinator = Some(Coordinator {
                provider: Some("claude".into()),
                model: None,
                host: "claude-code".into(),
                source: "inferred".into(),
                ..Default::default()
            });
        }
        let t = task_cases("t", &replies, &fs, &Plain);
        assert_eq!(t.cases[0].left_out, ["claude-fable-5-2", "claude-opus-5-5"]);
        assert_eq!(t.cases[0].players.len(), 2);
        // one player left: no case
        replies.retain(|r| r.model != "b-model");
        assert!(task_cases("t", &replies, &fs, &Plain).cases.is_empty());
    }

    // Old records (no judged, no by_model): zero cases that count.
    #[test]
    fn old_records_count_nothing() {
        let mut fs = vec![finding("F02-1", "blocker"), finding("F03-1", "major")];
        fs[0]
            .set_status(FindingStatus::Verified, "", "ran it", "t", "coordinator")
            .unwrap();
        reject(&mut fs[1], "ran it", None);
        let replies = [
            reply(1, "a-model", &["F02-1"], "HOLD"),
            reply(2, "b-model", &["F03-1"], "HOLD"),
        ];
        let t = task_cases("t", &replies, &fs, &Plain);
        assert!(t.cases.iter().all(|c| case_duels(c).is_empty()));
        assert!(standings(&t.cases, SEED).is_empty());
    }

    // Clean sheet: a case counts only with a finding created by a consultation that writes
    // `by_model`. An older case is no case: not counted, not silent, its claims do not wait; a
    // judgment recorded today does not bring it back.
    #[test]
    fn an_older_case_is_no_case() {
        let mut fs = vec![
            old_finding("F02-1", "blocker"),
            old_finding("F03-1", "major"),
        ];
        let replies = [
            reply(1, "a-model", &["F02-1"], "HOLD"),
            reply(2, "b-model", &["F03-1"], "HOLD"),
        ];
        let t = task_cases("t", &replies, &fs, &Plain);
        assert!(t.cases.is_empty());
        assert!(t.waiting.is_empty());
        assert_eq!(t.older, 1);
        judge(&mut fs[0], "blocker");
        let t = task_cases("t", &replies, &fs, &Plain);
        assert!(t.cases.is_empty());
        assert_eq!(t.older, 1);

        // one finding of the case created with the key (empty: coordinator unknown) is enough
        fs[1] = finding("F03-1", "major");
        let t = task_cases("t", &replies, &fs, &Plain);
        assert_eq!((t.cases.len(), t.older), (1, 0));
        assert_eq!(t.waiting, ["F03-1"]);
        assert_eq!(case_duels(&t.cases[0])[0].counts.a, 1);

        // a group without any finding is no case and no older case either
        let replies = [
            reply(1, "a-model", &[], "ACCEPT"),
            reply(2, "b-model", &[], "ACCEPT"),
        ];
        let t = task_cases("t", &replies, &fs, &Plain);
        assert_eq!((t.cases.len(), t.older), (0, 0));
    }

    // A refuted claim: who did not name it at all wins against the claimant; who named it as
    // minor or note takes no part in that unit (no win, no loss against anyone there).
    #[test]
    fn who_named_a_refuted_claim_lower_takes_no_part() {
        let mut fs = vec![
            finding("F02-1", "blocker"),
            finding("F03-1", "minor"),
            finding("F04-1", "note"),
        ];
        reject(&mut fs[0], "ran it: no crash", Some("m"));
        link_to(&mut fs[1], "F02-1");
        let replies = [
            reply(1, "a-model", &["F02-1"], "HOLD"),
            reply(2, "b-model", &["F03-1"], "ACCEPT"),
            reply(3, "c-model", &["F04-1"], "ACCEPT"),
        ];
        let t = task_cases("t", &replies, &fs, &Plain);
        let c = &t.cases[0];
        assert_eq!(c.players[0].refuted.len(), 1);
        assert_eq!(c.players[1].named_lower.len(), 1);
        let duels = case_duels(c);
        // a-b: nothing; a-c: c wins; b-c: nothing
        assert_eq!(duels.len(), 1);
        let d = &duels[0];
        assert_eq!((d.a.as_str(), d.b.as_str()), ("a-model", "c-model"));
        assert_eq!(
            d.counts,
            DuelCounts {
                a: 0,
                b: 1,
                shared: 0
            }
        );
    }

    // Replies that changed, or carry no structured reply, make no case; one model counts once.
    #[test]
    fn eligibility_and_the_first_reply() {
        let fs = vec![finding("F02-1", "major")];
        let mut changed = reply(2, "b-model", &[], "ACCEPT");
        changed.tree_changed = true;
        let mut prose = reply(3, "c-model", &[], "");
        prose.structured = false;
        let replies = [reply(1, "a-model", &["F02-1"], "HOLD"), changed, prose];
        assert!(task_cases("t", &replies, &fs, &Plain).cases.is_empty());

        // the case needs a finding of a player (F02-2); a's second reply plays no part
        let fs = vec![finding("F02-1", "major"), finding("F04-1", "note")];
        let replies = [
            reply(1, "a-model", &[], "ACCEPT"),
            reply(2, "a-model", &["F02-1"], "HOLD"),
            reply(3, "b-model", &["F04-1"], "ACCEPT"),
        ];
        let t = task_cases("t", &replies, &fs, &Plain);
        let a = &t.cases[0].players[0];
        assert_eq!((a.model.as_str(), a.n), ("a-model", 1));
        assert!(t.waiting.is_empty());
    }

    // The same input twice gives the same numbers; player order does not matter.
    #[test]
    fn the_same_records_give_the_same_numbers() {
        let cases: Vec<Case> = (0..12)
            .map(|i| Case {
                task: format!("t{i:02}"),
                purpose: "acceptance".into(),
                replies: vec![1, 2, 3],
                players: vec![
                    player("x", &["1", "2"], &[]),
                    player("y", if i % 3 == 0 { &["1"] } else { &[] }, &[]),
                    player("z", &["2"], if i % 4 == 0 { &["9"] } else { &[] }),
                ],
                left_out: vec![],
                ..Default::default()
            })
            .collect();
        let one = standings(&cases, SEED);
        assert_eq!(one, standings(&cases, SEED));
        let mut shuffled = cases.clone();
        shuffled.reverse();
        for c in &mut shuffled {
            c.players.reverse();
        }
        assert_eq!(one, standings(&shuffled, SEED));
        assert_eq!(one[0].model, "x");
        assert_eq!(one[0].cases, 12);
        assert!(one.iter().all(|s| s.low <= s.rating && s.rating <= s.high));
        assert!(!one[0].provisional || one[0].high - one[0].low > MAX_RANGE);
    }

    // One model spelled two ways in two cases is one row of the table, under one name.
    #[test]
    fn one_player_one_name_across_cases() {
        let mk = |task: &str, spelled: &str| Case {
            task: task.into(),
            purpose: "acceptance".into(),
            replies: vec![1, 2],
            players: vec![
                CasePlayer {
                    key: "deepseek-v4-1".into(),
                    ..player(spelled, &["1"], &[])
                },
                player("other", &[], &[]),
            ],
            left_out: vec![],
            ..Default::default()
        };
        let cases = vec![mk("a", "deepseek-v4.1"), mk("b", "deepseek-v4-1")];
        let table = standings(&cases, SEED);
        assert_eq!(table.len(), 2);
        assert_eq!(table[0].model, "deepseek-v4-1");
        assert_eq!(table[0].cases, 2);
        let mut unified = cases.clone();
        unify_names(&mut unified);
        assert!(unified
            .iter()
            .all(|c| c.players[0].model == "deepseek-v4-1"));
    }

    // Everyone starts equal: a model that never lost stays finite; a lone draw keeps 1500.
    #[test]
    fn the_fit_is_anchored() {
        let players = vec!["a".to_string(), "b".to_string()];
        let win = Duel {
            a: "a".into(),
            b: "b".into(),
            weight: 1.0,
            score_a: 1.0,
            counts: DuelCounts::default(),
        };
        let r = fit(&players, &[win.clone(), win.clone(), win]);
        assert!(r[0].is_finite() && r[0] > START && r[1] < START);
        assert!(((r[0] - START) + (r[1] - START)).abs() < 1e-6, "{r:?}");
        let draw = Duel {
            a: "a".into(),
            b: "b".into(),
            weight: 0.25,
            score_a: 0.5,
            counts: DuelCounts::default(),
        };
        let r = fit(&players, &[draw]);
        assert!((r[0] - START).abs() < 1e-6 && (r[1] - START).abs() < 1e-6);
    }

    // A ledger entry reads into a reply record.
    #[test]
    fn a_ledger_entry_reads() {
        let v = json!({
            "n": 4, "purpose": "diff-review",
            "reviewer": {"provider": "grok", "model": "grok-4.7", "engine": "grok"},
            "coordinator": {"provider": "anthropic", "model": "claude-fable-5-2", "host": "claude-code", "source": "host-model"},
            "brief_sha256": "b", "brief_changed_during_review": false,
            "tree_sha256": "t", "tree_changed_during_review": false,
            "base_commit": "c", "diff": {"sha256": "d"}, "structured": true, "verdict": "HOLD",
            "finding_ids": ["F05-1", "F05-2"]
        });
        let r = ReplyRecord::from_value(&v);
        assert!(r.eligible());
        assert_eq!(r.model, "grok-4.7");
        assert_eq!(r.diff_sha256, "d");
        assert_eq!(r.finding_ids, ["F05-1", "F05-2"]);
        assert_eq!(
            r.coordinator.unwrap().model.as_deref(),
            Some("claude-fable-5-2")
        );
    }

    // ------------------------------------------------------------------ stage 2

    /// A finding created at `when` by a consultation that writes `by_model`.
    fn finding_at(id: &str, severity: &str, when: &str) -> Finding {
        serde_json::from_value(json!({
            "id": id, "status": "proposed", "severity": severity,
            "history": [{"when": when, "status": "proposed", "by": "codex-consult", "by_model": ""}]
        }))
        .unwrap()
    }

    fn judge_at(f: &mut Finding, severity: &str, when: &str) {
        f.judge_severity(
            Judged {
                severity: severity.into(),
                evidence: "ran the test".into(),
                when: when.into(),
                by_model: "claude-fable-5-2".into(),
                ..Default::default()
            },
            "",
            "coordinator",
        );
    }

    // The content key is the task and the five hashes, each with its length: moving a byte from
    // one field to the next is another case; the same content in another folder is the same.
    #[test]
    fn the_digest_names_the_content() {
        let k = |a: &str, b: &str| {
            (
                "acceptance".to_string(),
                a.to_string(),
                b.to_string(),
                "c".to_string(),
                String::new(),
            )
        };
        let d = content_digest("t", &k("ab", "c"));
        assert_eq!(d.len(), 64);
        assert_eq!(d, content_digest("t", &k("ab", "c")));
        assert_ne!(d, content_digest("t", &k("a", "bc")));
        assert_ne!(d, content_digest("u", &k("ab", "c")));
        let replies = [
            reply(1, "a-model", &["F02-1"], "HOLD"),
            reply(2, "b-model", &[], "ACCEPT"),
        ];
        let mut fs = vec![finding("F02-1", "major")];
        judge(&mut fs[0], "major");
        let t = task_cases("t", &replies, &fs, &Plain);
        assert_eq!(
            t.cases[0].digest,
            content_digest(
                "t",
                &(
                    "acceptance".into(),
                    "b".into(),
                    "t".into(),
                    "c".into(),
                    String::new()
                )
            )
        );
        // not in --json
        let v = serde_json::to_value(&t.cases[0]).unwrap();
        assert!(v.get("digest").is_none() && v.get("decided").is_none());
    }

    // The time of a case is its newest decision: a history event of the coordinator, a judgment. A
    // reply's own time is none.
    #[test]
    fn the_time_of_a_case_is_its_newest_decision() {
        let mut fs = vec![
            finding_at("F02-1", "major", "2026-12-01T10:00:00+01:00"),
            finding_at("F03-1", "note", "2026-12-01T10:00:00+01:00"),
        ];
        let mut replies = [
            reply(1, "a-model", &["F02-1"], "HOLD"),
            reply(2, "b-model", &["F03-1"], "ACCEPT"),
        ];
        replies[1].when = "2026-12-02T08:00:00.000Z".into();
        judge_at(&mut fs[0], "major", "2026-12-03T12:30:00+01:00");
        let t = task_cases("t", &replies, &fs, &Plain);
        assert_eq!(t.cases[0].decided, "2026-12-03T11:30:00.000Z");
        // a later decision on the canonical finding of a linked one counts too
        link_to(&mut fs[1], "F02-1");
        fs[0]
            .set_status(
                FindingStatus::Verified,
                "",
                "ran it",
                "2026-12-04T00:00:00Z",
                "coordinator",
            )
            .unwrap();
        let t = task_cases("t", &replies, &fs, &Plain);
        assert_eq!(t.cases[0].decided, "2026-12-04T00:00:00.000Z");
        // no time that parses: empty
        let fs = vec![finding("F02-1", "major")];
        let replies = [
            reply(1, "a-model", &["F02-1"], "HOLD"),
            reply(2, "b-model", &[], "ACCEPT"),
        ];
        assert_eq!(task_cases("t", &replies, &fs, &Plain).cases[0].decided, "");
        assert!(newer(
            "2026-12-04T00:00:00.000Z",
            "2026-12-03T23:59:59.999Z"
        ));
        assert!(!newer(
            "2026-12-04T00:00:00.000Z",
            "2026-12-04T01:00:00+01:00"
        ));
        assert!(newer("2026-12-04T00:00:00.000Z", ""));
        assert!(!newer("", "2026-12-04T00:00:00.000Z"));
        assert!(!newer("", ""));
    }

    // Every group read that is no counted case is named: a silent case, an older case, a group of
    // one player; a counted case is not.
    #[test]
    fn the_groups_that_count_nothing_are_named() {
        let mut fs = vec![
            finding("F02-1", "major"),
            finding("F03-1", "note"),
            old_finding("F05-1", "major"),
        ];
        judge(&mut fs[0], "minor");
        let mut replies = vec![
            reply(1, "a-model", &["F02-1"], "HOLD"),
            reply(2, "b-model", &["F03-1"], "ACCEPT"),
        ];
        // a lone reply on another brief
        let mut lone = reply(3, "c-model", &[], "ACCEPT");
        lone.brief_sha256 = "other".into();
        replies.push(lone);
        // an older case on a third brief
        let mut o1 = reply(4, "a-model", &["F05-1"], "HOLD");
        let mut o2 = reply(5, "b-model", &[], "ACCEPT");
        o1.brief_sha256 = "old".into();
        o2.brief_sha256 = "old".into();
        replies.extend([o1, o2]);
        let t = task_cases("t", &replies, &fs, &Plain);
        assert_eq!(t.cases.len(), 1);
        assert!(case_duels(&t.cases[0]).is_empty());
        assert_eq!(t.not_counted.len(), 3);
        assert!(t.not_counted.iter().any(|g| g.digest == t.cases[0].digest));
        // judged major: the case counts and is no longer named
        judge(&mut fs[0], "major");
        let t = task_cases("t", &replies, &fs, &Plain);
        assert_eq!(t.not_counted.len(), 2);
        assert!(t.not_counted.iter().all(|g| g.digest != t.cases[0].digest));
    }

    // The vote of a case: units are the claimed problems numbered in the order of their ids; a
    // refuted finding nobody claimed is no unit; lower names only units; no duel, no vote.
    #[test]
    fn the_vote_of_a_case() {
        let mut fs = vec![
            finding("F02-1", "major"),
            finding("F02-2", "blocker"),
            finding("F03-1", "major"),
            finding("F03-2", "blocker"),
            finding("F04-1", "minor"),
            finding("F04-2", "note"),
        ];
        judge(&mut fs[0], "major");
        judge(&mut fs[1], "blocker");
        link_to(&mut fs[2], "F02-1");
        reject(&mut fs[3], "ran it: no crash", Some("m"));
        link_to(&mut fs[4], "F03-2");
        reject(&mut fs[5], "not real", Some("m"));
        let replies = [
            reply(1, "astra", &["F02-1", "F02-2"], "HOLD"),
            reply(2, "grok", &["F03-1", "F03-2"], "HOLD"),
            reply(3, "minimax", &["F04-1", "F04-2"], "ACCEPT"),
        ];
        let t = task_cases("t", &replies, &fs, &Plain);
        let v = case_vote(&t.cases[0]).unwrap();
        assert_eq!(v.units, 3);
        // (model, proven, lost, lower)
        type Row<'a> = (&'a str, &'a [u32], &'a [u32], &'a [u32]);
        let got: Vec<Row> = v
            .players
            .iter()
            .map(|p| {
                (
                    p.model.as_str(),
                    p.proven.as_slice(),
                    p.lost.as_slice(),
                    p.lower.as_slice(),
                )
            })
            .collect();
        // F02-1 = 1, F02-2 = 2, F03-2 = 3; F04-2 (a refuted note nobody claimed) is no unit
        assert_eq!(
            got,
            vec![
                ("astra", &[1u32, 2][..], &[][..], &[][..]),
                ("grok", &[1u32][..], &[3u32][..], &[][..]),
                ("minimax", &[][..], &[][..], &[3u32][..]),
            ]
        );
        let d = case_duels(&t.cases[0]);
        let want = [
            ("astra", "grok", 0.5, 0.9444444444444444),
            ("astra", "minimax", 0.5, 1.0),
            ("grok", "minimax", 0.5, 1.0),
        ];
        for (d, (a, b, w, s)) in d.iter().zip(want) {
            assert_eq!((d.a.as_str(), d.b.as_str()), (a, b));
            assert!((d.weight - w).abs() < 1e-12 && (d.score_a - s).abs() < 1e-12);
        }
        // a case without a duel has no vote
        let mut fs = vec![finding("F02-1", "major")];
        judge(&mut fs[0], "minor");
        let replies = [
            reply(1, "a-model", &["F02-1"], "HOLD"),
            reply(2, "b-model", &[], "ACCEPT"),
        ];
        assert!(case_vote(&task_cases("t", &replies, &fs, &Plain).cases[0]).is_none());
    }

    // The model that ran is the one the engine's stream named.
    #[test]
    fn the_model_that_ran() {
        let mut v = json!({
            "n": 1, "reviewer": {"provider": "anthropic", "model": "opus", "engine": "claude"},
            "when": "2026-12-01T10:00:00+01:00", "finished_at": "2026-12-01T10:05:00+01:00"
        });
        assert_eq!(ReplyRecord::from_value(&v).model, "opus");
        v["engine_run"] = json!({"model_resolved": "claude-opus-5-5"});
        let r = ReplyRecord::from_value(&v);
        assert_eq!(r.model, "claude-opus-5-5");
        assert_eq!(r.when, "2026-12-01T09:05:00.000Z");
        v["engine_run"] = json!({"model_resolved": null});
        assert_eq!(ReplyRecord::from_value(&v).model, "opus");
    }

    // (K2) A mark is behind another when the other saw an event it did not: no time decides it. Two
    // copies with the same newest time and number of events that went different ways are each behind
    // the other; their join has seen both.
    #[test]
    fn a_mark_is_behind_what_it_did_not_see() {
        let mut base = finding_at("F01-1", "major", "2026-12-16T08:00:00Z");
        judge_at(&mut base, "major", "2026-12-16T09:00:00Z");
        let mut a = base.clone();
        judge_at(&mut a, "none", "2026-12-16T10:00:00Z");
        let mut b = base.clone();
        judge_at(&mut b, "minor", "2026-12-16T10:00:00Z");
        let (m0, ma, mb) = (Mark::of(&base), Mark::of(&a), Mark::of(&b));
        assert_eq!((&ma.when, ma.events), (&mb.when, mb.events));
        assert!(ma.older_than(&mb) && mb.older_than(&ma));
        assert!(m0.older_than(&ma) && !ma.older_than(&m0));
        assert!(!ma.older_than(&ma));
        // a later event of another kind in a copy that missed one does not make it newer
        let mut later = base.clone();
        later.history.push(crate::findings::HistoryEvent {
            when: "2026-12-16T11:00:00Z".into(),
            status: FindingStatus::Wontfix,
            by: "coordinator".into(),
            ..Default::default()
        });
        assert!(Mark::of(&later).older_than(&ma));
        let j = ma.joined(&mb);
        assert!(!j.older_than(&ma) && !j.older_than(&mb));
        assert_eq!(j.seen.len(), m0.seen.len() + 2);
        assert_eq!((j.when.as_str(), j.events), (ma.when.as_str(), ma.events));
        // the id rests on the stable members only
        let mut e = a.history.last().unwrap().clone();
        let id = event_id(&e);
        assert_eq!(id.len(), 16);
        e.evidence = "other words".into();
        e.base_commit = "c".into();
        e.by = "someone".into();
        assert_eq!(event_id(&e), id);
        e.note = "a note".into();
        assert_ne!(event_id(&e), id);
    }

    // (E2) "every copy takes the replies of a case in one order: by `n`, then by `consult_id`":
    // the first reply of a model in that order counts for it, whatever order the file had.
    #[test]
    fn replies_with_one_n_stand_in_the_order_of_their_consult_id() {
        let mut fs = vec![finding("F01-1", "major"), finding("F02-1", "major")];
        judge(&mut fs[0], "major");
        judge(&mut fs[1], "major");
        let with = |n: i64, id: &str, model: &str, ids: &[&str]| ReplyRecord {
            consult_id: id.into(),
            ..reply(n, model, ids, "HOLD")
        };
        let a = with(2, "bbbb", "m", &["F01-1"]);
        let b = with(2, "aaaa", "m", &["F02-1"]);
        let c = with(1, "zzzz", "x", &[]);
        for replies in [
            vec![a.clone(), b.clone(), c.clone()],
            vec![c.clone(), b.clone(), a.clone()],
        ] {
            let groups = case_groups(&replies);
            assert_eq!(groups.len(), 1);
            let order: Vec<&str> = groups[0]
                .1
                .iter()
                .map(|&i| replies[i].consult_id.as_str())
                .collect();
            assert_eq!(order, ["zzzz", "aaaa", "bbbb"]);
            let t = task_cases("t", &replies, &fs, &Plain);
            let m = t.cases[0].players.iter().find(|p| p.model == "m").unwrap();
            assert_eq!(replies[m.reply].consult_id, "aaaa");
            assert_eq!(m.proven.iter().collect::<Vec<_>>(), ["F02-1"]);
        }
    }

    // (R21, section 1 "stage-1 result") The history wins over the stored members: a stored link,
    // judgment or status without its event counts for nothing; one written by an event counts.
    #[test]
    fn stage_one_reads_the_history_not_the_stored_members() {
        let mut fs = vec![finding("F01-1", "major"), finding("F02-1", "major")];
        judge(&mut fs[0], "major");
        // stored only: F02-1 "is" F01-1 and "is judged" major
        fs[1].same_as = Some("F01-1".into());
        fs[1].judged = fs[0].judged.clone();
        let replies = [
            reply(1, "a", &["F01-1"], "HOLD"),
            reply(2, "b", &["F02-1"], "HOLD"),
        ];
        let t = task_cases("t", &replies, &fs, &Plain);
        let b = t.cases[0].players.iter().find(|p| p.model == "b").unwrap();
        assert!(b.proven.is_empty(), "{b:?}");
        assert_eq!(t.waiting, ["F02-1"]);
        // the same link by its event: one problem, both named it
        let mut fs2 = vec![fs[0].clone(), finding("F02-1", "major")];
        link_to(&mut fs2[1], "F01-1");
        let t = task_cases("t", &replies, &fs2, &Plain);
        let b = t.cases[0].players.iter().find(|p| p.model == "b").unwrap();
        assert_eq!(b.proven.iter().collect::<Vec<_>>(), ["F01-1"]);
        assert!(t.waiting.is_empty());
    }

    // (section 1, "evidence") "uses" follows every link any event ever named, also one cut later;
    // a stored link without its event is not followed.
    #[test]
    fn the_evidence_follows_every_link_an_event_named() {
        let mut fs = vec![
            finding("F01-1", "major"),
            finding("F02-1", "major"),
            finding("F03-1", "major"),
            finding("F04-1", "major"),
        ];
        link_to(&mut fs[0], "F02-1");
        fs[0].link(None, "", "coordinator", Judged::default());
        link_to(&mut fs[1], "f03-1");
        fs[3].same_as = Some("F01-1".into());
        let r = reply(1, "a", &["F01-1"], "HOLD");
        assert_eq!(used_finding_indexes(&[&r], &fs), [0, 1, 2]);
        let r = reply(1, "a", &["F04-1", "nothing"], "HOLD");
        assert_eq!(used_finding_indexes(&[&r], &fs), [3]);
    }

    // (E2) Stage 1 holds each reply's `consult_id`, read as its other members are (R25: stage 1's
    // own reading; the votes digest section 8's text of the raw value).
    #[test]
    fn a_reply_holds_its_consult_id() {
        let r = ReplyRecord::from_value(&json!({"n": 3, "consult_id": " c-1 "}));
        assert_eq!((r.n, r.consult_id.as_str()), (3, "c-1"));
        let r = ReplyRecord::from_value(&json!({"consult_id": 12}));
        assert_eq!(r.consult_id, "12");
        let r = ReplyRecord::from_value(&json!({"consult_id": ["x"]}));
        assert_eq!(r.consult_id, "");
    }

    // (E8, R22) The player key: one key per model whatever plan spelled it.
    #[test]
    fn the_player_key_of_a_model() {
        assert_eq!(
            player_key("deepseek/DeepSeek-V4.1_Flash"),
            "deepseek-v4-1-flash"
        );
        assert_eq!(player_key(" GLM-5.4 "), "glm-5-4");
        assert_eq!(player_key("glm-5-4"), "glm-5-4");
        assert_eq!(player_key(""), "");
    }
}

//! Findings: `findings.json`, the finding lifecycle and ratings.
//!
//! Mirrors the stored record `codex-findings.ps1` keeps (README "Findings: ids, status,
//! ratings"): the id `F<NN>-<k>` (`NN` the handoff number of the reply that raised it,
//! `k` its 1-based position in that reply's `findings[]`), the tracked `status`, the
//! severity, locations, the reviewer's claim/trigger/evidence, `supersedes`/`superseded_by`
//! bookkeeping, `source`, an append-only `history[]` (one entry per status change) and
//! `reviewer_checks[]` (one entry per later reply that reported on it). Field order matches
//! the on-disk record and is preserved by [`crate::ps_json`].
//!
//! ## Schema tolerance (F02-6, F07-1/2, F08-1/2)
//!
//! Every struct that mirrors a plugin file carries `#[serde(default)]` on the fields the
//! plugin may omit in an older or a freshly-created file, and a trailing
//! `#[serde(flatten)] extra` map so an unknown member (a field a later plugin wave adds)
//! is preserved *in place* on rewrite instead of being dropped. [`FindingStatus`] is a
//! tolerant token: a status string the bridge writes that C3 does not know becomes
//! [`FindingStatus::Other`] rather than a parse error, and it round-trips unchanged.
//! `ratings` is modelled as `Option<Vec<Rating>>`: a fresh store the plugin writes has no
//! `ratings` member at all (`New-FindingsStore`), so `None` is omitted and a brand-new
//! store round-trips byte-for-byte, while a store that has been rated round-trips its list.
//!
//! ## Status gating (F03-7, F08-11)
//!
//! [`Finding::status`] is private; the only way to move it is [`Finding::set_status`],
//! which runs the [`transition`] gate and, on success, appends one [`HistoryEvent`] and
//! sets the field - the gate and the append-only history are bound together, so a caller
//! cannot change the status without recording it. Acceptance test: `tests/formats.rs`
//! round-trips the real `.collab/c3-design/findings.json` byte-for-byte, and a fresh store
//! with no `ratings` member round-trips too.

use serde::de::Deserializer;
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::ps_json;

/// Closed set of Orthogonal Defect Classification (ODC) tags for findings (`--odc`).
pub const ODC_TAGS: &[&str] = &[
    "checking",
    "interface",
    "algorithm",
    "assignment",
    "timing",
    "build",
    "docs",
    "security",
    "performance",
];

/// The whole `findings.json` document.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FindingsFile {
    #[serde(default)]
    pub task_id: String,
    #[serde(default)]
    pub findings: Vec<Finding>,
    /// A fresh store (`New-FindingsStore`) has no `ratings` member; it is added lazily on
    /// the first `-Rate`. `None` is omitted so a fresh store round-trips byte-for-byte.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratings: Option<Vec<Rating>>,
    /// Unknown top-level members, preserved in place on rewrite.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The tracked lifecycle status of a finding. Known tokens plus a tolerant
/// [`FindingStatus::Other`] for a status string a later plugin wave may add.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum FindingStatus {
    #[default]
    Proposed,
    Implemented,
    Verified,
    Rejected,
    Wontfix,
    Superseded,
    /// A status token C3 does not know; preserved verbatim.
    Other(String),
}

impl FindingStatus {
    /// The on-disk token (`proposed`, ...); an unknown token is returned verbatim.
    pub fn as_str(&self) -> &str {
        match self {
            FindingStatus::Proposed => "proposed",
            FindingStatus::Implemented => "implemented",
            FindingStatus::Verified => "verified",
            FindingStatus::Rejected => "rejected",
            FindingStatus::Wontfix => "wontfix",
            FindingStatus::Superseded => "superseded",
            FindingStatus::Other(s) => s,
        }
    }

    /// Parse a token into a known variant or [`FindingStatus::Other`].
    pub fn from_token(s: &str) -> FindingStatus {
        match s {
            "proposed" => FindingStatus::Proposed,
            "implemented" => FindingStatus::Implemented,
            "verified" => FindingStatus::Verified,
            "rejected" => FindingStatus::Rejected,
            "wontfix" => FindingStatus::Wontfix,
            "superseded" => FindingStatus::Superseded,
            other => FindingStatus::Other(other.to_string()),
        }
    }
}

impl Serialize for FindingStatus {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for FindingStatus {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Ok(FindingStatus::from_token(&s))
    }
}

/// One stored finding.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Finding {
    #[serde(default)]
    pub id: String,
    /// Private: move it only through [`Finding::set_status`] so the gate and the
    /// append-only `history[]` stay bound together.
    #[serde(default)]
    status: FindingStatus,
    /// `blocker | major | minor | note`.
    #[serde(default)]
    pub severity: String,
    #[serde(default)]
    pub locations: Vec<Location>,
    #[serde(default)]
    pub claim: String,
    #[serde(default)]
    pub trigger: String,
    #[serde(default)]
    pub evidence: Vec<Evidence>,
    #[serde(default)]
    pub verification: String,
    #[serde(default)]
    pub remedy: String,
    /// Ids this finding supersedes.
    #[serde(default)]
    pub supersedes: Vec<String>,
    /// Ids that superseded this finding (filled on the OLD finding; bookkeeping).
    #[serde(default)]
    pub superseded_by: Vec<String>,
    #[serde(default)]
    pub source: Source,
    #[serde(default)]
    pub history: Vec<HistoryEvent>,
    #[serde(default)]
    pub reviewer_checks: Vec<ReviewerCheck>,
    /// Optional canonical finding id this finding duplicates (`--same-as`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub same_as: Option<String>,
    /// Optional Orthogonal Defect Classification tag (`--odc`, one of [`ODC_TAGS`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub odc: Option<String>,
    /// The severity the judge confirmed by a check (`--severity`, the latest one); absent until
    /// then. The arena counts a problem only through it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub judged: Option<Judged>,
    /// Unknown members, preserved in place on rewrite.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Finding {
    /// The tracked status (read-only; move it with [`Finding::set_status`]).
    pub fn status(&self) -> &FindingStatus {
        &self.status
    }

    /// Set the status if [`transition`] allows it, appending one [`HistoryEvent`] and then
    /// updating the field. The gate and the append are one operation: a rejected transition
    /// leaves both the status and the history untouched. `note`/`evidence` are the trimmed
    /// argument values; `when`/`by` stamp the history entry. Revision provenance
    /// (`base_commit`/`tree_sha256`) is left empty here and filled by the runtime when it
    /// has a resolved revision (it is not an input to the pure gate). (arena) A rejection takes
    /// the judged severity off (its event stays in the history): a reopened finding waits for the
    /// judge again.
    pub fn set_status(
        &mut self,
        to: FindingStatus,
        note: &str,
        evidence: &str,
        when: &str,
        by: &str,
    ) -> Result<(), TransitionError> {
        transition(&self.status, &to, note, evidence)?;
        self.history.push(HistoryEvent {
            when: when.to_string(),
            status: to.clone(),
            by: by.to_string(),
            note: note.to_string(),
            evidence: evidence.to_string(),
            base_commit: String::new(),
            tree_sha256: String::new(),
            by_model: None,
            severity: None,
            same_as: None,
            extra: Map::new(),
        });
        if to == FindingStatus::Rejected {
            self.judged = None;
        }
        self.status = to;
        Ok(())
    }

    /// Record the judged severity: `judged` takes `j` (replacing an earlier one) and one
    /// [`HistoryEvent`] with the unchanged status, `severity` and the note
    /// `severity judged: <severity>` is appended (`note`, when given, follows it). The event
    /// carries the judgment's evidence, time, revision and `by_model`.
    pub fn judge_severity(&mut self, j: Judged, note: &str, by: &str) {
        let mut text = format!("{SEVERITY_NOTE_PREFIX} {}", j.severity);
        if !note.trim().is_empty() {
            text = format!("{text} - {}", note.trim());
        }
        self.history.push(HistoryEvent {
            when: j.when.clone(),
            status: self.status.clone(),
            by: by.to_string(),
            note: text,
            evidence: j.evidence.clone(),
            base_commit: j.base_commit.clone(),
            tree_sha256: j.tree_sha256.clone(),
            by_model: Some(j.by_model.clone()),
            severity: Some(j.severity.clone()),
            same_as: None,
            extra: Map::new(),
        });
        self.judged = Some(j);
    }

    /// Take the judged severity back (`--severity none --note`): `judged` is removed and one
    /// [`HistoryEvent`] with the unchanged status, `severity: none` and the note
    /// `severity judged: none - <why>` is appended. `event` gives the time, evidence, revision and
    /// `by_model` of that event.
    pub fn take_back_judged(&mut self, why: &str, by: &str, event: Judged) {
        self.history.push(HistoryEvent {
            when: event.when,
            status: self.status.clone(),
            by: by.to_string(),
            note: format!("{SEVERITY_NOTE_PREFIX} none - {}", why.trim()),
            evidence: event.evidence,
            base_commit: event.base_commit,
            tree_sha256: event.tree_sha256,
            by_model: Some(event.by_model),
            severity: Some("none".to_string()),
            same_as: None,
            extra: Map::new(),
        });
        self.judged = None;
    }

    /// (arena) Take over the judged severity of a duplicate linked to this finding: `judged`
    /// becomes `j` as it was (severity, evidence, `by_model`) and one [`HistoryEvent`] with the
    /// unchanged status and the note `severity judged: <severity> - moved from <from>` is appended.
    pub fn take_over_judged(&mut self, j: Judged, from: &str, when: &str, by: &str) {
        self.history.push(HistoryEvent {
            when: when.to_string(),
            status: self.status.clone(),
            by: by.to_string(),
            note: format!("{SEVERITY_NOTE_PREFIX} {} - moved from {from}", j.severity),
            evidence: j.evidence.clone(),
            base_commit: j.base_commit.clone(),
            tree_sha256: j.tree_sha256.clone(),
            by_model: Some(j.by_model.clone()),
            severity: Some(j.severity.clone()),
            same_as: None,
            extra: Map::new(),
        });
        self.judged = Some(j);
    }

    /// (arena) Hand the judged severity over when this finding is linked to `canon`: `judged` is
    /// removed and one [`HistoryEvent`] with the unchanged status, `severity: none` and the note
    /// `severity judged: none - moved to <canon>` (or `- <canon> keeps its own`) is appended.
    /// Returns the judgment it carried.
    pub fn hand_over_judged(
        &mut self,
        canon: &str,
        moved: bool,
        when: &str,
        by: &str,
        by_model: Option<String>,
    ) -> Option<Judged> {
        let j = self.judged.take()?;
        let why = if moved {
            format!("moved to {canon}")
        } else {
            format!("{canon} keeps its own")
        };
        self.history.push(HistoryEvent {
            when: when.to_string(),
            status: self.status.clone(),
            by: by.to_string(),
            note: format!("{SEVERITY_NOTE_PREFIX} none - {why}"),
            evidence: String::new(),
            base_commit: String::new(),
            tree_sha256: String::new(),
            by_model,
            severity: Some("none".to_string()),
            same_as: None,
            extra: Map::new(),
        });
        Some(j)
    }

    /// (arena) Link this finding to `to`, or cut its link (`None`): one [`HistoryEvent`] with the
    /// unchanged status and `same_as`, since a link changes whose problem is whose. `event` gives its
    /// time, revision and `by_model`.
    pub fn link(&mut self, to: Option<String>, why: &str, by: &str, event: Judged) {
        let mut note = match &to {
            Some(t) => format!("same problem as {t}"),
            None => format!(
                "no longer the same problem as {}",
                self.same_as.as_deref().unwrap_or("another")
            ),
        };
        if !why.trim().is_empty() {
            note = format!("{note} - {}", why.trim());
        }
        self.history.push(HistoryEvent {
            when: event.when,
            status: self.status.clone(),
            by: by.to_string(),
            note,
            evidence: String::new(),
            base_commit: event.base_commit,
            tree_sha256: event.tree_sha256,
            by_model: Some(event.by_model),
            severity: None,
            same_as: Some(to.clone().unwrap_or_else(|| "none".into())),
            extra: Map::new(),
        });
        self.same_as = to;
    }

    /// Whether the reviewer claimed a blocker or a major problem (its own `severity`).
    pub fn claims_major(&self) -> bool {
        is_major(&self.severity)
    }

    /// The judged severity, when it is `blocker` or `major`.
    pub fn judged_major(&self) -> bool {
        self.judged.as_ref().is_some_and(|j| is_major(&j.severity))
    }

    /// Whether a consultation that writes `by_model` created this finding: its creation event (the
    /// first of `history[]`, written by `codex-consult`) has the key, empty or not. The arena's
    /// clean sheet: a case counts only with such a finding.
    pub fn created_with_by_model(&self) -> bool {
        self.history
            .first()
            .is_some_and(|e| e.by == "codex-consult" && e.by_model.is_some())
    }

    /// The `rejected` events since the finding last had another status (proposed again, or verified:
    /// either takes the rejection back), latest first, severity judgments and links left out (they
    /// keep the status they found). None when the finding is not rejected now.
    pub fn rejections(&self) -> impl Iterator<Item = &HistoryEvent> {
        let rejected = self.status == FindingStatus::Rejected;
        let since = self
            .history
            .iter()
            .rposition(|e| e.status != FindingStatus::Rejected && !e.keeps_status())
            .map_or(0, |i| i + 1);
        self.history[since..]
            .iter()
            .rev()
            .filter(move |e| rejected && e.status == FindingStatus::Rejected && !e.keeps_status())
    }

    /// The rejection the arena counts (a refuted claim): the latest of [`Finding::rejections`]
    /// with evidence and `by_model`. A later rejection without evidence does not hide it.
    pub fn refutation(&self) -> Option<&HistoryEvent> {
        self.rejections()
            .find(|e| !e.evidence.trim().is_empty() && e.by_model.is_some())
    }

    /// (arena, ruling R21) What the history says of this finding: the status, the judged severity
    /// and the link, replayed event by event as this module's mutators make them - the ONE replay
    /// stage 1 and the votes share. Where the stored members (`status`, `judged`, `same_as`) say
    /// otherwise, the history wins (`.collab/arena/votes-b.md` section 1, "stage-1 result"):
    /// only the history is in the tokens of a case, so equal tokens give equal results.
    ///
    /// Event by event, from a finding that is `proposed`, judged by nobody and linked to nothing
    /// (an empty history leaves it so, whatever the stored members say):
    /// - an event with `severity` ([`Finding::judge_severity`], [`Finding::take_over_judged`]):
    ///   the judged severity is that one, with the event's evidence, time and `by_model`;
    ///   `none` ([`Finding::take_back_judged`], [`Finding::hand_over_judged`]) takes it back;
    /// - an event with `same_as` ([`Finding::link`]): the link is that finding; `none` cuts it;
    /// - any other event ([`Finding::set_status`]): the status is the event's; a rejection takes
    ///   the judged severity off.
    pub fn replay(&self) -> Replay {
        let mut out = Replay {
            status: FindingStatus::Proposed,
            judged: None,
            same_as: None,
        };
        for e in &self.history {
            if let Some(s) = &e.severity {
                out.judged = if is_none_word(s) {
                    None
                } else {
                    Some(Judged {
                        severity: s.clone(),
                        evidence: e.evidence.clone(),
                        when: e.when.clone(),
                        by_model: e.by_model.clone().unwrap_or_default(),
                        base_commit: e.base_commit.clone(),
                        tree_sha256: e.tree_sha256.clone(),
                        extra: Map::new(),
                    })
                };
            }
            if let Some(to) = &e.same_as {
                out.same_as = link_target(to).map(str::to_string);
            }
            if !e.keeps_status() {
                out.status = e.status.clone();
                if out.status == FindingStatus::Rejected {
                    out.judged = None;
                }
            }
        }
        out
    }

    /// This finding with its status, judged severity and link as the history says
    /// ([`Finding::replay`]); every other member as stored.
    pub fn replayed(&self) -> Finding {
        let r = self.replay();
        let mut f = self.clone();
        f.status = r.status;
        f.judged = r.judged;
        f.same_as = r.same_as;
        f
    }

    /// (arena, ruling R38) This finding with its stored link as a last history event when no event
    /// names a link at all: builds before 0.2.24 stored `same_as` without one. For the LOCAL table
    /// only, whose older cases would otherwise lose the link; the votes read the history alone. The
    /// event has no time and no judge, so it moves neither the case's time nor its judges.
    pub fn with_unrecorded_link(mut self) -> Finding {
        let stored = self.same_as.as_deref().and_then(link_target);
        if let (Some(to), true) = (stored, self.history.iter().all(|e| e.same_as.is_none())) {
            let to = to.to_string();
            self.history.push(HistoryEvent {
                when: String::new(),
                status: self.status.clone(),
                by: String::new(),
                note: format!("same problem as {to}"),
                evidence: String::new(),
                base_commit: String::new(),
                tree_sha256: String::new(),
                by_model: None,
                severity: None,
                same_as: Some(to),
                extra: Map::new(),
            });
        }
        self
    }

    /// (arena) Every finding an event of this finding ever linked it to, in history order - also a
    /// link that a later event cut (section 1, "evidence": "uses" follows every link that any event
    /// ever named). A cut (`none`) names no finding.
    pub fn links_named(&self) -> impl Iterator<Item = &str> {
        self.history
            .iter()
            .filter_map(|e| e.same_as.as_deref().and_then(link_target))
    }
}

/// The word `none` (white space at both ends, any case): a judgment taken back, a link cut.
fn is_none_word(s: &str) -> bool {
    s.trim().eq_ignore_ascii_case("none")
}

/// The finding a link event names: its `same_as` trimmed; `None` for a cut (`none`) or a blank one.
fn link_target(to: &str) -> Option<&str> {
    let t = to.trim();
    (!t.is_empty() && !is_none_word(t)).then_some(t)
}

/// What [`Finding::replay`] gives: a finding's status, judged severity and link as its history
/// says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replay {
    pub status: FindingStatus,
    pub judged: Option<Judged>,
    pub same_as: Option<String>,
}

/// The note that starts every severity judgment event (`severity judged: major`), for readers;
/// the event is known by its `severity` member.
pub const SEVERITY_NOTE_PREFIX: &str = "severity judged:";

/// The severities a judge may confirm (`--severity`; `none` takes a judgment back).
pub const JUDGED_SEVERITIES: &[&str] = &["blocker", "major", "minor", "note"];

/// `blocker` or `major` (any case).
pub fn is_major(severity: &str) -> bool {
    let s = severity.trim();
    s.eq_ignore_ascii_case("blocker") || s.eq_ignore_ascii_case("major")
}

/// The finding `id` names (exact, else any case) followed along `same_as` to the end of the chain:
/// the canonical finding. A link to a finding that does not exist ends the walk at the last
/// finding found; every member of a stored cycle resolves to the smallest id of the cycle. `None`
/// when `id` itself is not there.
pub fn canonical_of<'a>(findings: &'a [Finding], id: &str) -> Option<&'a Finding> {
    let find = |id: &str| {
        let id = id.trim();
        findings
            .iter()
            .find(|f| f.id == id)
            .or_else(|| findings.iter().find(|f| f.id.eq_ignore_ascii_case(id)))
    };
    let mut cur = find(id)?;
    let mut path = vec![cur];
    while let Some(next) = cur.same_as.as_deref().filter(|s| !s.trim().is_empty()) {
        let Some(f) = find(next) else { break };
        if let Some(at) = path.iter().position(|p| p.id.eq_ignore_ascii_case(&f.id)) {
            return path[at..].iter().copied().min_by(|a, b| a.id.cmp(&b.id));
        }
        path.push(f);
        cur = f;
    }
    Some(cur)
}

/// The judge's confirmed severity of a finding (`judged`), with the check that settled it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Judged {
    /// `blocker | major | minor | note`.
    #[serde(default)]
    pub severity: String,
    /// What was run to confirm it.
    #[serde(default)]
    pub evidence: String,
    #[serde(default)]
    pub when: String,
    /// The coordinator's model as C3 resolved it; empty when unknown.
    #[serde(default)]
    pub by_model: String,
    #[serde(default)]
    pub base_commit: String,
    #[serde(default)]
    pub tree_sha256: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A code location; `line` is `null` when unknown.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Location {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub line: Option<i64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A piece of evidence the reviewer cited.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Evidence {
    /// `read-code | ran-command | inferred | assumed`.
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub reference: String,
    #[serde(default)]
    pub observation: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Where the finding came from.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Source {
    #[serde(default)]
    pub consult: i64,
    #[serde(default)]
    pub reply: String,
    #[serde(default)]
    pub thread: String,
    #[serde(default)]
    pub base_commit: String,
    #[serde(default)]
    pub tree_sha256: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One append-only status-change record.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HistoryEvent {
    #[serde(default)]
    pub when: String,
    #[serde(default)]
    pub status: FindingStatus,
    #[serde(default)]
    pub by: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub evidence: String,
    #[serde(default)]
    pub base_commit: String,
    #[serde(default)]
    pub tree_sha256: String,
    /// The coordinator's model as C3 resolved it (empty when unknown). Every event C3 writes
    /// carries it; an event written before it existed has none (the arena's clean sheet).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_model: Option<String>,
    /// (arena) The judged severity this event records (`blocker`..`note`, `none` when taken back);
    /// absent on every other event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub severity: Option<String>,
    /// (arena) The finding this one was linked to by this event (`none`: the link was cut); absent on
    /// every other event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub same_as: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl HistoryEvent {
    /// Whether this event leaves the status as it found it: a severity judgment or a link.
    pub fn keeps_status(&self) -> bool {
        self.is_severity_judgment() || self.same_as.is_some()
    }

    /// Whether this event records a severity judgment (it has `severity`); such an event keeps
    /// the status it found.
    pub fn is_severity_judgment(&self) -> bool {
        self.severity.is_some()
    }
}

/// One later reply's report on a finding (the reviewer's own `fixed`/`still-open`/
/// `not-checked`, never the tracked status).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReviewerCheck {
    #[serde(default)]
    pub consult: i64,
    #[serde(default)]
    pub when: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub base_commit: String,
    #[serde(default)]
    pub tree_sha256: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A coordinator usefulness mark, copied from the ledger entry so it survives pruning.
///
/// Field order is the plugin's wave-26 literal `{n, consult_id, lineage, provider, model,
/// engine, purpose, topics, consult_when, useful, note, when}` (`codex-findings.ps1 -Rate`,
/// D2) and MUST NOT change. `engine`, `topics` and `consult_when` are the wave-26 additions
/// (D2); a mark recorded before wave 26 has none of them, so they are omittable (`Option`
/// with `skip_serializing_if`): absent (`None`) is skipped on rewrite, keeping a pre-wave-26
/// store byte-identical, while a fresh mark writes `engine` (a string), `topics` (an array,
/// possibly empty) and `consult_when` (the consultation's own time). A rating that carries a
/// `consult_id` is keyed by it (the routing score joins by `consult_id`); a pre-wave-26 mark
/// without one is keyed by `n` within its task.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Rating {
    #[serde(default)]
    pub n: i64,
    #[serde(default)]
    pub consult_id: String,
    #[serde(default)]
    pub lineage: String,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub model: String,
    /// (wave 26) the engine that carried the consultation (`codex` | `agy` | `muse`); absent
    /// in a pre-wave-26 mark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    #[serde(default)]
    pub purpose: String,
    /// (wave 26) the consultation's `-Topic` slugs (a fresh mark writes an array, possibly
    /// empty); absent in a pre-wave-26 mark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topics: Option<Vec<Value>>,
    /// (wave 26) the consultation's own time (the ledger entry's `when`); `when` is the time
    /// of the mark. Absent in a pre-wave-26 mark; a tri-state so a present `null` (the entry
    /// had no time) round-trips distinct from an absent key.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_present_string"
    )]
    pub consult_when: Option<Option<String>>,
    /// `yes | partly | no`.
    #[serde(default)]
    pub useful: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub when: String,
    /// (0.6.1, F06-2) The mark's own revision among its consultation's marks: 1 + the highest
    /// `rating_rev` of the same consultation's marks in the store, allocated under the task lock in
    /// the commit that writes the mark (a mark without one counts as 0). Every send of the mark's
    /// rating event carries exactly this value. Absent in a mark rated before 0.6.1 (kept absent
    /// on rewrite); kept as the raw JSON value so any form the plugin wrote round-trips.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating_rev: Option<Value>,
    /// (0.6.1, U3 / F06-1) The judge `{provider, model, source}` resolved AT RATING TIME (classes
    /// only) and saved with the mark - telemetry on or off - so every later send of its event (the
    /// retry, the backfill) carries this judge. Absent in a mark rated before 0.6.1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub judge: Option<Value>,
    /// (R24) Unix seconds of the moment the mark's rating event went into the telemetry spool; a
    /// mark that has it is never sent again (`c3 telemetry --backfill-ratings` sends the others).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telemetry_sent: Option<Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Rating {
    /// `ConvertTo-RatingRev` of this mark's `rating_rev`: a whole number >= 1 (a JSON number or its
    /// digits), else `None` (a mark rated before 0.6.1 has none).
    pub fn rating_rev_value(&self) -> Option<i64> {
        rating_rev_of(self.rating_rev.as_ref())
    }

    /// Whether this mark rates the consultation `(consult_id, n)`: by `consult_id` when both carry
    /// one (case-insensitive), else by `n` (-Rate's replacement rule).
    pub fn rates(&self, consult_id: &str, n: i64) -> bool {
        if !consult_id.is_empty() && !self.consult_id.is_empty() {
            self.consult_id.eq_ignore_ascii_case(consult_id)
        } else {
            self.n == n
        }
    }

    /// `Test-RatingMarkSame`: the same consultation, the same `rating_rev` (none counts as 0) and
    /// the same `when` (the instant; a time that does not parse compares as text).
    pub fn same_mark(&self, other: &Rating) -> bool {
        let same = if !self.consult_id.is_empty() && !other.consult_id.is_empty() {
            self.consult_id.eq_ignore_ascii_case(&other.consult_id)
        } else {
            self.n == other.n
        };
        if !same {
            return false;
        }
        if self.rating_rev_value().unwrap_or(0) != other.rating_rev_value().unwrap_or(0) {
            return false;
        }
        match (
            chrono::DateTime::parse_from_rfc3339(self.when.trim()),
            chrono::DateTime::parse_from_rfc3339(other.when.trim()),
        ) {
            (Ok(a), Ok(b)) => a == b,
            _ => self.when == other.when,
        }
    }
}

/// `ConvertTo-RatingRev`: a whole number >= 1 (a JSON number, or a string of digits), else `None`.
pub fn rating_rev_of(v: Option<&Value>) -> Option<i64> {
    match v? {
        Value::Number(n) => n.as_i64().filter(|r| *r >= 1),
        Value::String(s) if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) => {
            s.parse::<i64>().ok().filter(|r| *r >= 1)
        }
        _ => None,
    }
}

/// `Get-NextRatingRev`: the `rating_rev` of a NEW mark of the consultation `(consult_id, n)` - 1 +
/// the highest among its existing marks in `ratings` (a mark without one counts as 0). Called under
/// the task lock, in the commit that writes the mark.
pub fn next_rating_rev(ratings: &[Rating], consult_id: &str, n: i64) -> i64 {
    ratings
        .iter()
        .filter(|r| r.rates(consult_id, n))
        .filter_map(|r| r.rating_rev_value())
        .max()
        .unwrap_or(0)
        + 1
}

/// Deserialize an optional string so a *present* value (including `null`) becomes `Some(..)`
/// and an *absent* key stays `None` (the [`Rating::consult_when`] tri-state). With
/// `#[serde(default)]`, an absent key never calls this and defaults to `None`.
fn deserialize_present_string<'de, D>(d: D) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Some(Option::<String>::deserialize(d)?))
}

/// Why a status change was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransitionError {
    /// `verified` needs `-Evidence`.
    EvidenceRequired,
    /// `rejected` needs `-Note`.
    NoteRequiredReject,
    /// A reopen (`-> proposed` from a non-`proposed` state) needs `-Note`.
    NoteRequiredReopen,
}

impl std::fmt::Display for TransitionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TransitionError::EvidenceRequired => write!(
                f,
                "verified requires -Evidence (what you ran, not that you believe it)"
            ),
            TransitionError::NoteRequiredReject => write!(f, "rejected requires -Note"),
            TransitionError::NoteRequiredReopen => {
                write!(f, "reopening a finding (-Status proposed) requires -Note")
            }
        }
    }
}

impl std::error::Error for TransitionError {}

/// The status-transition rule (README). Any status may follow any other; the gates are:
/// `verified` requires non-empty `evidence`; `rejected` requires a non-empty `note`; a
/// reopen (`to == proposed` while `from != proposed`) requires a non-empty `note`;
/// `superseded` requires neither. `note`/`evidence` are the trimmed argument values. A
/// tolerant [`FindingStatus::Other`] token is treated as any other target: no gate fires.
pub fn transition(
    from: &FindingStatus,
    to: &FindingStatus,
    note: &str,
    evidence: &str,
) -> Result<(), TransitionError> {
    match to {
        FindingStatus::Verified if evidence.trim().is_empty() => {
            Err(TransitionError::EvidenceRequired)
        }
        FindingStatus::Rejected if note.trim().is_empty() => {
            Err(TransitionError::NoteRequiredReject)
        }
        FindingStatus::Proposed if *from != FindingStatus::Proposed && note.trim().is_empty() => {
            Err(TransitionError::NoteRequiredReopen)
        }
        _ => Ok(()),
    }
}

/// `F<NN>-<k>` for a reply's handoff number `nn` and 1-based finding position `k`.
pub fn finding_id(nn: u32, k: usize) -> String {
    format!("F{nn:02}-{k}")
}

impl FindingsFile {
    /// Parse `findings.json` bytes.
    pub fn read(bytes: &[u8]) -> Result<Self, serde_json::Error> {
        serde_json::from_slice(bytes)
    }

    /// Serialize to the exact on-disk byte stream `Write-JsonFile` would produce.
    pub fn to_bytes(&self) -> Result<Vec<u8>, serde_json::Error> {
        ps_json::to_ps_json_bytes(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use FindingStatus::*;

    #[test]
    fn verified_needs_evidence() {
        assert_eq!(
            transition(&Implemented, &Verified, "", ""),
            Err(TransitionError::EvidenceRequired)
        );
        assert!(transition(&Implemented, &Verified, "", "ran cargo test: 21 passed").is_ok());
    }

    #[test]
    fn rejected_needs_note() {
        assert_eq!(
            transition(&Proposed, &Rejected, "", ""),
            Err(TransitionError::NoteRequiredReject)
        );
        assert!(transition(&Proposed, &Rejected, "not a real bug", "").is_ok());
    }

    #[test]
    fn reopen_needs_note_but_superseded_does_not() {
        assert_eq!(
            transition(&Verified, &Proposed, "", ""),
            Err(TransitionError::NoteRequiredReopen)
        );
        assert!(transition(&Verified, &Proposed, "regressed", "").is_ok());
        // proposed -> proposed is not a reopen.
        assert!(transition(&Proposed, &Proposed, "", "").is_ok());
        // superseded requires neither.
        assert!(transition(&Verified, &Superseded, "", "").is_ok());
    }

    #[test]
    fn set_status_gates_and_appends_history() {
        let mut f = Finding {
            status: Implemented,
            ..Default::default()
        };
        // A gated transition changes nothing.
        assert!(f.set_status(Verified, "", "", "t0", "me").is_err());
        assert_eq!(f.status(), &Implemented);
        assert!(f.history.is_empty());
        // An allowed transition appends exactly one history entry and moves the status.
        f.set_status(Verified, "", "ran cargo test", "t1", "me")
            .unwrap();
        assert_eq!(f.status(), &Verified);
        assert_eq!(f.history.len(), 1);
        assert_eq!(f.history[0].status, Verified);
        assert_eq!(f.history[0].evidence, "ran cargo test");
    }

    #[test]
    fn status_token_is_tolerant() {
        let s = FindingStatus::from_token("archived");
        assert_eq!(s, FindingStatus::Other("archived".into()));
        assert_eq!(s.as_str(), "archived");
        // round-trips as a bare string
        let j = serde_json::to_string(&s).unwrap();
        assert_eq!(j, "\"archived\"");
        let back: FindingStatus = serde_json::from_str(&j).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn fresh_store_has_no_ratings_member() {
        let fresh = r#"{"task_id":"x","findings":[]}"#;
        let f = FindingsFile::read(fresh.as_bytes()).unwrap();
        assert!(f.ratings.is_none());
        let v: Value = serde_json::from_slice(&f.to_bytes().unwrap()).unwrap();
        assert!(
            !v.as_object().unwrap().contains_key("ratings"),
            "a fresh store keeps no ratings member"
        );
    }

    #[test]
    fn unknown_member_is_preserved() {
        let src = r#"{"task_id":"x","findings":[],"future_field":{"a":1}}"#;
        let f = FindingsFile::read(src.as_bytes()).unwrap();
        assert!(f.extra.contains_key("future_field"));
        let v: Value = serde_json::from_slice(&f.to_bytes().unwrap()).unwrap();
        assert_eq!(v["future_field"]["a"], serde_json::json!(1));
    }

    #[test]
    fn old_and_judged_records_round_trip() {
        // an old record: no `judged`, no `by_model` - rewritten unchanged
        let old = r#"{"task_id":"x","findings":[{"id":"F02-1","status":"verified","severity":"major","history":[{"when":"t","status":"verified","by":"coordinator","note":"","evidence":"ran it","base_commit":"","tree_sha256":""}]}]}"#;
        let f = FindingsFile::read(old.as_bytes()).unwrap();
        assert!(f.findings[0].judged.is_none());
        assert!(f.findings[0].history[0].by_model.is_none());
        let back: Value = serde_json::from_slice(&f.to_bytes().unwrap()).unwrap();
        assert!(back["findings"][0].get("judged").is_none());
        assert!(back["findings"][0]["history"][0].get("by_model").is_none());
        // a judged record keeps its members, unknown ones inside them too
        let new = r#"{"task_id":"x","findings":[{"id":"F02-1","status":"verified","severity":"major","history":[{"when":"t","status":"verified","by":"coordinator","note":"severity judged: major","evidence":"ran it","base_commit":"","tree_sha256":"","by_model":"m","severity":"major"}],"judged":{"severity":"major","evidence":"ran it","when":"t","by_model":"m","base_commit":"","tree_sha256":"","later":1}}]}"#;
        let f = FindingsFile::read(new.as_bytes()).unwrap();
        assert_eq!(f.findings[0].judged.as_ref().unwrap().severity, "major");
        assert!(f.findings[0].judged_major());
        assert!(f.findings[0].history[0].is_severity_judgment());
        let back: Value = serde_json::from_slice(&f.to_bytes().unwrap()).unwrap();
        assert_eq!(back["findings"][0]["judged"]["later"], serde_json::json!(1));
        assert_eq!(back["findings"][0]["history"][0]["by_model"], "m");
        assert_eq!(back["findings"][0]["history"][0]["severity"], "major");
    }

    fn judged(severity: &str) -> Judged {
        Judged {
            severity: severity.into(),
            evidence: "ran the test".into(),
            when: "t".into(),
            by_model: "m".into(),
            ..Default::default()
        }
    }

    fn reject(f: &mut Finding, evidence: &str) {
        f.set_status(FindingStatus::Rejected, "no", evidence, "t", "coordinator")
            .unwrap();
        f.history.last_mut().unwrap().by_model = Some("m".into());
    }

    // F03-1: a rejection takes the judged severity off; the reopened finding has none
    #[test]
    fn a_rejection_takes_the_judgment_off() {
        let mut f = Finding {
            id: "F02-1".into(),
            severity: "blocker".into(),
            ..Default::default()
        };
        f.judge_severity(judged("blocker"), "", "coordinator");
        reject(&mut f, "ran it");
        assert!(f.judged.is_none());
        assert_eq!(f.history[0].severity.as_deref(), Some("blocker"));
        f.set_status(
            FindingStatus::Proposed,
            "open again",
            "",
            "t",
            "coordinator",
        )
        .unwrap();
        assert!(f.judged.is_none());
        assert!(!f.judged_major());
        assert!(f.refutation().is_none());
        // another status keeps it
        let mut g = Finding::default();
        g.judge_severity(judged("major"), "", "coordinator");
        g.set_status(FindingStatus::Verified, "", "ran it", "t", "coordinator")
            .unwrap();
        assert!(g.judged_major());
    }

    // F03-3: a later rejection without evidence does not hide an earlier one with evidence; a
    // reopening ends both
    #[test]
    fn a_rejection_counts_until_the_finding_is_reopened() {
        let mut f = Finding::default();
        reject(&mut f, "ran it: no crash");
        reject(&mut f, "");
        assert_eq!(f.rejections().count(), 2);
        assert_eq!(f.refutation().unwrap().evidence, "ran it: no crash");
        f.set_status(
            FindingStatus::Proposed,
            "open again",
            "",
            "t",
            "coordinator",
        )
        .unwrap();
        assert!(f.refutation().is_none());
        reject(&mut f, "");
        assert_eq!(f.rejections().count(), 1);
        assert!(f.refutation().is_none());
        // verified in between takes the first rejection back as well
        let mut f = Finding::default();
        reject(&mut f, "ran it: no crash");
        f.set_status(
            FindingStatus::Verified,
            "",
            "it crashes",
            "t",
            "coordinator",
        )
        .unwrap();
        reject(&mut f, "");
        assert!(f.refutation().is_none());
        // a rejection without by_model (made before the arena) does not count
        let mut g = Finding::default();
        g.set_status(FindingStatus::Rejected, "no", "ran it", "t", "coordinator")
            .unwrap();
        assert!(g.refutation().is_none());
    }

    // F02-5 = F03-4: a judgment is known by its `severity` member, not by the note
    #[test]
    fn a_note_with_the_prefix_is_no_judgment() {
        let mut f = Finding::default();
        f.set_status(
            FindingStatus::Rejected,
            "severity judged: it is not real",
            "ran it",
            "t",
            "coordinator",
        )
        .unwrap();
        f.history[0].by_model = Some("m".into());
        assert!(!f.history[0].is_severity_judgment());
        assert!(f.refutation().is_some());
        // a judgment on a rejected finding is not a rejection
        f.judge_severity(judged("minor"), "", "coordinator");
        assert!(f.history[1].is_severity_judgment());
        assert_eq!(f.rejections().count(), 1);
    }

    // F03-2: the judgment of a linked duplicate moves to its canonical finding
    #[test]
    fn a_judgment_moves_to_the_canonical_finding() {
        let mut dup = Finding {
            id: "F03-1".into(),
            ..Default::default()
        };
        let mut canon = Finding {
            id: "F02-1".into(),
            ..Default::default()
        };
        dup.judge_severity(judged("major"), "", "coordinator");
        let j = dup
            .hand_over_judged("F02-1", true, "t2", "coordinator", Some("n".into()))
            .unwrap();
        canon.take_over_judged(j, "F03-1", "t2", "coordinator");
        assert!(dup.judged.is_none());
        assert_eq!(dup.history[1].severity.as_deref(), Some("none"));
        assert_eq!(
            dup.history[1].note,
            "severity judged: none - moved to F02-1"
        );
        let cj = canon.judged.as_ref().unwrap();
        assert_eq!(
            (
                cj.severity.as_str(),
                cj.evidence.as_str(),
                cj.by_model.as_str()
            ),
            ("major", "ran the test", "m")
        );
        assert_eq!(
            canon.history[0].note,
            "severity judged: major - moved from F03-1"
        );
        assert_eq!(canon.history[0].by_model.as_deref(), Some("m"));
        assert!(dup
            .hand_over_judged("F02-1", false, "t", "c", None)
            .is_none());
    }

    #[test]
    fn canonical_follows_same_as_to_the_end() {
        let mk = |id: &str, same: Option<&str>| Finding {
            id: id.into(),
            same_as: same.map(str::to_string),
            ..Default::default()
        };
        let list = vec![
            mk("F02-1", None),
            mk("F03-1", Some("F02-1")),
            mk("F04-1", Some("f03-1")),
            mk("F05-1", Some("F09-9")),
            mk("F06-2", Some("F06-1")),
            mk("F06-1", Some("F06-2")),
            mk("F08-1", Some("F06-2")),
            mk("F09-3", Some("F09-1")),
            mk("F09-1", Some("F09-2")),
            mk("F09-2", Some("F09-3")),
        ];
        assert_eq!(canonical_of(&list, "F04-1").unwrap().id, "F02-1");
        assert_eq!(canonical_of(&list, "F05-1").unwrap().id, "F05-1");
        // F02-3: every member of a stored cycle, and a chain into it, ends at its smallest id
        for id in ["F06-1", "F06-2", "F08-1"] {
            assert_eq!(canonical_of(&list, id).unwrap().id, "F06-1", "{id}");
        }
        for id in ["F09-1", "F09-2", "F09-3"] {
            assert_eq!(canonical_of(&list, id).unwrap().id, "F09-1", "{id}");
        }
        assert!(canonical_of(&list, "F07-1").is_none());
    }

    fn by(model: &str) -> Judged {
        Judged {
            when: "t".into(),
            by_model: model.into(),
            ..Default::default()
        }
    }

    // (R21, votes-b.md section 1 "stage-1 result") The replay is what the mutators do: every
    // mutator's effect on status, judged severity and link comes back from the history alone.
    #[test]
    fn the_replay_is_what_the_mutators_did() {
        let mut f = Finding {
            id: "F02-1".into(),
            severity: "minor".into(),
            ..Default::default()
        };
        let check = |f: &Finding| {
            let r = f.replay();
            assert_eq!(&r.status, f.status(), "{:?}", f.history);
            assert_eq!(r.judged, f.judged, "{:?}", f.history);
            assert_eq!(r.same_as, f.same_as, "{:?}", f.history);
        };
        check(&f);
        f.set_status(Proposed, "", "", "t", "codex-consult")
            .unwrap();
        check(&f);
        f.judge_severity(judged("major"), "", "coordinator");
        check(&f);
        f.link(Some("F01-1".into()), "", "coordinator", by("m"));
        check(&f);
        f.set_status(Verified, "", "ran it", "t", "coordinator")
            .unwrap();
        check(&f);
        f.take_back_judged("wrong", "coordinator", by("m"));
        check(&f);
        f.judge_severity(judged("blocker"), "", "coordinator");
        reject(&mut f, "ran it");
        check(&f);
        assert!(f.judged.is_none());
        f.link(None, "", "coordinator", by("m"));
        check(&f);
        f.set_status(Proposed, "open again", "", "t", "coordinator")
            .unwrap();
        f.judge_severity(judged("major"), "", "coordinator");
        let j = f
            .hand_over_judged("F09-1", true, "t", "coordinator", Some("m".into()))
            .unwrap();
        check(&f);
        f.take_over_judged(j, "F09-1", "t", "coordinator");
        check(&f);
        // the link cut later is still named: the evidence follows it
        assert_eq!(f.links_named().collect::<Vec<_>>(), ["F01-1"]);
    }

    // (R21) Where the stored members say otherwise, the history wins: a status, a judgment and a
    // link without their events count for nothing, and an empty history is a proposed finding.
    #[test]
    fn the_history_wins_over_the_stored_members() {
        let f: Finding = serde_json::from_value(serde_json::json!({
            "id": "F02-1", "status": "verified", "severity": "major", "same_as": "F01-1",
            "judged": {"severity": "major", "evidence": "x", "when": "t", "by_model": "m"},
            "history": [{"when": "t", "status": "proposed", "by": "codex-consult", "by_model": ""}]
        }))
        .unwrap();
        let r = f.replay();
        assert_eq!(r.status, Proposed);
        assert_eq!((r.judged, r.same_as), (None, None));
        assert_eq!(f.links_named().count(), 0);
        let g = f.replayed();
        assert_eq!(g.status(), &Proposed);
        assert!(g.judged.is_none() && g.same_as.is_none());
        assert_eq!(g.severity, "major");
        let empty = Finding {
            status: Rejected,
            same_as: Some("F01-1".into()),
            judged: Some(judged("major")),
            ..Default::default()
        };
        assert_eq!(
            empty.replay(),
            Replay {
                status: Proposed,
                judged: None,
                same_as: None
            }
        );
        // a cut spelled otherwise, a blank link: no link; the word `none` takes a judgment back
        let h: Finding = serde_json::from_value(serde_json::json!({
            "id": "F03-1",
            "history": [
                {"when": "t", "status": "proposed", "by": "coordinator", "same_as": "F01-1"},
                {"when": "t", "status": "proposed", "by": "coordinator", "severity": "major"},
                {"when": "t", "status": "proposed", "by": "coordinator", "same_as": " NONE "},
                {"when": "t", "status": "proposed", "by": "coordinator", "same_as": "F02-2"},
                {"when": "t", "status": "proposed", "by": "coordinator", "same_as": "  "},
                {"when": "t", "status": "proposed", "by": "coordinator", "severity": "None"}
            ]
        }))
        .unwrap();
        let r = h.replay();
        assert_eq!((r.same_as, r.judged), (None, None));
        assert_eq!(h.links_named().collect::<Vec<_>>(), ["F01-1", "F02-2"]);
    }

    #[test]
    fn id_format() {
        assert_eq!(finding_id(2, 1), "F02-1");
        assert_eq!(finding_id(15, 4), "F15-4");
        assert_eq!(finding_id(100, 3), "F100-3");
    }
}

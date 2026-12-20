//! One task's records read into cases (section 1, section 7, section 8; K9-K11).
//!
//! For EVERY group of eligible replies of a task - a case as stage 1 groups them, also one stage 1
//! does not list (`ledger-e8-left-out` is contested with one player) - [`read_task`] gives the
//! predicates of section 1 (mine, whole, contested, decided), the evidence with its canonical
//! texts and tokens, the stage-1 result and the sent outcome; [`snapshot`] gives the message C2
//! queues, or why there is none. Stage 1's order (E2) and replay (R21) are `c3_core::arena`'s
//! own, shared with the local table.
//!
//! A player's name (E9, R5, R22) comes from the build's own tables, which enter as DATA
//! ([`Tables`]): the closed lists of the build, with no published or downloaded list of models -
//! the function [`name`] is `reviewer_class` of `crates/c3` on an EMPTY published set, the
//! reviewer's model replaced by section 8's `model`.

use std::collections::BTreeSet;

use c3_core::arena::{
    case_groups, case_vote, content_digest, player_key, task_cases, used_finding_indexes, Case,
    Identity, ReplyRecord,
};
use c3_core::findings::FindingsFile;
use c3_core::ledger::LedgerEntry;
use c3_votes::{CaseId, CaseMessage, Limits, Model, Outcome, PayloadError, Player, Token};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::canon;
use crate::words::Key;

// ------------------------------------------------------------------------------------ tables

/// One row of the build's vendor table (`crates/c3/src/telemetry/classes.rs`, `Vendor`): the
/// class, the endpoint hosts that belong to it (the host equals one or ends with `.` + one), the
/// engine whose runs belong to it, the Codex built-in provider it stands for, and its CLOSED list
/// of model names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VendorRow<'a> {
    /// The class (`openai`, `zai`, ...).
    pub class: &'a str,
    /// The endpoint hosts of the class.
    pub hosts: &'a [&'a str],
    /// The engine whose runs belong to the class (`""`: none).
    pub engine: &'a str,
    /// The Codex built-in provider the class stands for (`""`: none).
    pub builtin: &'a str,
    /// The closed list of model names, as the table spells them.
    pub models: &'a [&'a str],
}

/// The build's own tables (E9: "the token the build's own tables give for the reply's ledger entry
/// with that model (`reviewer_class`; a published or downloaded list of models takes no part)").
/// They belong to the rules number (ruling R19: [`Tables::digest`] is what a test pins to
/// [`crate::RULES`]). The edge passes the build's constants; the tests pass a copy.
#[derive(Clone, Copy, Debug)]
pub struct Tables<'a> {
    /// The engines an event may name; any other engine is `other` (no vendor).
    pub engines: &'a [&'a str],
    /// The vendor table, in its order.
    pub vendors: &'a [VendorRow<'a>],
    /// The OpenRouter row (a host, no list: its token is `<slug>/<listed model>`).
    pub openrouter: VendorRow<'a>,
    /// OpenRouter's vendor slugs and the class whose closed list the model part is checked against.
    pub openrouter_vendors: &'a [(&'a str, &'a str)],
}

impl Tables<'_> {
    /// A digest of the tables (hex SHA-256 over every member with its length before it, rows in
    /// order): the value a test pins to [`crate::RULES`] (ruling R19), so that a change of a list
    /// fails until the rules number moves.
    pub fn digest(&self) -> String {
        let mut h = Sha256::new();
        let mut put = |s: &str| {
            h.update((s.len() as u64).to_be_bytes());
            h.update(s.as_bytes());
        };
        put("c3-arena-tables-v1");
        put(&self.engines.len().to_string());
        self.engines.iter().for_each(|e| put(e));
        let rows = self.vendors.iter().chain(std::iter::once(&self.openrouter));
        put(&(self.vendors.len() + 1).to_string());
        for v in rows {
            put(v.class);
            put(&v.hosts.len().to_string());
            v.hosts.iter().for_each(|x| put(x));
            put(v.engine);
            put(v.builtin);
            put(&v.models.len().to_string());
            v.models.iter().for_each(|x| put(x));
        }
        put(&self.openrouter_vendors.len().to_string());
        for (slug, class) in self.openrouter_vendors {
            put(slug);
            put(class);
        }
        c3_votes::hex::encode(&h.finalize())
    }

    fn vendor_of_class(&self, class: &str) -> Option<&VendorRow<'_>> {
        self.vendors
            .iter()
            .find(|v| v.class == class)
            .or_else(|| (class == self.openrouter.class).then_some(&self.openrouter))
    }

    fn vendor_of_engine(&self, engine: &str) -> Option<&VendorRow<'_>> {
        if engine.is_empty() || engine == "codex" {
            return None;
        }
        self.vendors
            .iter()
            .find(|v| !v.engine.is_empty() && v.engine == engine)
    }

    fn vendor_by_host(&self, base_url: &str) -> Option<&VendorRow<'_>> {
        let host = c3_core::config::agreed_host(base_url)?;
        let host = host.trim_end_matches('.');
        if host.is_empty() || host.starts_with('[') {
            return None;
        }
        self.vendors
            .iter()
            .chain(std::iter::once(&self.openrouter))
            .find(|v| {
                v.hosts
                    .iter()
                    .any(|h| host == *h || host.ends_with(&format!(".{h}")))
            })
    }

    /// `vendor_of_reviewer`: the class of `provider_config.base_url`'s host when it names one,
    /// else the engine's row, else (codex) the built-in provider's row; `None` otherwise.
    fn vendor_of_reviewer(&self, engine: &str, provider_config: &Value) -> Option<&VendorRow<'_>> {
        let engine = if engine.is_empty() { "codex" } else { engine };
        let base_url = provider_config
            .get("base_url")
            .and_then(Value::as_str)
            .unwrap_or("");
        if !base_url.is_empty() {
            return self.vendor_by_host(base_url);
        }
        if engine != "codex" {
            return self.vendor_of_engine(engine);
        }
        let builtin = provider_config
            .get("builtin")
            .and_then(Value::as_str)
            .unwrap_or("");
        if builtin.is_empty() {
            return None;
        }
        self.vendors
            .iter()
            .find(|v| !v.builtin.is_empty() && v.builtin == builtin)
    }

    /// `model_token_with` on an empty published set: the entry of the vendor's closed list the model
    /// equals after lower-casing both (a trailing `[1m]` stripped), as the table spells it; a
    /// Claude id with dots as the table's dash id; `other` outside the list or without a vendor;
    /// `unknown` without a model.
    fn model_token(&self, vendor: Option<&VendorRow<'_>>, model: &str) -> String {
        let m = model.trim().to_lowercase();
        if m.is_empty() {
            return "unknown".to_string();
        }
        let Some(v) = vendor else {
            return "other".to_string();
        };
        if v.class == self.openrouter.class {
            return self.openrouter_token(&m);
        }
        let m = strip_1m(&m);
        if let Some(known) = v.models.iter().find(|k| k.to_lowercase() == m) {
            return known.to_string();
        }
        if v.class == "anthropic" {
            if let Some(dashed) = claude_dash_form(m) {
                if let Some(known) = v.models.iter().find(|k| k.to_lowercase() == dashed) {
                    return known.to_string();
                }
            }
        }
        "other".to_string()
    }

    fn openrouter_token(&self, model: &str) -> String {
        let m = model.trim().to_lowercase();
        if m.is_empty() {
            return "unknown".to_string();
        }
        let m = strip_1m(&m);
        let Some((slug, rest)) = m.split_once('/') else {
            return "other".to_string();
        };
        let Some((slug, class)) = self.openrouter_vendors.iter().find(|(s, _)| *s == slug) else {
            return "other".to_string();
        };
        match self.model_token(self.vendor_of_class(class), rest).as_str() {
            "other" | "unknown" => "other".to_string(),
            listed => format!("{slug}/{listed}"),
        }
    }

    /// `reviewer_class(entry).2`: the model token of a ledger entry.
    pub fn reviewer_token(&self, entry: &LedgerEntry) -> String {
        let rev = &entry.reviewer;
        let engine = if rev.engine.trim().is_empty() {
            "codex"
        } else {
            rev.engine.trim()
        };
        let vendor = if self.engines.contains(&engine) {
            self.vendor_of_reviewer(engine, &rev.provider_config)
        } else {
            None
        };
        let model_raw = if rev.model.trim().is_empty() {
            entry.model.as_str()
        } else {
            rev.model.as_str()
        };
        self.model_token(vendor, model_raw)
    }
}

/// A model without its trailing `[1m]`, any case.
fn strip_1m(m: &str) -> &str {
    let n = m.len();
    if n >= 4 && m.is_char_boundary(n - 4) && m[n - 4..].eq_ignore_ascii_case("[1m]") {
        &m[..n - 4]
    } else {
        m
    }
}

/// A Claude id with dots in its version in the claude engine's dash form, when it differs and is
/// of the published Claude shape (`crates/c3`'s `claude_dash_form`).
fn claude_dash_form(model: &str) -> Option<String> {
    let rest = model.strip_prefix("claude-")?;
    let (family, version) = rest.split_once('-')?;
    let dashed = format!("claude-{family}-{}", version.replace('.', "-"));
    (dashed != model && c3_core::claude::is_published_claude_shape(&dashed)).then_some(dashed)
}

// ------------------------------------------------------------------------------------- names

/// The build's name function (E9): the token it gives for a reply's ledger entry with `model`
/// (section 8's) in the place of `reviewer.model` (ruling R5); `None` when what it reads does not
/// read. [`Tables`] is the build's; a test may substitute another (the `name_table` of
/// `ledger2.json`, ruling R22).
pub trait NameSource {
    /// The token for `entry` with `model` as its reviewer's model.
    fn token(&self, entry: &Value, model: &str) -> Option<String>;
}

/// The tables read the entry's `reviewer` only (its engine, its provider's configuration; its model
/// is section 8's, R5), so a member they do not read - a `consult_id`, an `n` or a `purpose` of an
/// unexpected type - takes no name away (E9: "every player has a name: the token the build's own
/// tables give"). A `reviewer` that is no object has no members (R20, made exact); one whose
/// members do not read as the ledger's types gives no token - no name, the empty outcome.
impl NameSource for Tables<'_> {
    fn token(&self, entry: &Value, model: &str) -> Option<String> {
        let mut only = serde_json::Map::new();
        if let Some(r @ Value::Object(_)) = entry.get("reviewer") {
            only.insert("reviewer".into(), r.clone());
        }
        let mut e = serde_json::from_value::<LedgerEntry>(Value::Object(only)).ok()?;
        e.reviewer.model = model.to_string();
        Some(self.reviewer_token(&e))
    }
}

/// A player's name (E9, R5, R22): what the build's tables make of a reply's ledger entry with
/// section 8's `model` in the place of `reviewer.model`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Name {
    /// A listed model: the table's token and its name on the wire, `player_key(token)`.
    Listed {
        /// The token of the tables (`glm-5.4`).
        token: String,
        /// `player_key(token)` (`glm-5-4`), which matches the pattern of section 7.
        m: Model,
    },
    /// `other`: outside the closed lists, or an engine or vendor the tables do not know.
    Other,
    /// `unknown`: no model.
    Unknown,
    /// An alias (`claude::is_alias`, ruling R6): the model behind it is not recorded.
    Alias(String),
    /// A token whose `player_key` does not match `^[a-z0-9][a-z0-9-]{1,63}$`.
    NotAKey(String),
    /// The entry does not read as a ledger entry: the build's function gives no token.
    Unread,
}

impl Name {
    /// The token the tables gave (`other`, `unknown` included); `None` when the entry did not read.
    pub fn token(&self) -> Option<&str> {
        match self {
            Name::Listed { token, .. } | Name::Alias(token) | Name::NotAKey(token) => Some(token),
            Name::Other => Some("other"),
            Name::Unknown => Some("unknown"),
            Name::Unread => None,
        }
    }

    /// The name on the wire, when it is one (E9).
    pub fn model(&self) -> Option<&Model> {
        match self {
            Name::Listed { m, .. } => Some(m),
            _ => None,
        }
    }
}

/// The name of a reply (E9): the token `names` gives for the ledger entry `entry` with `model`
/// (section 8's: the resolved one first, ruling R5) in the place of `reviewer.model`; a name only
/// when it is not `other`, not `unknown`, not an alias (ruling R6) and its `player_key` (ruling R22)
/// matches section 7's pattern.
pub fn name(entry: &Value, model: &str, names: &dyn NameSource) -> Name {
    let Some(token) = names.token(entry, model) else {
        return Name::Unread;
    };
    match token.as_str() {
        "other" => Name::Other,
        "unknown" => Name::Unknown,
        t if c3_core::claude::is_alias(t) => Name::Alias(token),
        t => match Model::new(&player_key(t)) {
            Ok(m) => Name::Listed { token, m },
            Err(_) => Name::NotAKey(token),
        },
    }
}

// ------------------------------------------------------------------------------------- cases

/// A reply of a case's evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvidenceReply {
    /// `consult_id`, as section 8 reads it.
    pub consult_id: String,
    /// Section 8's `model`.
    pub model: String,
    /// Its `arena` is the key's mark (ruling R6).
    pub marked: bool,
    /// The canonical text.
    pub text: Vec<u8>,
    /// Its token.
    pub token: Token,
    /// Its index among the task's `codex.consults`.
    pub index: usize,
}

/// An event of a finding of a case's evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvidenceEvent {
    /// The number of earlier events of the finding with the same members.
    pub k: usize,
    /// The canonical text.
    pub text: Vec<u8>,
    /// Its token.
    pub token: Token,
}

/// A finding of a case's evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvidenceFinding {
    /// `id`, as section 8 reads it.
    pub id: String,
    /// The canonical text.
    pub text: Vec<u8>,
    /// Its token.
    pub token: Token,
    /// Its events, in history order.
    pub events: Vec<EvidenceEvent>,
}

/// Why a sent outcome is the empty one (section 1, "sent outcome"; G1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Empty {
    /// (E5) The case is not whole under the key.
    NotWhole,
    /// `case_vote` gives no vote: stage 1 lists no case for the group, or the case has no duel.
    NoVote,
    /// (E9) A player has no name: the reply that counts for it, and what its name is.
    NoName {
        /// The reply's `consult_id`.
        consult_id: String,
        /// Its name.
        name: Name,
    },
    /// (R22) Two players' names coincide.
    SameName(String),
    /// The vote does not make an outcome of section 7 (by construction it does; kept so that
    /// it is checked, not assumed).
    Refused(PayloadError),
}

/// One group of eligible replies of a task, read under one key (section 1).
#[derive(Clone, Debug)]
pub struct CaseRead {
    /// The case digest (section 8).
    pub digest: String,
    /// `C`.
    pub case: CaseId,
    /// The rules number the snapshot is made under.
    pub rules: u64,
    /// The replies, in the order (`n`, `consult_id`) (E2).
    pub replies: Vec<EvidenceReply>,
    /// The findings the case uses, sorted by id (section 1, "evidence").
    pub findings: Vec<EvidenceFinding>,
    /// At least one reply carries the key's mark.
    pub mine: bool,
    /// Every reply does.
    pub whole: bool,
    /// (E8) At least two different player keys among the replies, before anyone is left out.
    pub contested: bool,
    /// The evidence holds an event the coordinator wrote.
    pub decided: bool,
    /// The distinct player keys of the replies, sorted (E8).
    pub player_keys: Vec<String>,
    /// The case stage 1 lists for the group (`task_cases`), if it lists one.
    pub stage1: Option<Case>,
    /// The name of every reply, in the order of [`CaseRead::replies`] (E9).
    pub names: Vec<Name>,
    /// Every token of the evidence.
    pub seen: BTreeSet<Token>,
    /// The sent outcome.
    pub outcome: Outcome,
    /// Why the sent outcome is empty; `None` when it has players.
    pub empty: Option<Empty>,
}

/// What C2 makes of a case (section 1, "snapshot"; row C2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Snapshot {
    /// No reply carries the key's mark.
    NotMine,
    /// One player key only (E8).
    NotContested,
    /// No event of the evidence was written by the coordinator.
    NotDecided,
    /// The message: form 1, or the `over` form past a limit of section 7.
    Message(CaseMessage),
    /// No message can be made (a rules number of 0): nothing is queued.
    Refused(PayloadError),
}

/// The records of a task do not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordsError {
    /// `findings.json` does not read as a findings file; `c3 arena` leaves such a task out, and so
    /// does C2 (one reading for the table and the votes, K11).
    FindingsUnread,
}

/// Read one task's records into cases under `key`: every group of eligible replies of
/// `sessions.codex.consults` (stage 1's `case_groups`), each with its predicates, evidence,
/// tokens, names and sent outcome. `task` is the task folder's name as the directory entry spells
/// it; `sessions` and `findings` are the two files as JSON (a byte-order mark removed; `findings`
/// is `Null` when there is no file); `identity` is stage 1's identity of models (in `crates/c3`,
/// `LocalIdentity`). Groups come in the order of their content key.
pub fn read_task(
    task: &str,
    sessions: &Value,
    findings: &Value,
    key: &Key,
    rules: u64,
    names: &dyn NameSource,
    identity: &dyn Identity,
) -> Result<Vec<CaseRead>, RecordsError> {
    let consults: Vec<&Value> = match sessions.get("codex").and_then(|c| c.get("consults")) {
        Some(Value::Array(a)) => a.iter().collect(),
        _ => Vec::new(),
    };
    let typed: Vec<c3_core::findings::Finding> = match findings {
        Value::Null => Vec::new(),
        v => {
            serde_json::from_value::<FindingsFile>(v.clone())
                .map_err(|_| RecordsError::FindingsUnread)?
                .findings
        }
    };
    let raw_findings: Vec<&Value> = match findings.get("findings") {
        Some(Value::Array(a)) => a.iter().collect(),
        _ => Vec::new(),
    };
    let records: Vec<ReplyRecord> = consults
        .iter()
        .map(|v| ReplyRecord::from_value(v))
        .collect();
    let stage1 = task_cases(task, &records, &typed, identity);
    let mut out = Vec::new();
    for (stage1_key, indexes) in case_groups(&records) {
        // R34: one key, one digest - the digest is that of the key stage 1 grouped by.
        let digest = content_digest(task, &stage1_key);
        let group: Vec<&ReplyRecord> = indexes.iter().map(|&i| &records[i]).collect();
        let replies: Vec<EvidenceReply> = indexes
            .iter()
            .map(|&i| {
                let entry = consults[i];
                let consult_id = canon::text(entry.get("consult_id"));
                let mark = key.mark(&consult_id);
                let text = canon::reply_text(entry, &mark);
                EvidenceReply {
                    model: canon::model(entry),
                    marked: canon::marked(entry, &mark),
                    token: key.token(&digest, &text),
                    consult_id,
                    text,
                    index: i,
                }
            })
            .collect();
        let used: Vec<&Value> = used_finding_indexes(&group, &typed)
            .into_iter()
            .filter_map(|i| raw_findings.get(i).copied())
            .collect();
        let mut findings: Vec<EvidenceFinding> = used
            .iter()
            .map(|f| {
                let text = canon::finding_text(f);
                EvidenceFinding {
                    id: canon::text(f.get("id")),
                    token: key.token(&digest, &text),
                    text,
                    events: canon::event_texts(f)
                        .into_iter()
                        .map(|(k, text)| EvidenceEvent {
                            k,
                            token: key.token(&digest, &text),
                            text,
                        })
                        .collect(),
                }
            })
            .collect();
        findings.sort_by(|a, b| a.id.cmp(&b.id));
        let decided = used
            .iter()
            .filter_map(|f| f.get("history").and_then(Value::as_array))
            .flatten()
            .any(canon::by_coordinator);
        let player_keys: BTreeSet<String> = replies
            .iter()
            .map(|r| player_key(&r.model))
            .filter(|k| !k.is_empty())
            .collect();
        let seen: BTreeSet<Token> = replies
            .iter()
            .map(|r| r.token)
            .chain(findings.iter().map(|f| f.token))
            .chain(
                findings
                    .iter()
                    .flat_map(|f| f.events.iter().map(|e| e.token)),
            )
            .collect();
        let reply_names: Vec<Name> = replies
            .iter()
            .map(|r| name(consults[r.index], &r.model, names))
            .collect();
        let mine = replies.iter().any(|r| r.marked);
        let whole = !replies.is_empty() && replies.iter().all(|r| r.marked);
        // the vote is stage 1's case of this group (R25), found by the digest (R34: the same one)
        let case_stage1 = stage1.cases.iter().find(|c| c.digest == digest).cloned();
        let (outcome, empty) = sent_outcome(whole, case_stage1.as_ref(), &replies, &reply_names);
        out.push(CaseRead {
            case: key.case_id(&digest),
            digest,
            rules,
            mine,
            whole,
            contested: player_keys.len() >= 2,
            decided,
            player_keys: player_keys.into_iter().collect(),
            stage1: case_stage1,
            names: reply_names,
            seen,
            outcome,
            empty,
            replies,
            findings,
        });
    }
    Ok(out)
}

/// The sent outcome of a group (section 1): `case_vote` with each player named by its key, only
/// when the case is whole (E5), `case_vote` gives a vote, every player has a name (E9) and no two
/// names coincide (R22); otherwise the empty one, and why.
fn sent_outcome(
    whole: bool,
    case: Option<&Case>,
    replies: &[EvidenceReply],
    names: &[Name],
) -> (Outcome, Option<Empty>) {
    if !whole {
        return (Outcome::EMPTY, Some(Empty::NotWhole));
    }
    let Some(vote) = case.and_then(case_vote) else {
        return (Outcome::EMPTY, Some(Empty::NoVote));
    };
    let mut players = Vec::new();
    let mut taken: BTreeSet<String> = BTreeSet::new();
    for p in &vote.players {
        let Some(at) = replies.iter().position(|r| r.index == p.reply) else {
            return (Outcome::EMPTY, Some(Empty::NoVote));
        };
        let name = names.get(at).cloned().unwrap_or(Name::Unread);
        let Some(m) = name.model() else {
            let consult_id = replies[at].consult_id.clone();
            return (Outcome::EMPTY, Some(Empty::NoName { consult_id, name }));
        };
        if !taken.insert(m.as_str().to_string()) {
            return (
                Outcome::EMPTY,
                Some(Empty::SameName(m.as_str().to_string())),
            );
        }
        match Player::new(
            m.as_str(),
            p.proven.clone(),
            p.lost.clone(),
            p.lower.clone(),
        ) {
            Ok(pl) => players.push(pl),
            Err(e) => return (Outcome::EMPTY, Some(Empty::Refused(e))),
        }
    }
    match Outcome::new(vote.units, players) {
        Ok(o) if o.has_players() => (o, None),
        Ok(_) => (Outcome::EMPTY, Some(Empty::NoVote)),
        Err(e) => (Outcome::EMPTY, Some(Empty::Refused(e))),
    }
}

/// The snapshot of a case (section 1, row C2): only for a case that is mine, contested and decided
/// (asked in that order), the case form of section 7 with `C`, the tokens of the evidence and the
/// sent outcome, or the `over` form when that form would break a size limit of section 7.
pub fn snapshot(case: &CaseRead) -> Snapshot {
    if !case.mine {
        return Snapshot::NotMine;
    }
    if !case.contested {
        return Snapshot::NotContested;
    }
    if !case.decided {
        return Snapshot::NotDecided;
    }
    match CaseMessage::snapshot(
        case.case,
        case.rules,
        case.seen.clone(),
        case.outcome.clone(),
        &Limits::V2,
    ) {
        Ok(m) => Snapshot::Message(m),
        Err(e) => Snapshot::Refused(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dash_form_and_strip() {
        assert_eq!(
            claude_dash_form("claude-opus-4.7").as_deref(),
            Some("claude-opus-4-7")
        );
        assert_eq!(claude_dash_form("claude-opus-4-7"), None);
        assert_eq!(strip_1m("opus[1M]"), "opus");
    }
}

//! What a task folder says for the votes: every group of replies read, as a counted case with its
//! outcome, a case that waits (and why), or a group that counts nothing.
//!
//! Only a consultation whose entry says that it ran with telemetry on enters a vote: every other
//! reply (telemetry off, an older C3 that did not write its switch) is left out before the cases are
//! made. A model leaves the machine only as the player key of the token [`reviewer_class`] gives for
//! its ledger entry (the closed lists, or the published set): a model outside them (`other`,
//! `unknown`), or a Claude alias whose model is not recorded, makes the whole case wait.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use c3_core::arena::{self, ReplyRecord};
use c3_core::ledger::LedgerEntry;

use super::plan::{Kind, ReadCase};
use super::state::{Known, Outcome, Player};
use crate::arena::{player_key, LocalIdentity, TaskRecords};
use crate::telemetry::classes::reviewer_class;

/// Decided problems of one case, and players of one case, the hub takes; the largest request.
const MAX_UNITS: u32 = 200;
const MAX_PLAYERS: usize = 32;
const MAX_BODY: usize = 16 * 1024;

/// An arena player key the hub takes: `^[a-z0-9][a-z0-9-]{1,63}$`.
pub fn valid_player_key(s: &str) -> bool {
    let b = s.as_bytes();
    (2..=64).contains(&b.len())
        && matches!(b[0], b'a'..=b'z' | b'0'..=b'9')
        && b.iter()
            .all(|c| matches!(c, b'a'..=b'z' | b'0'..=b'9' | b'-'))
}

/// The hub's name of the model that ran a consultation (`model`, its ledger entry `consult`): the
/// player key of the token [`reviewer_class`] gives for the entry with that model; `Err(why the case
/// waits)` otherwise.
pub fn player_m(consult: &Value, model: &str) -> Result<String, String> {
    if c3_core::claude::is_alias(model) {
        return Err(format!(
            "the model behind the alias `{}` is not recorded",
            c3_core::claude::model_base(model)
        ));
    }
    let mut entry: LedgerEntry = serde_json::from_value(consult.clone())
        .map_err(|_| "a ledger entry of it does not read".to_string())?;
    entry.reviewer.model = model.to_string();
    let (_, _, token) = reviewer_class(&entry);
    if token == "other" || token == "unknown" {
        return Err(format!(
            "the model {} is outside the closed list of models C3 may name",
            if model.is_empty() { "(none)" } else { model }
        ));
    }
    if c3_core::claude::is_alias(&token) {
        return Err(format!(
            "the model behind the alias `{token}` is not recorded"
        ));
    }
    let m = player_key(&token);
    if !valid_player_key(&m) {
        return Err(format!("the model key {m} is not one the hub takes"));
    }
    Ok(m)
}

/// What tells one reply from another in every copy of its records: the id of its consultation, else
/// (an old or foreign entry) its number and time.
fn reply_id(entry: &Value, r: &ReplyRecord) -> String {
    match entry.get("consult_id").and_then(Value::as_str) {
        Some(id) if !id.trim().is_empty() => id.trim().to_string(),
        _ => format!("#{} {}", r.n, r.when),
    }
}

/// The groups of one task folder, for the plan. A task without a findings file was not read for
/// the votes: what was voted stays as it is.
pub fn read_task(t: &TaskRecords) -> Vec<ReadCase> {
    if !t.findings_file {
        return Vec::new();
    }
    let mut by_n: BTreeMap<i64, (&Value, ReplyRecord)> = BTreeMap::new();
    let mut replies: Vec<ReplyRecord> = Vec::new();
    let mut group: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for v in &t.consults {
        let r = ReplyRecord::from_value(v);
        if !r.telemetry_on {
            continue;
        }
        by_n.entry(r.n).or_insert((v, r.clone()));
        if r.eligible() {
            let digest = arena::content_digest(&t.name, &r.case_key());
            group.entry(digest).or_default().insert(reply_id(v, &r));
        }
        replies.push(r);
    }
    let tc = arena::task_cases(&t.name, &replies, &t.findings, &LocalIdentity);
    let mark = |f: &c3_core::findings::Finding| (f.id.clone(), arena::Mark::of(f));
    let folder: arena::Marks = t.findings.iter().map(mark).collect();
    let mut out = Vec::new();
    for case in &tc.cases {
        let Some(vote) = arena::case_vote(case) else {
            continue; // named in `not_counted`
        };
        let kind = outcome_of(&vote, &by_n);
        out.push(ReadCase {
            task: t.name.clone(),
            digest: case.digest.clone(),
            decided: case.decided.clone(),
            known: Known {
                replies: group.remove(&case.digest).unwrap_or_default(),
                marks: case.marks.clone(),
            },
            folder: folder.clone(),
            kind,
        });
    }
    for g in &tc.not_counted {
        out.push(ReadCase {
            task: t.name.clone(),
            digest: g.digest.clone(),
            decided: g.decided.clone(),
            known: Known {
                replies: group.remove(&g.digest).unwrap_or_default(),
                marks: g.marks.clone(),
            },
            folder: folder.clone(),
            kind: Kind::NotCounted,
        });
    }
    out
}

/// The outcome of a case's vote with every player named by the hub's key, or why it waits.
fn outcome_of(vote: &arena::CaseVote, by_n: &BTreeMap<i64, (&Value, ReplyRecord)>) -> Kind {
    if vote.units > MAX_UNITS {
        return Kind::Waits(format!(
            "it has {} decided problems, more than the {MAX_UNITS} a vote may carry",
            vote.units
        ));
    }
    if vote.players.len() > MAX_PLAYERS {
        return Kind::Waits(format!(
            "it has {} players, more than the {MAX_PLAYERS} a vote may carry",
            vote.players.len()
        ));
    }
    let mut players: Vec<Player> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for p in &vote.players {
        let Some((consult, reply)) = by_n.get(&p.n) else {
            return Kind::Waits(format!("reply #{} of it is not in the ledger", p.n));
        };
        let m = match player_m(consult, &reply.model) {
            Ok(m) => m,
            Err(why) => return Kind::Waits(why),
        };
        if !seen.insert(m.clone()) {
            return Kind::Waits(format!("two of its players are one model on the hub ({m})"));
        }
        players.push(Player {
            m,
            proven: p.proven.clone(),
            lost: p.lost.clone(),
            // a problem the player lost is not also one it rated lower
            lower: p
                .lower
                .iter()
                .copied()
                .filter(|u| !p.lost.contains(u))
                .collect(),
        });
    }
    players.sort_by(|a, b| a.m.cmp(&b.m));
    let outcome = Outcome {
        units: vote.units,
        players,
    };
    if let Some(why) = contract_problem(&outcome) {
        return Kind::Waits(format!("its vote breaks a rule of the hub ({why})"));
    }
    if envelope_len(&outcome) > MAX_BODY {
        return Kind::Waits(format!(
            "its vote would be larger than the {} KiB the hub takes",
            MAX_BODY / 1024
        ));
    }
    Kind::Counted(outcome)
}

/// What the hub would refuse in an outcome (the contract's checks of a case), if anything: units
/// 1..=200, players 2..=32 with valid and distinct keys, every list sorted without repeats and
/// within the units, every unit in some player's proven or lost list, no unit both proven and
/// refuted, no unit both lost and rated lower by one player.
pub fn contract_problem(o: &Outcome) -> Option<String> {
    if !(1..=MAX_UNITS).contains(&o.units) {
        return Some(format!("{} units", o.units));
    }
    if !(2..=MAX_PLAYERS).contains(&o.players.len()) {
        return Some(format!("{} players", o.players.len()));
    }
    let mut keys = BTreeSet::new();
    let mut covered = BTreeSet::new();
    let mut proven = BTreeSet::new();
    let mut refuted = BTreeSet::new();
    for p in &o.players {
        if !valid_player_key(&p.m) || !keys.insert(p.m.as_str()) {
            return Some(format!("the player key {}", p.m));
        }
        for list in [&p.proven, &p.lost, &p.lower] {
            if list.windows(2).any(|w| w[0] >= w[1]) || list.iter().any(|u| *u == 0 || *u > o.units)
            {
                return Some(format!("a list of {}", p.m));
            }
        }
        if p.lost.iter().any(|u| p.lower.contains(u)) {
            return Some(format!("{} both lost and rated lower", p.m));
        }
        covered.extend(p.proven.iter().chain(p.lost.iter()).copied());
        proven.extend(p.proven.iter().copied());
        refuted.extend(p.lost.iter().chain(p.lower.iter()).copied());
    }
    if let Some(u) = proven.intersection(&refuted).next() {
        return Some(format!("unit {u} both proven and refuted"));
    }
    if covered.len() != o.units as usize {
        return Some("a unit nobody proved or lost".into());
    }
    None
}

/// The size of the request an outcome makes at its largest (the highest revision number), the
/// payload escaped into the envelope as a string.
fn envelope_len(o: &Outcome) -> usize {
    let payload = super::state::case_payload("0000000000000000", 2_147_483_647, o);
    // {"key":"<64>","payload":<string>,"sig":"<128>"}
    Value::String(payload).to_string().len() + 64 + 128 + 30
}

#[cfg(test)]
mod tests {
    use super::*;
    use c3_core::findings::{Finding, FindingStatus, Judged};
    use serde_json::json;

    fn finding(id: &str, severity: &str) -> Finding {
        serde_json::from_value(json!({
            "id": id, "status": "proposed", "severity": severity,
            "history": [{"when": "2026-12-16T09:00:00Z", "status": "proposed", "by": "codex-consult", "by_model": "m"}]
        }))
        .unwrap()
    }

    fn judge(f: &mut Finding, severity: &str) {
        f.judge_severity(
            Judged {
                severity: severity.into(),
                evidence: "ran it".into(),
                when: "2026-12-16T10:00:00Z".into(),
                by_model: "deepseek-v4".into(),
                ..Default::default()
            },
            "",
            "coordinator",
        );
    }

    /// A link with its event: stage 1 reads links from the history.
    fn link(f: &mut Finding, to: &str) {
        f.link(
            Some(to.into()),
            "",
            "coordinator",
            Judged {
                when: "2026-12-16T10:00:00Z".into(),
                by_model: "deepseek-v4".into(),
                ..Default::default()
            },
        );
    }

    fn reject(f: &mut Finding) {
        f.set_status(
            FindingStatus::Rejected,
            "not real",
            "ran it: no crash",
            "2026-12-16T11:00:00Z",
            "coordinator",
        )
        .unwrap();
        f.history.last_mut().unwrap().by_model = Some("deepseek-v4".into());
    }

    /// A ledger entry of `engine` with `model`.
    fn consult(n: i64, engine: &str, model: &str, ids: &[&str]) -> Value {
        json!({
            "n": n, "when": "2026-12-16T08:00:00Z", "purpose": "acceptance",
            "reviewer": {"provider": engine, "model": model, "engine": engine, "provider_config": {}},
            "coordinator": {"provider": "deepseek", "model": "deepseek-v4", "host": "unknown", "source": "explicit"},
            "brief_sha256": "b", "tree_sha256": "t", "base_commit": "c", "telemetry": "on",
            "structured": true, "verdict": if ids.is_empty() { "ACCEPT" } else { "HOLD" },
            "finding_ids": ids,
        })
    }

    fn findings() -> Vec<Finding> {
        let mut fs = vec![
            finding("F01-1", "major"),
            finding("F01-2", "blocker"),
            finding("F02-1", "major"),
            finding("F02-2", "blocker"),
            finding("F03-1", "minor"),
        ];
        judge(&mut fs[0], "major");
        judge(&mut fs[1], "blocker");
        link(&mut fs[2], "F01-1");
        reject(&mut fs[3]);
        link(&mut fs[4], "F02-2");
        fs
    }

    // The vectors' case from records: Grok and MiniMax by their closed lists; the payload C3 builds
    // for it is the vector's, byte for byte (the hub's name of a model outside the closed list, as
    // GPT-6.3 Astra is today, comes from the published set - here it stands in as given).
    #[test]
    fn the_vectors_case_from_records() {
        let t = TaskRecords {
            name: "t".into(),
            consults: vec![
                consult(1, "grok", "grok-4.7", &["F02-1", "F02-2"]),
                consult(2, "mcode", "MiniMax-M4", &["F03-1"]),
            ],
            findings: findings(),
            findings_file: true,
        };
        let read = read_task(&t);
        assert_eq!(read.len(), 1);
        let Kind::Counted(o) = &read[0].kind else {
            panic!("{read:?}")
        };
        let ms: Vec<&str> = o.players.iter().map(|p| p.m.as_str()).collect();
        assert_eq!(ms, ["grok-4-7", "minimax-m4"]);
        assert_eq!(read[0].decided, "2026-12-16T11:00:00.000Z");

        // with the third player of the vectors under the hub's key
        let replies: Vec<ReplyRecord> = [
            consult(1, "codex", "gpt-6.3-astra", &["F01-1", "F01-2"]),
            consult(2, "grok", "grok-4.7", &["F02-1", "F02-2"]),
            consult(3, "mcode", "minimax-m4", &["F03-1"]),
        ]
        .iter()
        .map(ReplyRecord::from_value)
        .collect();
        let tc = arena::task_cases("t", &replies, &t.findings, &LocalIdentity);
        let vote = arena::case_vote(&tc.cases[0]).unwrap();
        let named = ["gpt-6-3-astra", "grok-4-7", "minimax-m4"];
        let o = Outcome {
            units: vote.units,
            players: vote
                .players
                .iter()
                .zip(named)
                .map(|(p, m)| Player {
                    m: m.into(),
                    proven: p.proven.clone(),
                    lost: p.lost.clone(),
                    lower: p.lower.clone(),
                })
                .collect(),
        };
        let v: Value = serde_json::from_str(include_str!("testdata/stage2-vectors.json")).unwrap();
        assert_eq!(
            super::super::state::case_payload("0123456789abcdef", 1, &o),
            v["case"]["payload"].as_str().unwrap()
        );
        assert_eq!(
            super::super::state::case_payload("0123456789abcdef", 2, &Outcome::withdrawn()),
            v["withdrawal"]["payload"].as_str().unwrap()
        );
    }

    // A model outside the closed list, a Claude alias whose model is not recorded: the case waits.
    // The model the engine's stream named takes the alias's place.
    #[test]
    fn a_model_the_hub_must_not_be_told_makes_the_case_wait() {
        let mut t = TaskRecords {
            name: "t".into(),
            consults: vec![
                consult(1, "grok", "grok-4.7", &["F02-1", "F02-2"]),
                consult(2, "mcode", "my-private-model", &["F03-1"]),
            ],
            findings: findings(),
            findings_file: true,
        };
        let read = read_task(&t);
        assert_eq!(
            read[0].kind,
            Kind::Waits(
                "the model my-private-model is outside the closed list of models C3 may name"
                    .into()
            )
        );
        t.consults[1] = consult(2, "claude", "opus", &["F03-1"]);
        assert_eq!(
            read_task(&t)[0].kind,
            Kind::Waits("the model behind the alias `opus` is not recorded".into())
        );
        t.consults[1]["engine_run"] = json!({"model_resolved": "claude-opus-5-5"});
        let Kind::Counted(o) = &read_task(&t)[0].kind else {
            panic!()
        };
        assert_eq!(o.players[0].m, "claude-opus-5-5");
        assert!(player_m(&t.consults[1], "claude-opus-5-5[1m]").unwrap() == "claude-opus-5-5");
        assert!(valid_player_key("a1") && !valid_player_key("a") && !valid_player_key("-a"));
        assert!(!valid_player_key("A1") && !valid_player_key("a.1"));
    }

    // What the hub would refuse is never sent: the vectors' case passes, every broken rule is named.
    #[test]
    fn the_contracts_checks_of_a_case() {
        let p = |m: &str, proven: &[u32], lost: &[u32], lower: &[u32]| Player {
            m: m.into(),
            proven: proven.to_vec(),
            lost: lost.to_vec(),
            lower: lower.to_vec(),
        };
        let good = Outcome {
            units: 3,
            players: vec![
                p("gpt-6-3-astra", &[1, 2], &[], &[]),
                p("grok-4-7", &[1], &[3], &[]),
                p("minimax-m4", &[], &[], &[3]),
            ],
        };
        assert_eq!(contract_problem(&good), None);
        let broken = |f: &dyn Fn(&mut Outcome)| {
            let mut o = good.clone();
            f(&mut o);
            contract_problem(&o)
        };
        assert!(broken(&|o| o.units = 0).is_some());
        assert!(broken(&|o| o.units = 4).is_some()); // unit 4 in no list
        assert!(broken(&|o| o.players.truncate(1)).is_some());
        assert!(broken(&|o| o.players[1].m = "gpt-6-3-astra".into()).is_some());
        assert!(broken(&|o| o.players[0].m = "Bad".into()).is_some());
        assert!(broken(&|o| o.players[0].proven = vec![2, 1]).is_some());
        assert!(broken(&|o| o.players[0].proven = vec![1, 1, 2]).is_some());
        assert!(broken(&|o| o.players[2].lower = vec![4]).is_some());
        assert!(broken(&|o| o.players[1].lower = vec![3]).is_some());
        assert!(broken(&|o| o.players[2].lower = vec![1]).is_some());
    }

    // A vote larger than the hub takes waits.
    #[test]
    fn a_vote_too_large_waits() {
        let big = Outcome {
            units: 200,
            players: (0..32)
                .map(|i| Player {
                    m: format!("model-{i:02}"),
                    proven: (1..=200).collect(),
                    ..Default::default()
                })
                .collect(),
        };
        assert!(envelope_len(&big) > MAX_BODY);
        let small = Outcome {
            units: 1,
            players: vec![Player::default(), Player::default()],
        };
        assert!(envelope_len(&small) < 1024);
    }

    // A consultation that ran with telemetry off never enters a vote: without it the case has one
    // player, so it counts nothing.
    #[test]
    fn a_run_with_telemetry_off_never_enters_a_vote() {
        let mut t = TaskRecords {
            name: "t".into(),
            consults: vec![
                consult(1, "grok", "grok-4.7", &["F02-1", "F02-2"]),
                consult(2, "mcode", "minimax-m4", &["F03-1"]),
            ],
            findings: findings(),
            findings_file: true,
        };
        assert!(matches!(read_task(&t)[0].kind, Kind::Counted(_)));
        t.consults[1]["telemetry"] = json!("off");
        let read = read_task(&t);
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].kind, Kind::NotCounted);
    }
}

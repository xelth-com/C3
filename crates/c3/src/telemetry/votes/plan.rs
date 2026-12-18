//! The plan (pure): the known state and what was read give new revisions, withdrawals and the cases
//! that wait, with the reason.
//!
//! The rules (`.collab/arena/stage2-contract.md`, "C3"):
//! - a case is voted only while it has a duel; a case read that has none any more is withdrawn (a
//!   higher revision without players); a case not read (its records are gone) is left as it is;
//! - a read is taken only when it knows everything that is known of the case: every reply, and of every
//!   finding every event of its history that was seen ([`behind`]; no time decides it). Records that
//!   lack one, are a part, or have gone another way (another worktree) change nothing at all, neither
//!   the case nor its wait, and leave no trace;
//! - what is known of a case only grows (R4): a read taken adds its replies and the events it has
//!   seen, and no mark is dropped while the case exists - not by a link cut either;
//! - what a read that was taken says is the case: another outcome makes a revision;
//! - a revision not sent yet is replaced by a newer one under the same revision number; one that was
//!   tried without an answer may have reached the hub, so the next number takes its place;
//! - a new revision is due at a random time within 24 hours;
//! - a case with a player the hub must not be told about waits, with the reason, and nothing of it
//!   is sent; only a withdrawal, which names nobody, goes out of a case that has no duel any more;
//! - after a deletion (or a state that did not read) only cases decided after the floor are voted.

use chrono::{DateTime, Duration, SecondsFormat, Utc};

use c3_core::arena::{newer, Mark, Marks};
use serde::{Deserialize, Serialize};

use super::state::{case_payload, CaseState, Known, Outcome, State, Vote, Waiting, DUE, REPLACED};

/// What one case read says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// A case with a duel: its outcome.
    Counted(Outcome),
    /// A case with a duel that cannot be sent now: why.
    Waits(String),
    /// A group read that makes no counted case.
    NotCounted,
}

/// One case (or group) as read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadCase {
    pub task: String,
    pub digest: String,
    /// The time of its newest decision ([`c3_core::arena::Case::decided`]).
    pub decided: String,
    /// What it rests on.
    pub known: Known,
    /// How far the decisions on every finding of the task folder go.
    pub folder: Marks,
    pub kind: Kind,
}

/// What the plan did to one case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// A new case, revision 1.
    New { digest: String },
    /// A new revision.
    Revised { digest: String, rev: u64 },
    /// The revision not sent yet took the newer outcome (same number).
    Replaced { digest: String, rev: u64 },
    /// A withdrawal revision.
    Withdrawn { digest: String, rev: u64 },
    /// A case never sent that has no duel any more: its revision is dropped, nothing goes out.
    Dropped { digest: String },
    /// The case waits.
    Waits { digest: String, reason: String },
}

/// A time as the state keeps it.
pub fn time_text(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// The time from which cases count again: to the millisecond, as decisions are written, and after
/// every decision of `at`'s own millisecond.
pub fn floor_text(at: DateTime<Utc>) -> String {
    (at + Duration::milliseconds(1)).to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// A due time within 24 hours of `now` from a random number.
fn due_of(now: DateTime<Utc>, random: u64) -> String {
    time_text(now + Duration::seconds((random % 86_400) as i64))
}

/// The revision a change goes into: the newest one in place while it was never tried, else a new
/// one (the tried one is marked replaced); `Step` says which.
fn revise(
    c: &mut CaseState,
    digest: &str,
    outcome: &Outcome,
    now: DateTime<Utc>,
    rnd: &mut dyn FnMut() -> u64,
) -> Step {
    let withdrawal = outcome.is_withdrawal();
    if let Some(last) = c
        .votes
        .last_mut()
        .filter(|v| v.state == DUE && v.attempts == 0)
    {
        last.payload = case_payload(&c.case, last.rev, outcome);
        return Step::Replaced {
            digest: digest.to_string(),
            rev: last.rev,
        };
    }
    if let Some(last) = c.votes.last_mut().filter(|v| v.state == DUE) {
        last.state = REPLACED.to_string();
    }
    let rev = c.votes.iter().map(|v| v.rev).max().unwrap_or(0) + 1;
    c.votes.push(Vote {
        rev,
        payload: case_payload(&c.case, rev, outcome),
        made: time_text(now),
        due: due_of(now, rnd()),
        state: DUE.to_string(),
        ..Default::default()
    });
    if withdrawal {
        Step::Withdrawn {
            digest: digest.to_string(),
            rev,
        }
    } else {
        Step::Revised {
            digest: digest.to_string(),
            rev,
        }
    }
}

/// Whether a read stands behind what is known of its case: it lacks a reply, or its folder knows less
/// of a finding the case rests on. The one comparison of two states of a case; a read that is behind
/// changes nothing.
fn behind(r: &ReadCase, k: &Known) -> bool {
    let less = |(id, m)| !matches!(r.folder.get(id), Some(now) if !Mark::older_than(now, m));
    !k.replies.is_subset(&r.known.replies) || k.marks.iter().any(less)
}

/// (R4) What is known of a case only grows: every reply read, and of every finding every event seen
/// (K2: the marks are joined). A link cut later must not forget how far the decisions on its old
/// target went, or an older copy of the records that links it again would pass for a newer one.
fn grown(old: &Known, new: &Known) -> Known {
    let mut k = old.clone();
    k.replies.extend(new.replies.iter().cloned());
    for (id, m) in &new.marks {
        let joined = k
            .marks
            .get(id)
            .map_or_else(|| m.clone(), |had| had.joined(m));
        k.marks.insert(id.clone(), joined);
    }
    k
}

/// The read is taken: its decision and task, and what it knows grows what was known of the case
/// (and of the wait it leaves, `waited`). A case held back because a decision's records did not
/// give it is read again: it is held back no more.
fn take(c: &mut CaseState, r: &ReadCase, waited: Option<&Known>) {
    if newer(&r.decided, &c.decided) {
        c.decided = r.decided.clone();
    }
    let known = waited.map_or_else(|| c.known.clone(), |w| grown(&c.known, w));
    c.known = grown(&known, &r.known);
    c.task = r.task.clone();
    c.unread.clear();
}

/// (R4) What a case made from a read knows: the read, and what the wait it leaves knew.
fn known_from(r: &ReadCase, waited: Option<&Known>) -> Known {
    waited.map_or_else(|| r.known.clone(), |w| grown(w, &r.known))
}

/// Plan the votes of what was read into `state`. `rnd` gives random numbers (a new case's id, a due
/// time); `case_id` makes the id of a new case from its digest.
pub fn plan(
    state: &mut State,
    read: &[ReadCase],
    now: DateTime<Utc>,
    rnd: &mut dyn FnMut() -> u64,
    case_id: &mut dyn FnMut(&str) -> String,
) -> Vec<Step> {
    let mut steps = Vec::new();
    for r in read {
        let case = state.cases.get(&r.digest);
        // after a deletion: only what is decided after it
        if case.is_none()
            && ((state.forgotten.get(&r.digest)).is_some_and(|t| !newer(&r.decided, t))
                || (!state.floor.is_empty() && !newer(&r.decided, &state.floor)))
        {
            continue;
        }
        let wait = state.waiting.get(&r.digest);
        if case.is_some_and(|c| behind(r, &c.known)) || wait.is_some_and(|w| behind(r, &w.known)) {
            continue;
        }
        match &r.kind {
            Kind::Waits(reason) => {
                // (R4) the wait knows what the case and an earlier wait knew, grown by the read
                let mut had = case.map(|c| c.known.clone()).unwrap_or_default();
                if let Some(w) = wait {
                    had = grown(&had, &w.known);
                }
                let known = grown(&had, &r.known);
                // what is due of the case stays and is held back ([`super::state::due_votes`])
                state.waiting.insert(
                    r.digest.clone(),
                    Waiting {
                        task: r.task.clone(),
                        reason: reason.clone(),
                        decided: r.decided.clone(),
                        known,
                    },
                );
                steps.push(Step::Waits {
                    digest: r.digest.clone(),
                    reason: reason.clone(),
                });
            }
            Kind::Counted(outcome) => {
                let waited = state.waiting.remove(&r.digest).map(|w| w.known);
                let Some(c) = state.cases.get_mut(&r.digest) else {
                    let case = case_id(&r.digest);
                    state.cases.insert(
                        r.digest.clone(),
                        CaseState {
                            case: case.clone(),
                            task: r.task.clone(),
                            decided: r.decided.clone(),
                            outcome: outcome.clone(),
                            known: known_from(r, waited.as_ref()),
                            votes: vec![Vote {
                                rev: 1,
                                payload: case_payload(&case, 1, outcome),
                                made: time_text(now),
                                due: due_of(now, rnd()),
                                state: DUE.to_string(),
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    );
                    steps.push(Step::New {
                        digest: r.digest.clone(),
                    });
                    continue;
                };
                take(c, r, waited.as_ref());
                if c.outcome != *outcome {
                    c.outcome = outcome.clone();
                    steps.push(revise(c, &r.digest, outcome, now, rnd));
                }
            }
            Kind::NotCounted => {
                let waited = state.waiting.remove(&r.digest).map(|w| w.known);
                let Some(c) = state.cases.get_mut(&r.digest) else {
                    if waited.is_some() {
                        // known, and it stays known: an older copy of its records does not vote it
                        let case = CaseState {
                            case: case_id(&r.digest),
                            task: r.task.clone(),
                            decided: r.decided.clone(),
                            outcome: Outcome::withdrawn(),
                            known: known_from(r, waited.as_ref()),
                            votes: Vec::new(),
                            ..Default::default()
                        };
                        state.cases.insert(r.digest.clone(), case);
                        steps.push(Step::Dropped {
                            digest: r.digest.clone(),
                        });
                    }
                    continue;
                };
                take(c, r, waited.as_ref());
                if c.outcome.is_withdrawal() {
                    continue;
                }
                c.outcome = Outcome::withdrawn();
                // never tried at all: the hub knows nothing of it, so nothing is withdrawn there
                if c.votes.iter().all(|v| v.state == DUE && v.attempts == 0) {
                    c.votes.clear();
                    steps.push(Step::Dropped {
                        digest: r.digest.clone(),
                    });
                    continue;
                }
                let step = revise(c, &r.digest, &Outcome::withdrawn(), now, rnd);
                steps.push(match step {
                    Step::Replaced { digest, rev } | Step::Revised { digest, rev } => {
                        Step::Withdrawn { digest, rev }
                    }
                    other => other,
                });
            }
        }
    }
    steps
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::state::{CasePayload, Player, SENT};
    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-17T10:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    fn outcome(proven_a: &[u32]) -> Outcome {
        Outcome {
            units: 2,
            players: vec![
                Player {
                    m: "a-model".into(),
                    proven: proven_a.to_vec(),
                    ..Default::default()
                },
                Player {
                    m: "b-model".into(),
                    proven: vec![2],
                    ..Default::default()
                },
            ],
        }
    }

    std::thread_local! {
        /// The times of the decisions of this test so far: one history of the finding.
        static TIMES: std::cell::RefCell<std::collections::BTreeSet<String>> =
            Default::default();
    }

    /// Replies, and one finding decided at `when`: of the one history the test writes (K2), every
    /// decision up to `when` is seen - a copy read at an earlier time misses the later ones.
    pub(in crate::telemetry::votes) fn known(replies: &[&str], when: &str) -> Known {
        let seen = TIMES.with(|t| {
            let mut t = t.borrow_mut();
            t.insert(when.to_string());
            t.iter().filter(|x| !newer(x, when)).cloned().collect()
        });
        Known {
            replies: replies.iter().map(|r| r.to_string()).collect(),
            marks: [(
                "F01-1".to_string(),
                Mark {
                    when: when.into(),
                    events: 2,
                    seen,
                },
            )]
            .into(),
        }
    }

    fn read(decided: &str, kind: Kind) -> Vec<ReadCase> {
        vec![ReadCase {
            task: "t".into(),
            digest: "d1".into(),
            decided: decided.into(),
            known: known(&["x", "y"], decided),
            folder: known(&[], decided).marks,
            kind,
        }]
    }

    struct Rng(u64);

    fn go(state: &mut State, r: &[ReadCase], rng: &mut Rng) -> Vec<Step> {
        plan(
            state,
            r,
            now(),
            &mut || {
                rng.0 += 3600;
                rng.0
            },
            &mut |_| "0123456789abcdef".to_string(),
        )
    }

    fn payload(v: &Vote) -> CasePayload {
        serde_json::from_str(&v.payload).unwrap()
    }

    // A new case with a duel: revision 1, due within a day; read again: nothing.
    #[test]
    fn a_new_case_gets_revision_one_due_within_a_day() {
        let mut s = State::default();
        let mut rng = Rng(0);
        let r = read("2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
        assert_eq!(
            go(&mut s, &r, &mut rng),
            vec![Step::New {
                digest: "d1".into()
            }]
        );
        let c = &s.cases["d1"];
        assert_eq!(c.case, "0123456789abcdef");
        assert_eq!(c.votes.len(), 1);
        let v = &c.votes[0];
        assert_eq!((v.rev, v.state.as_str()), (1, DUE));
        assert_eq!(v.made, "2026-12-17T10:00:00Z");
        assert_eq!(v.due, "2026-12-17T11:00:00Z");
        assert_eq!(payload(v).players, outcome(&[1]).players);
        // the same again: nothing
        assert!(go(&mut s, &r, &mut rng).is_empty());
        assert_eq!(s.cases["d1"].votes.len(), 1);
    }

    // A change is made only when the outcome differs AND its decision is newer.
    #[test]
    fn a_revision_needs_another_outcome_and_a_newer_decision() {
        let mut s = State::default();
        let mut rng = Rng(0);
        go(
            &mut s,
            &read("2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1]))),
            &mut rng,
        );
        s.cases.get_mut("d1").unwrap().votes[0].state = SENT.into();
        // another outcome from older records: nothing
        assert!(go(
            &mut s,
            &read("2026-12-15T09:00:00.000Z", Kind::Counted(outcome(&[]))),
            &mut rng
        )
        .is_empty());
        // a newer decision with the same outcome: nothing
        assert!(go(
            &mut s,
            &read("2026-12-17T09:00:00.000Z", Kind::Counted(outcome(&[1]))),
            &mut rng
        )
        .is_empty());
        // ... but it is known now: what was decided before it changes nothing any more
        assert!(go(
            &mut s,
            &read("2026-12-16T12:00:00.000Z", Kind::Counted(outcome(&[]))),
            &mut rng
        )
        .is_empty());
        // a newer decision and another outcome: revision 2
        let steps = go(
            &mut s,
            &read("2026-12-17T09:30:00.000Z", Kind::Counted(outcome(&[]))),
            &mut rng,
        );
        assert_eq!(
            steps,
            vec![Step::Revised {
                digest: "d1".into(),
                rev: 2
            }]
        );
        let c = &s.cases["d1"];
        assert_eq!(c.decided, "2026-12-17T09:30:00.000Z");
        assert_eq!(payload(&c.votes[1]).rev, 2);
        assert_eq!(payload(&c.votes[1]).case, c.case);
    }

    // A revision not sent yet is replaced under its number; one tried without an answer gives way
    // to the next number.
    #[test]
    fn a_revision_not_sent_is_replaced() {
        let mut s = State::default();
        let mut rng = Rng(0);
        go(
            &mut s,
            &read("2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1]))),
            &mut rng,
        );
        let due = s.cases["d1"].votes[0].due.clone();
        let steps = go(
            &mut s,
            &read("2026-12-16T10:00:00.000Z", Kind::Counted(outcome(&[]))),
            &mut rng,
        );
        assert_eq!(
            steps,
            vec![Step::Replaced {
                digest: "d1".into(),
                rev: 1
            }]
        );
        let c = &s.cases["d1"];
        assert_eq!(c.votes.len(), 1);
        assert_eq!(c.votes[0].due, due);
        assert_eq!(payload(&c.votes[0]).players, outcome(&[]).players);
        // tried, no answer: the next number, the tried one replaced
        s.cases.get_mut("d1").unwrap().votes[0].attempts = 1;
        let steps = go(
            &mut s,
            &read("2026-12-16T11:00:00.000Z", Kind::Counted(outcome(&[1]))),
            &mut rng,
        );
        assert_eq!(
            steps,
            vec![Step::Revised {
                digest: "d1".into(),
                rev: 2
            }]
        );
        let c = &s.cases["d1"];
        assert_eq!(c.votes[0].state, REPLACED);
        assert_eq!((c.votes[1].rev, c.votes[1].state.as_str()), (2, DUE));
    }

    // A case read without a duel any more is withdrawn; never sent: dropped; not read: left as it
    // is; a withdrawn case that comes back is a new revision.
    #[test]
    fn withdrawals() {
        let mut s = State::default();
        let mut rng = Rng(0);
        go(
            &mut s,
            &read("2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1]))),
            &mut rng,
        );
        // never sent: dropped, nothing goes out
        let steps = go(
            &mut s,
            &read("2026-12-16T10:00:00.000Z", Kind::NotCounted),
            &mut rng,
        );
        assert_eq!(
            steps,
            vec![Step::Dropped {
                digest: "d1".into()
            }]
        );
        assert!(s.cases["d1"].votes.is_empty());
        assert!(s.cases["d1"].outcome.is_withdrawal());
        // it comes back: revision 1 again (the hub never saw it)
        go(
            &mut s,
            &read("2026-12-16T11:00:00.000Z", Kind::Counted(outcome(&[1]))),
            &mut rng,
        );
        assert_eq!(s.cases["d1"].votes[0].rev, 1);
        s.cases.get_mut("d1").unwrap().votes[0].state = SENT.into();
        // records gone (nothing read): nothing changes
        assert!(go(&mut s, &[], &mut rng).is_empty());
        // read, no duel, an older decision: nothing
        assert!(go(
            &mut s,
            &read("2026-12-16T10:30:00.000Z", Kind::NotCounted),
            &mut rng
        )
        .is_empty());
        // read, no duel, newer: the withdrawal, revision 2 without players
        let steps = go(
            &mut s,
            &read("2026-12-16T12:00:00.000Z", Kind::NotCounted),
            &mut rng,
        );
        assert_eq!(
            steps,
            vec![Step::Withdrawn {
                digest: "d1".into(),
                rev: 2
            }]
        );
        let p = payload(&s.cases["d1"].votes[1]);
        assert_eq!((p.rev, p.units, p.players.len()), (2, 0, 0));
        // withdrawn again: nothing more
        assert!(go(
            &mut s,
            &read("2026-12-16T13:00:00.000Z", Kind::NotCounted),
            &mut rng
        )
        .is_empty());
        // back with a duel: revision 2 (not sent yet) takes it in place
        let steps = go(
            &mut s,
            &read("2026-12-16T14:00:00.000Z", Kind::Counted(outcome(&[1]))),
            &mut rng,
        );
        assert_eq!(
            steps,
            vec![Step::Replaced {
                digest: "d1".into(),
                rev: 2
            }]
        );
        // a group never voted that counts nothing: nothing
        let mut fresh = State::default();
        assert!(go(
            &mut fresh,
            &read("2026-12-16T14:00:00.000Z", Kind::NotCounted),
            &mut rng
        )
        .is_empty());
        assert!(fresh.cases.is_empty());
    }

    // A case that waits is recorded with its reason and nothing of it changes; once it counts, the
    // reason goes.
    #[test]
    fn a_case_waits_with_its_reason() {
        let mut s = State::default();
        let mut rng = Rng(0);
        let why = "the model behind the alias `opus` is not recorded".to_string();
        let steps = go(
            &mut s,
            &read("2026-12-16T09:00:00.000Z", Kind::Waits(why.clone())),
            &mut rng,
        );
        assert_eq!(
            steps,
            vec![Step::Waits {
                digest: "d1".into(),
                reason: why.clone()
            }]
        );
        assert!(s.cases.is_empty());
        assert_eq!(s.waiting["d1"].reason, why);
        go(
            &mut s,
            &read("2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1]))),
            &mut rng,
        );
        assert!(s.waiting.is_empty());
        assert_eq!(s.cases["d1"].votes.len(), 1);
    }

    // After a deletion only cases decided after the floor are voted.
    #[test]
    fn the_floor_keeps_what_was_forgotten_out() {
        let mut s = State {
            floor: "2026-12-16T12:00:00Z".into(),
            ..State::default()
        };
        let mut rng = Rng(0);
        assert!(go(
            &mut s,
            &read("2026-12-16T11:00:00.000Z", Kind::Counted(outcome(&[1]))),
            &mut rng
        )
        .is_empty());
        assert!(go(&mut s, &read("", Kind::Counted(outcome(&[1]))), &mut rng).is_empty());
        assert_eq!(
            go(
                &mut s,
                &read("2026-12-16T12:00:01.000Z", Kind::Counted(outcome(&[1]))),
                &mut rng
            )
            .len(),
            1
        );
    }
}

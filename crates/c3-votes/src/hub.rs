//! The hub's rows H1-H6 of section 6 as pure functions.
//!
//! Everything a row reads is an argument - the voter's stored record or its absence, the
//! verified request, the hub's clock, the caps and limits, whether the hub has the account
//! secret, a candidate code and who holds it - and everything it writes is returned in a
//! [`Step`]. The hub runs one step of one voter at a time (section 6: "Every row reads the
//! voter's state and writes in one step that no other row of the same voter interleaves with")
//! and stores what the step returns.
//!
//! A hub request goes:
//! 1. [`crate::request::check_request`] - a [`Checked::Refused`] is answered with
//!    [`Answer::refusal`] and touches nothing;
//! 2. for a verified request, under the voter's one-at-a-time step: read the voter (and, for a
//!    case message, its stored case and its number of stored cases), call [`hub_step`], store
//!    the [`Step`], answer [`Step::answer`]; a [`HubResult::DrawAgain`] means: draw another
//!    candidate code and call again (nothing was written).
//!
//! [`Checked::Refused`]: crate::request::Checked::Refused

use crate::answer::{Answer, ErrorWord, LinkState};
use crate::code::Code;
use crate::limits::Limits;
use crate::merge::{merge_message, CaseState};
use crate::payload::{Nonce, Payload};
use crate::request::{Name, Verified, VoterId};

/// The hash of a GitHub account, as the hub makes it (under its account secret). This crate
/// never computes it; it only stores and compares it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AccountHash(pub [u8; 32]);

/// A live voter's account (section 6).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Account {
    /// No attempt, not confirmed.
    None,
    /// An attempt: its nonce, its code, and `until` - the last clock value at which it is in
    /// time (see [`in_time`]).
    Pending {
        /// The attempt's nonce.
        nonce: Nonce,
        /// The code.
        code: Code,
        /// The last second the code is in time: the second it was issued + the lifetime - 1
        /// (ruling R3, revised); past it the code has run out.
        until: u64,
    },
    /// Confirmed: the hash of the account and the nonce of the attempt that confirmed it.
    Confirmed {
        /// The account's hash.
        account: AccountHash,
        /// The nonce.
        nonce: Nonce,
    },
}

impl Account {
    /// The value this account holds as its pending code, run out or not.
    pub fn pending_code(&self) -> Option<Code> {
        match self {
            Account::Pending { code, .. } => Some(*code),
            _ => None,
        }
    }
}

/// A voter at the hub (section 6). `Retired` holds only the voter id (which is the key the hub
/// stores it under).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Voter {
    /// Never seen (nothing stored).
    Unknown,
    /// Live, with its account.
    Live {
        /// The account.
        account: Account,
    },
    /// Retired, for good.
    Retired,
}

/// A month of the hub's clock (UTC): G2's "the month it first stored the case".
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Month {
    /// The year.
    pub year: u64,
    /// 1 to 12.
    pub month: u8,
}

impl Month {
    /// The month (UTC, ruling R6) of a clock value in seconds since 1970. The rows compute it
    /// from [`HubContext::now`] when they first store a case.
    pub fn of(secs: u64) -> Month {
        // Days to civil date (H. Hinnant's algorithm), for days >= 0.
        let z = secs / 86_400 + 719_468;
        let era = z / 146_097;
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = yoe + era * 400 + u64::from(m <= 2);
        Month {
            year: y,
            month: u8::try_from(m).unwrap_or(1),
        }
    }
}

/// A stored case: its merged state and the month the hub first stored it (not part of the
/// merged state).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct StoredCase {
    /// `(U, V, C)` or `over`.
    pub state: CaseState,
    /// The month it was first stored.
    pub month: Month,
}

/// What one step reads of the voter.
#[derive(Clone, Copy, Debug)]
pub struct VoterRead<'a> {
    /// The voter's stored state.
    pub voter: &'a Voter,
    /// How many cases the hub stores for the voter, whatever their state (the case cap counts
    /// them all; `forget` answers their number).
    pub stored_cases: u64,
    /// For a case message: the stored case of its case id, `None` when absent. Ignored for
    /// other requests.
    pub case: Option<&'a StoredCase>,
}

/// The hub's side of one step: its clock and its policy.
#[derive(Clone, Copy, Debug)]
pub struct HubContext<'a> {
    /// The hub's clock, seconds since 1970.
    ///
    /// Ruling R10: the rows are functions of the clock value they are given and of nothing else
    /// about time. The hub is to hand them a clock that does not go back while it runs (the
    /// largest value it has handed out); that is the hub's part. For an older sample a row
    /// answers what the function gives: a `link`'s time left is still at most the lifetime
    /// ([`time_left`]) and the stored `until` is not moved; a run-out attempt that (E3) or the
    /// sweep removed is gone, so nothing is left for an older sample to revive; H6 removes
    /// nothing, so after "no such code" an older sample that is in time confirms.
    pub now: u64,
    /// The limits (production: [`Limits::V2`]).
    pub limits: Limits,
    /// The cap of cases per voter: a NEW case is refused (`403`) when the voter already has
    /// this many. The text gives no value; it is the hub's.
    pub max_cases: u64,
    /// Whether the cap of new voters lets one more voter become live now (`false`: `429`). The
    /// text gives the cap no form; the hub decides it.
    pub new_voter_allowed: bool,
    /// The `Retry-After` seconds of a `429` this step gives (the new-voter cap).
    pub retry_after: u64,
    /// Whether the hub has the account secret ((E4): without it, every `link` is `404`).
    pub account_secret: bool,
    /// `url` of a `link` answer: the hub's page where a signed-in GitHub account types the code.
    pub url: &'a str,
}

/// A candidate for a new code and who holds that value now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CodeCandidate {
    /// A value from 40 random bits ([`Code::from_bits`]).
    pub code: Code,
    /// The voter whose stored attempt holds this value as its pending code - run out or not -
    /// or `None` (section 6: "a value is free again once no stored attempt holds it").
    pub held_by: Option<VoterId>,
}

/// What one step writes and answers.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Step {
    /// The voter's new state; `None`: unchanged.
    pub voter: Option<Voter>,
    /// The new state of the case of the request's case id; `None`: not written.
    pub case: Option<StoredCase>,
    /// Remove every stored case of the voter (`forget` of a live voter).
    pub delete_cases: bool,
    /// (E3): the voter's run-out attempt holding this code was removed in this step, before the
    /// row; the value is free again.
    pub expired: Option<Code>,
    /// The row ended the voter's pending attempt holding this code (replaced, unlinked,
    /// confirmed, forgotten); the value is free again.
    pub released: Option<Code>,
    /// The row issued this code as the voter's pending code.
    pub issued: Option<Code>,
    /// The answer.
    pub answer: Answer,
}

/// What [`hub_step`] answers.
// One value per step, moved once: boxing the large variant buys nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum HubResult {
    /// The step: store it, send its answer.
    Step(Step),
    /// "Draw again" (ruling R6: "A new code" is new): the row needs a new code and the
    /// candidate is missing or held by a stored attempt - the one being replaced included. Draw
    /// another candidate and call again; nothing was written.
    DrawAgain,
}

/// Whether a pending code is in time at `now`. (E3): "run out - past `until` by the hub's
/// clock"; so it is in time while `now <= until`.
///
/// Ruling R3 (revised): the hub's clock is whole seconds; `until` is the last second in time -
/// the second the code was issued + 599 ("It is in time for 600 seconds"); in time is
/// `now <= until`, and the time left is `until - now + 1` ([`time_left`]; never above the
/// lifetime, ruling R10): 600 at the issue, 1 at `until` - so `expires_in` stays "from 1 to 600"
/// and every in-time answer is one C3 confirms. At `until` `link_status` says `pending` and H6 confirms; at `until + 1` the attempt
/// has run out.
pub fn in_time(until: u64, now: u64) -> bool {
    now <= until
}

/// The seconds an attempt that is in time at `now` has left, as a `link` answers them:
/// `until - now + 1` (ruling R3, revised: 1 at `until`), never above the lifetime (ruling R10:
/// `min(until - now + 1, lifetime)`, so a clock sample older than the issue second still
/// answers at most the lifetime; the stored `until` is not moved). A lifetime of 0 is outside
/// the contract and is taken as 1. Only meaningful while [`in_time`] holds.
pub fn time_left(until: u64, now: u64, lifetime: u64) -> u64 {
    until
        .saturating_sub(now)
        .saturating_add(1)
        .min(lifetime.max(1))
}

/// The `until` of a code issued at `now` with a lifetime of `lifetime` seconds (ruling R3,
/// revised): `now + lifetime - 1`, saturating. A lifetime of 0 is outside the contract and is
/// taken as 1.
pub fn until_of(now: u64, lifetime: u64) -> u64 {
    now.saturating_add(lifetime.max(1) - 1)
}

/// (E3): a run-out attempt is dead at once and is removed when the hub next handles a request
/// of that voter whose signature verified, or by its sweep. Answers the voter without it and
/// the code it held, or the voter unchanged and `None`. Idempotent.
///
/// Ruling R2: from the moment the signature verified the removal happens whatever follows (a
/// payload `400`, E4's `404`, a `403`, a `409`). [`hub_step`] applies it first; a hub that
/// answers a verified request without calling [`hub_step`] applies this itself, and its sweep
/// calls it for every voter. A per-address rate-limit `429` comes before the body is read and
/// removes nothing.
pub fn remove_run_out(voter: &Voter, now: u64) -> (Voter, Option<Code>) {
    match voter {
        Voter::Live {
            account: Account::Pending { code, until, .. },
        } if !in_time(*until, now) => (
            Voter::Live {
                account: Account::None,
            },
            Some(*code),
        ),
        other => (other.clone(), None),
    }
}

/// One step of the hub for a request whose signature verified: (E3)'s clean-up, then the
/// payload's `400`, then (E4), then the row of section 6 (H1-H5) with its caps.
pub fn hub_step(
    req: &Verified,
    read: &VoterRead<'_>,
    ctx: &HubContext<'_>,
    candidate: Option<&CodeCandidate>,
) -> HubResult {
    // (E3) before the row and before any cap, also when the request is then refused.
    let (voter, expired) = remove_run_out(read.voter, ctx.now);
    let cleaned = expired.map(|_| voter.clone());
    let base = Step {
        voter: cleaned,
        case: None,
        delete_cases: false,
        expired,
        released: None,
        issued: None,
        answer: Answer::status(500, ErrorWord::Internal),
    };
    let with = |answer: Answer| {
        HubResult::Step(Step {
            answer,
            ..base.clone()
        })
    };
    let payload = match &req.payload {
        Ok(p) => p,
        Err(refusal) => return with(Answer::refusal(refusal)),
    };
    // (E4) A hub that has no account secret answers every `link` with `404` before any row.
    // Ruling R2: "changes nothing" means nothing but (E3)'s removal above.
    if matches!(payload, Payload::Link(_)) && !ctx.account_secret {
        return with(Answer::status(404, ErrorWord::NoAccountSecret));
    }
    let name = &req.name;
    match payload {
        Payload::Case(msg) => h1_case(msg, name, &voter, read, ctx, base),
        Payload::Forget => h2_forget(name, &voter, read, base),
        Payload::Link(x) => h3_link(*x, name, req.voter, &voter, ctx, candidate, base),
        Payload::LinkStatus(x) => h4_link_status(*x, name, &voter, ctx, base),
        Payload::Unlink => h5_unlink(name, &voter, base),
    }
}

fn gone() -> Answer {
    Answer::status(410, ErrorWord::Retired)
}

/// H1 - a case message.
fn h1_case(
    msg: &crate::payload::CaseMessage,
    name: &Name,
    voter: &Voter,
    read: &VoterRead<'_>,
    ctx: &HubContext<'_>,
    base: Step,
) -> HubResult {
    let (stored, count, becomes_live) = match voter {
        Voter::Retired => {
            return HubResult::Step(Step {
                answer: gone(),
                ..base
            })
        }
        // An unknown voter holds nothing: its stored case and count are absent whatever was
        // passed.
        Voter::Unknown => {
            if !ctx.new_voter_allowed {
                return HubResult::Step(Step {
                    answer: Answer::too_many(ctx.retry_after),
                    ..base
                });
            }
            (None, 0, true)
        }
        Voter::Live { .. } => (read.case, read.stored_cases, false),
    };
    // A NEW case over the voter's cap is refused and nothing is stored. (For an unknown voter
    // this is reached only with a cap of 0, which ruling R6 puts outside the contract; the
    // voter then stays unknown.)
    if stored.is_none() && count >= ctx.max_cases {
        return HubResult::Step(Step {
            answer: Answer::status(403, ErrorWord::CaseCap),
            ..base
        });
    }
    let state = merge_message(stored.map(|s| &s.state), msg, &ctx.limits);
    let month = stored.map_or_else(|| Month::of(ctx.now), |s| s.month);
    let answer = Answer::case(name, state.answer());
    HubResult::Step(Step {
        voter: if becomes_live {
            Some(Voter::Live {
                account: Account::None,
            })
        } else {
            base.voter
        },
        case: Some(StoredCase { state, month }),
        answer,
        ..base
    })
}

/// H2 - `forget`.
fn h2_forget(name: &Name, voter: &Voter, read: &VoterRead<'_>, base: Step) -> HubResult {
    match voter {
        // No cap refuses a `forget`.
        Voter::Unknown => HubResult::Step(Step {
            voter: Some(Voter::Retired),
            answer: Answer::forget(name, 0),
            ..base
        }),
        Voter::Live { account } => HubResult::Step(Step {
            voter: Some(Voter::Retired),
            delete_cases: true,
            released: account.pending_code(),
            answer: Answer::forget(name, read.stored_cases),
            ..base
        }),
        Voter::Retired => HubResult::Step(Step {
            answer: Answer::forget(name, 0),
            ..base
        }),
    }
}

/// Whether `candidate` may be issued to `me`, whose account after (E3)'s clean-up is `account`
/// and whose run-out attempt this very step removed `removed`: no stored attempt may hold the
/// value - not another voter's (run out or not), and not this voter's own pending one (a
/// replaced code must die, not move to the new attempt; ruling R6).
///
/// Fails closed on an inconsistent index: a value the index says `me` holds is free only when
/// this step's (E3) removal took exactly that value; a value the index says nobody holds is
/// still not free while `me`'s own account holds it.
fn free(candidate: &CodeCandidate, me: VoterId, account: &Account, removed: Option<Code>) -> bool {
    let mine = account.pending_code() == Some(candidate.code);
    match candidate.held_by {
        None => !mine,
        Some(holder) => holder == me && removed == Some(candidate.code) && !mine,
    }
}

/// H3 - `link` with nonce `x`.
fn h3_link(
    x: Nonce,
    name: &Name,
    me: VoterId,
    voter: &Voter,
    ctx: &HubContext<'_>,
    candidate: Option<&CodeCandidate>,
    base: Step,
) -> HubResult {
    let lifetime = ctx.limits.code_lifetime;
    let account = match voter {
        Voter::Retired => {
            return HubResult::Step(Step {
                answer: gone(),
                ..base
            })
        }
        Voter::Unknown => {
            if !ctx.new_voter_allowed {
                return HubResult::Step(Step {
                    answer: Answer::too_many(ctx.retry_after),
                    ..base
                });
            }
            Account::None
        }
        Voter::Live { account } => account.clone(),
    };
    let released = match &account {
        Account::Confirmed { .. } => {
            return HubResult::Step(Step {
                answer: Answer::status(409, ErrorWord::Confirmed),
                ..base
            })
        }
        Account::Pending { nonce, code, until } if *nonce == x && in_time(*until, ctx.now) => {
            // The same code again, with the time it has left (1 at `until`: ruling R3, revised).
            let left = time_left(*until, ctx.now, lifetime);
            return HubResult::Step(Step {
                answer: Answer::link(name, code, ctx.url, left),
                ..base
            });
        }
        // Another nonce, or (unreachable after (E3)) run out: a new code, the old one is dead.
        Account::Pending { code, .. } => Some(*code),
        Account::None => None,
    };
    let Some(c) = candidate.filter(|c| free(c, me, &account, base.expired)) else {
        return HubResult::DrawAgain;
    };
    let until = until_of(ctx.now, lifetime);
    HubResult::Step(Step {
        voter: Some(Voter::Live {
            account: Account::Pending {
                nonce: x,
                code: c.code,
                until,
            },
        }),
        released,
        issued: Some(c.code),
        answer: Answer::link(name, &c.code, ctx.url, time_left(until, ctx.now, lifetime)),
        ..base
    })
}

/// H4 - `link_status` with nonce `x`.
fn h4_link_status(
    x: Nonce,
    name: &Name,
    voter: &Voter,
    ctx: &HubContext<'_>,
    base: Step,
) -> HubResult {
    let state = match voter {
        Voter::Retired => {
            return HubResult::Step(Step {
                answer: gone(),
                ..base
            })
        }
        Voter::Unknown => LinkState::Gone,
        Voter::Live { account } => match account {
            Account::Pending { nonce, until, .. } if *nonce == x && in_time(*until, ctx.now) => {
                LinkState::Pending
            }
            Account::Confirmed { nonce, .. } if *nonce == x => LinkState::Confirmed,
            _ => LinkState::Gone,
        },
    };
    HubResult::Step(Step {
        answer: Answer::link_status(name, state),
        ..base
    })
}

/// H5 - `unlink`.
fn h5_unlink(name: &Name, voter: &Voter, base: Step) -> HubResult {
    match voter {
        Voter::Retired => HubResult::Step(Step {
            answer: gone(),
            ..base
        }),
        Voter::Unknown => HubResult::Step(Step {
            answer: Answer::unlink(name),
            ..base
        }),
        Voter::Live { account } => HubResult::Step(Step {
            voter: Some(Voter::Live {
                account: Account::None,
            }),
            released: account.pending_code(),
            answer: Answer::unlink(name),
            ..base
        }),
    }
}

/// What row H6 answers to the browser page (not part of the wire).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum H6Answer {
    /// The holder is confirmed with this account.
    Confirmed,
    /// "no such code".
    NoSuchCode,
}

/// What row H6 writes and answers.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct H6Step {
    /// The holder's new state; `None`: unchanged.
    pub voter: Option<Voter>,
    /// The code the confirmation ended (free again).
    pub released: Option<Code>,
    /// The answer to the page.
    pub answer: H6Answer,
}

/// H6 - a signed-in GitHub account (its hash `account`) typed `typed`. `holder` is the stored
/// state of the voter that holds that value as its pending code (`None`: no voter does); the
/// hub runs this in that voter's one-at-a-time step. It confirms the one live voter whose
/// pending code this is, in time, at that moment; otherwise "no such code" and nothing is
/// attached. H6 is not signed by the key, so (E3)'s clean-up is not part of it.
pub fn h6_confirm(typed: &str, account: AccountHash, holder: Option<&Voter>, now: u64) -> H6Step {
    let none = H6Step {
        voter: None,
        released: None,
        answer: H6Answer::NoSuchCode,
    };
    let Some(code) = Code::from_typed(typed) else {
        return none;
    };
    match holder {
        Some(Voter::Live {
            account:
                Account::Pending {
                    nonce,
                    code: held,
                    until,
                },
        }) if *held == code && in_time(*until, now) => H6Step {
            voter: Some(Voter::Live {
                account: Account::Confirmed {
                    account,
                    nonce: *nonce,
                },
            }),
            released: Some(code),
            answer: H6Answer::Confirmed,
        },
        _ => none,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months() {
        assert_eq!(
            Month::of(0),
            Month {
                year: 1970,
                month: 1
            }
        );
        // 2026-12-19T00:00:00Z
        assert_eq!(
            Month::of(1_797_638_400),
            Month {
                year: 2026,
                month: 12
            }
        );
        // 2024-02-29T23:59:59Z and the next second
        assert_eq!(
            Month::of(1_709_251_199),
            Month {
                year: 2024,
                month: 2
            }
        );
        assert_eq!(
            Month::of(1_709_251_200),
            Month {
                year: 2024,
                month: 3
            }
        );
        // 2000-12-31T23:59:59Z, 2001-01-01T00:00:00Z
        assert_eq!(
            Month::of(978_307_199),
            Month {
                year: 2000,
                month: 12
            }
        );
        assert_eq!(
            Month::of(978_307_200),
            Month {
                year: 2001,
                month: 1
            }
        );
        let _ = Month::of(u64::MAX);
    }

    #[test]
    fn free_fails_closed() {
        let me = VoterId([1; 16]);
        let other = VoterId([2; 16]);
        let a = Code::from_bits(5);
        let b = Code::from_bits(6);
        let pend = |code| Account::Pending {
            nonce: Nonce([1; 16]),
            code,
            until: 600,
        };
        let cand = |held_by| CodeCandidate { code: a, held_by };
        // Consistent: this step's (E3) removal took exactly `a` - free again.
        assert!(free(&cand(Some(me)), me, &Account::None, Some(a)));
        // Inconsistent index, case 1: it says `me` holds `a`, but no removal took `a`.
        assert!(!free(&cand(Some(me)), me, &pend(b), None));
        assert!(!free(&cand(Some(me)), me, &Account::None, None));
        assert!(!free(&cand(Some(me)), me, &Account::None, Some(b)));
        // Inconsistent index, case 2: it says nobody holds `a`, but `me`'s own account does.
        assert!(!free(&cand(None), me, &pend(a), None));
        // Nobody holds it, and `me` does not: free.
        assert!(free(&cand(None), me, &pend(b), None));
        assert!(free(&cand(None), me, &Account::None, Some(a)));
        // Another voter's value is never free.
        assert!(!free(&cand(Some(other)), me, &Account::None, Some(a)));
        assert!(!free(&cand(Some(other)), me, &Account::None, None));
    }

    #[test]
    fn in_time_boundary() {
        // Ruling R3 (revised): issued at 1, `until` = 600; in time from 1 to 600 with 600 .. 1
        // seconds left; run out at 601.
        assert_eq!(until_of(1, 600), 600);
        assert_eq!(time_left(600, 1, 600), 600);
        assert_eq!(time_left(600, 599, 600), 2);
        assert_eq!(time_left(600, 600, 600), 1);
        // Ruling R10: a sample older than the issue second answers at most the lifetime.
        assert_eq!(time_left(600, 0, 600), 600);
        assert_eq!(time_left(u64::MAX, 0, 600), 600);
        assert_eq!(time_left(600, 0, 0), 1);
        assert!(in_time(600, 0));
        assert!(in_time(600, 600));
        assert!(!in_time(600, 601));
        assert_eq!(until_of(u64::MAX - 5, 600), u64::MAX);
        assert_eq!(until_of(7, 0), 7);
        assert_eq!(time_left(u64::MAX, u64::MAX, 600), 1);
        let v = Voter::Live {
            account: Account::Pending {
                nonce: Nonce([1; 16]),
                code: Code::from_bits(5),
                until: 600,
            },
        };
        assert_eq!(remove_run_out(&v, 600), (v.clone(), None));
        assert_eq!(
            remove_run_out(&v, 601),
            (
                Voter::Live {
                    account: Account::None
                },
                Some(Code::from_bits(5))
            )
        );
    }
}

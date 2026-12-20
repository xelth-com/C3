//! A hub in memory for the tests: the accepted crate's `check_request` and `hub_step` over two maps.
//! The end-to-end test of `c3-cli` includes this file too, behind a loopback listener.
#![allow(dead_code)]

use std::collections::BTreeMap;

use c3_votes::{
    check_request, hub_step, Answer, CaseId, Checked, HubContext, HubResult, Limits, Payload,
    StoredCase, Voter, VoterId, VoterRead,
};

/// The hub's voters and cases, and every body it was given.
#[derive(Default)]
pub struct MemHub {
    pub voters: BTreeMap<VoterId, Voter>,
    pub cases: BTreeMap<(VoterId, CaseId), StoredCase>,
    pub bodies: Vec<Vec<u8>>,
}

/// What a body asks, checked as the hub checks it; `None` for one it refuses.
pub fn asked(body: &[u8]) -> Option<(VoterId, Payload)> {
    let checked = check_request(
        body,
        &Limits::V2,
        c3_votes_client::words::verify_signed,
        |rules| rules == 1,
    );
    match checked {
        Checked::Verified(v) => Some((v.voter, v.payload.ok()?)),
        Checked::Refused(_) => None,
    }
}

impl MemHub {
    /// One request, as the accepted rows answer and store it.
    pub fn answer(&mut self, body: &[u8]) -> Answer {
        self.bodies.push(body.to_vec());
        let checked = check_request(
            body,
            &Limits::V2,
            c3_votes_client::words::verify_signed,
            |rules| rules == 1,
        );
        let req = match checked {
            Checked::Verified(v) => v,
            Checked::Refused(r) => return Answer::refusal(&r),
        };
        let voter = self
            .voters
            .get(&req.voter)
            .cloned()
            .unwrap_or(Voter::Unknown);
        let case = match &req.payload {
            Ok(Payload::Case(m)) => Some(m.case()),
            _ => None,
        };
        let stored = case.and_then(|c| self.cases.get(&(req.voter, c)).cloned());
        let read = VoterRead {
            voter: &voter,
            stored_cases: self.cases_of(&req.voter).count() as u64,
            case: stored.as_ref(),
        };
        let ctx = HubContext {
            now: 1_800_000_000,
            limits: Limits::V2,
            max_cases: 100_000,
            new_voter_allowed: true,
            retry_after: 60,
            account_secret: false,
            url: "",
        };
        let HubResult::Step(step) = hub_step(&req, &read, &ctx, None) else {
            panic!("this hub draws no code: the client asks for none");
        };
        if step.delete_cases {
            self.cases.retain(|(v, _), _| *v != req.voter);
        }
        if let Some(v) = step.voter {
            self.voters.insert(req.voter, v);
        }
        if let (Some(c), Some(s)) = (case, step.case) {
            self.cases.insert((req.voter, c), s);
        }
        step.answer
    }

    /// The cases stored for one voter.
    pub fn cases_of<'a>(&'a self, voter: &'a VoterId) -> impl Iterator<Item = &'a StoredCase> {
        self.cases
            .iter()
            .filter(move |((v, _), _)| v == voter)
            .map(|(_, c)| c)
    }
}

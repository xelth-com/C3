//! A hub in memory for the tests: the accepted crate's `check_request` and `hub_step` over two maps.
//! The end-to-end test of `c3-cli` includes this file too, behind a loopback listener.
#![allow(dead_code)]

use std::collections::BTreeMap;

use c3_votes::{
    check_request, h6_confirm, hub_step, Account, AccountHash, Answer, CaseId, Checked, Code,
    CodeCandidate, H6Answer, HubContext, HubResult, Limits, Payload, StoredCase, Voter, VoterId,
    VoterRead,
};

/// The hub's clock: it stands.
const HUB_NOW: u64 = 1_800_000_000;

/// The hub's voters and cases, and every body it was given.
#[derive(Default)]
pub struct MemHub {
    pub voters: BTreeMap<VoterId, Voter>,
    pub cases: BTreeMap<(VoterId, CaseId), StoredCase>,
    pub bodies: Vec<Vec<u8>>,
    /// Its page for the codes; `None`: it has no account secret and offers no confirmation.
    pub page: Option<String>,
    /// The bits of the next code it hands out ([`Code::from_bits`]); they go up by one.
    pub next_code: u64,
}

/// What a body asks, checked as the hub checks it; `None` for one it refuses.
pub fn asked(body: &[u8]) -> Option<(VoterId, Payload)> {
    let checked = check_request(
        body,
        &Limits::V2,
        c3_votes_client::words::verify_signed,
        |rules| (1..=c3_votes_client::RULES).contains(&rules),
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
            |rules| (1..=c3_votes_client::RULES).contains(&rules),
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
            now: HUB_NOW,
            limits: Limits::V2,
            max_cases: 100_000,
            new_voter_allowed: true,
            retry_after: 60,
            account_secret: self.page.is_some(),
            url: self.page.as_deref().unwrap_or_default(),
        };
        let step = loop {
            let code = Code::from_bits(self.next_code);
            let held_by = self.holder(code);
            match hub_step(&req, &read, &ctx, Some(&CodeCandidate { code, held_by })) {
                HubResult::Step(step) => break step,
                HubResult::DrawAgain => self.next_code += 1,
            }
        };
        if step.issued.is_some() {
            self.next_code += 1;
        }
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

    /// The voter whose pending code this is.
    fn holder(&self, code: Code) -> Option<VoterId> {
        let pending = |v: &Voter| match v {
            Voter::Live { account } => account.pending_code(),
            _ => None,
        };
        (self.voters.iter())
            .find(|(_, v)| pending(v) == Some(code))
            .map(|(id, _)| *id)
    }

    /// A signed-in GitHub account types a code on the page (row H6): whether that confirmed a voter.
    pub fn typed(&mut self, code: &str, account: [u8; 32]) -> bool {
        let holder = Code::from_typed(code).and_then(|c| self.holder(c));
        let stored = holder.and_then(|id| self.voters.get(&id));
        let step = h6_confirm(code, AccountHash(account), stored, HUB_NOW);
        if let (Some(id), Some(v)) = (holder, step.voter) {
            self.voters.insert(id, v);
        }
        step.answer == H6Answer::Confirmed
    }

    /// The account of a voter, if it is live.
    pub fn account(&self, voter: &VoterId) -> Option<&Account> {
        match self.voters.get(voter) {
            Some(Voter::Live { account }) => Some(account),
            _ => None,
        }
    }

    /// The cases stored for one voter.
    pub fn cases_of<'a>(&'a self, voter: &'a VoterId) -> impl Iterator<Item = &'a StoredCase> {
        self.cases
            .iter()
            .filter(move |((v, _), _)| v == voter)
            .map(|(_, c)| c)
    }
}

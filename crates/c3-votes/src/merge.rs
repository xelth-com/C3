//! The merge of section 6: a case message into the stored case of a live voter.
//!
//! The limit of tokens is a parameter ([`Limits::max_tokens`]); nothing here names a number.

use std::collections::BTreeSet;

use crate::limits::Limits;
use crate::payload::{CaseContent, CaseMessage, Outcome, Token};

/// `C` of a case: `nothing`, `one(outcome)` or `disputed`.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Merged {
    /// No message has exactly `U` and `V` (or none has been joined since `U` or `V` grew).
    Nothing,
    /// The messages with exactly `U` and `V` all have this sent outcome.
    One(Outcome),
    /// Two messages with exactly `U` and `V` have different sent outcomes.
    Disputed,
}

impl Merged {
    /// The join `⊔` of section 6: `nothing ⊔ x = x`, `one(o) ⊔ one(o) = one(o)`,
    /// `one(o) ⊔ one(p) = disputed` for `o ≠ p`, `disputed ⊔ x = disputed`; commutative.
    pub fn join(self, other: Merged) -> Merged {
        match (self, other) {
            (Merged::Nothing, x) | (x, Merged::Nothing) => x,
            (Merged::Disputed, _) | (_, Merged::Disputed) => Merged::Disputed,
            (Merged::One(o), Merged::One(p)) => {
                if o == p {
                    Merged::One(o)
                } else {
                    Merged::Disputed
                }
            }
        }
    }
}

/// A stored case of a live voter: `(U, V, C)` or `over`. An absent case is `None` wherever a
/// case is read; the merge reads it as `(U = {}, V = 0, C = nothing)`.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum CaseState {
    /// `(U, V, C)`.
    Open {
        /// `U`: the union of the tokens of the accepted messages.
        seen: BTreeSet<Token>,
        /// `V`: the highest rules number among them.
        rules: u64,
        /// `C`.
        merged: Merged,
    },
    /// `over`: keeps no tokens and never counts; only a `forget` removes it.
    Over,
}

/// The `state` of a case message's answer (section 6, step 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CaseAnswer {
    /// `C = one(o)` and `o` has players: the case counts.
    Counts,
    /// `C = one(o)` and `o` is the empty outcome.
    Empty,
    /// `C = nothing`.
    Incomplete,
    /// `C = disputed`.
    Disputed,
    /// The case is `over`.
    Over,
}

impl CaseAnswer {
    /// The word on the wire.
    pub fn as_str(&self) -> &'static str {
        match self {
            CaseAnswer::Counts => "counts",
            CaseAnswer::Empty => "empty",
            CaseAnswer::Incomplete => "incomplete",
            CaseAnswer::Disputed => "disputed",
            CaseAnswer::Over => "over",
        }
    }

    /// The value of a word on the wire; `None` for any other text.
    pub fn from_wire(word: &str) -> Option<CaseAnswer> {
        Some(match word {
            "counts" => CaseAnswer::Counts,
            "empty" => CaseAnswer::Empty,
            "incomplete" => CaseAnswer::Incomplete,
            "disputed" => CaseAnswer::Disputed,
            "over" => CaseAnswer::Over,
            _ => return None,
        })
    }
}

impl CaseState {
    /// The `state` an answer names for this case.
    pub fn answer(&self) -> CaseAnswer {
        match self {
            CaseState::Over => CaseAnswer::Over,
            CaseState::Open { merged, .. } => match merged {
                Merged::Nothing => CaseAnswer::Incomplete,
                Merged::Disputed => CaseAnswer::Disputed,
                Merged::One(o) if o.has_players() => CaseAnswer::Counts,
                Merged::One(_) => CaseAnswer::Empty,
            },
        }
    }

    /// The case counts: `C = one(o)` and `o` has players.
    pub fn counts(&self) -> bool {
        self.answer() == CaseAnswer::Counts
    }
}

/// Merges one case message (its rules number `N` and its content) into the case `case`
/// (`None`: absent), section 6:
/// 1. the case is `over`, or the message says `over`, or `U ∪ S` has more than
///    `limits.max_tokens` tokens: the case is `over`;
/// 2. otherwise `U' = U ∪ S`, `V' = max(V, N)`,
///    `C' = (C if U' = U and V' = V, else nothing) ⊔ (one(o) if S = U' and N = V', else nothing)`.
pub fn merge(
    case: Option<&CaseState>,
    rules: u64,
    content: &CaseContent,
    limits: &Limits,
) -> CaseState {
    let (seen, outcome) = match content {
        CaseContent::Over => return CaseState::Over,
        CaseContent::Seen { seen, outcome } => (seen, outcome),
    };
    let empty = BTreeSet::new();
    let (u, v, c) = match case {
        Some(CaseState::Over) => return CaseState::Over,
        None => (&empty, 0, Merged::Nothing),
        Some(CaseState::Open {
            seen: u,
            rules: v,
            merged: c,
        }) => (u, *v, c.clone()),
    };
    let union: BTreeSet<Token> = u.union(seen).copied().collect();
    if union.len() > limits.max_tokens {
        return CaseState::Over;
    }
    let new_rules = v.max(rules);
    let kept = if union == *u && new_rules == v {
        c
    } else {
        Merged::Nothing
    };
    let this = if *seen == union && rules == new_rules {
        Merged::One(outcome.clone())
    } else {
        Merged::Nothing
    };
    CaseState::Open {
        seen: union,
        rules: new_rules,
        merged: kept.join(this),
    }
}

/// [`merge`] for a whole message.
pub fn merge_message(case: Option<&CaseState>, msg: &CaseMessage, limits: &Limits) -> CaseState {
    merge(case, msg.rules(), msg.content(), limits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::payload::Player;

    fn tok(n: u8) -> Token {
        Token([0, 0, 0, 0, 0, 0, 0, n])
    }

    fn set(ns: &[u8]) -> BTreeSet<Token> {
        ns.iter().map(|&n| tok(n)).collect()
    }

    fn outcome(k: u8) -> Outcome {
        if k == 0 {
            return Outcome::EMPTY;
        }
        // Two distinct outcomes with players: who proved unit 1.
        let (a, b) = if k == 1 {
            (vec![1], vec![])
        } else {
            (vec![], vec![1])
        };
        Outcome::new(
            1,
            vec![
                Player::new("aa", a, vec![], vec![]).unwrap(),
                Player::new("bb", b, vec![], vec![]).unwrap(),
            ],
        )
        .unwrap()
    }

    #[derive(Clone, Debug)]
    enum Msg {
        Seen(Vec<u8>, u64, u8),
        Over(u64),
    }

    fn content(m: &Msg) -> (u64, CaseContent) {
        match m {
            Msg::Seen(s, n, o) => (
                *n,
                CaseContent::Seen {
                    seen: set(s),
                    outcome: outcome(*o),
                },
            ),
            Msg::Over(n) => (*n, CaseContent::Over),
        }
    }

    fn run(msgs: &[&Msg], limits: &Limits) -> Option<CaseState> {
        let mut state: Option<CaseState> = None;
        for m in msgs {
            let (n, c) = content(m);
            state = Some(merge(state.as_ref(), n, &c, limits));
        }
        state
    }

    /// G3 as a function of the set, written apart from the merge: the oracle the explorer keeps.
    fn oracle(msgs: &[&Msg], limits: &Limits) -> Option<CaseState> {
        if msgs.is_empty() {
            return None;
        }
        let mut u = BTreeSet::new();
        let mut v = 0;
        for m in msgs {
            match m {
                Msg::Over(_) => return Some(CaseState::Over),
                Msg::Seen(s, n, _) => {
                    u.extend(set(s));
                    v = v.max(*n);
                }
            }
        }
        if u.len() > limits.max_tokens {
            return Some(CaseState::Over);
        }
        let at_top: Vec<Outcome> = msgs
            .iter()
            .filter_map(|m| match m {
                Msg::Seen(s, n, o) if set(s) == u && *n == v => Some(outcome(*o)),
                _ => None,
            })
            .collect();
        let merged = match at_top.first() {
            None => Merged::Nothing,
            Some(first) if at_top.iter().all(|o| o == first) => Merged::One(first.clone()),
            Some(_) => Merged::Disputed,
        };
        Some(CaseState::Open {
            seen: u,
            rules: v,
            merged,
        })
    }

    fn permutations<'a>(items: &[&'a Msg]) -> Vec<Vec<&'a Msg>> {
        if items.len() <= 1 {
            return vec![items.to_vec()];
        }
        let mut out = Vec::new();
        for i in 0..items.len() {
            let mut rest = items.to_vec();
            let first = rest.remove(i);
            for mut p in permutations(&rest) {
                p.insert(0, first);
                out.push(p);
            }
        }
        out
    }

    /// Every set of up to three messages over three tokens, two rules numbers and three
    /// outcomes (with `over` and a token limit of 2), in every order and with a repeat: the
    /// merge equals the set function of G3 (plus merge step 1's size rule).
    #[test]
    fn merge_is_the_set_function_of_g3() {
        let limits = Limits {
            max_tokens: 2,
            ..Limits::V2
        };
        let mut msgs = Vec::new();
        let subsets: [&[u8]; 6] = [&[1], &[2], &[3], &[1, 2], &[1, 3], &[2, 3]];
        for s in subsets {
            for n in [1, 2] {
                for o in 0..3 {
                    msgs.push(Msg::Seen(s.to_vec(), n, o));
                }
            }
        }
        msgs.push(Msg::Over(1));
        msgs.push(Msg::Over(2));
        let all: Vec<&Msg> = msgs.iter().collect();
        let mut checked = 0;
        for i in 0..all.len() {
            for j in i..all.len() {
                for k in j..all.len() {
                    let mut set: Vec<&Msg> = vec![all[i]];
                    if j > i {
                        set.push(all[j]);
                    }
                    if k > j {
                        set.push(all[k]);
                    }
                    let want = oracle(&set, &limits);
                    for order in permutations(&set) {
                        assert_eq!(run(&order, &limits), want, "{order:?}");
                        // A repeat changes nothing.
                        let mut again = order.clone();
                        again.push(order[0]);
                        assert_eq!(run(&again, &limits), want, "{again:?}");
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 40_000, "{checked}");
    }

    #[test]
    fn join_table() {
        let o = Merged::One(outcome(1));
        let p = Merged::One(outcome(2));
        for x in [Merged::Nothing, o.clone(), p.clone(), Merged::Disputed] {
            assert_eq!(Merged::Nothing.join(x.clone()), x);
            assert_eq!(x.clone().join(Merged::Nothing), x);
            assert_eq!(Merged::Disputed.join(x.clone()), Merged::Disputed);
            assert_eq!(x.clone().join(Merged::Disputed), Merged::Disputed);
        }
        assert_eq!(o.clone().join(o.clone()), o);
        assert_eq!(o.clone().join(p.clone()), Merged::Disputed);
        assert_eq!(p.join(o), Merged::Disputed);
    }

    #[test]
    fn answer_states() {
        let l = Limits::V2;
        let s = |ns: &[u8], o| CaseContent::Seen {
            seen: set(ns),
            outcome: outcome(o),
        };
        let counts = merge(None, 1, &s(&[1], 1), &l);
        assert_eq!(counts.answer(), CaseAnswer::Counts);
        assert!(counts.counts());
        assert_eq!(merge(None, 1, &s(&[1], 0), &l).answer(), CaseAnswer::Empty);
        let inc = merge(Some(&counts), 1, &s(&[2], 1), &l);
        assert_eq!(inc.answer(), CaseAnswer::Incomplete);
        let dis = merge(Some(&counts), 1, &s(&[1], 2), &l);
        assert_eq!(dis.answer(), CaseAnswer::Disputed);
        // A higher rules number with the same tokens: the old outcome no longer counts.
        let higher = merge(Some(&counts), 2, &s(&[1], 2), &l);
        assert_eq!(higher, merge(None, 2, &s(&[1], 2), &l));
        // A lower rules number or a strict subset never counts again (G4).
        let lower = merge(Some(&higher), 1, &s(&[1], 2), &l);
        assert_eq!(lower, higher);
        let over = merge(Some(&counts), 1, &CaseContent::Over, &l);
        assert_eq!(over.answer(), CaseAnswer::Over);
        assert_eq!(merge(Some(&over), 1, &s(&[1], 1), &l), CaseState::Over);
        for w in ["counts", "empty", "incomplete", "disputed", "over"] {
            assert_eq!(CaseAnswer::from_wire(w).unwrap().as_str(), w);
        }
        assert_eq!(CaseAnswer::from_wire("Counts"), None);
    }

    fn tokens(n: usize, from: u64) -> BTreeSet<Token> {
        (0..n as u64)
            .map(|i| Token((from + i).to_be_bytes()))
            .collect()
    }

    /// Section 6 step 1 at the production limit: a union of 1024 tokens stays a case, 1025 is
    /// `over`.
    #[test]
    fn union_at_the_limit_and_one_past() {
        let l = Limits::V2;
        let a = CaseContent::Seen {
            seen: tokens(1000, 0),
            outcome: Outcome::EMPTY,
        };
        let first = merge(None, 1, &a, &l);
        let b24 = CaseContent::Seen {
            seen: tokens(24, 1000),
            outcome: Outcome::EMPTY,
        };
        match merge(Some(&first), 1, &b24, &l) {
            CaseState::Open { seen, .. } => assert_eq!(seen.len(), 1024),
            other => panic!("{other:?}"),
        }
        let b25 = CaseContent::Seen {
            seen: tokens(25, 1000),
            outcome: Outcome::EMPTY,
        };
        assert_eq!(merge(Some(&first), 1, &b25, &l), CaseState::Over);
    }
}

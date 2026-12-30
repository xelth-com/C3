//! Arena votes, variant B - the client's pure functions.
//!
//! The contract is `.collab/arena/votes-b.md` (frozen 2026-12-19) with the coordinator's rulings
//! R1-R58 (`.collab/votes-b/state.md`, `github.md`); the obligations are `docs/votes-client.md`. This
//! crate is every decision of the client as a function with named results, so that the edge in
//! `crates/c3` only reads and writes what these functions say:
//! - [`words`]: the key from its seed - public key, voter id, `mac` - and the words derived from
//!   it (mark, case id, token), the signature of a payload (section 1, section 7);
//! - [`canon`] (feature `records`): section 8's canonical texts and the case digest from the raw
//!   JSON values of the two record files (ruling R20);
//! - [`cases`] (feature `records`): one task's records read into cases - the predicates of
//!   section 1, the evidence, the tokens, the sent outcome (E5, E8, E9, R5, R6, R22) and the
//!   snapshot;
//! - [`rows`]: the rows of section 5 (C0-C7) as decisions over one key-state read, the answer
//!   table of section 7, the bytes of the key file and of a message file (section 4);
//! - [`github`]: row C6, the GitHub requests' column of that table and the turns of the waiting.
//!
//! Nothing here is impure: no file, lock, clock, network, environment, randomness or printing.
//! The files' bytes, the time, the random number of a due time and the run's facts come in as
//! arguments.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod github;
pub mod rows;
pub mod words;

#[cfg(feature = "records")]
pub mod canon;
#[cfg(feature = "records")]
pub mod cases;

/// The rules number of this build (ruling R19): the way units are counted and the build's lists of
/// models together. A build that changes either raises it, and the hub's accepted list with it.
///
/// 2 (0.4.0): the engine `qwen`, two hosts and five models came into the lists; the counting is
/// that of 1.
pub const RULES: u64 = 2;

pub use rows::{KeyRef, KeyView};
pub use words::Key;

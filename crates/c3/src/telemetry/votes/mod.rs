//! Arena votes, variant B: the edge of the client. The obligations are in `docs/votes-client.md`
//! (K1-K27), the decisions in the pure crate `c3-votes-client`; this module reads and changes the
//! files ([`files`]), posts ([`wire`]), names the players by the build's own lists ([`names`]) and
//! carries the decisions out ([`client`]).
//!
//! A run asks [`Run::read`] once when it starts. A consultation then calls [`Run::start`] and, before
//! its entry is committed, [`Run::mark_for_entry`]; `c3 consult`, `c3 findings` after a decision and
//! `c3 arena` call [`Run::end`] once, after their own output. [`forget`] is `c3 arena --forget` and
//! the first step of `c3 forget-me`; [`confirm_github`] and [`forget_github`] are the two GitHub
//! commands of `c3 arena`. Nothing else makes or sends anything.

mod client;
mod files;
mod names;
mod wire;

pub use client::{
    confirm_github, facts, forget, forget_github, key_here, key_trouble, sent, status_line, Run,
    Tools, BUILD_ON,
};
pub use files::{Disk, Home, RealDisk};
pub use names::tables;
pub use wire::Reply;

/// The home of this user's votes.
pub fn home() -> Home {
    Home::at(&super::telemetry_dir())
}

#[cfg(test)]
mod test_hub;
#[cfg(test)]
mod tests;

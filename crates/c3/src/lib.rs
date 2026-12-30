//! C3 runtime library.
//!
//! The runtime modules that build on `c3-core`'s types and formats. [`providers`]
//! is implemented (milestone 1); [`cli`] holds the clap argument structs and the
//! `run` entry point of every subcommand so the binary in `c3-cli` only dispatches;
//! the other modules are named here so the crate's shape matches the design and
//! later milestones drop in without moving code.

// The dry-run `sessions.json` entry preview is one large `json!{...}` literal whose macro
// expansion needs more than the default 128-deep recursion budget.
#![recursion_limit = "256"]

pub mod providers;

pub mod cli;
pub mod dashboard;
pub mod roster_session;
pub mod roster_tree;

pub mod engines;

pub mod http_engine;

pub mod liveness;

pub mod consult;

pub mod findings_tool;

pub mod scoreboard;

pub mod arena;

pub mod hook;

pub mod panel;

pub mod router;

pub mod c3config;

pub mod index;

pub mod pack;

pub mod telemetry;

pub mod update;

pub mod maintain;

pub mod mcp;

pub mod work;

pub mod finish;

pub mod ci_check;

pub mod bounded;

pub mod setup;

pub mod state_dir;

pub(crate) mod contain;

pub(crate) mod unicode;

pub mod budget;

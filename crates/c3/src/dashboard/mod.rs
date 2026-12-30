//! `c3 dashboard`: a read-only page on this machine - plans, models, what runs, health. The binary
//! serves it itself on 127.0.0.1 while the command runs ([`server`]); it reads the files that exist
//! ([`collect`]) and starts no vendor CLI, no quota probe and no network call. The projects it looks
//! into are kept in one machine-wide list ([`projects`]).

pub mod collect;
pub mod forecast;
pub mod projects;
pub mod server;

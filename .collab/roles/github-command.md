# Role: the command

Read what runs when a person types `c3 arena --confirm-github` or `--forget-github`:
`crates/c3/src/cli/arena.rs`, `crates/c3/src/telemetry/votes/client.rs` (from "C6, the GitHub commands"; also `c7` and
the forget it shares with the sender since this change), `votes/wire.rs` (`address`), `crates/c3/src/telemetry/lines.rs`
(the variants `Github`, `GithubRefused`, `Code`, `NotInTime` and their hints), the tests in `votes/tests.rs`,
`votes/test_hub.rs`, `crates/c3-cli/tests/arena_votes.rs`.

The texts: `.collab/arena/votes-b.md` (frozen) row C6, note (g), C7, section 7's table; `.collab/votes-b/github.md`
R49-R54 and the erratum; `docs/votes-client.md` K24-K27.

Look for: the key's seed or the attempt's nonce in any line, Debug output, error text or file; an answer of a hostile or
broken hub (any status, body, `url`, `Retry-After`, a body that repeats the nonce, control characters, a very long
value) that makes the command print something it must not, end with the wrong exit code, wait longer than ten minutes
plus one request, or write a file; a GitHub request sent in a run that is not allowed or with a key that is not the
usable active one; a line that says more than this run received, did or read; a change in what the SENDER or
`--forget` do, now that `c7` and its forget are shared functions; a test that would pass with the behaviour broken.

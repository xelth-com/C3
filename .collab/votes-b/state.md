# Task `votes-b` - decisions

## 2026-12-19 - the council on "where does the text stop" (brief 15; replies 16, 17, 19, 20; 18 failed on quota)

Asked after three passes of the acceptor on the text (blocker+major: 15, 10, 11; pass 3 without a counterexample at
the level of the tables). Four of four usable replies choose the same path - gpt-6.3-astra calls it D, "a bounded
revision of B"; GLM-5.4, mistral-large-4 and DeepSeek-Flash call it B with an erratum first. The coordinator
(claude-fable-5-2) is the judge and takes it:

1. **One bounded erratum, then the text is frozen.** Eleven decisions E1..E11 for F14-1..12 (draft 9). The
   acceptor's closure pass reads the erratum, not the whole text again. The text is reopened only for a concrete
   counterexample, for two results it allows where one was meant, or for a changed product decision.
2. **The layer below is code.** A small pure crate that the hub and C3 both use: encoding, decoding and validating
   the six payloads and the answers (own strict parsers, no `serde_json` in it - F17-5), the merge with its limits
   as a parameter (F16-2, F17-4), the hub's rows as a function. Nothing impure and no policy in it: no clock, no
   files, no HTTP; the closed list, the rules number, caps and delays are inputs (F17-2, F19-2).
3. **What only C3 does stays in C3, once**: key files, message files, the predicates over the records. Their
   decisions are pure functions over what was read, with named results (F20-3); real-file-system tests cover the
   two assumptions - a key-state read is one step, a file operation happened or it did not (F19-4).
4. **Sections 7 and 8 stay** - they are what an independent encoder is written from (F17-3). Beside the crate: a
   table "sentence of sections 6-8 -> the test that pins it".
5. **Independent checks stay independent** (F16-1, F19-1, F19-5, F20-1): the vectors are written from the text by a
   script that is not the crate, before the crate; vectors at each limit and one past it (1024/1025 tokens,
   200/201 units, 32/33 players, 32768/32769 bytes); negative parser vectors (a member name twice, U+0085,
   U+FEFF); at least one whole, decided, contested ledger fixture with an independently worked-out payload and its
   empty and ineligible neighbours. The explorer steps through the crate's merge and KEEPS its set-function oracle
   (where F19-5 and F20-1 pull apart, this is the answer to both); the planted rule changes are planted again.
6. **Sharing** (F17-6, F20-4): the hub takes the crate by git at an annotated tag, the real pin is the commit in
   its committed `Cargo.lock`, `--locked` in CI, and its CI runs the crate's tests by name; vectors and the table
   live in the crate's directory. A change that touches canonical bytes is a new prefix and a new rules number.
7. **Stopping rule**: per object (this text, the crate, the hub, the client) one decision pass and one closure
   pass. A finding counts when it is C (a counterexample to sections 1-6 under the two assumptions), D (an open
   decision that touches consent, the hub's storage or fixed bytes) or M (code against a vector, the oracle or a
   frozen sentence). U (unspecified one layer down) becomes a vector, not a sentence. If the crate's closure pass
   repeats a kind: the crate's tested behaviour is frozen as the reference, open M become tracked bugs with failing
   tests, and scope is cut before method is changed again (first candidate: the GitHub confirmation, later).

Open check (GLM's RC1): `cargo tree -e features -i serde_json` in the hub's repository - moot while the crate has
no `serde_json`.

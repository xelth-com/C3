# Role: the decisions

Read the pure layer and its vectors against the texts, nothing else:
`crates/c3-votes-client/src/github.rs`, `rows::not_allowed` and `allowed` in `crates/c3-votes-client/src/rows.rs`,
`crates/c3-votes-client/tests/github.rs`, `crates/c3-votes-client/vectors/github.json` (its format: the section
`github.json` of `vectors/README.md`).

The texts: `.collab/arena/votes-b.md` (frozen) - section 1 "allowed", section 5 row C6 and note (g), section 7 the table
"What C3 does with an answer", third column; `.collab/votes-b/github.md` - R49, R51 and the erratum.

Look for: an input (state, run facts, intake; request and answer class; a sequence of answers with their latencies) for
which the code, a vector and the text do not say the same; a vector whose expected value is wrong by the text; a wrong
implementation the vectors would still pass (name it); a caller of `allowed` whose result changed with the reshaping;
anything the test accepts without checking (a vector kind it skips, a count it does not hold).

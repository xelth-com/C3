# release 0.2.28 - acceptance

**Purpose:** acceptance before a release. Verdict ACCEPT or HOLD. You are the acceptor. The change is the patch named in this
prompt (against `4ed42ef` = v0.2.27, new files included); two diff reviews by other labs came before you.

## The object

Read the top section `[0.2.28]` of `CHANGELOG.md` first: every sentence there is a promise to a user, and the object is that
these hold. The parts: the way in for ideas and faults (`c3 suggest`, the hint in the session-start line, the rules in two
skills); runs of a worker without a result (`crates/c3/src/work/arena.rs`, `push_kind`); `c3 work --record`; the wait bound of
two MCP tools; the quiet end when the reader of the output has gone (`set_panic_hook`, `only_reads`); the shorter
`coordinate` skill with `hosts.md`; `unicode::garbles_a_line`.

## What was read and run before you

- Diff review 1 (Mistral Large 4, `05-vibe-diff-review.md`): ACCEPT, six findings; five fixed: `work --record | head` still
  panicked; a `y` from a pipe sent a text; the CHANGELOG said the panic hint without its condition; a discard of a run
  that never ran counted as rework; the hub's error words had their own weaker filter. Rejected: the hint in a child
  session - `c3 hook` prints nothing there.
- Diff review 2 (Qwen 4 Max, `06-claudecode-diff-review.md`): ACCEPT, six findings, all answered: the same pipe case;
  an applied run without a result was missing in the texts; `--explain coordinate` did not print the hosts' rules (now it
  does); `--recommend` did not name runs without an answer (now it does); the pipe test could pass by luck (now the reader is
  closed before the start); `workers.md` led past looking at what a broken-off run left.
- Tests: clippy `-D warnings` clean; 2411 tests passed, 1 failed on this board only (`branches`,
  `descriptions_are_exact_and_odd_names_address_their_own_key`: Debian's git 2.39.5 itself drops a `\r` when it reads a
  config value). CI on Linux and Windows runs beside you.

## What to decide

1. Can anything be sent to the makers without a clear yes of the person, or other bytes than were shown?
2. `push_kind`: does every combination of status, apply state, check, tamper and discard reason land where the CHANGELOG
   says? Is there one where a worker's bad work, once judged, no longer counts?
3. `set_panic_hook`: can `exit(0)` cut something a reading command still had to write, release or say?
4. Did the fixes of the two reviews bring something new? Nobody but their author has read them.
5. Do the skills tell a coordinator anything that is wrong or that weakens a needed confirmation ("Do not ask for a yes you
   already have", "How a worker waits")?

## Known limits - no findings

- The 20,000-character cut of Claude Code is another project's report; the text says so.
- The kind of a text is a word in it; the hub does not know it. Taking back one single text is not possible yet.
- A worker's run without a result that nobody looked at counts as no answer: the operator's rule of 2026-12-25.
- No run against the live hub was made: a text goes there only with the operator's yes.

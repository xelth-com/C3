# State visibility and the published directory

Status: decided 2026-12-13 by the repository owner, generalised from the xelixir publication
(panel 'c3-repo-publish-2026-12-13', four seats, 4/4 ADVISE) and confirmed by the implementation
that followed it. Revised the same day after the Astra consultation
('c3-state-visibility-2026-12-13', verdict ADVISE - 3 blockers, 6 major, 3 minor): the model
stands, the rollout is rewritten. This file records decisions; it does not amend
"docs/DESIGN.md", which changes only through a consultation on the 'c3-design' task.

## 1. Why there is a rule at all

C3 writes three different kinds of file into a repository it works on:

1. **The project's working state** - '.c3/': the nine manifests, the journal, the runtime notes,
   the scouts, the hand-off snapshots, the code index cache.
2. **The collaboration ledger** - '<collab>/<task>/': 'sessions.json', 'findings.json', the
   handoffs, the work runs, the reviewer packs.
3. **The project's own documents** - the contracts, the protocols, the procedures that say how to
   build the program, how to run it and how to recover it.

Only the third kind belongs in a repository that other people clone. The first two are the tool's
working memory: large, changing every hour, addressed to the developer. The owner calls the first
two 'мусор' (garbage) and defines it exactly:

> 'под мусором я понимал всё что нужно разработчику и не нужно тому кто просто хочет собрать
> программу и ей пользоваться'

That definition is the publication criterion of this document. Everything else follows from it.

## 2. The three layers

| Layer | Path | In git? | Content |
|---|---|---|---|
| The C3 state | '.c3/' | **no** - the whole folder is git-ignored | the nine manifests, the journal, the ledger ('collab/'), the scouts, the snapshots, the index cache |
| The legacy ledger root | '.collab/' | **no** - it is consolidated into '.c3/collab/' and leaves the index | the ledger of the old default location |
| The published documents | 'c3/' | **yes** | only the documents that travel with the repository |

The owner's wording fixes both ends of the model:

> 'все файлы в .c3 пусть летят в гит а вот папки остаются недоступными'

> 'для отправки в гит нужна другая директория пусть c3 без точки в которой будут только те файлы
> которые едут в гит'

Two consequences that are easy to get wrong, so they are stated explicitly:

- **'files fly to git' means the CONTENT, not the location.** A document that travels is *copied*
  into 'c3/'; the authoritative copy stays in '.c3/'. The repository never carries '.c3/' itself.
- **'folders stay inaccessible' means no folder of '.c3/' is published.** Only files are. A
  directory of documents is published as the files it contains, under 'c3/'.

This supersedes the direction of 2026-12-12 ('the whole C3 trace is local garbage'): the state is
invisible, but the documents it holds are published - through 'c3/', never through '.c3/'.

The consultation confirmed the three alternatives it ranked: **a separate 'c3/' with a reviewed
allowlist is preferred**; selectively tracking files inside '.c3/' is rejected (one namespace for
private and public material, and every future top-level file becomes a disclosure risk); keeping
everything private is rejected (a clean clone would lose the procedures and contracts needed to
build and operate the program).

## 3. What stays visible and what stays invisible

### Visible - published into 'c3/'

- the contracts: the interfaces between the components, the data model, the error semantics;
- the protocols: wire formats, handshakes, the state machines around them;
- the procedures a builder or an operator needs: build, test, deploy, run, back up, recover;
- the knowledge-bearing manifests as **snapshots**: 'ARCHITECTURE.md', 'CONTEXT.md',
  'OPERATIONS.md', 'DEPLOY_CHECKLIST.md';
- an index ('c3/README.md') that says what is published and what is not.

### Invisible - stays in '.c3/', never in git

- the working manifests 'ROADMAP.md', 'TECH_DEBT.md', 'JOURNAL.md', 'ENVIRONMENT.md',
  'RUNTIME_STATE.md': they are the project's own process, and a snapshot of them goes stale;
- the collaboration ledger: every session, finding, hand-off, reviewer pack and work run;
- the vendor trees, the device captures, the scout folders, the index cache, the hand-off
  snapshots;
- everything that carries a live credential value.

## 4. The publication criterion

One test: **does a person who wants to build the program and use it need this document?**

- Yes -> publish it into 'c3/'.
- No -> it stays in '.c3/'.
- Undecided -> it stays in '.c3/'. The default is invisible; publishing is a decision, never a
  side effect of a glob.

The criterion is applied per document, not per folder and not per project. A folder of drafts is
invisible; one of its files may still be published.

Two rules keep the published tree from rotting:

- **The publish list is explicit** - a reviewed list of documents, not a glob over the state
  folder. A glob would publish 15 MB of drafts and client material the first time it ran.
- **A published document carries no live value.** It names a credential by its variable, never by
  its value.

## 5. How a tracked file may cite the state

The repository is read by people who do not have '.c3/'. A citation that resolves into the
invisible state is a broken promise, so a citation has three legal forms:

| Form | Example | When |
|---|---|---|
| published path | 'c3/contracts/android-agent-shape.md' | the document is published |
| neutral phrase | 'the self-repair lead protocol', 'the operator-local C3 state' | the document is developer-only |
| bare folder mention | 'the local .c3/ folder' | the text describes the layout and promises no file |

Forbidden: '.c3/<path>' in a tracked file. A bare '.c3/' is allowed because it names the folder,
not a file - and a literal that is the object of a test (a policy fixture) is allowed too, with
the test as the reason.

**Amendment (F01-10).** A blanket textual ban is wrong for C3 itself: 29 tracked Rust files carry
matching path text, and CLI help, resolver documentation and compatibility fixtures describe the
real local paths. The validator must distinguish a **reader-facing reference** (forbidden) from an
**implementation literal** (allowed) and from a **historical fixture** (allowed). The exceptions
are narrow, reviewed and tested in both directions - false positives and genuinely broken
citations.

## 6. The manifest snapshots

Four manifests are published as snapshots, byte for byte:

| Manifest | Published as |
|---|---|
| 'ARCHITECTURE.md' | 'c3/ARCHITECTURE.md' |
| 'CONTEXT.md' | 'c3/CONTEXT.md' |
| 'OPERATIONS.md' | 'c3/OPERATIONS.md' |
| 'DEPLOY_CHECKLIST.md' | 'c3/DEPLOY_CHECKLIST.md' |

The authoritative copy stays at '.c3/<NAME>.md', because that is where the tool edits it
('c3 manifest'). The snapshot exists so that the repository can be read without the state. A
snapshot that no longer matches its manifest is a stale promise: the pre-finish check refuses the
commit until the publish script runs again.

The other five manifests are not published. A mirrored 'ROADMAP.md' goes stale the day after it is
written, and a stale document in a published tree is worse than a missing one. (That was the
deciding argument in the panel: the mirror under '.eck/' had already rotted.)

**Amendment (F01-6).** Byte-identical copies and the ban on private citations collide: today
'CONTEXT.md' holds three private path references and 'DEPLOY_CHECKLIST.md' four. The resolution
ordered by the consultation is to make the four authoritative documents **publication-safe before
copying them**, to define the byte and line-ending contract explicitly (the repository applies
text normalisation, so the working file and the staged blob are not the same bytes), and to keep a
**tracked public digest inventory** for the clone-side check. In a clean clone the equality with
the private original cannot be proven - the check is reported as *unavailable* there, and the
published hashes and links are verified independently.

## 7. The gate

Five checks:

1. the private state and the ledger are not tracked;
2. no tracked file cites '.c3/<path>' (narrow, reviewed exceptions for layout descriptions,
   implementation literals and fixtures);
3. every 'c3/...' citation resolves **in the tree that will be committed**, and 'c3/' is not
   git-ignored;
4. the four snapshots match the manifests they copy (where the originals exist);
5. no live credential value appears in the published tree.

**Ownership (amended by the consultation).** The ranking is **hybrid first**, tool-only second,
script-only third. A repository script alone is bypassable and, as it stands, runs before the
staging; a tool-only implementation imposes repository-specific semantics on every project.

| Check | Enforcement |
|---|---|
| 1. private state absent | mandatory in 'finish' after staging, advisory in 'doctor', repeated in CI |
| 2. private citations | repository policy with narrow literal and fixture exceptions |
| 3. public references | shared validator over the tracked destinations and the effective ignores |
| 4. snapshot equality | publisher-side comparison against the authoritative inputs where they exist |
| 5. credentials | the existing staged gate plus a full scan of the published tree |

Two rules come out of this: **'--skip-checks' must never bypass the exclusion of the private
roots**, and the validator must look at the staged tree - including files staged earlier - not at
the working directory.

## 8. The decisions for C3 itself

**D1 - The ledger root resolves to '.c3/collab/', with backward-compatible discovery.**
New repositories get the new default; an existing repository keeps its history. The effective root
is resolved in ONE place, for every caller - CLI, MCP, 'work', hooks, 'doctor', 'init', detached
runs and the generated resume commands. The order: an explicit flag wins; then the persisted
repository choice; then the sole populated root. Neither populated -> '.c3/collab/' is selected;
both populated -> the tool refuses to write until the operator chooses. Read-only commands
diagnose the ambiguity instead of failing. Interoperability with the older plugin ('.collab/')
is preserved until the plugin switches roots.

**D2 - 'c3 init' provisions the layout; it does not mutate the index.**
It provisions the selected layout and the root-anchored ignore rules, and it *reports* tracked
legacy entries and offers an explicit migration. **It never removes the operator's indexed
evidence silently** - the index removal is an explicit coordinator migration, and the unrelated
staged changes are preserved.

**D3 - 'c3 finish' never commits the invisible layer.** (Amended - the consultation calls this
essential.) When this was written 'finish' ran 'git add -A' (since 0.4.0 it stages tracked changes only, unless
'--include-untracked' is given), which honours '.gitignore': '.c3/' is safe by accident, '.collab/' and a ledger root outside the conventional paths are not.
'finish' must exclude '.c3', '.collab', the legacy state and **every declared in-repository
ledger root** from the broad staging, inspect the **complete index immediately before the
commit**, and refuse any remaining private entry - regardless of '--skip-checks'. A staged
*removal* of those entries is preserved, not undone.

**D3a - The bulk unstage is replaced, not patched.** (F01-4.) 'finish::git::unstage' appends
every path to one 'git reset -q -- <paths>' (78 041 characters for the 1164 ledger entries here),
treats *any* failed reset as an unborn-branch case, and restores the removed index entries from
HEAD. For a privacy migration it must not be used at all: the staged deletions are preserved
directly, the remaining bulk operations use NUL-delimited path input or bounded batches, and an
unborn HEAD is distinguished explicitly before any fallback.

**D4 - 'c3 doctor' reports the visibility layout.** Read-only by default: both roots, the
effective ignores, the tracked entries, the ambiguity, the publication status and whether the
snapshot verification is available.

**D5 - 'c3/' (no dot) is a first-class name for the tool** - the recognised default for an
opted-in publication. The tool must not claim an unrelated existing directory (see D9).

**D6 - C3's own repository adopts the model** - after the prerequisites in section 10.

**D7 - '.eck/' is a read-only legacy input, with one precise exception.** (Amended - F01-9.)
As written today, a deferred migration returns '.eck/' as the active state directory, the collab
resolver returns the legacy path, and 'finish' writes the report and the journal there. Either
the writers refuse during the deferral (only the controlled migration may write) or the temporary
legacy-write exception is documented and tested. The first is preferred.

**D8 - The publisher stays repository-owned for now.**
A versioned publisher in the repository understands the document semantics, the sensitive content
and the link rewrites; a generic rewriting engine in the tool can corrupt examples, mutate
authoritative text or publish unintended material. One mapping, deterministic output, a dry-run
mode, explicit removal of the obsolete generated files, contained operations that refuse links,
and **no staging or committing from the publisher**. Confidential source mappings may stay local
while the tracked public output inventory describes what was published. An optional 'c3 publish'
command comes later, when several projects share a stable declarative mapping.

**D9 - The publisher needs an explicit adoption and a managed output inventory.**
It may not overwrite unrelated project files or follow a symlink, junction or other reparse point
in the source or the destination. It writes only through the contained file operations C3 already
specifies (component by component, no follow, regular files only, atomic publication), refuses
collisions, and removes only the outputs it produced before.

## 9. What the consultation changed

| Finding | Severity | What it changes |
|---|---|---|
| F01-1 | blocker | five core contract tests read the live ledger - fixtures must replace them **before** the ledger is untracked |
| F01-3 | blocker | 'finish' can commit private records - the index guard is unconditional (§7, D3) |
| F01-5 | blocker | a whole-directory move cannot consolidate a dual-root checkout - the migration needs an exclusive protocol (§10) |
| F01-2 | major | a default flip alone splits the history - one root resolver, ambiguity refused (§8, D1) |
| F01-4 | major | the bulk unstage is unusable for a privacy migration (§8, D3a) |
| F01-6 | major | byte-identical snapshots collide with the citation ban (§6) |
| F01-7 | major | a script-only gate cannot guarantee the committed tree (§7) |
| F01-8 | major | the staged-diff secret gate does not cover the published tree or the history (§7) |
| F01-9 | major | the read-only '.eck/' rule needs one precise exception (§8, D7) |
| F01-10 | minor | a blanket literal ban would reject legitimate implementation text (§5) |
| F01-11 | minor | 'init' must not mutate the index on its own (§8, D2) |
| F01-12 | minor | the publisher needs adoption, inventory and link refusal (§8, D9) |

The ledger stays authoritative, as the C3 invariant says - but only if the migration preserves the
bytes, the locks, the recovery semantics and the discoverability of the records.

## 10. How C3's own repository migrates

Both roots are populated in this checkout - 33 task directories under '.collab/', one under
'.c3/collab/' - so the move cannot be a quiet rename. Five phases:

1. **Prepare.** Land the staging guard, the root resolver and the ignore rules first. Replace the
   five live-ledger test dependencies with reviewed, byte-exact fixtures under the existing
   '-text' fixture rule. Prepare the publication and the citation changes **without** moving any
   live record.
2. **Drain.** Coordinate a maintenance window across the old and the new clients: stop admissions,
   drain the detached work and the consultations, check the recovery records, take an exclusive
   migration lock, back up both roots and inventory their hashes.
3. **Consolidate.** Task by task into the existing destination: refuse collisions, verify the
   bytes, preserve the historical references through a compatible lookup, switch all writers
   together. Keep a recoverable private backup.
4. **Untrack.** 'git rm -r --cached -- .collab' (the files stay on disk), retire the obsolete
   '.gitattributes' rule once the fixture coverage is independent, inspect the complete staged
   tree and run the gate and the clean-clone tests before the coordinator finishes.
5. **Reopen.** Validate the lookup and the resume paths, then reopen the admissions. Audit the
   retained Git history separately before any public release.

## 11. The checks the consultation asked for

- **RC1** - In a disposable clean clone of the migrated candidate: 'cargo test -p c3-core --test
  contracts' must pass with neither private root present. Budget 5 minutes. Finding #1.
- **RC2** - In a disposable Git fixture: exercise the revised finish path with 1164 tracked legacy
  records, staged cached deletions, a force-added private file and '--skip-checks'. Require a
  refusal on the private addition and a preserved deletion-only migration after its removal.
  Budget 10 minutes. Findings #3-4.
- **RC3** - In a disposable repository with both roots populated: rehearse the migration with a
  detached consultation holding its lock, then repeat after it exits. Require an initial refusal,
  a byte-identical consolidation and a successful historical lookup. Budget 10 minutes. Findings
  #2 and #5.

## 12. What is NOT decided

- **The publication command.** D8 keeps the publisher in the repository for now; the optional
  'c3 publish' command is a later step, for projects that share a stable declarative mapping.
- **The home of the allowlist.** A tool-owned allowlist would be a second source of truth; today it
  is a reviewed file in the state folder.
- **Secret rotation and history rewriting.** The real values (a master uuid, a WiFi PSK, a bearer
  token, an API key) remain in the xelixir history. Rotating them, revoking the master licence and
  rewriting the history ('git filter-repo') is the owner's decision, and it must happen before
  that repository is opened to the public. The staged-diff gate does not cover this - a separate
  historical exposure assessment is needed (F01-8).
- **The CLA text.** The owner keeps it; it is to be added before the first external contributor.
- **The commit moment.** The xelixir repository is fully staged and gated; the owner deferred the
  commit.
- **The DESIGN.md wording.** The ledger-location contract and the old port specification
  ('docs/eck-port.md', the 'finish' tests) still describe the old root; they change through the
  designated design process, not through this file.

## 13. How xelixir implements it today

The reference implementation is in the xelixir repository. Three places where it knowingly
differs from the decisions above, recorded here so the difference is not a surprise later:

- the gate is a **repository script** ('tools/ci/check_c3_state.ps1', five checks) that runs
  before the commit, not a check inside 'finish' - the ranking puts that third, and the operator
  chose the cheap variant for now;
- the four published snapshots **keep** their private references and are covered by the gate's
  allowlist, where F01-6 prescribes making the sources publication-safe first;
- the removal of the state from the index relies on the check after 'finish', where D3a
  prescribes not using the bulk unstage for a privacy migration at all.

## 14. Evidence

- The consultation: '.c3/collab/c3-state-visibility-2026-12-13/' in the C3 repository - the brief
  ('01-brief.md'), the reply ('handoffs/01-codex-astra.md'), the findings ('findings.json'), the
  sessions ledger.
- xelixir: '.c3/collab/c3-repo-publish-2026-12-13/' (the brief, the publish list, the four panel
  replies and the reconciliation), the published tree 'c3/' (146 files) with its index, the gate
  'tools/ci/check_c3_state.ps1', the publish script 'tools/ci/publish_c3_docs.ps1'.
- C3: 'crates/c3/src/state_dir.rs' (the state folder, the move, the collab resolvers),
  'crates/c3/src/cli/*.rs' (the '--collab-dir' default), 'crates/c3/src/finish/git.rs'
  ('add_all', 'unstage'), 'crates/c3/src/finish/never_commit.rs', 'crates/c3/src/setup/init.rs',
  'crates/c3/src/contain.rs', 'crates/c3-core/tests/contracts.rs' (the five live-ledger tests).

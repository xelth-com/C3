# Handoff 01 - Kimi (kimi): reply

Date: 2026-12-30 06:16 local. Author: Kimi (kimi) (model kimi-code/k3.1-pro, effort tier in the model id), kimi-cli (version unknown).
Reviewer: kimi :: kimi-code/k3.1-pro [kimi] (provider from -Provider, model from -Model; engine kimi (/home/radxa/.local/bin/kimi); provider fingerprint 282da20c8e15; harness kimi-cli (version unknown)).
Preflight: ok: signed in (~/.kimi-code/credentials) - Kimi Code plan (managed oauth).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 8 of 42 for -Provider kimi (engine applied).
Effort: nothing sent (requested max, mapping model-tier, by caps-v1: engine kimi, the tier is part of the model id; not confirmed by the provider). Consultation id: 324e5c9b-e66b-47de-a769-1bc100656e5d.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `kimi -p Your brief is the file /tmp/codex-consult-prompt-a54d75ba093141fbb7a797bd2b03506a.txt. Read it completely first, then follow it; answer in the format it requires. --output-format stream-json -m kimi-code/k3.1-pro` (a pointer to the prompt file, inline in argv: --prompt).
Isolation: the reviewer ran in a throwaway git worktree `/tmp/c3-kimi-wt-80820b6d2f2a4f61a5053c0c5c67bde7` of HEAD 72292adaa96ae33d523fec67dd64ef59ae2690ba (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `session_d5552c59-d37f-4b21-955d-377b164580c8` (source: events).
Brief: `.collab/rev040-dashboard/brief.md` (sha256 4f1b1459b626). Reviewed: 72292ad, base 72292adaa96ae33d523fec67dd64ef59ae2690ba, tree sha256 802f31e4ddc4, 0 changed files.
Bridge outcome: usable reply. Wall time: 633.1 s. Tokens: not reported by kimi.
Engine turns: 1.
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - Independent Claude quota windows are discarded, every local OS account can read the unauthenticated state, supported ledger locations can be omitted, and one blocking ledger can hold all state requests indefinitely. Findings: 0 blocker, 4 major, 2 minor, 0 note (F01-1..F01-6, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/01-kimi-reply.reply.json`.
Raw event stream: `handoffs/01-kimi-reply.events.jsonl`.
Verbatim reply follows.

---

## Verdict

HOLD. Findings #1–#4 are major.

## Numbered answers

1. **Web and local-user access.** Foreign-origin pages cannot read responses through the browser: the exact loopback-and-port `Host` check defeats DNS rebinding, there is no CORS permission, and CSP/CORP add further isolation. Only `GET` routes exist, so a web page cannot mutate state. However, any other local OS account can directly open the predictable dashboard URL and read its JSON; there is no per-user credential (finding #2). Task names and other strings are appended as text, and the page uses nonced scripts and styles, so markup/script injection is blocked.

2. **Sensitive content.** The serializer selects names, paths, counts, timestamps, verdicts and controlled outcome words rather than briefs, replies, commands, provider messages, endpoint configuration or credential fields. Parser messages are reduced to paths. I found no normal data path for file contents, credential values or reply text into the JSON. Finding #2 nevertheless exposes project roots, task names and usage across local accounts.

3. **Blocking and locks.** The project-list lock has a bounded one-second acquisition loop. State collection has no equivalent bound: whole ledgers are read and parsed while the shared state mutex is held, and the browser fetch has no deadline. A huge ledger delays every state request; an unreadable-blocking special file can stall them indefinitely (finding #3).

4. **Numbers and forecasts.** The forecast arithmetic matches its documented reading-time pace, but distinct Claude model-family windows are merged and same-named later windows are dropped, potentially hiding an exhausted quota (finding #1). An unreadable roster also produces the affirmative “Everybody is available” message despite availability being unknown (finding #5).

5. **Regression and coverage.** A current repository whose ledger exists only under the supported `.c3/collab` layout is silently omitted when absent from the new project list (finding #4). Copied live detached consultations are also counted once per worktree despite the documented deduplication guarantee (finding #6). I found no dashboard operation that starts, repeats or loses actual work.

## Requested checks

- **RC1 — finding #2:** Working directory: repository root; read-only. As user A, run `c3 dashboard --port 7833`; as local user B, request `curl -H 'Host: 127.0.0.1:7833' http://127.0.0.1:7833/api/state`. A 200 response containing A's state confirms the exposure. Budget: 2 minutes.
- **RC2 — finding #3:** Working directory: disposable fixture; workspace-write. Replace its listed `.collab/t/sessions.json` with a FIFO that has no writer, start the dashboard, then make two `/api/state` requests using `curl --max-time 10`; stop the server afterwards. Both requests timing out confirms the unbounded mutex wait. Budget: 60 seconds.

---

### Findings

- **F01-1** [major] `crates/c3/src/dashboard/collect.rs:837`, `crates/c3/src/dashboard/collect.rs:858`, `crates/c3/src/dashboard/collect.rs:891`, `crates/c3/src/budget/mod.rs:677` - Claude model-family quota groups are merged by the display name `Claude`, and only the first group's window with a given name is retained, so the dashboard can omit a spent window and show another family's healthier reading instead. Trigger: At least two Claude login model families have same-named windows such as `week` with different usage or reset times. Evidence: read-code: Claude entries deliberately receive family-specific keys because a model may have its own window.; read-code: Every `claude@login...` key maps to `Claude`; groups are found by that display name and a later window is discarded whenever its name already exists. Verify: Collect a fixture with two Claude families whose `week` readings are 20% and 100%; confirm that only one reading survives. Remedy: Retain the budget-group key as row identity and render family-specific rows, or combine windows without discarding distinct groups; add a two-family regression test.
- **F01-2** [major] `crates/c3/src/dashboard/server.rs:23`, `crates/c3/src/dashboard/server.rs:39`, `crates/c3/src/dashboard/server.rs:213`, `crates/c3/src/dashboard/server.rs:227` - The dashboard is accessible to every OS user sharing the host's loopback interface, exposing all serialized project roots, task names, model usage and health to other local accounts. Trigger: While one user runs the dashboard, another local user requests the default or discovered port with `Host: 127.0.0.1:<port>`. Evidence: read-code: The listener uses a predictable default range on IPv4 loopback.; read-code: Routing checks only Host, method and path; there is no authentication or per-run secret. Verify: Perform RC1 from a second local account. Remedy: Require a cryptographically random per-run capability in addition to the Host check, and document that loopback alone is not a user boundary.
- **F01-3** [major] `crates/c3/src/dashboard/collect.rs:322`, `crates/c3/src/dashboard/server.rs:145`, `crates/c3/src/dashboard/server.rs:160`, `crates/c3/src/dashboard/page.html:344` - A single ledger read or parse can block every `/api/state` request without a time bound because collection runs under the shared state mutex and reads whole files without a type or size guard. Trigger: A listed ledger is extremely large, or on Unix its `sessions.json` is a FIFO with no writer. Evidence: read-code: `std::fs::read` consumes the entire path before parsing, with no regular-file check, size cap or deadline.; read-code: The mutex remains held throughout `Collector::collect`.; read-code: The polling fetch has no abort timeout and `busy` prevents replacement requests while it remains pending. Verify: Perform RC2 and observe both the first request and a concurrent second request. Remedy: Accept only bounded regular files, cap collection work, and use deadline-aware single-flight collection outside the response mutex while serving the last good state.
- **F01-4** [major] `crates/c3/src/dashboard/collect.rs:657`, `crates/c3/src/dashboard/collect.rs:676`, `docs/state-visibility.md:34`, `docs/dashboard.md:30` - The current repository is silently omitted when its only ledger is under the supported `.c3/collab` layout and it is not already in `projects.json`. Trigger: Upgrade an existing repository containing `.c3/collab/<task>/sessions.json` but no `.collab` or project-list entry, then run the dashboard there before starting another run. Evidence: read-code: `.c3/collab` is the consolidated ledger location and `.collab` is legacy.; read-code: The current-repository fallback requires `.collab`, and only `.collab` is added automatically to each project's stored collab paths.; read-code: The documentation says the repository where the command starts is shown too. Verify: Run `--once --json` in a fresh fixture with only `.c3/collab/t/sessions.json`; the project and consultation are absent. Remedy: Discover current and legacy ledger locations through the same resolver used by consultations, including `.c3/collab`, rather than hard-coding `.collab`.
- **F01-5** [minor] `crates/c3/src/dashboard/collect.rs:289`, `crates/c3/src/dashboard/page.html:305` - An unreadable roster makes availability unknown, but the health section affirmatively reports that everybody is available. Trigger: The roster exists but cannot be parsed or read. Evidence: read-code: The error path records a problem and leaves `out` defaulted to empty.; read-code: Every empty `health.out` array renders the `all` message, whose English text is `Everybody is available.`. Verify: Run against a malformed roster and inspect the health section alongside the roster problem warning. Remedy: Represent roster/availability failure explicitly and render an unknown-health message for that state.
- **F01-6** [minor] `crates/c3/src/dashboard/collect.rs:470`, `docs/dashboard.md:31` - The same live detached consultation is displayed once per copied worktree rather than once overall. Trigger: Main and linked-worktree collab directories carry the same non-done detached status record. Evidence: read-code: Detached records have a stable `id`, but every encountered live record is pushed without consulting the `seen` set used for finished ledger entries.; read-code: The documentation promises that a consultation carried by several worktrees counts once. Verify: Copy one running detached status record into two listed worktrees and collect; two identical running rows result. Remedy: Deduplicate detached consultations by stable record id before updating live state or pushing rows.

### Prior findings

_(none)_

## Verdict: HOLD

Independent Claude quota windows are discarded, every local OS account can read the unauthenticated state, supported ledger locations can be omitted, and one blocking ledger can hold all state requests indefinitely.

### Blockers

_(none)_

### Unproven scenarios

- No tests or executables were run because this consultation forbids shell commands.
- Large-ledger resource use, second-account socket access, and Windows path canonicalisation were not exercised at runtime.

### First-run checklist (observable)

_(none)_

# Handoff 01 - GLM (zcode): reply

Date: 2026-12-30 05:40 local. Author: GLM (zcode) (model GLM-5.4, effort max), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (/home/radxa/.local/bin/zcode); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (env ZAI_API_KEY set).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 4 of 42 for -Provider zai (engine applied).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 5dd6f69e-3f9f-434a-80f3-c13395bcdca5.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file /tmp/codex-consult-prompt-b674988070224f8f8e53ff63cbe075f9.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `/tmp/c3-kimi-wt-c652fa27ab2d4032aeb1455b18049ac5` of HEAD d907b5af2efb18eb69f86b7fd8b79a06c26fbecd (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_9b18ef6f-2d92-43f3-9219-934452235207` (source: events).
Brief: `.collab/rev031-quota/brief.md` (sha256 97bd6a85fbe3). Reviewed: d907b5a, base d907b5af2efb18eb69f86b7fd8b79a06c26fbecd, tree sha256 c4737394d109, 0 changed files.
Bridge outcome: usable reply. Wall time: 1161.2 s. Tokens: in 7350690 (cached 7139328), out 79996, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - No major or blocker is left: the hold, the readings and the bounded Grok probe compute what the documents say; one minor gap (a payment does not release a non-Grok balance hold) and three notes remain. Findings: 0 blocker, 0 major, 1 minor, 3 note (F01-1..F01-4, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/01-zcode-reply.reply.json`.
Raw event stream: `handoffs/01-zcode-reply.events.jsonl`.
Verbatim reply follows.

---

## Verdict
**ACCEPT** - no major or blocker: one minor (a documented trade-off with a gap, not a wrong computation) and three notes.

## What was read
The whole patch (21 paths) and the code it calls: `budget/mod.rs` (cache, `live_read`, budget keys, `judge_hold`), `providers.rs` (`plan_verdict`, `recorded_limit_verdict`, `judged_hold`, `budget_verdict`), `health.rs` (`endpoint_health_set`, the reset forms), `verdict.rs`, `plan.rs`, `retention.rs`, `bounded.rs` (`run_registered_dialog`, `stop`, `within`), engines `claude.rs`, `zcode.rs`, `grok.rs`, `maintain/`. Not read: the c3-cli harness tests, the smoke code, docs beyond CHANGELOG and README.

## The three special questions
**1. A stale or wrong reading.** An Anthropic (`claude-event`) window keeps a reviewer out only while it is fresh (one hour, `FRESH_SECS`) and its reset is ahead (`budget/mod.rs:254`); a Grok reading likewise. `judge_hold` never lengthens a named hold: it keeps it, takes the earlier of the message's time and the window's, or clears it only when a window began after the hit and reads under 98 % after it (`budget/mod.rs:374`) - or, for Grok's `usage balance` alone, when a later reading shows room. A stale reading therefore keeps nobody out for long. A wrong or aging one can seat a reviewer that is out: after an hour without a run the Anthropic windows stop blocking, and the earlier-of-two rule may release before the vendor does. Each costs one refused call; then the record holds. By design.

**2. Grok's ACP child.** It cannot hang C3. The probe runs under `within(15 s)`; the stop waits at most `REAP_WAIT` 5 s and `WORKER_GRACE` 1.5 s (about 21.5 s at worst), the child's stdin is closed as soon as the answer is read, its process group is killed on Unix and its tree swept by the held pid on Windows (`bounded.rs:771-795`); no lock is held across the wait. New cost: a hung or slow `grok` CLI now delays the roster walk (`c3 providers`, a consult's preflight) by up to 15 s, retried every 120 s - bounded, and the TUI's log is the fallback. None of this is proven against the real CLI: the test runs a shell fake, on Unix only.

**3. Cleared too early.** Only by the two paths in 1, and both need a reading newer than the hit. A reading older than the hit never clears.

## Findings
- **#1 (minor)** A payment does not bring a non-Grok reviewer back: the 24 h hold ends when a usable reply succeeds, but nothing starts one, and only a message containing `usage balance` (Grok's) can be cleared by a reading. After a recharge the seat stays out up to 24 h (0.3.0: one hour) unless the operator forces a run with `-SkipPreflight`. The retention comment (a payment does end it) says otherwise.
- **#2 (note)** A ledger row up to 24 h old that 0.3.0 stored as `unknown` (Kimi's plan refusal) is read as a balance hold after the upgrade, even when the plan was fixed before it.
- **#3 (note)** `failure_kind` reads any bare `402` in a quota text as a spent balance: 24 h instead of 60 min.
- **#4 (note)** CHANGELOG: `kimi-for-coding-highspeed` is sent none - an explicit `--native-effort` is still sent verbatim there (the test says so).

## Requested checks
- **RC1** (read-only, about 1 min, needs the real grok CLI; settles the unproven items of question 2), from the repository root: `printf '%s\n%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1,"clientCapabilities":{}}}' '{"jsonrpc":"2.0","id":2,"method":"_x.ai/billing","params":{}}' | timeout 25 grok agent stdio; echo exit=$?; pgrep -af grok`. Settled when an `id:2` result carries `config.creditUsagePercent`, a line feed follows it, the exit is 0 within seconds, and no `grok` process is left.
- **RC2** (workspace-write, about 2 min): `cargo test -p c3 a_spent_balance_lasts_until_the_window_resets`. The `other` case (`402 insufficient balance` beside a roomy week gives `Hold::Until`) confirms the mechanism of finding #1.
- **RC3** (workspace-write, Windows, about 5 min): with a grok seat whose launcher is a `.cmd`, run `c3 providers`: the QUOTA column shows the `wk` window from `grok-billing`, not `fetch failed`.

---

### Findings

- **F01-1** [minor] `crates/c3/src/budget/mod.rs:344`, `crates/c3/src/budget/mod.rs:335`, `crates/c3-core/src/retention.rs:51`, `crates/c3-core/src/verdict.rs:180` - A spent-balance hold on a vendor other than Grok (mimo, qwen, Kimi) ends only by its own 24 h out-window: nothing starts the usable reply the verdict names, no reading can clear it (only a message containing "usage balance" is judged against a reading, and mimo and qwen have no live source), and no command clears a provider-health record. Trigger: mimo answers "[1113][Insufficient balance or no resource package. Please recharge.]" at 10:00; the operator recharges at 10:30; until the next day 10:00 every c3 consult refuses the seat with "out until <hit+24h> or until a reply succeeds" and starts nothing (0.3.0 kept it out one hour). Evidence: read-code: The balance branch of judge_hold returns Cleared only for a message containing "usage balance", read after the hit, with the long window under 80 %; every other balance gets Until(the long window's reset) or Keep.; read-code: credential_key knows kimi, zai, minimax, muse, grok and claude only: a mimo or qwen entry has no live group, so judge_hold sees no window and Keeps the record for its whole out-window.; read-code: The refusal promises "out until {until} or until a reply succeeds"; the preflight starts no run, so no reply can arrive without -SkipPreflight.; read-code: Only arena and telemetry have a forget; nothing clears a health record.; read-code: The comment on BALANCE_OUT_MINUTES says a payment or the plan's next period brings the endpoint back; for these vendors a payment does not. Verify: Record a mimo 402, recharge the account, then run `c3 providers`: the seat reads "balance spent or plan refused ... out until <hit+24h>"; `c3 consult` starts nothing; `c3 consult --SkipPreflight` on that seat succeeds and only then clears it. Remedy: Let a later successful live read of the plan clear a balance hold (a 2xx from /usages or the quota endpoint after the hit proves the account answers), or cap the hold at a few hours for vendors without a room reading; at least name the forced run ("pass -SkipPreflight once after paying") in the refusal and the README.
- **F01-2** [note] `crates/c3-core/src/health.rs:1280`, `crates/c3-core/src/health.rs:1315` - On read, a ledger row of class unknown whose message is a billing refusal becomes a quota record of kind balance with until = hit + 24 h, so rows that 0.3.0 stored as unknown (which held nobody) keep the seat out for a day after the upgrade. Trigger: Kimi refuses the plan at 09:00 under 0.3.0 (class unknown, no hold); the operator upgrades the plan at 09:30 and C3 to 0.3.1 at 10:00: Kimi is unavailable until 09:00 the next day. Evidence: read-code: A record of class auth or unknown whose message is a billing refusal is re-read as quota.; read-code: kind comes from failure_kind and until from kind_out_minutes (1440 for balance) whenever the row stores no until; a ledger row stores none.; read-code: The test a_billing_refusal_holds_a_day_and_a_reply_ends_it asserts this on an class-unknown row on purpose. Verify: Put a ledger row with provider_failure.class unknown and Kimi's message, dated two hours ago, into a test context and run the verdict: unavailable, kind quota-unknown-reset, until hit+24h. Remedy: Apply the balance window only to rows whose stored kind is balance (or whose until this build wrote); leave pre-0.3.1 unknown rows as they were.
- **F01-3** [note] `crates/c3-core/src/health.rs:139` - failure_kind names balance for any quota-class text with a bare 402 token, not only a 402 status, so such a reset-less failure is held 24 h instead of 60 min. Trigger: A usage-limit message with no parseable reset that carries 402 as a count or a delay in seconds, e.g. "usage limit reached: 402 requests this hour". Evidence: read-code: The test `billing_refusal(text) || (?i)\b402\b|payment[ _]required` runs before the burst and window checks.; read-code: kind_out_minutes("balance") is 1440; every other reset-less kind gets 60 or 10. Verify: Evaluate failure_kind("quota", "usage limit reached: 402 requests this hour") in a unit test: it returns "balance". Remedy: Match the status form only (402 beside status / HTTP / error / code, or the record's own code being 402) and keep the billing words.
- **F01-4** [note] `CHANGELOG.md:34`, `crates/c3/src/consult/orchestrate/mod.rs:695`, `crates/c3/src/consult/orchestrate/mod.rs` - The changelog says kimi-for-coding-highspeed "is sent none", but with --native-effort a value is still sent verbatim on api.kimi.ai; only the default sends none. Trigger: c3 consult --native-effort low on api.kimi.ai with kimi-for-coding-highspeed: effort.sent is "low". Evidence: read-code: The per-model exception is filtered out whenever native is set, except for engine:agy.; read-code: It asserts sent == Some("low") for that model with an explicit value, so the behaviour is meant.; read-code: "kimi-for-coding-highspeed, which has no effort levels, is sent none.". Verify: Run c3 consult --dry-run --native-effort low on that seat and read the effort basis: it says -NativeEffort, sent verbatim. Remedy: Say "is sent none by default" in the changelog, or drop the effort for that model whatever was asked (the existing warning already says so).

### Prior findings

_(none)_

## Verdict: ACCEPT

No major or blocker is left: the hold, the readings and the bounded Grok probe compute what the documents say; one minor gap (a payment does not release a non-Grok balance hold) and three notes remain.

### Blockers

_(none)_

### Unproven scenarios

- The real grok agent stdio (1.0.122 and later): that it answers _x.ai/billing before an initialized notification, ends its last line with a line feed (an unterminated line is dropped as no answer), exits on stdin EOF, opens no session and leaves no child behind; the test runs a shell fake on Unix only (crates/c3/src/budget/tests.rs, the_grok_window_is_read_over_the_agent_protocol).
- That Grok's 402 "usage balance exhausted" is the same balance as creditUsagePercent: if it is the prepaid balance instead, a reading under 80 % taken after the hit clears the hold, and the seat is refused again at each cache refresh.
- What the billing method answers on the xAI API-key route: an auth error would add "quota check: the key was rejected" to a healthy seat.
- That z.ai and Z Code print every reset in UTC+8 on every route (api.z.ai included); the fixtures are self-consistent only.
- That Claude Code's rate_limit_event.unifiedWindows always carries five_hour and seven_day: record_claude_windows replaces the family's file wholesale, so a later event with fewer windows drops the earlier block; and that an allowed event at 100 % utilization means the next request is refused.
- Windows: the .cmd launcher through cmd /c with a piped stdin; the dialog path has no Windows test.
- A daylight-saving change between the failure and a Claude reset date (claude_reset uses the failure's fixed offset): at most one hour.

### First-run checklist (observable)

_(none)_

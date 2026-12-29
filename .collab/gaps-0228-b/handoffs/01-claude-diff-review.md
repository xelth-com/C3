# Diff review: four small gaps of 0.2.28

Object: the diff of commit 6f19989 (checked out here) against 71a945f. What is promised is the entry `[Unreleased]` of
CHANGELOG.md, and nothing more.

Please check:
1. `c3 suggest` (`crates/c3/src/cli/telemetry.rs`, `crates/c3/src/telemetry/complaint.rs`): can anything be sent whose
   exact bytes were not shown with the same code before? The kind, the text, redaction, the version and host fields, a
   change of the payload between showing and sending; the behaviour without a terminal.
2. The PreToolUse hook (`plugin/hooks/c3-confirm.sh`, `claude-confirm.json`, `c3-hook.sh`, `c3-hook.ps1`,
   `plugin/.claude-plugin/plugin.json`): valid shape for Claude Code; a command form of `c3 suggest ... --yes` it misses
   although an honest agent would write it (full path, `env` before it, `&&`, quotes, the plugin's own wrapper); a
   command that is not a suggest and is stopped by it; a hook failure that blocks ordinary shell commands.
3. The redactor (`crates/c3/src/pack/redact.rs`): ordinary text or code that is destroyed now (hashes, identifiers,
   file names, `token` as a count, test names); catastrophic regular expressions; a key printed by an error path.
   Known limit: a key without its own form that stands alone passes.
4. The new session-start line and the template: does it say clearly that a yes covers only what was asked, and not a
   later or larger action?
5. The model lists: consistent across code, docs and skills.

Give per finding: file and line, a concrete input that shows it, the smallest fix. Style is not wanted. HOLD only for a
defect that makes a promise false or breaks an ordinary use. Do not run builds or tests: the machine is shared and the
author ran them. Never print a real key; use made-up ones.

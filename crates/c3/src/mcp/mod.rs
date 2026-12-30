//! Stdio MCP server: `c3 mcp`.
//!
//! A newline-delimited JSON-RPC 2.0 server over stdin/stdout (the MCP stdio
//! transport) that exposes C3's tools to a coordinator model (Claude Code, or
//! any MCP client). All but one are *read-and-record*; the single exception is
//! the supervisor-only `c3_finish_task`, which commits — the port's rule "C3
//! commits only via `c3 finish`" (replacing the older "C3 never commits"). No
//! OTHER tool dispatched here runs a Git write command. That is a statement
//! about C3's own operations, not a sandbox around what a reviewer process a
//! tool launches might do on its own; reviewers run in their own
//! sandboxes/read-only modes, and the engine tree check reports any
//! working-tree or HEAD change it observes.
//!
//! Every tool runs the *same code path* as the matching CLI subcommand: the
//! server re-invokes its own executable (`std::env::current_exe()`) with the CLI
//! arguments and captures stdout / stderr / the exit code. That guarantees the
//! same implementation and the same file set as a CLI run — not byte-identical
//! artifacts across separate runs, since some fields (timestamps, ids, anchors)
//! are run-dependent by design — and isolates each tool's locks and timeouts in
//! a child process. Console output only leaves through the captured pipe, so
//! this server's stdout carries JSON-RPC frames alone.
//!
//! CRITICAL: stdout is JSON-RPC only. All logging goes to stderr and only when
//! `C3_DEBUG=1`.

use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use c3_core::task_slug::{contained_join, is_slug};

/// The protocol revisions this server speaks, the newest last. For a server of tools over stdio they
/// differ in one point only: 2025-03-26 lets a client send a batch ([`handle_line`]). The revision
/// 2026-07-28 is not here: it has no `initialize`, and half of it would be worse than none.
const PROTOCOL_VERSIONS: &[&str] = &["2024-11-05", "2025-03-26", "2025-06-18"];
/// The newest of them: the answer to a client that asks for another revision, or for none.
const LATEST_PROTOCOL_VERSION: &str = "2025-06-18";

/// What a client's model reads about this server before it looks at any tool.
const INSTRUCTIONS: &str = "C3 asks AI models of other labs to review work (c3_consult, c3_panel) and to do it (c3_work). Look first at c3_roster: which labs there are, their native and fallback routes, what is switched off and why. c3_providers says who is available now. Long runs go to the background; c3_status waits for them.";
/// The same inside a child, where only the reading tools are offered.
const CHILD_INSTRUCTIONS: &str =
    "C3, reading tools only: this session is a reviewer or worker that C3 started.";

/// Per-tool timeouts: a consultation may take an hour, and its repair, retry and continuation turns
/// half an hour more; everything else is bounded.
const CONSULT_TIMEOUT: Duration = Duration::from_secs(7200);
/// The longest wait a tool call may ask for: below [`CONSULT_TIMEOUT`], which ends the call.
const MAX_WAIT_SEC: i64 = 7000;
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);

/// Log to stderr only under `C3_DEBUG=1`.
fn dlog(msg: &str) {
    if std::env::var("C3_DEBUG").as_deref() == Ok("1") {
        eprintln!("[c3 mcp] {msg}");
    }
}

/// Entry point for `c3 mcp`: serve until stdin closes. Returns the process exit code.
pub fn run() -> i32 {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut writer = stdout.lock();
    match serve(stdin.lock(), &mut writer) {
        Ok(()) => 0,
        Err(e) => {
            dlog(&format!("serve error: {e}"));
            1
        }
    }
}

/// The stdio serve loop: one JSON-RPC message per line in, one frame per response
/// out. Parse failures answer with a `-32700` error; notifications (no `id`) get
/// no response. Split out from [`run`] so tests can drive it with in-memory pipes.
pub fn serve<R: BufRead, W: Write>(reader: R, writer: &mut W) -> std::io::Result<()> {
    dlog("stdio MCP server ready");
    for line in reader.lines() {
        let line = line?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        dlog(&format!("<- {line}"));
        if let Some(v) = handle_line(line) {
            write_frame(writer, &v)?;
        }
    }
    Ok(())
}

/// The answer to one line: a message, or a batch of them (an array, revision 2025-03-26) answered
/// with the array of its replies; `None` when nothing in it takes one.
fn handle_line(line: &str) -> Option<Value> {
    match serde_json::from_str::<Value>(line) {
        Ok(Value::Array(batch)) if batch.is_empty() => {
            Some(rpc_error(Value::Null, -32600, "an empty batch"))
        }
        Ok(Value::Array(batch)) => {
            let replies: Vec<Value> = batch.iter().filter_map(handle_message).collect();
            (!replies.is_empty()).then_some(Value::Array(replies))
        }
        Ok(msg) => handle_message(&msg),
        Err(e) => Some(rpc_error(Value::Null, -32700, &format!("parse error: {e}"))),
    }
}

fn write_frame<W: Write>(writer: &mut W, v: &Value) -> std::io::Result<()> {
    let s = v.to_string();
    dlog(&format!("-> {s}"));
    writer.write_all(s.as_bytes())?;
    writer.write_all(b"\n")?;
    writer.flush()
}

/// Read-only MCP tools allowed when `c3 mcp` runs inside a C3 child (`C3_CHILD` set, or - 0.2.16 -
/// its working directory inside a throwaway reviewer worktree, see [`ChildContext`]).
/// Reason: an `agy` CLI reviewer loads the user's global Antigravity plugins, including C3's own
/// MCP server, so write/consultation/finish tools must be hidden and refused there.
/// (0.2.16, F04) The same list is the rule of the CLI's run guard: a child runs the CLI form of
/// each of these tools ([`child_tool_argv`]) plus a short list of local status reads, and nothing
/// else ([`crate::cli::ChildGate`]).
pub const CHILD_READ_ONLY_TOOLS: &[&str] = &[
    "c3_providers",
    "c3_roster",
    "c3_status",
    "c3_router_explain",
    "c3_router_replay",
    "c3_findings_list",
    "c3_findings_stats",
    "c3_scoreboard",
    "c3_telemetry_status",
    "c3_index_stats",
    "c3_index_query",
];

fn is_child_allowed_tool(name: &str) -> bool {
    CHILD_READ_ONLY_TOOLS.contains(&name)
}

/// Whether a call of `c3_roster` writes (its `off` and `on`, and a change of the session's roster): not offered to a child.
fn roster_write(name: &str, args: &Value) -> bool {
    name == "c3_roster"
        && opt_str(args, "action").is_some_and(|a| a != "view" && a != "session_show")
}

/// The actions of `c3_roster`.
const ROSTER_ACTIONS: &[&str] = &[
    "view",
    "off",
    "on",
    "session_only",
    "session_also",
    "session_role",
    "session_show",
    "session_clear",
];

/// The arguments of `c3 roster` for a `session_` action of `c3_roster`.
fn session_argv(form: &str, args: &Value) -> Result<Vec<String>, String> {
    let takes = |k: &str| match form {
        "only" | "also" => k == "names" || k == "project",
        "role" => k == "names" || k == "role" || k == "project",
        "show" => k == "json",
        "clear" => k == "project",
        _ => false,
    };
    if let Some(k) = [
        "lab", "item", "plan", "label", "why", "names", "role", "json", "project",
    ]
    .into_iter()
    .find(|k| args.get(*k).is_some() && !takes(k))
    {
        return Err(format!("'{k}' does not go with action session_{form}"));
    }
    let mut v = vec!["session".to_string(), form.to_string()];
    if form == "show" && opt_bool(args, "json") {
        v.push("--json".into());
    }
    if form != "show" && opt_bool(args, "project") {
        v.push("--project".into());
    }
    if form == "role" {
        let role = req_str(args, "role")?;
        validate_enum(&role, &["reviewer", "advisor", "worker"], "role")?;
        v.push(role);
    }
    if takes("names") {
        let names: Vec<String> = args
            .get("names")
            .and_then(Value::as_array)
            .and_then(|a| a.iter().map(|n| n.as_str().map(String::from)).collect())
            .filter(|n: &Vec<String>| !n.is_empty())
            .ok_or("'names' must be a non-empty array of strings")?;
        v.push("--".into());
        v.extend(names);
    }
    Ok(v)
}

/// (0.2.16, F04) The `c3` argv (without the program) this server runs for one of the tools it
/// offers a child, built exactly as a `tools/call` builds it; `Err` for a tool a child is not
/// offered or for arguments the tool refuses. The binary's tests check that every such argv is a
/// form its run guard lets through inside a child.
pub fn child_tool_argv(name: &str, args: &Value) -> Result<Vec<String>, String> {
    if !is_child_allowed_tool(name) {
        return Err(format!("{name} is not offered inside a C3 child"));
    }
    if roster_write(name, args) {
        return Err(format!("{name} only views inside a C3 child"));
    }
    build_argv(name, args).map(|(argv, _timeout)| argv)
}

/// (0.2.16, W1-1) Why this server counts as running inside a child C3 started - and so lists and
/// runs only [`CHILD_READ_ONLY_TOOLS`]. The environment alone is not enough: a host may start its
/// stdio MCP servers with an environment of its own (Vibe 3.2.1 passes a fixed list of system
/// variables, so `C3_CHILD` never arrives), so the server's working directory counts as well.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChildContext {
    /// `C3_CHILD` is set (any role: the server is never C3's own maintenance).
    Marked,
    /// The working directory, or an ancestor of it, is one of C3's throwaway reviewer worktrees
    /// ([`crate::engines::throwaway_worktree_of`]); a worktree the operator made by hand is not.
    ThrowawayWorktree,
}

impl ChildContext {
    /// The reason in the refusal texts.
    fn reason(self) -> &'static str {
        match self {
            ChildContext::Marked => "C3_CHILD is set",
            ChildContext::ThrowawayWorktree => {
                "the working directory is inside a throwaway reviewer worktree"
            }
        }
    }
}

/// [`ChildContext`] of this process: the mark first, then the working directory.
fn child_context() -> Option<ChildContext> {
    child_context_from(
        crate::engines::in_c3_child(),
        std::env::current_dir().ok().as_deref(),
    )
}

/// [`child_context`] over explicit inputs.
fn child_context_from(marked: bool, cwd: Option<&Path>) -> Option<ChildContext> {
    if marked {
        return Some(ChildContext::Marked);
    }
    cwd.and_then(crate::engines::throwaway_worktree_of)
        .map(|_| ChildContext::ThrowawayWorktree)
}

/// Route one parsed JSON-RPC message. Returns `None` for notifications (no `id`),
/// which take no response.
pub fn handle_message(msg: &Value) -> Option<Value> {
    handle_message_with_child(msg, child_context())
}

fn handle_message_with_child(msg: &Value, child: Option<ChildContext>) -> Option<Value> {
    let method = msg
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
    // Notifications carry no `id` and get no reply (this also covers
    // `notifications/initialized`).
    let id = msg.get("id").cloned()?;

    match method {
        "initialize" => {
            let pv = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .filter(|v| PROTOCOL_VERSIONS.contains(v))
                .unwrap_or(LATEST_PROTOCOL_VERSION);
            Some(rpc_result(
                id,
                json!({
                    "protocolVersion": pv,
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "c3", "version": env!("CARGO_PKG_VERSION") },
                    "instructions": if child.is_some() { CHILD_INSTRUCTIONS } else { INSTRUCTIONS },
                }),
            ))
        }
        "ping" => Some(rpc_result(id, json!({}))),
        "tools/list" => Some(rpc_result(
            id,
            json!({ "tools": tool_defs_for(child.is_some()) }),
        )),
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let (text, is_error) = match call_tool_with_child(name, &args, child) {
                Ok(t) => (t, false),
                Err(t) => (t, true),
            };
            Some(rpc_result(
                id,
                json!({
                    "content": [{ "type": "text", "text": text }],
                    "isError": is_error,
                }),
            ))
        }
        other => Some(rpc_error(id, -32601, &format!("method not found: {other}"))),
    }
}

fn rpc_result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

// ---------------------------------------------------------------------------
// Argument accessors
// ---------------------------------------------------------------------------

/// A non-empty trimmed string argument, if present.
fn opt_str(args: &Value, key: &str) -> Option<String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// A required non-empty string argument.
fn req_str(args: &Value, key: &str) -> Result<String, String> {
    opt_str(args, key).ok_or_else(|| format!("missing required string argument '{key}'"))
}

fn opt_bool(args: &Value, key: &str) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn opt_i64(args: &Value, key: &str) -> Option<i64> {
    args.get(key).and_then(Value::as_i64)
}

fn opt_arr(args: &Value, key: &str) -> Vec<String> {
    args.get(key)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Reject a path argument that is absolute, contains a `..` component, or —
/// after both the working directory and the argument are resolved
/// (canonicalized, following symlinks/junctions) — lands outside the server's
/// working directory. The MCP server inherits the coordinator's repo as its
/// cwd, and no read-and-record tool has any business outside it; lexical
/// containment alone is not enough because a normal-looking path component can
/// be a symlink or junction that points elsewhere (F03-1).
fn reject_escape(val: &str) -> Result<(), String> {
    let cwd = std::env::current_dir().map_err(|e| format!("cannot read cwd: {e}"))?;
    check_contained(&cwd, val)
}

/// The resolved-path half of [`reject_escape`], split out so tests can pass an explicit
/// base directory instead of the process cwd.
fn check_contained(base: &Path, val: &str) -> Result<(), String> {
    let joined =
        contained_join(base, val).map_err(|e| format!("path argument '{val}' is refused: {e}"))?;
    let real_base = canonicalize_best_effort(base).map_err(|e| {
        format!("path argument '{val}' is refused: cannot resolve the working directory: {e}")
    })?;
    let real_target = canonicalize_best_effort(&joined).map_err(|e| {
        format!("path argument '{val}' is refused: cannot resolve the target path: {e}")
    })?;
    if real_target.starts_with(&real_base) {
        Ok(())
    } else {
        Err(format!(
            "path argument '{val}' is refused: resolves outside the working directory"
        ))
    }
}

/// Canonicalize `path`, resolving symlinks and junctions. When `path` (or a trailing part
/// of it) does not exist yet — the common case for an `out` file the tool is about to
/// create — canonicalize the deepest existing ancestor instead and re-append the missing
/// tail, so the check still follows any link earlier in the chain.
fn canonicalize_best_effort(path: &Path) -> std::io::Result<PathBuf> {
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let mut cur = path.to_path_buf();
    loop {
        match std::fs::canonicalize(&cur) {
            Ok(mut resolved) => {
                for part in tail.into_iter().rev() {
                    resolved.push(part);
                }
                return Ok(resolved);
            }
            Err(e) => {
                let popped = cur.file_name().map(|n| n.to_os_string());
                let had_parent = cur.pop();
                match (popped, had_parent) {
                    (Some(name), true) => tail.push(name),
                    _ => return Err(e),
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Tool dispatch: build the CLI argv, validate paths, run the child, format.
// ---------------------------------------------------------------------------

fn call_tool_with_child(
    name: &str,
    args: &Value,
    child: Option<ChildContext>,
) -> Result<String, String> {
    let mut owned_args;
    let effective_args = if let Some(child) = child {
        if !is_child_allowed_tool(name) {
            return Err(format!("refused inside a C3 child ({})", child.reason()));
        }
        if roster_write(name, args) {
            return Err(format!(
                "c3_roster with action {} is refused inside a C3 child ({})",
                match opt_str(args, "action") {
                    Some(a) if a.starts_with("session_") => a,
                    _ => "off or on".to_string(),
                },
                child.reason()
            ));
        }
        if name == "c3_status" && opt_bool(args, "wait") {
            return Err(format!(
                "c3_status with wait=true is refused inside a C3 child ({})",
                child.reason()
            ));
        }
        if name == "c3_providers" {
            owned_args = args.clone();
            if let Some(obj) = owned_args.as_object_mut() {
                obj.insert("no_network".to_string(), json!(true));
            } else {
                owned_args = json!({ "no_network": true });
            }
            &owned_args
        } else {
            args
        }
    } else {
        args
    };
    let (argv, timeout) = build_argv(name, effective_args)?;
    let mut result = run_cli(&argv, timeout)?;
    if opt_bool(effective_args, "dry_run") {
        plan_only(&mut result);
    }
    let text = format_result(&result);
    if is_failure(&result) && !is_state(name, effective_args, &result) {
        Err(text)
    } else {
        Ok(text)
    }
}

fn tool_defs_for(in_child: bool) -> Value {
    let all = tool_defs();
    if !in_child {
        return all;
    }
    let filtered: Vec<Value> = all
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|t| {
                    t.get("name")
                        .and_then(Value::as_str)
                        .is_some_and(is_child_allowed_tool)
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    Value::Array(filtered)
}

/// Map a tool name + its JSON arguments to the `c3` CLI argv and a timeout.
/// Every path-shaped argument is checked for containment first.
fn build_argv(name: &str, args: &Value) -> Result<(Vec<String>, Duration), String> {
    let mut v: Vec<String> = Vec::new();

    match name {
        "c3_providers" => {
            v.push("providers".into());
            if let Some(p) = opt_str(args, "provider") {
                v.push("--provider".into());
                v.push(p);
            }
            if opt_bool(args, "short") {
                v.push("--short".into());
            }
            if opt_bool(args, "no_network") {
                v.push("--no-network".into());
            }
            if let Some(c) = opt_str(args, "collab_dir") {
                reject_escape(&c)?;
                v.push("--collab-dir".into());
                v.push(c);
            }
            Ok((v, DEFAULT_TIMEOUT))
        }
        "c3_roster" => {
            let action = opt_str(args, "action").unwrap_or_else(|| "view".into());
            validate_enum(&action, ROSTER_ACTIONS, "action")?;
            v.push("roster".into());
            if let Some(form) = action.strip_prefix("session_") {
                return session_argv(form, args).map(|rest| {
                    v.extend(rest);
                    (v, DEFAULT_TIMEOUT)
                });
            }
            for k in ["names", "role", "project"] {
                if args.get(k).is_some() {
                    return Err(format!("'{k}' goes with the session_ actions"));
                }
            }
            // `--flag=value` and `--`: no value can be read as an option
            if action == "view" {
                if let Some(k) = ["item", "plan", "label", "why"]
                    .into_iter()
                    .find(|k| args.get(*k).is_some())
                {
                    return Err(format!("'{k}' goes with action off or on"));
                }
                if opt_bool(args, "json") {
                    v.push("--json".into());
                }
                if let Some(lab) = opt_str(args, "lab") {
                    // a lab of that name, not the subcommand
                    if ["off", "on", "session", "help"].contains(&lab.as_str()) {
                        return Err(format!("no lab '{lab}': name it as the action"));
                    }
                    v.push("--".into());
                    v.push(lab);
                }
                return Ok((v, DEFAULT_TIMEOUT));
            }
            v.push(action.clone());
            for key in ["plan", "label"] {
                if let Some(val) = opt_str(args, key) {
                    v.push(format!("--{key}={val}"));
                }
            }
            if action == "on" && args.get("why").is_some() {
                return Err("'why' goes with action off".to_string());
            }
            if action == "off" {
                v.push(format!("--why={}", req_str(args, "why")?));
            }
            if let Some(item) = opt_str(args, "item") {
                v.push("--".into());
                v.push(item);
            }
            Ok((v, DEFAULT_TIMEOUT))
        }
        "c3_consult" => {
            v.push("consult".into());
            let task = req_str(args, "task")?;
            let purpose = req_str(args, "purpose")?;
            let brief = req_str(args, "brief")?;
            let prompt = req_str(args, "prompt")?;
            let reply_name = req_str(args, "reply_name")?;
            reject_escape(&brief)?;
            v.push("--task".into());
            v.push(task);
            v.push("--purpose".into());
            v.push(purpose);
            v.push("--brief".into());
            v.push(brief);
            v.push("--prompt".into());
            v.push(prompt);
            v.push("--reply-name".into());
            v.push(reply_name);
            for (key, flag) in [
                ("mode", "--mode"),
                ("thread", "--thread"),
                ("provider", "--provider"),
                ("model", "--model"),
                ("effort", "--effort"),
                ("range", "--range"),
                ("rev", "--rev"),
                ("diff", "--diff"),
                ("schema_transport", "--schema-transport"),
                ("telemetry", "--telemetry"),
            ] {
                if let Some(val) = opt_str(args, key) {
                    // (R5, F19-5) `rev` / `diff` reach git: refused here, before anything starts,
                    // by the same checks the CLI runs (no value can become a git option)
                    match key {
                        "rev" => crate::consult::reviewed::check_rev_value(&val)?,
                        "diff" => {
                            crate::consult::reviewed::parse_diff_spec(&val)?;
                        }
                        _ => {}
                    }
                    v.push(flag.into());
                    v.push(val);
                }
            }
            for (key, flag) in [
                ("max_words", "--max-words"),
                ("timeout_sec", "--timeout-sec"),
                ("continue_sec", "--continue-sec"),
                ("format_retry", "--format-retry"),
            ] {
                if let Some(n) = opt_i64(args, key) {
                    v.push(flag.into());
                    v.push(n.to_string());
                }
            }
            for a in opt_arr(args, "artifact") {
                reject_escape(&a)?;
                v.push("--artifact".into());
                v.push(a);
            }
            for c in opt_arr(args, "codex_config") {
                v.push("--codex-config".into());
                v.push(c);
            }
            if opt_bool(args, "raw") {
                v.push("--raw".into());
            }
            if opt_bool(args, "dry_run") {
                v.push("--dry-run".into());
            }
            if opt_bool(args, "skip_preflight") {
                v.push("--skip-preflight".into());
            }
            // (0.2.5 R8, F51-5 / F53-7) a one-revision diff carries untracked files only when asked
            if opt_bool(args, "diff_untracked") {
                v.push("--diff-untracked".into());
            }
            if opt_bool(args, "off_peak_only") {
                v.push("--off-peak-only".into());
            }
            if let Some(c) = opt_str(args, "collab_dir") {
                reject_escape(&c)?;
                v.push("--collab-dir".into());
                v.push(c);
            }
            Ok((v, CONSULT_TIMEOUT))
        }
        "c3_panel" => {
            v.push("consult".into());
            let task = req_str(args, "task")?;
            validate_slug(&task, "task")?;
            let brief = req_str(args, "brief")?;
            reject_escape(&brief)?;
            v.push("--task".into());
            v.push(task);
            v.push("--brief".into());
            v.push(brief);
            v.push("--panel".into());
            if let Some(p) = opt_str(args, "purpose") {
                validate_enum(&p, &crate::consult::prompt::presets::VALID, "purpose")?;
                v.push("--purpose".into());
                v.push(p);
            }
            for a in opt_arr(args, "artifacts") {
                reject_escape(&a)?;
                v.push("--artifact".into());
                v.push(a);
            }
            if let Some(n) = opt_i64(args, "size") {
                validate_range(n, 1, 16, "size")?;
                v.push("--panel-size".into());
                v.push(n.to_string());
            }
            if let Some(o) = opt_str(args, "order") {
                validate_enum(&o, &["routed", "roster"], "order")?;
                v.push("--panel-order".into());
                v.push(o);
            }
            let require = opt_arr(args, "require");
            validate_require(&require)?;
            for r in require {
                v.push("--require".into());
                v.push(r);
            }
            if let Some(r) = opt_str(args, "role") {
                validate_slug(&r, "role")?;
                v.push("--role".into());
                v.push(r);
            }
            for r in opt_arr(args, "roles") {
                validate_slug(&r, "roles")?;
                v.push("--roles".into());
                v.push(r);
            }
            for t in opt_arr(args, "topics") {
                validate_slug(&t, "topics")?;
                v.push("--topic".into());
                v.push(t);
            }
            if let Some(n) = opt_i64(args, "timeout_sec") {
                v.push("--timeout-sec".into());
                v.push(n.to_string());
            }
            // (0.2.5 R8, F51-5 / F53-7) the change as a patch, syntax-checked like c3_consult's
            if let Some(d) = opt_str(args, "diff") {
                crate::consult::reviewed::parse_diff_spec(&d)?;
                v.push("--diff".into());
                v.push(d);
            }
            if opt_bool(args, "diff_untracked") {
                v.push("--diff-untracked".into());
            }
            let dry_run = opt_bool(args, "dry_run");
            // detach defaults to true: a panel takes minutes and an MCP call must
            // return. --detach and --dry-run are refused together by the CLI, so a
            // dry run never carries --detach even though the default is on.
            let detach = args.get("detach").and_then(Value::as_bool).unwrap_or(true);
            if dry_run {
                v.push("--dry-run".into());
            } else if detach {
                v.push("--detach".into());
            }
            push_collab(&mut v, args)?;
            Ok((v, CONSULT_TIMEOUT))
        }
        "c3_status" => {
            v.push("consult".into());
            let task = req_str(args, "task")?;
            validate_slug(&task, "task")?;
            v.push("--task".into());
            v.push(task);
            let wait = opt_bool(args, "wait");
            if wait {
                v.push("--wait".into());
            } else {
                v.push("--status".into());
            }
            if let Some(id) = opt_str(args, "id") {
                v.push("--id".into());
                v.push(id);
            }
            if wait {
                let wt = opt_i64(args, "wait_timeout_sec").unwrap_or(300);
                validate_range(wt, 1, MAX_WAIT_SEC, "wait_timeout_sec")?;
                v.push("--wait-timeout-sec".into());
                v.push(wt.to_string());
            }
            push_collab(&mut v, args)?;
            let timeout = if wait {
                CONSULT_TIMEOUT
            } else {
                DEFAULT_TIMEOUT
            };
            Ok((v, timeout))
        }
        "c3_router_explain" => {
            v.push("router".into());
            v.push("explain".into());
            let purpose = req_str(args, "purpose")?;
            validate_enum(&purpose, &crate::consult::prompt::presets::VALID, "purpose")?;
            v.push("--purpose".into());
            v.push(purpose);
            for t in opt_arr(args, "topic") {
                validate_slug(&t, "topic")?;
                v.push("--topic".into());
                v.push(t);
            }
            push_collab(&mut v, args)?;
            Ok((v, DEFAULT_TIMEOUT))
        }
        "c3_router_replay" => {
            v.push("router".into());
            v.push("replay".into());
            let task = req_str(args, "task")?;
            validate_slug(&task, "task")?;
            v.push("--task".into());
            v.push(task);
            if let Some(n) = opt_i64(args, "nn") {
                v.push("--nn".into());
                v.push(n.to_string());
            }
            push_collab(&mut v, args)?;
            Ok((v, DEFAULT_TIMEOUT))
        }
        "c3_findings_list" => {
            v.push("findings".into());
            v.push("--task".into());
            v.push(req_str(args, "task")?);
            v.push("--list".into());
            if opt_bool(args, "all") {
                v.push("--all".into());
            }
            push_collab(&mut v, args)?;
            Ok((v, DEFAULT_TIMEOUT))
        }
        "c3_findings_stats" => {
            v.push("findings".into());
            v.push("--task".into());
            v.push(req_str(args, "task")?);
            v.push("--stats".into());
            push_collab(&mut v, args)?;
            Ok((v, DEFAULT_TIMEOUT))
        }
        "c3_findings_status" => {
            v.push("findings".into());
            v.push("--task".into());
            v.push(req_str(args, "task")?);
            v.push("--id".into());
            v.push(req_str(args, "id")?);
            // (arena) a judged severity may go alone; without one the status is required
            let severity = findings_severity(args, c3_core::spelling::plugin())?;
            match (opt_str(args, "status"), &severity) {
                (Some(st), _) => {
                    v.push("--status".into());
                    v.push(st);
                }
                (None, Some(_)) => {}
                (None, None) => return Err("missing required string argument 'status'".into()),
            }
            if let Some(sev) = severity {
                v.push("--severity".into());
                v.push(sev);
            }
            if let Some(n) = opt_str(args, "note") {
                v.push("--note".into());
                v.push(n);
            }
            if let Some(e) = opt_str(args, "evidence") {
                v.push("--evidence".into());
                v.push(e);
            }
            if let Some(sa) = opt_str(args, "same_as") {
                v.push("--same-as".into());
                v.push(sa);
            }
            if let Some(odc) = opt_str(args, "odc") {
                let norm = odc.trim().to_ascii_lowercase();
                if norm != "none" {
                    validate_enum(&norm, c3_core::findings::ODC_TAGS, "odc")?;
                }
                v.push("--odc".into());
                v.push(norm);
            }
            push_collab(&mut v, args)?;
            Ok((v, DEFAULT_TIMEOUT))
        }
        "c3_rate" => {
            v.push("findings".into());
            v.push("--task".into());
            v.push(req_str(args, "task")?);
            let n = opt_i64(args, "n")
                .ok_or_else(|| "missing required integer argument 'n'".to_string())?;
            v.push("--rate".into());
            v.push(n.to_string());
            v.push("--useful".into());
            v.push(req_str(args, "useful")?);
            if let Some(note) = opt_str(args, "note") {
                v.push("--note".into());
                v.push(note);
            }
            push_collab(&mut v, args)?;
            Ok((v, DEFAULT_TIMEOUT))
        }
        "c3_scoreboard" => {
            v.push("scoreboard".into());
            if let Some(t) = opt_str(args, "task") {
                v.push("--task".into());
                v.push(t);
            }
            if opt_bool(args, "json") {
                v.push("--json".into());
            }
            push_collab(&mut v, args)?;
            Ok((v, DEFAULT_TIMEOUT))
        }
        "c3_pack" => {
            v.push("pack".into());
            let brief = req_str(args, "brief")?;
            reject_escape(&brief)?;
            v.push("--brief".into());
            v.push(brief);
            let out = req_str(args, "out")?;
            reject_escape(&out)?;
            v.push("--out".into());
            v.push(out);
            for f in opt_arr(args, "focus") {
                reject_escape(&f)?;
                v.push("--focus".into());
                v.push(f);
            }
            if let Some(b) = opt_i64(args, "budget") {
                v.push("--budget".into());
                v.push(b.to_string());
            }
            if let Some(t) = opt_str(args, "task") {
                v.push("--task".into());
                v.push(t);
            }
            push_collab(&mut v, args)?;
            Ok((v, DEFAULT_TIMEOUT))
        }
        "c3_explain" => {
            v.push("explain".into());
            v.push("--claim".into());
            v.push(req_str(args, "claim")?);
            // The explainer pack is meant to leave the machine; the CLI asks
            // before writing, so the tool always confirms.
            v.push("--yes".into());
            for f in opt_arr(args, "focus") {
                reject_escape(&f)?;
                v.push("--focus".into());
                v.push(f);
            }
            if let Some(b) = opt_i64(args, "budget") {
                v.push("--budget".into());
                v.push(b.to_string());
            }
            if let Some(a) = opt_str(args, "audience") {
                v.push("--audience".into());
                v.push(a);
            }
            if let Some(o) = opt_str(args, "out") {
                reject_escape(&o)?;
                v.push("--out".into());
                v.push(o);
            }
            push_collab(&mut v, args)?;
            Ok((v, DEFAULT_TIMEOUT))
        }
        "c3_snapshot" => {
            v.push("snapshot".into());
            if let Some(o) = opt_str(args, "out") {
                reject_escape(&o)?;
                v.push("--out".into());
                v.push(o);
            }
            if opt_bool(args, "delta") {
                v.push("--delta".into());
            }
            if let Some(d) = opt_i64(args, "depth") {
                v.push("--depth".into());
                v.push(d.to_string());
            }
            if let Some(b) = opt_i64(args, "budget") {
                v.push("--budget".into());
                v.push(b.to_string());
            }
            for f in opt_arr(args, "focus") {
                reject_escape(&f)?;
                v.push("--focus".into());
                v.push(f);
            }
            push_collab(&mut v, args)?;
            Ok((v, DEFAULT_TIMEOUT))
        }
        "c3_telemetry_status" => {
            v.push("telemetry".into());
            v.push("status".into());
            Ok((v, DEFAULT_TIMEOUT))
        }
        "c3_index_stats" => {
            v.push("index".into());
            v.push("stats".into());
            v.push("--json".into());
            if let Some(c) = opt_str(args, "conn") {
                validate_conn(&c)?;
                v.push("--conn".into());
                v.push(c);
            }
            push_collab(&mut v, args)?;
            Ok((v, DEFAULT_TIMEOUT))
        }
        "c3_index_query" => {
            v.push("index".into());
            v.push("query".into());
            v.push(req_str(args, "query")?);
            if let Some(b) = opt_i64(args, "budget") {
                v.push("--budget".into());
                v.push(b.to_string());
            }
            if opt_bool(args, "json") {
                v.push("--json".into());
            }
            if let Some(c) = opt_str(args, "conn") {
                validate_conn(&c)?;
                v.push("--conn".into());
                v.push(c);
            }
            push_collab(&mut v, args)?;
            Ok((v, DEFAULT_TIMEOUT))
        }
        "c3_finish_task" => {
            v.push("finish".into());
            v.push("--message".into());
            v.push(req_str(args, "message")?);
            v.push("--status".into());
            v.push(req_str(args, "status")?);
            if opt_bool(args, "snapshot") {
                v.push("--snapshot".into());
            }
            // (0.2.5) the CLI's `--allow-secret`, one per reviewed repo-relative path (never the
            // commit message), and (0.3.1) its `--add`; a path that leaves the working directory is
            // refused
            for (key, flag) in [("allow_secret", "--allow-secret"), ("add", "--add")] {
                if args.get(key).is_some_and(|a| {
                    !a.as_array()
                        .is_some_and(|items| items.iter().all(Value::is_string))
                }) {
                    return Err(format!(
                        "{key} argument must be an array of repo-relative paths"
                    ));
                }
                for p in opt_arr(args, key) {
                    reject_escape(&p)?;
                    v.push(flag.into());
                    v.push(p);
                }
            }
            if opt_bool(args, "include_untracked") {
                v.push("--include-untracked".into());
            }
            if opt_bool(args, "staged_only") {
                v.push("--staged-only".into());
            }
            if opt_bool(args, "skip_checks") {
                v.push("--skip-checks".into());
            }
            push_collab(&mut v, args)?;
            Ok((v, DEFAULT_TIMEOUT))
        }
        "c3_fail_task" => {
            v.push("fail".into());
            v.push("--status".into());
            v.push(req_str(args, "status")?);
            if opt_bool(args, "snapshot") {
                v.push("--snapshot".into());
            }
            push_collab(&mut v, args)?;
            Ok((v, DEFAULT_TIMEOUT))
        }
        "c3_manifest_edit" => {
            v.push("manifest".into());
            v.push("--file".into());
            v.push(req_str(args, "file")?);
            v.push("--action".into());
            v.push(req_str(args, "action")?);
            v.push("--content".into());
            v.push(req_str(args, "content")?);
            if let Some(s) = opt_str(args, "section_header") {
                v.push("--section".into());
                v.push(s);
            }
            if let Some(t) = opt_str(args, "target_text") {
                v.push("--target".into());
                v.push(t);
            }
            push_collab(&mut v, args)?;
            Ok((v, DEFAULT_TIMEOUT))
        }
        "c3_work" => {
            const ACTIONS: &[&str] = &[
                "run",
                "status",
                "wait",
                "apply",
                "revert",
                "discard",
                "reconcile",
                "mark",
                "resume",
                "kick",
                "board_read",
                "board_post",
                "board_resolve",
                "record",
                "arena",
                "recommend",
            ];
            let action = opt_str(args, "action").unwrap_or_else(|| "run".into());
            validate_enum(&action, ACTIONS, "action")?;
            v.push("work".into());
            if matches!(action.as_str(), "record" | "arena" | "recommend") {
                if let Some(task) = opt_str(args, "task") {
                    validate_slug(&task, "task")?;
                    v.push("--task".into());
                    v.push(task);
                }
            } else {
                let task = req_str(args, "task")?;
                validate_slug(&task, "task")?;
                v.push("--task".into());
                v.push(task);
            }
            match action.as_str() {
                "status" => {
                    v.push("--status".into());
                    if args.get("json").and_then(Value::as_bool).unwrap_or(true) {
                        v.push("--json".into());
                    }
                    if let Some(id) = opt_str(args, "id") {
                        v.push("--id".into());
                        v.push(id);
                    }
                    push_collab(&mut v, args)?;
                    Ok((v, DEFAULT_TIMEOUT))
                }
                "wait" => {
                    v.push("--wait".into());
                    if opt_bool(args, "json") {
                        v.push("--json".into());
                    }
                    if let Some(id) = opt_str(args, "id") {
                        v.push("--id".into());
                        v.push(id);
                    }
                    // below the server's own limit for the call (CONSULT_TIMEOUT), which would
                    // cut a longer wait as an error
                    let wt = opt_i64(args, "wait_timeout_sec").unwrap_or(MAX_WAIT_SEC);
                    validate_range(wt, 1, MAX_WAIT_SEC, "wait_timeout_sec")?;
                    v.push("--wait-timeout-sec".into());
                    v.push(wt.to_string());
                    push_collab(&mut v, args)?;
                    Ok((v, CONSULT_TIMEOUT))
                }
                "apply" => {
                    v.push("--apply".into());
                    if let Some(id) = opt_str(args, "id") {
                        v.push("--id".into());
                        v.push(id);
                    }
                    push_collab(&mut v, args)?;
                    Ok((v, DEFAULT_TIMEOUT))
                }
                "revert" => {
                    v.push("--revert".into());
                    if let Some(id) = opt_str(args, "id") {
                        v.push("--id".into());
                        v.push(id);
                    }
                    push_collab(&mut v, args)?;
                    Ok((v, DEFAULT_TIMEOUT))
                }
                "discard" => {
                    v.push("--discard".into());
                    let reason = req_str(args, "discard_reason")?;
                    validate_enum(
                        &reason,
                        crate::work::isolate::DISCARD_REASONS,
                        "discard_reason",
                    )?;
                    v.push("--discard-reason".into());
                    v.push(reason);
                    if let Some(id) = opt_str(args, "id") {
                        v.push("--id".into());
                        v.push(id);
                    }
                    push_collab(&mut v, args)?;
                    Ok((v, DEFAULT_TIMEOUT))
                }
                "reconcile" => {
                    v.push("--reconcile".into());
                    v.push("--id".into());
                    v.push(req_str(args, "id")?);
                    push_collab(&mut v, args)?;
                    Ok((v, DEFAULT_TIMEOUT))
                }
                "mark" => {
                    let mark = req_str(args, "mark")?;
                    validate_enum(&mark, crate::work::isolate::MARKS, "mark")?;
                    v.push("--mark".into());
                    v.push(mark);
                    v.push("--reason".into());
                    v.push(req_str(args, "reason")?);
                    v.push("--id".into());
                    v.push(req_str(args, "id")?);
                    push_collab(&mut v, args)?;
                    Ok((v, DEFAULT_TIMEOUT))
                }
                "resume" => {
                    v.push("--resume".into());
                    if let Some(id) = opt_str(args, "id") {
                        v.push("--id".into());
                        v.push(id);
                    }
                    if let Some(w) = opt_i64(args, "quota_window_sec") {
                        validate_range(w, 1, 604800, "quota_window_sec")?;
                        v.push("--quota-window-sec".into());
                        v.push(w.to_string());
                    }
                    if let Some(m) = opt_i64(args, "max_resumes") {
                        validate_range(m, 1, 20, "max_resumes")?;
                        v.push("--max-resumes".into());
                        v.push(m.to_string());
                    }
                    push_collab(&mut v, args)?;
                    Ok((v, CONSULT_TIMEOUT))
                }
                "kick" => {
                    v.push("--kick".into());
                    if let Some(id) = opt_str(args, "id") {
                        v.push("--id".into());
                        v.push(id);
                    }
                    push_collab(&mut v, args)?;
                    Ok((v, DEFAULT_TIMEOUT))
                }
                "board_read" => {
                    v.push("--board-read".into());
                    if args.get("json").and_then(Value::as_bool).unwrap_or(true) {
                        v.push("--json".into());
                    }
                    push_collab(&mut v, args)?;
                    Ok((v, DEFAULT_TIMEOUT))
                }
                "board_post" => {
                    v.push("--board-post".into());
                    v.push("--board-summary".into());
                    v.push(req_str(args, "board_summary")?);
                    if let Some(kind) = opt_str(args, "board_kind") {
                        validate_enum(&kind, crate::work::board::BOARD_KINDS, "board_kind")?;
                        v.push("--board-kind".into());
                        v.push(kind);
                    }
                    if let Some(to) = opt_str(args, "board_to") {
                        v.push("--board-to".into());
                        v.push(to);
                    }
                    if let Some(author) = opt_str(args, "board_author") {
                        v.push("--board-author".into());
                        v.push(author);
                    }
                    for ptr in opt_arr(args, "board_pointer") {
                        reject_escape(&ptr)?;
                        v.push("--board-pointer".into());
                        v.push(ptr);
                    }
                    if let Some(rt) = opt_str(args, "board_reply_to") {
                        v.push("--board-reply-to".into());
                        v.push(rt);
                    }
                    if let Some(mr) = opt_i64(args, "board_max_rounds") {
                        validate_range(
                            mr,
                            1,
                            crate::work::board::HARD_MAX_ROUNDS as i64,
                            "board_max_rounds",
                        )?;
                        v.push("--board-max-rounds".into());
                        v.push(mr.to_string());
                    }
                    if args.get("json").and_then(Value::as_bool).unwrap_or(true) {
                        v.push("--json".into());
                    }
                    push_collab(&mut v, args)?;
                    Ok((v, DEFAULT_TIMEOUT))
                }
                "board_resolve" => {
                    v.push("--board-resolve".into());
                    v.push(req_str(args, "id")?);
                    if let Some(author) = opt_str(args, "board_author") {
                        v.push("--board-author".into());
                        v.push(author);
                    }
                    if args.get("json").and_then(Value::as_bool).unwrap_or(true) {
                        v.push("--json".into());
                    }
                    push_collab(&mut v, args)?;
                    Ok((v, DEFAULT_TIMEOUT))
                }
                "record" | "arena" | "recommend" => {
                    v.push(if action == "recommend" {
                        "--recommend".into()
                    } else {
                        "--record".into()
                    });
                    if let Some(tk) = opt_str(args, "task_kind") {
                        v.push("--task-kind".into());
                        v.push(tk);
                    }
                    if args.get("json").and_then(Value::as_bool).unwrap_or(true) {
                        v.push("--json".into());
                    }
                    push_collab(&mut v, args)?;
                    Ok((v, DEFAULT_TIMEOUT))
                }
                "run" => {
                    let brief = req_str(args, "brief")?;
                    reject_escape(&brief)?;
                    v.push("--brief".into());
                    v.push(brief);
                    v.push("--provider".into());
                    v.push(req_str(args, "provider")?);
                    if let Some(m) = opt_str(args, "model") {
                        v.push("--model".into());
                        v.push(m);
                    }
                    if let Some(p) = opt_str(args, "prompt") {
                        v.push("--prompt".into());
                        v.push(p);
                    }
                    if let Some(e) = opt_str(args, "effort") {
                        validate_enum(&e, &["low", "medium", "high", "xhigh"], "effort")?;
                        v.push("--effort".into());
                        v.push(e);
                    }
                    if let Some(t) = opt_i64(args, "max_turns") {
                        validate_range(t, 1, 500, "max_turns")?;
                        v.push("--max-turns".into());
                        v.push(t.to_string());
                    }
                    if let Some(t) = opt_i64(args, "timeout_sec") {
                        validate_range(t, 1, 86400, "timeout_sec")?;
                        v.push("--timeout-sec".into());
                        v.push(t.to_string());
                    }
                    for a in opt_arr(args, "allow") {
                        v.push("--allow".into());
                        v.push(a);
                    }
                    if opt_bool(args, "isolate") {
                        v.push("--isolate".into());
                    }
                    if opt_bool(args, "unrestricted") {
                        v.push("--unrestricted".into());
                    }
                    if let Some(role) = opt_str(args, "role") {
                        validate_enum(&role, &["tests"], "role")?;
                        v.push("--role".into());
                        v.push(role);
                    }
                    if let Some(of_id) = opt_str(args, "of") {
                        v.push("--of".into());
                        v.push(of_id);
                    }
                    for s in opt_arr(args, "scope") {
                        v.push("--scope".into());
                        v.push(s);
                    }
                    if let Some(chk) = opt_str(args, "check") {
                        v.push("--check".into());
                        v.push(chk);
                    }
                    if let Some(m) = opt_i64(args, "max_self_fix") {
                        validate_range(m, 0, 3, "max_self_fix")?;
                        v.push("--max-self-fix".into());
                        v.push(m.to_string());
                    }
                    if let Some(tk) = opt_str(args, "task_kind") {
                        v.push("--task-kind".into());
                        v.push(tk);
                    }
                    let detached = opt_bool(args, "detach");
                    if detached {
                        v.push("--detach".into());
                    }
                    push_collab(&mut v, args)?;
                    Ok((
                        v,
                        if detached {
                            DEFAULT_TIMEOUT
                        } else {
                            CONSULT_TIMEOUT
                        },
                    ))
                }
                _ => unreachable!(),
            }
        }
        other => Err(format!("unknown tool: {other}")),
    }
}

/// Validate an `index` `conn` string's path portion, if it names a local path
/// (`surrealkv:<path>` / `surrealkv://<path>`); a `none` or `ws://` connection string
/// carries no path to contain.
fn validate_conn(conn: &str) -> Result<(), String> {
    let c = conn.trim();
    let path = c
        .strip_prefix("surrealkv://")
        .or_else(|| c.strip_prefix("surrealkv:"));
    if let Some(p) = path {
        reject_escape(p)?;
    }
    Ok(())
}

/// Validate a slug argument (task id, topic, role name) against the plugin's slug rule.
fn validate_slug(val: &str, field: &str) -> Result<(), String> {
    if is_slug(val) {
        Ok(())
    } else {
        Err(format!(
            "{field} argument '{val}' is not a slug (letters, digits, dot, dash, underscore; the first character a letter or digit)"
        ))
    }
}

/// (arena) The `severity` of `c3_findings_status`, lower-cased and checked; refused in the
/// plugin-compatible run (`plugin`) with the command's own sentence.
fn findings_severity(args: &Value, plugin: bool) -> Result<Option<String>, String> {
    let Some(sev) = opt_str(args, "severity").map(|s| s.to_ascii_lowercase()) else {
        return Ok(None);
    };
    if plugin {
        return Err(crate::findings_tool::SEVERITY_IN_PLUGIN_MODE.to_string());
    }
    if sev != "none" {
        validate_enum(&sev, c3_core::findings::JUDGED_SEVERITIES, "severity")?;
    }
    Ok(Some(sev))
}

/// Validate `val` against a fixed enumeration.
fn validate_enum(val: &str, allowed: &[&str], field: &str) -> Result<(), String> {
    if allowed.contains(&val) {
        Ok(())
    } else {
        Err(format!(
            "{field} must be one of {} (got '{val}')",
            allowed.join(", ")
        ))
    }
}

/// Validate an integer argument is within `lo..=hi`.
fn validate_range(val: i64, lo: i64, hi: i64, field: &str) -> Result<(), String> {
    if (lo..=hi).contains(&val) {
        Ok(())
    } else {
        Err(format!("{field} must be between {lo} and {hi} (got {val})"))
    }
}

/// Validate `--require` values: at most 8, each at most 128 bytes, no control characters,
/// and never starting with `-` (they are passed as the VALUE of `--require`, one flag per
/// value, so an argument can never be read as a flag).
fn validate_require(items: &[String]) -> Result<(), String> {
    if items.len() > 8 {
        return Err(format!(
            "--require accepts at most 8 values (got {})",
            items.len()
        ));
    }
    // The refusal names the position, never the value: the answer goes into a model's context,
    // and a value that is refused for its control characters must not be echoed with them.
    for (i, r) in items.iter().enumerate() {
        let n = i + 1;
        if r.is_empty() {
            return Err(format!("--require value {n} is empty"));
        }
        if r.len() > 128 {
            return Err(format!("--require value {n} exceeds 128 bytes"));
        }
        if r.chars().any(|c| c.is_control()) {
            return Err(format!("--require value {n} contains a control character"));
        }
        if r.starts_with('-') {
            return Err(format!("--require value {n} must not start with '-'"));
        }
    }
    Ok(())
}

/// Push a validated `--collab-dir` if the argument is present.
fn push_collab(v: &mut Vec<String>, args: &Value) -> Result<(), String> {
    if let Some(c) = opt_str(args, "collab_dir") {
        reject_escape(&c)?;
        v.push("--collab-dir".into());
        v.push(c);
    }
    Ok(())
}

/// The captured outcome of a child `c3` run.
struct CliResult {
    stdout: String,
    stderr: String,
    code: Option<i32>,
    timed_out: bool,
}

/// How long the output of an ended command is still waited for.
const PIPE_GRACE: Duration = Duration::from_secs(5);

/// One pipe of a command, read on a thread of its own.
struct Drain {
    /// `None` once the answer was given: what still comes is read and thrown away.
    read: std::sync::Arc<std::sync::Mutex<Option<Vec<u8>>>>,
    thread: std::thread::JoinHandle<()>,
}

impl Drain {
    fn of(mut pipe: impl Read + Send + 'static) -> Drain {
        let read = std::sync::Arc::new(std::sync::Mutex::new(Some(Vec::new())));
        let into = read.clone();
        let thread = std::thread::spawn(move || {
            let mut buf = [0u8; 16 * 1024];
            while let Ok(n @ 1..) = pipe.read(&mut buf) {
                if let Some(all) = into.lock().ok().as_mut().and_then(|g| g.as_mut()) {
                    all.extend_from_slice(&buf[..n]);
                }
            }
        });
        Drain { read, thread }
    }

    /// What was read until the pipe closed or `by` came, and whether the pipe is still open.
    fn take(self, by: Instant) -> (String, bool) {
        while !self.thread.is_finished() && Instant::now() < by {
            std::thread::sleep(Duration::from_millis(20));
        }
        let open = !self.thread.is_finished();
        let bytes = self.read.lock().ok().and_then(|mut b| b.take());
        let bytes = bytes.unwrap_or_default();
        (String::from_utf8_lossy(&bytes).into_owned(), open)
    }
}

/// Re-invoke this executable with `argv`, capturing stdout/stderr and enforcing a
/// timeout by polling `try_wait` (no extra dependency). The child inherits the
/// environment and this process's working directory; its stdin is closed.
fn run_cli(argv: &[String], timeout: Duration) -> Result<CliResult, String> {
    let exe =
        std::env::current_exe().map_err(|e| format!("cannot locate the c3 executable: {e}"))?;
    dlog(&format!("run: {} {:?}", exe.display(), argv));
    let mut child = Command::new(&exe)
        .args(argv)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to spawn c3: {e}"))?;

    // Drain both pipes on threads so a full pipe never deadlocks the wait loop.
    let out_pipe = Drain::of(child.stdout.take().expect("stdout piped"));
    let err_pipe = Drain::of(child.stderr.take().expect("stderr piped"));

    let start = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    crate::engines::subprocess::root_exited_within(&mut child, 10_000);
                    timed_out = true;
                    break None;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(format!("waiting on c3 failed: {e}")),
        }
    };

    // (0.3.1) a process the command started may keep a pipe open after the command itself ended: it
    // does not hold the answer back
    let by = Instant::now() + PIPE_GRACE;
    let (stdout, out_open) = out_pipe.take(by);
    let (mut stderr, err_open) = err_pipe.take(by);
    if out_open || err_open {
        stderr.push_str("\n[a process the command started still holds its output; what it writes later is not here]");
    }
    Ok(CliResult {
        stdout,
        stderr,
        code: status.and_then(|s| s.code()),
        timed_out,
    })
}

/// Assemble the tool result text: the console output plus the exit code (and any
/// stderr). A non-zero exit or a timeout is reported by the caller via `isError`.
fn format_result(r: &CliResult) -> String {
    let mut out = String::new();
    out.push_str(r.stdout.trim_end());
    if !r.stderr.trim().is_empty() {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str("--- stderr ---\n");
        out.push_str(r.stderr.trim_end());
    }
    if !out.is_empty() {
        out.push('\n');
    }
    if r.timed_out {
        out.push_str("[timed out]");
    } else {
        match r.code {
            Some(c) => out.push_str(&format!("[exit code: {c}]")),
            None => out.push_str("[terminated without an exit code]"),
        }
    }
    out
}

/// (0.3.1) Whether a non-zero exit is the answer to a question about a run rather than a failed
/// call: a report on standard output of `c3_status`, of `c3_work` asked for its state, or a dry
/// run's plan. A refusal prints nothing there and stays an error.
fn is_state(name: &str, args: &Value, r: &CliResult) -> bool {
    let asks = match name {
        "c3_status" => true,
        "c3_work" => matches!(opt_str(args, "action").as_deref(), Some("status" | "wait")),
        "c3_panel" => opt_bool(args, "dry_run") && r.stdout.contains(PANEL_DRY),
        _ => false,
    };
    asks && !r.timed_out && r.code.is_some() && !r.stdout.trim().is_empty()
}

/// The first line of a panel's dry run.
const PANEL_DRY: &str = " (dry run - nothing is executed or written)";

/// (0.3.1) A dry run's plan without the prompts, and where the whole output lies: the prompts of a
/// panel are several hundred thousand characters, more than a tool result may hold.
fn plan_only(r: &mut CliResult) {
    let Some(plan) = plan_of(&r.stdout) else {
        return;
    };
    let path =
        std::env::temp_dir().join(format!("c3-dry-run-{}.txt", uuid::Uuid::new_v4().simple()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = options
        .open(&path)
        .and_then(|mut f| std::io::Write::write_all(&mut f, r.stdout.as_bytes()));
    r.stdout = match written {
        Ok(()) => format!("{plan}\nthe prompts are in {}", path.display()),
        Err(e) => {
            format!("{plan}\nthe prompts were left out ({e}); c3 consult --dry-run prints them")
        }
    };
}

/// The plan part of a dry run's output: a single run's lines before its prompt; a panel's lines
/// before its first member's output and its closing summary. `None`: no dry run's output.
fn plan_of(out: &str) -> Option<String> {
    if let Some(at) = out.find(PANEL_DRY) {
        let id = out[..at].rsplit("Panel ").next()?.trim().to_string();
        let head = &out[..out.find("\n=== panel ")?];
        let end = out.rfind(&format!("\nPanel {id}: ")).map(|i| &out[i..]);
        return Some(format!(
            "{}\n{}",
            head.trim_end(),
            end.unwrap_or("").trim_end()
        ));
    }
    let at = ["\nprompt (stdin, ", "\nprompt (--prompt-file, "]
        .iter()
        .filter_map(|m| out.find(m))
        .min()?;
    Some(out[..at].trim_end().to_string())
}

/// True when the CLI run indicates failure (non-zero exit or a timeout).
fn is_failure(r: &CliResult) -> bool {
    r.timed_out || r.code != Some(0)
}

// ---------------------------------------------------------------------------
// Tool definitions (name, description for a coordinator model, input schema)
// ---------------------------------------------------------------------------

fn tool_defs() -> Value {
    json!([
        {
            "name": "c3_providers",
            "description": "List the configured C3 reviewer providers (Codex model endpoints) and whether each is usable right now — the same table the `c3 providers` CLI prints. Use it before a consultation to sanity-check who is available, or with `short: true` for a one-line summary of what is OUT and how many reviewers are ready. Read-only; writes nothing.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "provider": { "type": "string", "description": "Report only this provider (case-sensitive, as in the config)." },
                    "short": { "type": "boolean", "description": "One line: what is OUT per roster entry and how many reviewers are available." },
                    "no_network": { "type": "boolean", "description": "Do no network call (an agy sign-in reads 'not checked'; muse stays local)." },
                    "collab_dir": { "type": "string", "description": "Where consultations are stored; a relative path resolves against the repo root. Must stay inside the working directory." }
                }
            }
        },
        {
            "name": "c3_roster",
            "description": "The reviewers and workers as a tree: per lab its native route and its fallback routes, what is switched off, and what the machine knows but the roster lacks (signed-in engines, models of a plan's list, plans whose recorded failures say no access) - the same output as `c3 roster`. `lab` shows one lab in full, with since when and why something is off. action `off` / `on` switches every entry of a plan or a label (writes the roster file; positions stay): ask the user before you switch. When the user says whom to use in THIS session, set it yourself with the `session_` actions (the roster file stays): `session_only` = only these, `session_also` = these too (an on-request one by `#n`), `session_role` = these take the role reviewer, advisor (framing, decision, stuck) or worker, `session_show`, `session_clear`. They change this session's own; `project` = the one bound to the project, which other sessions may use. The view changes nothing and asks no network.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ROSTER_ACTIONS, "description": "Default view." },
                    "names": { "type": "array", "items": { "type": "string" }, "description": "session_only / session_also / session_role: `#<n>`, a label, or `<label> :: <model>`." },
                    "role": { "type": "string", "enum": ["reviewer", "advisor", "worker"], "description": "session_role: which role the names take." },
                    "project": { "type": "boolean", "description": "session_only / session_also / session_role / session_clear: change the one bound to the project, for every session that uses it (default false)." },
                    "lab": { "type": "string", "description": "view: this lab in full." },
                    "json": { "type": "boolean", "description": "view / session_show: a JSON object, nothing shortened (default false)." },
                    "item": { "type": "string", "description": "off / on: a plan slug or a provider label; `plan` or `label` instead when the name is both." },
                    "plan": { "type": "string", "description": "off / on: the plan slug." },
                    "label": { "type": "string", "description": "off / on: the provider label." },
                    "why": { "type": "string", "description": "off: the reason, one line of at most 200 characters (required)." }
                },
                "required": []
            }
        },
        {
            "name": "c3_consult",
            "description": "Ask one read-only reviewer (a different lab's model, through the engine its roster entry names: codex, claude, agy, muse, kimi, grok, vibe, mcode, zcode, mimo, qwen or http) to look at a one-page brief and reply with structured findings, recorded as files next to the code (the brief, the reply verbatim, a JSON ledger entry, findings tracked by id). This is the core consultation and MAY TAKE MINUTES — the call blocks until the reviewer finishes (timeout two hours). For several reviewers, or a run in the background, use `c3_panel` (detached by default) and read it with `c3_status`. C3 never commits: this only reads and records. `task` groups the consultation; `purpose` picks the preset (framing/decision/checkpoint/acceptance/diff-review/stuck/chore); `brief` is a repo path C3 reads, never writes; `prompt` is the ask.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task": { "type": "string", "description": "Task slug (letters, digits, dot, dash, underscore) grouping this consultation." },
                    "purpose": { "type": "string", "description": "framing | decision | checkpoint | core-contract | acceptance | diff-review | stuck | chore." },
                    "brief": { "type": "string", "description": "The one-page brief file, relative to the working directory with no '..' component; C3 reads it, never writes." },
                    "prompt": { "type": "string", "description": "The ask, prepended to the prompt." },
                    "reply_name": { "type": "string", "description": "The handoff base name (a slug), e.g. `reply`." },
                    "mode": { "type": "string", "description": "new | fork | resume (empty = auto)." },
                    "thread": { "type": "string", "description": "The thread uuid to fork or resume (needs mode fork or resume)." },
                    "provider": { "type": "string", "description": "The provider label; needs `model`." },
                    "model": { "type": "string", "description": "The model id." },
                    "effort": { "type": "string", "description": "low | medium | high | xhigh | max. Leave it out: the default is max, the highest level the reviewer takes (low for a chore)." },
                    "max_words": { "type": "integer", "description": "reply_markdown word cap (0 = the purpose preset)." },
                    "timeout_sec": { "type": "integer", "description": "Run timeout in seconds (0 = the purpose default)." },
                    "continue_sec": { "type": "integer", "description": "Timeout-continuation budget (-1 = min(timeout,900); 0 = none)." },
                    "range": { "type": "string", "description": "base..head or base...head (diff-review / acceptance only)." },
                    "rev": { "type": "string", "description": "Review this revision: the reviewer runs in a throwaway worktree of it (brief and task handoffs copied in)." },
                    "diff": { "type": "string", "description": "base..head, base...head or one revision (against the working tree): `git diff` written as a patch into the task's handoffs and named in the prompt. One revision carries the tracked changes only; the untracked files left out are named in the reply's warnings." },
                    "diff_untracked": { "type": "boolean", "description": "With a one-revision `diff`: carry the untracked, not ignored files in the patch too, with their content (redacted only where a value looks like a secret)." },
                    "artifact": { "type": "array", "items": { "type": "string" }, "description": "File(s) bound to the review (repo-relative)." },
                    "raw": { "type": "boolean", "description": "A plain-text consultation: no schema, no findings bookkeeping." },
                    "dry_run": { "type": "boolean", "description": "Print the plan and exit; writes nothing." },
                    "skip_preflight": { "type": "boolean", "description": "Skip the availability preflight (then warn)." },
                    "off_peak_only": { "type": "boolean", "description": "Refuse a run inside the provider's declared peak window." },
                    "codex_config": { "type": "array", "items": { "type": "string" }, "description": "Per-run `-c key=value` overrides (identity/effort keys are refused)." },
                    "schema_transport": { "type": "string", "description": "output-schema | prompt-only (empty = the endpoint default)." },
                    "format_retry": { "type": "integer", "description": "One format-repair turn if the reply is not valid JSON (0|1)." },
                    "collab_dir": { "type": "string", "description": "Where consultations are stored; inside the working directory." },
                    "telemetry": { "type": "string", "description": "on | off for this run (it wins over CODEX_CONSULT_TELEMETRY); omitted: the environment decides (unset: on)." }
                },
                "required": ["task", "purpose", "brief", "prompt", "reply_name"]
            }
        },
        {
            "name": "c3_panel",
            "description": "Start a review panel: several roster reviewers read the same brief and reply independently, recorded next to the code exactly like `c3_consult`. Runs `c3 consult --panel`. A panel takes MINUTES, so `detach` DEFAULTS TO TRUE: the call returns at once with the three lines `c3 consult --status`/`--wait`/`--id` print, which carry the detach id `c3_status` reads later. Pass `dry_run: true` for the plan alone; the prompts go to a temporary file it names (dry_run never carries --detach, since the CLI refuses the two together). C3 never commits: this only reads and records.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task": { "type": "string", "description": "Task slug grouping this panel." },
                    "brief": { "type": "string", "description": "The one-page brief file, relative to the working directory with no '..' component; C3 reads it, never writes." },
                    "artifacts": { "type": "array", "items": { "type": "string" }, "description": "File(s) bound to the review (repo-relative)." },
                    "purpose": { "type": "string", "description": "framing | decision | checkpoint | core-contract | acceptance | diff-review | stuck | chore." },
                    "size": { "type": "integer", "description": "Panel seats, 1..=16 (omit for the purpose default)." },
                    "order": { "type": "string", "description": "routed (a seeded weighted draw, default) | roster." },
                    "require": { "type": "array", "items": { "type": "string" }, "description": "Required reviewer matcher(s) (#n, a label, or `<provider> :: <model> [engine]`); at most 8, each at most 128 bytes, no control characters, never starting with '-'." },
                    "role": { "type": "string", "description": "One role (a slug) assigned to every panel member." },
                    "roles": { "type": "array", "items": { "type": "string" }, "description": "Roles (slugs) assigned to panel seats by seat order and willingness." },
                    "topics": { "type": "array", "items": { "type": "string" }, "description": "Topic tag(s) (slugs) for routing/rating." },
                    "dry_run": { "type": "boolean", "description": "Print the plan and exit; writes nothing (default false)." },
                    "detach": { "type": "boolean", "description": "Run in the background and return at once. DEFAULT TRUE." },
                    "timeout_sec": { "type": "integer", "description": "Run timeout in seconds (0 = the purpose default)." },
                    "diff": { "type": "string", "description": "base..head, base...head or one revision (against the working tree): `git diff` written as a patch into the task's handoffs and named in every member's prompt. One revision carries the tracked changes only; the untracked files left out are named in the warnings." },
                    "diff_untracked": { "type": "boolean", "description": "With a one-revision `diff`: carry the untracked, not ignored files in the patch too, with their content (redacted only where a value looks like a secret)." },
                    "collab_dir": { "type": "string", "description": "Where consultations are stored; inside the working directory." }
                },
                "required": ["task", "brief"]
            }
        },
        {
            "name": "c3_status",
            "description": "Read the state of a task's detached runs (from `c3_panel` or a detached `c3_consult`): the same output as `c3 consult --status` or, with `wait: true`, `c3 consult --wait`. THE EXIT CODE IS THE ANSWER, returned alongside the text (never as a failed call): 0 usable - a WARNING line names a panel member that was lost -, 1 failed, 2 still running, 3 wait timeout, 4 ambiguous id (name it more precisely with `id`), 5 a required reviewer is missing. Read-only; writes nothing except with `wait: true`, which blocks until the run finishes or `wait_timeout_sec` elapses.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task": { "type": "string", "description": "The task slug." },
                    "id": { "type": "string", "description": "A detach id, or its beginning, to select one run." },
                    "wait": { "type": "boolean", "description": "Block until the detached run(s) are done instead of reporting the current state (default false)." },
                    "wait_timeout_sec": { "type": "integer", "description": "1..=7000; default 300 when wait is true." },
                    "collab_dir": { "type": "string", "description": "Where consultations are stored; inside the working directory." }
                },
                "required": []
            }
        },
        {
            "name": "c3_router_explain",
            "description": "Print the score table the next routed panel draw would use, one line per roster lineage — the same output as `c3 router explain`. Read-only.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "purpose": { "type": "string", "description": "framing | decision | checkpoint | core-contract | acceptance | diff-review | stuck | chore." },
                    "topic": { "type": "array", "items": { "type": "string" }, "description": "Topic tag(s) (slugs) to score against." },
                    "collab_dir": { "type": "string", "description": "Where consultation ratings are stored; inside the working directory." }
                },
                "required": ["purpose"]
            }
        },
        {
            "name": "c3_router_replay",
            "description": "Replay a routed panel from the ledger and confirm the seats it drew match — the same output as `c3 router replay`. Read-only.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task": { "type": "string", "description": "The task (its directory under collab_dir)." },
                    "nn": { "type": "integer", "description": "Replay only this consult number; omit to replay every distinct routed panel." },
                    "collab_dir": { "type": "string", "description": "Where consultations are stored; inside the working directory." }
                },
                "required": []
            }
        },
        {
            "name": "c3_findings_list",
            "description": "List the tracked findings for a task (from `findings.json`). By default it prints the open findings (proposed | implemented); pass `all: true` for every finding including verified/rejected/wontfix/superseded. Read-only.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task": { "type": "string", "description": "The task slug." },
                    "all": { "type": "boolean", "description": "Print every finding, not just the open ones." },
                    "collab_dir": { "type": "string", "description": "Where consultations are stored; inside the working directory." }
                },
                "required": []
            }
        },
        {
            "name": "c3_findings_stats",
            "description": "One line per consultation of a task (from `sessions.json`), with its findings broken down by status. Use it to see how each reviewer's findings have landed. Read-only.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task": { "type": "string", "description": "The task slug." },
                    "collab_dir": { "type": "string", "description": "Where consultations are stored; inside the working directory." }
                },
                "required": []
            }
        },
        {
            "name": "c3_findings_status",
            "description": "Move one tracked finding to a new status and record it in `findings.json`. Status is one of proposed | implemented | verified | rejected | wontfix | superseded. A `note` is required for `rejected` and for reopening to `proposed`; `evidence` (what was run / where the proof is) is required for `verified`. `severity` records the severity you confirmed by a check (blocker | major | minor | note, with `evidence`; none with a `note` takes it back), alone or with a status, at the canonical finding and not on a rejected one (a rejection takes it off); the arena (`c3 arena`) counts only judged problems. This records the state change only — it never commits code.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task": { "type": "string", "description": "The task slug." },
                    "id": { "type": "string", "description": "Finding id (`F<NN>-<k>`)." },
                    "status": { "type": "string", "description": "proposed | implemented | verified | rejected | wontfix | superseded (required unless severity is given)." },
                    "severity": { "type": "string", "description": "The severity confirmed by a check: blocker | major | minor | note (needs evidence), or none to take it back (needs note). Judge a duplicate at its canonical finding." },
                    "note": { "type": "string", "description": "Why (required for rejected, for a reopen to proposed and for severity none)." },
                    "evidence": { "type": "string", "description": "What was run / where the proof is (required for verified and for a severity)." },
                    "same_as": { "type": "string", "description": "Optional canonical finding id this finding duplicates (--same-as)." },
                    "odc": { "type": "string", "description": "Optional ODC defect tag: checking | interface | algorithm | assignment | timing | build | docs | security | performance | none (clears)." },
                    "collab_dir": { "type": "string", "description": "Where consultations are stored; inside the working directory." }
                },
                "required": ["task", "id"]
            }
        },
        {
            "name": "c3_rate",
            "description": "Rate consultation number `n` of a task for how useful it was (yes | partly | no), recorded against that ledger entry. This feeds the reviewer scoreboard and later routing. Records only; no commit.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task": { "type": "string", "description": "The task slug." },
                    "n": { "type": "integer", "description": "The consultation number (a ledger entry of the task) to rate." },
                    "useful": { "type": "string", "description": "yes | partly | no." },
                    "note": { "type": "string", "description": "Optional note on the rating." },
                    "collab_dir": { "type": "string", "description": "Where consultations are stored; inside the working directory." }
                },
                "required": ["task", "n", "useful"]
            }
        },
        {
            "name": "c3_scoreboard",
            "description": "Print the per-reviewer usefulness scoreboard — how each provider/model has scored across rated consultations. Omit `task` for every task, or name one to scope it; `json: true` returns row objects instead of the table. Read-only.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task": { "type": "string", "description": "One task only; omit for every task." },
                    "json": { "type": "boolean", "description": "Return an array of row objects instead of the printed table." },
                    "collab_dir": { "type": "string", "description": "Where consultations are stored; inside the working directory." }
                }
            }
        },
        {
            "name": "c3_pack",
            "description": "Build a reviewer pack (a self-contained context bundle) from a one-page brief plus focus files, for the http engine, writing the pack and a `.pack.json` sidecar to `out`. Use it to prepare context for a reviewer that cannot browse the repo. Reads the repo and writes only the pack files (no commit).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "brief": { "type": "string", "description": "The one-page brief file (repo path)." },
                    "focus": { "type": "array", "items": { "type": "string" }, "description": "Focus file(s): path or glob, included in full (repeatable)." },
                    "budget": { "type": "integer", "description": "Token budget for the periphery (0 = none)." },
                    "task": { "type": "string", "description": "Task slug whose findings.json supplies the open-findings snapshot." },
                    "out": { "type": "string", "description": "Output path for the pack; the .pack.json sidecar is written beside it." },
                    "collab_dir": { "type": "string", "description": "Where consultations are stored; inside the working directory." }
                },
                "required": ["brief", "out"]
            }
        },
        {
            "name": "c3_explain",
            "description": "Build an explainer pack for one claim: a context bundle assembled around focus files and written to a markdown file. IMPORTANT: this file is meant to LEAVE THE MACHINE (it is what you hand to an outside audience), so the tool always confirms the write on your behalf. Reads the repo and writes the explainer file only; it never commits.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "claim": { "type": "string", "description": "The claim to explain, verbatim (marked unverified in the pack)." },
                    "focus": { "type": "array", "items": { "type": "string" }, "description": "Focus file(s): path or glob, in full with line numbers (repeatable)." },
                    "budget": { "type": "integer", "description": "Token budget for the periphery (0 = none)." },
                    "audience": { "type": "string", "description": "Who the explanation is for (free text)." },
                    "out": { "type": "string", "description": "Output path. Default: .c3/explains/<repo>_<ts>.md." },
                    "collab_dir": { "type": "string", "description": "Where consultations are stored; inside the working directory." }
                },
                "required": ["claim"]
            }
        },
        {
            "name": "c3_snapshot",
            "description": "Take a repository snapshot (a single markdown context file), optionally as a git delta since C3's last full-snapshot anchor. Depth 0-9 controls truncation (0 tree only, 5-6 skeleton, 7-9 full); a token budget trims the periphery while focus globs are kept whole. Reads the repo and writes the snapshot file; a full (non-delta) snapshot also updates C3's anchor and sequence state under .c3/ (C3's project folder, created with stub manifests when missing). No commit.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "out": { "type": "string", "description": "Output path. Default under .c3/snapshots/." },
                    "delta": { "type": "boolean", "description": "Snapshot only what changed since C3's anchor." },
                    "depth": { "type": "integer", "description": "0 tree only, 1-4 truncate, 5-6 skeleton, 7-9 full (default 9)." },
                    "budget": { "type": "integer", "description": "Token budget; periphery is trimmed to fit (0 = none)." },
                    "focus": { "type": "array", "items": { "type": "string" }, "description": "Keep matching files whole regardless of depth/budget (repeatable glob)." },
                    "collab_dir": { "type": "string", "description": "Where consultations are stored; inside the working directory." }
                }
            }
        },
        {
            "name": "c3_telemetry_status",
            "description": "Print C3's telemetry on/off status and this installation's instance id (the same output as `c3 telemetry status`). Telemetry is on by default with a one-line off switch. Read-only; creates nothing — if no instance id has been created yet, it reports that instead of creating one.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "c3_index_stats",
            "description": "Counts per table, the generation, the backend and its path for the derived context index (the same output as `c3 index stats --json`). Read-only; never builds or rebuilds the index (that stays CLI-only — it takes the index lock for minutes).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "collab_dir": { "type": "string", "description": "Where consultations are stored (the index itself lives in .c3/index); inside the working directory." },
                    "conn": { "type": "string", "description": "Connection string: none | surrealkv:<path> | ws://host. Default: an embedded store at .c3/index/." }
                }
            }
        },
        {
            "name": "c3_index_query",
            "description": "BM25 + reciprocal-rank retrieval with a bounded 1-hop expansion over the derived context index (the same output as `c3 index query`). Read-only; never builds or rebuilds the index (that stays CLI-only — it takes the index lock for minutes).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "The search text." },
                    "budget": { "type": "integer", "description": "Token budget for the returned hits (0 = no cap)." },
                    "json": { "type": "boolean", "description": "Return hit objects instead of the rendered text." },
                    "collab_dir": { "type": "string", "description": "Where consultations are stored (the index itself lives in .c3/index); inside the working directory." },
                    "conn": { "type": "string", "description": "Connection string: none | surrealkv:<path> | ws://host. Default: an embedded store at .c3/index/." }
                },
                "required": ["query"]
            }
        },
        {
            "name": "c3_finish_task",
            "description": "Supervisor-only: workers never call it. Finish the current task: make sure C3's project folder .c3/ is in place (created with stub manifests when missing), write the agent report to .c3/last-report.md and prepend a journal entry to .c3/JOURNAL.md, stage every change of a tracked file (an untracked file only when `add` names it or `include_untracked` is true; the output names the ones left out; `staged_only` commits the index as it is), unstage the machine-local never-commit set (consult/work event streams, lock files, a work run's .log/.stderr), gate on secrets in the STAGED content (a secret-shaped value refuses the commit, naming the file and KIND, never the value; `allow_secret` lets reviewed files through), and commit with the message verbatim. Before all of that it runs the repository's own pre-finish checks (\"finish_checks\" in .c3/config.json): one that fails refuses with nothing written or staged (`skip_checks` goes on without them). No snapshot unless `snapshot` is true (then a delta snapshot goes into .c3/snapshots/ and .c3/lastsnapshot/ - for a web reviewer that has no bridge). Use ONLY once, when the task is complete and tested.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "status": { "type": "string", "description": "The agent report (written to .c3/last-report.md and the journal)." },
                    "message": { "type": "string", "description": "The commit message (verbatim; the coordinator adds its own trailers)." },
                    "snapshot": { "type": "boolean", "description": "Also write the hand-off snapshot into .c3/snapshots/ (default false)." },
                    "allow_secret": { "type": "array", "items": { "type": "string" }, "description": "Repo-relative paths of staged files you have reviewed that the secret gate lets through (the CLI's --allow-secret, one per path). It never exempts the commit message." },
                    "add": { "type": "array", "items": { "type": "string" }, "description": "Repo-relative untracked files to commit too (the CLI's --add, one per path)." },
                    "include_untracked": { "type": "boolean", "description": "Commit every untracked file that is not ignored (the CLI's --include-untracked; default false)." },
                    "staged_only": { "type": "boolean", "description": "Commit exactly what the index holds, staging nothing (the CLI's --staged-only; not with add or include_untracked)." },
                    "skip_checks": { "type": "boolean", "description": "Finish without the repository's pre-finish checks (\"finish_checks\" in .c3/config.json; the CLI's --skip-checks). The output and the journal entry say they were skipped." },
                    "collab_dir": { "type": "string", "description": "Where consultations are stored; inside the working directory." }
                },
                "required": ["status", "message"]
            }
        },
        {
            "name": "c3_fail_task",
            "description": "Mark the current task BLOCKED/FAILED: make sure C3's project folder .c3/ is in place, write a '# Agent Report (BLOCKED/FAILED)' report to .c3/last-report.md and prepend a journal entry. No staging, no commit, and no snapshot unless `snapshot` is true (then an emergency delta snapshot of the working tree goes into .c3/snapshots/ and .c3/lastsnapshot/; when nothing changed since the anchor it reports no snapshot).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "status": { "type": "string", "description": "The agent report (written to .c3/last-report.md and the journal)." },
                    "snapshot": { "type": "boolean", "description": "Also write the emergency snapshot into .c3/snapshots/ (default false)." },
                    "collab_dir": { "type": "string", "description": "Where consultations are stored; inside the working directory." }
                },
                "required": ["status"]
            }
        },
        {
            "name": "c3_manifest_edit",
            "description": "Atomically edit a project manifest under .c3/ (ROADMAP.md, TECH_DEBT.md, CONTEXT.md, ...), C3's project folder (created with stub manifests when missing). The file must be a plain NAME.md directly under .c3/ (no path separator, no '..'); a missing file starts as '# NAME'. action replace_text replaces the first occurrence of target_text; append_to_section inserts content at the END of the section headed by section_header (before the next header of the same or higher level); replace_file writes the whole content. No git, no snapshot.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "file": { "type": "string", "description": "A plain NAME.md directly under .c3/." },
                    "action": { "type": "string", "description": "replace_text | append_to_section | replace_file." },
                    "content": { "type": "string", "description": "The text to write / append / substitute." },
                    "section_header": { "type": "string", "description": "The section header line (required by append_to_section)." },
                    "target_text": { "type": "string", "description": "The text to replace (required by replace_text)." }
                },
                "required": ["file", "action", "content"]
            }
        },
        {
            "name": "c3_work",
            "description": "Manage or launch a bounded worker run (`c3 work`) without consuming coordinator tokens: `action` selects `run` (launch worker, optionally `--isolate`d and gated by `--check` + `--max-self-fix`), `status` (compact JSON summary), `wait`, `apply` (transactional live apply; a run marked tampered needs a confirmation on the command line first), `revert` (hash-verified journal restore), `discard` (requires `discard_reason`), `reconcile` (requires `id`: closes a run whose launch was interrupted, once no worker of it is found), `mark` (requires `id`, `mark`, `reason`: your word on a finished run), `resume`, `kick`, `board_read`/`board_post`/`board_resolve`, or passive `record`/`recommend`. Coordinator-only: refused inside child workers/reviewers.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "description": "run | status | wait | apply | revert | discard | reconcile | mark | resume | kick | board_read | board_post | board_resolve | record (each worker's own record; `arena` is its old name) | recommend (default run)." },
                    "task": { "type": "string", "description": "Task slug grouping the work runs." },
                    "id": { "type": "string", "description": "Run id or prefix (or board message id B001 for board_resolve)." },
                    "brief": { "type": "string", "description": "Repo-relative brief file for action=run." },
                    "provider": { "type": "string", "description": "Roster worker provider label for action=run." },
                    "model": { "type": "string", "description": "Optional model override." },
                    "prompt": { "type": "string", "description": "Optional extra ask appended after brief." },
                    "effort": { "type": "string", "description": "low | medium | high | xhigh." },
                    "max_turns": { "type": "integer", "description": "Turn cap (1..=500)." },
                    "timeout_sec": { "type": "integer", "description": "Timeout in seconds (1..=86400)." },
                    "allow": { "type": "array", "items": { "type": "string" }, "description": "Claude allowedTools patterns." },
                    "isolate": { "type": "boolean", "description": "Run inside a retained isolated git worktree (`--isolate`)." },
                    "unrestricted": { "type": "boolean", "description": "Lift allow-list grammar / enable muse worker (`--unrestricted`)." },
                    "role": { "type": "string", "description": "Optional worker role (`tests`)." },
                    "of": { "type": "string", "description": "Work run id under test when role=tests." },
                    "scope": { "type": "array", "items": { "type": "string" }, "description": "Allowed repo-relative globs (`--scope`)." },
                    "check": { "type": "string", "description": "Verification command (`--check`) run before and after the worker." },
                    "max_self_fix": { "type": "integer", "description": "Bounded self-fix retries on check failure (0..=3)." },
                    "task_kind": { "type": "string", "description": "Optional task kind tag kept with the run's record." },
                    "board_kind": { "type": "string", "description": "For board_post: interface | note | question | answer | blocker | handoff." },
                    "board_to": { "type": "string", "description": "Target recipient for board_post (default all)." },
                    "board_author": { "type": "string", "description": "Author label for board_post / board_resolve." },
                    "board_summary": { "type": "string", "description": "Short redacted summary (<=280 chars) for board_post." },
                    "board_pointer": { "type": "array", "items": { "type": "string" }, "description": "Repo-relative file/line pointers for board_post." },
                    "board_reply_to": { "type": "string", "description": "Optional parent board id for board_post." },
                    "board_max_rounds": { "type": "integer", "description": "Optional round cap (1..=12) for board_post." },
                    "detach": { "type": "boolean", "description": "Start action=run in the background (`--detach`)." },
                    "wait_timeout_sec": { "type": "integer", "description": "Wait timeout in seconds for action=wait: 1..=7000, default 7000; call again to wait on." },
                    "discard_reason": { "type": "string", "description": "Required when action=discard: operator | superseded | bad_code | tampered | check_failed | out_of_scope." },
                    "mark": { "type": "string", "description": "Required when action=mark: as_asked | corrected | redone." },
                    "reason": { "type": "string", "description": "Required when action=mark: why, in one line (<=280 chars)." },
                    "json": { "type": "boolean", "description": "Emit compact JSON (default true for status)." },
                    "quota_window_sec": { "type": "integer", "description": "Quota window override for action=resume." },
                    "max_resumes": { "type": "integer", "description": "Max resumes override for action=resume." },
                    "collab_dir": { "type": "string", "description": "Where work runs live (inside working directory)." }
                },
                "required": []
            }
        }
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(id: i64, method: &str, params: Value) -> Value {
        json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
    }

    #[test]
    fn a_state_is_no_failed_call() {
        let r = |code, out: &str| CliResult {
            stdout: out.into(),
            stderr: String::new(),
            code: Some(code),
            timed_out: false,
        };
        let none = json!({});
        assert!(is_state(
            "c3_status",
            &none,
            &r(1, "detached x: done, exit 1")
        ));
        assert!(is_state("c3_status", &none, &r(2, "detached x: running")));
        assert!(!is_state("c3_status", &none, &r(1, "")), "a refusal");
        assert!(is_state(
            "c3_work",
            &json!({"action": "status"}),
            &r(2, "{}")
        ));
        assert!(!is_state("c3_work", &none, &r(1, "failed")));
        let dry = json!({"dry_run": true});
        let plan = format!("Panel ab{PANEL_DRY}\nx");
        assert!(is_state("c3_panel", &dry, &r(5, &plan)));
        assert!(!is_state("c3_panel", &dry, &r(4, "usage")));
        let mut late = r(2, "x");
        late.timed_out = true;
        assert!(!is_state("c3_status", &none, &late));
    }

    #[test]
    fn a_dry_run_gives_the_plan_and_names_the_file_of_the_prompts() {
        let long = "p".repeat(200_000);
        let panel = format!(
            "Panel 1a2b{PANEL_DRY}\n  seat 1\n\n=== panel 1a2b member 1 of 1: x ===\n{long}\nPanel 1a2b: 1 of 1 planned\nevery seat of this plan would run"
        );
        let single = format!("engine      : codex\nprompt (stdin, 9 bytes):\n{long}");
        for (all, end) in [
            (panel, "every seat of this plan would run"),
            (single, "codex"),
        ] {
            let mut r = CliResult {
                stdout: all.clone(),
                stderr: String::new(),
                code: Some(0),
                timed_out: false,
            };
            plan_only(&mut r);
            let (plan, path) = r.stdout.split_once("\nthe prompts are in ").unwrap();
            assert!(plan.len() < 300 && plan.ends_with(end), "{plan}");
            assert_eq!(std::fs::read_to_string(path).unwrap(), all);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::metadata(path).unwrap().permissions().mode();
                assert_eq!(mode & 0o777, 0o600);
            }
            std::fs::remove_file(path).unwrap();
        }
        assert!(plan_of("codex-consult: refused").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_pipe_somebody_keeps_open_does_not_hold_the_answer() {
        let mut child = Command::new("sh")
            .args(["-c", "echo said; sleep 20 &"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let pipe = Drain::of(child.stdout.take().unwrap());
        child.wait().unwrap();
        let start = Instant::now();
        let (text, open) = pipe.take(start + Duration::from_secs(1));
        assert_eq!((text.as_str(), open), ("said\n", true));
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn nothing_is_kept_of_a_pipe_after_the_answer() {
        struct Endless(std::sync::Arc<std::sync::atomic::AtomicUsize>);
        impl Read for Endless {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                std::thread::sleep(Duration::from_millis(5));
                let n = self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(if n < 400 { buf.len() } else { 0 })
            }
        }
        let reads = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = || reads.load(std::sync::atomic::Ordering::SeqCst);
        let pipe = Drain::of(Endless(reads.clone()));
        let kept = pipe.read.clone();
        let (text, open) = pipe.take(Instant::now() + Duration::from_millis(100));
        assert!(open && !text.is_empty());
        let then = count();
        while count() < then + 3 {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(kept.lock().unwrap().is_none(), "still read, not kept");
    }

    #[test]
    fn initialize_answers_a_revision_it_speaks_and_declares_tools() {
        let reply = handle_message(&req(
            1,
            "initialize",
            json!({ "protocolVersion": "2025-03-26" }),
        ))
        .unwrap();
        assert_eq!(reply["jsonrpc"], "2.0");
        assert_eq!(reply["id"], 1);
        assert_eq!(reply["result"]["protocolVersion"], "2025-03-26");
        assert!(reply["result"]["capabilities"]["tools"].is_object());
        assert_eq!(reply["result"]["serverInfo"]["name"], "c3");
    }

    #[test]
    fn initialize_answers_its_latest_to_every_other_revision() {
        assert_eq!(PROTOCOL_VERSIONS.last(), Some(&LATEST_PROTOCOL_VERSION));
        for asked in [
            json!({}),
            json!({ "protocolVersion": "2025-11-25" }),
            json!({ "protocolVersion": "2026-07-28" }),
            json!({ "protocolVersion": "nonsense" }),
        ] {
            let reply = handle_message(&req(1, "initialize", asked.clone())).unwrap();
            assert_eq!(
                reply["result"]["protocolVersion"], LATEST_PROTOCOL_VERSION,
                "{asked}"
            );
        }
        for spoken in PROTOCOL_VERSIONS {
            let asked = json!({ "protocolVersion": spoken });
            let reply = handle_message(&req(1, "initialize", asked)).unwrap();
            assert_eq!(reply["result"]["protocolVersion"], *spoken);
        }
    }

    #[test]
    fn initialize_sends_short_instructions_and_a_child_its_own() {
        let ask = |child| {
            handle_message_with_child(&req(1, "initialize", json!({})), child).unwrap()["result"]
                ["instructions"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let own = ask(None);
        assert!(
            own.contains("c3_roster") && own.chars().count() < 500,
            "{own}"
        );
        for word in own.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            if word.starts_with("c3_") {
                assert!(
                    tool_defs()
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|t| t["name"] == word),
                    "{word} is no tool"
                );
            }
        }
        assert!(ask(Some(ChildContext::Marked)).contains("reading tools only"));
    }

    // Revision 2025-03-26: a client may send a batch. Notifications in it take no reply, and a
    // batch of nothing else is answered with nothing.
    #[test]
    fn a_batch_is_answered_with_the_array_of_its_replies() {
        let note = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        let batch = json!([req(1, "ping", json!({})), note, req(2, "nope", json!({}))]);
        let reply = handle_line(&batch.to_string()).unwrap();
        let ids: Vec<&Value> = reply.as_array().unwrap().iter().map(|r| &r["id"]).collect();
        assert_eq!(ids, [&json!(1), &json!(2)]);
        assert_eq!(handle_line(&json!([note]).to_string()), None);
        assert_eq!(handle_line("[]").unwrap()["error"]["code"], -32600);
    }

    #[test]
    fn c3_roster_builds_its_argv_and_no_value_becomes_an_option() {
        let argv = |a: Value| build_argv("c3_roster", &a).map(|(v, _)| v.join(" "));
        assert_eq!(
            argv(json!({ "action": "on", "item": "p", "why": "w" })).unwrap_err(),
            "'why' goes with action off"
        );
        assert_eq!(argv(json!({})).unwrap(), "roster");
        assert_eq!(
            argv(json!({ "lab": "--json", "json": true })).unwrap(),
            "roster --json -- --json"
        );
        assert_eq!(
            argv(json!({ "action": "off", "plan": "p", "why": "--x" })).unwrap(),
            "roster off --plan=p --why=--x"
        );
        assert_eq!(
            argv(json!({ "action": "on", "item": "-p" })).unwrap(),
            "roster on -- -p"
        );
        for bad in [
            json!({ "action": "off", "item": "p" }),
            json!({ "action": "add", "item": "p" }),
            json!({ "plan": "p" }),
            json!({ "lab": "off" }),
            json!({ "lab": "session" }),
            json!({ "names": ["#1"] }),
            json!({ "action": "session_only" }),
            json!({ "action": "session_only", "names": [] }),
            json!({ "action": "session_only", "names": ["#1"], "role": "worker" }),
            json!({ "action": "session_role", "names": ["#1"] }),
            json!({ "action": "session_role", "names": ["#1"], "role": "boss" }),
            json!({ "action": "session_clear", "names": ["#1"] }),
            json!({ "action": "session_show", "project": true }),
            json!({ "project": true }),
        ] {
            assert!(argv(bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn c3_roster_sets_and_shows_the_sessions_roster() {
        let argv = |a: Value| build_argv("c3_roster", &a).map(|(v, _)| v.join(" "));
        for (args, want) in [
            (
                json!({ "action": "session_only", "names": ["#1", "a :: b"] }),
                "roster session only -- #1 a :: b",
            ),
            (
                json!({ "action": "session_also", "names": ["--json"] }),
                "roster session also -- --json",
            ),
            (
                json!({ "action": "session_role", "role": "worker", "names": ["w"] }),
                "roster session role worker -- w",
            ),
            (
                json!({ "action": "session_role", "role": "worker", "names": ["w"], "project": true }),
                "roster session role --project worker -- w",
            ),
            (
                json!({ "action": "session_only", "names": ["w"], "project": true }),
                "roster session only --project -- w",
            ),
            (
                json!({ "action": "session_show", "json": true }),
                "roster session show --json",
            ),
            (json!({ "action": "session_clear" }), "roster session clear"),
            (
                json!({ "action": "session_clear", "project": true }),
                "roster session clear --project",
            ),
        ] {
            assert_eq!(argv(args).unwrap(), want);
        }
        for action in [
            "session_only",
            "session_also",
            "session_role",
            "session_clear",
        ] {
            let args = json!({ "action": action, "names": ["#1"], "role": "worker" });
            assert!(child_tool_argv("c3_roster", &args).is_err(), "{action}");
            let why = call_tool_with_child("c3_roster", &args, Some(ChildContext::Marked));
            assert_eq!(
                why.unwrap_err(),
                format!(
                    "c3_roster with action {action} is refused inside a C3 child (C3_CHILD is set)"
                )
            );
        }
        assert_eq!(
            child_tool_argv("c3_roster", &json!({ "action": "session_show" })).unwrap(),
            ["roster", "session", "show"]
        );
    }

    #[test]
    fn a_child_views_the_roster_and_switches_nothing() {
        for action in ["off", "on", "anything"] {
            let args = json!({ "action": action, "item": "p", "why": "w" });
            assert!(child_tool_argv("c3_roster", &args).is_err(), "{action}");
            let reply = handle_message_with_child(
                &req(
                    2,
                    "tools/call",
                    json!({ "name": "c3_roster", "arguments": args }),
                ),
                Some(ChildContext::Marked),
            )
            .unwrap();
            assert_eq!(reply["result"]["isError"], true);
            assert_eq!(
                reply["result"]["content"][0]["text"],
                "c3_roster with action off or on is refused inside a C3 child (C3_CHILD is set)"
            );
        }
        assert_eq!(
            child_tool_argv("c3_roster", &json!({})).unwrap(),
            ["roster"]
        );
    }

    #[test]
    fn ping_returns_empty_result() {
        let reply = handle_message(&req(7, "ping", json!({}))).unwrap();
        assert_eq!(reply["id"], 7);
        assert!(reply["result"].is_object());
    }

    #[test]
    fn tools_list_names_every_tool() {
        let reply = handle_message(&req(2, "tools/list", json!({}))).unwrap();
        let tools = reply["result"]["tools"].as_array().unwrap();
        let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        for expected in [
            "c3_providers",
            "c3_roster",
            "c3_consult",
            "c3_panel",
            "c3_status",
            "c3_router_explain",
            "c3_router_replay",
            "c3_findings_list",
            "c3_findings_stats",
            "c3_findings_status",
            "c3_rate",
            "c3_scoreboard",
            "c3_pack",
            "c3_explain",
            "c3_snapshot",
            "c3_telemetry_status",
            "c3_index_stats",
            "c3_index_query",
            "c3_finish_task",
            "c3_fail_task",
            "c3_manifest_edit",
            "c3_work",
        ] {
            assert!(names.contains(&expected), "missing tool {expected}");
        }
        // Every tool carries a description and an object input schema.
        for t in tools {
            assert!(t["description"]
                .as_str()
                .map(|s| !s.is_empty())
                .unwrap_or(false));
            assert_eq!(t["inputSchema"]["type"], "object");
        }
    }

    /// (own-changes) Saying that the changes a tampered run saw are your own belongs to the command
    /// line: the schema has no field for it, and an argument of that name is not passed on.
    #[test]
    fn c3_work_never_offers_own_changes() {
        let reply = handle_message(&req(2, "tools/list", json!({}))).unwrap();
        let tools = reply["result"]["tools"].as_array().unwrap();
        let work = tools.iter().find(|t| t["name"] == "c3_work").unwrap();
        let props = work["inputSchema"]["properties"].as_object().unwrap();
        assert!(props.keys().all(|k| !k.contains("own")), "{props:?}");
        let schema = work.to_string();
        assert!(!schema.contains("own_changes") && !schema.contains("own-changes"));
        let (argv, _) = build_argv(
            "c3_work",
            &json!({ "action": "apply", "task": "t", "id": "01", "own_changes": "0123456789ab" }),
        )
        .unwrap();
        assert!(argv.contains(&"--apply".to_string()), "{argv:?}");
        assert!(
            argv.iter()
                .all(|a| !a.contains("own") && a != "0123456789ab"),
            "{argv:?}"
        );
    }

    #[test]
    fn unknown_method_is_method_not_found() {
        let reply = handle_message(&req(3, "does/not/exist", json!({}))).unwrap();
        assert_eq!(reply["error"]["code"], -32601);
        assert_eq!(reply["id"], 3);
    }

    #[test]
    fn notifications_get_no_reply() {
        let note = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        assert!(handle_message(&note).is_none());
    }

    #[test]
    fn parse_error_frame_on_bad_json() {
        let input = b"not json at all\n" as &[u8];
        let mut out: Vec<u8> = Vec::new();
        serve(std::io::BufReader::new(input), &mut out).unwrap();
        let line = String::from_utf8(out).unwrap();
        let v: Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(v["error"]["code"], -32700);
        assert!(v["id"].is_null());
    }

    #[test]
    fn serve_answers_a_script_of_messages() {
        let mut input = String::new();
        input.push_str(
            &req(1, "initialize", json!({ "protocolVersion": "2025-06-18" })).to_string(),
        );
        input.push('\n');
        input.push_str(
            &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string(),
        );
        input.push('\n');
        input.push_str(&req(2, "tools/list", json!({})).to_string());
        input.push('\n');
        let mut out: Vec<u8> = Vec::new();
        serve(std::io::BufReader::new(input.as_bytes()), &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        // Two responses: initialize + tools/list. The notification produced none.
        assert_eq!(lines.len(), 2, "got: {text}");
        let init: Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(init["id"], 1);
        let list: Value = serde_json::from_str(lines[1]).unwrap();
        assert_eq!(list["id"], 2);
        assert!(list["result"]["tools"].is_array());
    }

    #[test]
    fn build_argv_maps_flags() {
        let (argv, _t) = build_argv(
            "c3_providers",
            &json!({ "short": true, "no_network": true }),
        )
        .unwrap();
        assert_eq!(argv[0], "providers");
        assert!(argv.contains(&"--short".to_string()));
        assert!(argv.contains(&"--no-network".to_string()));
    }

    // (0.2.5 R8, F51-5 / F53-7) c3_consult and c3_panel pass `diff_untracked` on as
    // `--diff-untracked` (without it a one-revision diff carries the tracked changes only); the
    // panel takes `diff` too, refused like the consult's when it is not a revision.
    #[test]
    fn consult_and_panel_pass_diff_untracked() {
        let base = json!({ "task": "t", "purpose": "checkpoint", "brief": "b.md", "prompt": "p",
            "reply_name": "r", "diff": "HEAD" });
        let (argv, _t) = build_argv("c3_consult", &base).unwrap();
        assert!(argv.contains(&"--diff".to_string()));
        assert!(!argv.contains(&"--diff-untracked".to_string()), "{argv:?}");
        let mut asked = base.clone();
        asked["diff_untracked"] = json!(true);
        let (argv, _t) = build_argv("c3_consult", &asked).unwrap();
        assert!(argv.contains(&"--diff-untracked".to_string()), "{argv:?}");
        let (argv, _t) = build_argv(
            "c3_panel",
            &json!({ "task": "t", "brief": "b.md", "diff": "HEAD", "diff_untracked": true }),
        )
        .unwrap();
        let at = argv.iter().position(|a| a == "--diff").unwrap();
        assert_eq!(argv[at + 1], "HEAD");
        assert!(argv.contains(&"--diff-untracked".to_string()), "{argv:?}");
        let err = build_argv(
            "c3_panel",
            &json!({ "task": "t", "brief": "b.md", "diff": "-c" }),
        )
        .unwrap_err();
        assert!(err.starts_with("-Diff '"), "{err}");
    }

    #[test]
    fn build_argv_rejects_path_escape() {
        let err = build_argv(
            "c3_pack",
            &json!({ "brief": "../evil.md", "out": "pack.md" }),
        )
        .unwrap_err();
        assert!(err.contains("refused"), "got: {err}");
    }

    #[test]
    fn build_argv_requires_consult_fields() {
        let err = build_argv("c3_consult", &json!({ "task": "t" })).unwrap_err();
        assert!(
            err.contains("purpose") || err.contains("required"),
            "got: {err}"
        );
    }

    #[test]
    fn explain_always_confirms() {
        let (argv, _t) = build_argv("c3_explain", &json!({ "claim": "x" })).unwrap();
        assert!(argv.contains(&"--yes".to_string()));
    }

    #[test]
    fn unknown_tool_errors() {
        assert!(build_argv("c3_nope", &json!({})).is_err());
    }

    #[test]
    fn index_stats_always_requests_json() {
        let (argv, _t) = build_argv("c3_index_stats", &json!({})).unwrap();
        assert_eq!(argv[0], "index");
        assert_eq!(argv[1], "stats");
        assert!(argv.contains(&"--json".to_string()));
    }

    #[test]
    fn index_query_maps_flags() {
        let (argv, _t) = build_argv(
            "c3_index_query",
            &json!({ "query": "consult flow", "budget": 500, "json": true }),
        )
        .unwrap();
        assert_eq!(argv[0], "index");
        assert_eq!(argv[1], "query");
        assert_eq!(argv[2], "consult flow");
        assert!(argv.contains(&"--budget".to_string()));
        assert!(argv.contains(&"500".to_string()));
        assert!(argv.contains(&"--json".to_string()));
    }

    #[test]
    fn index_query_requires_query() {
        let err = build_argv("c3_index_query", &json!({})).unwrap_err();
        assert!(err.contains("query"), "got: {err}");
    }

    #[test]
    fn index_conn_rejects_path_escape() {
        let err = build_argv(
            "c3_index_query",
            &json!({ "query": "x", "conn": "surrealkv:../evil" }),
        )
        .unwrap_err();
        assert!(err.contains("refused"), "got: {err}");
    }

    // ------------------------------------------------------------------
    // c3_panel / c3_status / c3_router_explain / c3_router_replay
    // ------------------------------------------------------------------

    #[test]
    fn panel_dry_run_builds_expected_argv() {
        let (argv, _t) = build_argv(
            "c3_panel",
            &json!({
                "task": "wave27",
                "brief": "brief.md",
                "purpose": "diff-review",
                "size": 4,
                "order": "roster",
                "require": ["#1", "openai::gpt-6"],
                "topics": ["consult-flow"],
                "dry_run": true,
            }),
        )
        .unwrap();
        assert_eq!(
            argv,
            vec![
                "consult",
                "--task",
                "wave27",
                "--brief",
                "brief.md",
                "--panel",
                "--purpose",
                "diff-review",
                "--panel-size",
                "4",
                "--panel-order",
                "roster",
                "--require",
                "#1",
                "--require",
                "openai::gpt-6",
                "--topic",
                "consult-flow",
                "--dry-run",
            ]
        );
    }

    #[test]
    fn panel_detach_defaults_to_true() {
        let (argv, _t) =
            build_argv("c3_panel", &json!({ "task": "t", "brief": "brief.md" })).unwrap();
        assert!(argv.contains(&"--detach".to_string()));
        assert!(!argv.contains(&"--dry-run".to_string()));
    }

    #[test]
    fn panel_detach_false_is_honoured() {
        let (argv, _t) = build_argv(
            "c3_panel",
            &json!({ "task": "t", "brief": "brief.md", "detach": false }),
        )
        .unwrap();
        assert!(!argv.contains(&"--detach".to_string()));
    }

    #[test]
    fn panel_dry_run_never_carries_detach() {
        let (argv, _t) = build_argv(
            "c3_panel",
            &json!({ "task": "t", "brief": "brief.md", "dry_run": true, "detach": true }),
        )
        .unwrap();
        assert!(argv.contains(&"--dry-run".to_string()));
        assert!(!argv.contains(&"--detach".to_string()));
    }

    #[test]
    fn panel_rejects_brief_path_escape() {
        let err =
            build_argv("c3_panel", &json!({ "task": "t", "brief": "../evil.md" })).unwrap_err();
        assert!(err.contains("refused"), "got: {err}");
    }

    #[test]
    fn panel_rejects_artifact_path_escape() {
        let err = build_argv(
            "c3_panel",
            &json!({ "task": "t", "brief": "brief.md", "artifacts": ["../evil.md"] }),
        )
        .unwrap_err();
        assert!(err.contains("refused"), "got: {err}");
    }

    #[test]
    fn panel_rejects_require_starting_with_dash() {
        let err = build_argv(
            "c3_panel",
            &json!({ "task": "t", "brief": "brief.md", "require": ["-x"] }),
        )
        .unwrap_err();
        assert!(err.contains("start"), "got: {err}");
    }

    #[test]
    fn panel_rejects_too_many_require_values() {
        let items: Vec<String> = (0..9).map(|i| format!("r{i}")).collect();
        let err = build_argv(
            "c3_panel",
            &json!({ "task": "t", "brief": "brief.md", "require": items }),
        )
        .unwrap_err();
        assert!(err.contains("at most 8"), "got: {err}");
    }

    #[test]
    fn panel_rejects_size_out_of_range() {
        for bad in [0, 17] {
            let err = build_argv(
                "c3_panel",
                &json!({ "task": "t", "brief": "brief.md", "size": bad }),
            )
            .unwrap_err();
            assert!(err.contains("between"), "got: {err}");
        }
    }

    #[test]
    fn panel_rejects_non_slug_task() {
        let err = build_argv(
            "c3_panel",
            &json!({ "task": "not a slug", "brief": "brief.md" }),
        )
        .unwrap_err();
        assert!(err.contains("slug"), "got: {err}");
    }

    #[test]
    fn panel_rejects_bad_order() {
        let err = build_argv(
            "c3_panel",
            &json!({ "task": "t", "brief": "brief.md", "order": "sideways" }),
        )
        .unwrap_err();
        assert!(err.contains("one of"), "got: {err}");
    }

    #[test]
    fn status_builds_expected_argv() {
        let (argv, _t) = build_argv("c3_status", &json!({ "task": "wave27" })).unwrap();
        assert_eq!(argv, vec!["consult", "--task", "wave27", "--status"]);
    }

    #[test]
    fn status_wait_builds_expected_argv_with_default_timeout() {
        let (argv, _t) = build_argv(
            "c3_status",
            &json!({ "task": "t", "wait": true, "id": "abcd" }),
        )
        .unwrap();
        assert_eq!(
            argv,
            vec![
                "consult",
                "--task",
                "t",
                "--wait",
                "--id",
                "abcd",
                "--wait-timeout-sec",
                "300"
            ]
        );
    }

    #[test]
    fn status_rejects_wait_timeout_out_of_range() {
        let err = build_argv(
            "c3_status",
            &json!({ "task": "t", "wait": true, "wait_timeout_sec": 7001 }),
        )
        .unwrap_err();
        assert!(err.contains("between"), "got: {err}");
    }

    /// A wait of `c3_work` ends before the server would cut the call: bounded like `c3_status`, and
    /// never without a limit.
    #[test]
    fn work_wait_is_bounded_below_the_servers_own_limit() {
        assert!(Duration::from_secs(MAX_WAIT_SEC as u64) < CONSULT_TIMEOUT);
        let (argv, _t) = build_argv("c3_work", &json!({ "action": "wait", "task": "t" })).unwrap();
        assert_eq!(
            argv,
            vec![
                "work",
                "--task",
                "t",
                "--wait",
                "--wait-timeout-sec",
                "7000"
            ]
        );
        let err = build_argv(
            "c3_work",
            &json!({ "action": "wait", "task": "t", "wait_timeout_sec": 7001 }),
        )
        .unwrap_err();
        assert!(err.contains("between"), "got: {err}");
    }

    /// `arena` is the old name of `record`.
    #[test]
    fn work_record_answers_to_its_old_name() {
        for action in ["record", "arena"] {
            let (argv, _t) = build_argv("c3_work", &json!({ "action": action })).unwrap();
            assert_eq!(argv, vec!["work", "--record", "--json"], "{action}");
        }
    }

    #[test]
    fn router_explain_builds_expected_argv() {
        let (argv, _t) = build_argv(
            "c3_router_explain",
            &json!({ "purpose": "framing", "topic": ["consult-flow"] }),
        )
        .unwrap();
        assert_eq!(
            argv,
            vec![
                "router",
                "explain",
                "--purpose",
                "framing",
                "--topic",
                "consult-flow"
            ]
        );
    }

    #[test]
    fn router_explain_rejects_bad_purpose() {
        let err = build_argv("c3_router_explain", &json!({ "purpose": "nope" })).unwrap_err();
        assert!(err.contains("one of"), "got: {err}");
    }

    #[test]
    fn router_replay_builds_expected_argv() {
        let (argv, _t) =
            build_argv("c3_router_replay", &json!({ "task": "wave27", "nn": 3 })).unwrap();
        assert_eq!(
            argv,
            vec!["router", "replay", "--task", "wave27", "--nn", "3"]
        );
    }

    // ------------------------------------------------------------------
    // F03-1: symlink/junction path containment
    // ------------------------------------------------------------------

    fn scratch_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "c3-mcp-contain-{tag}-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(windows)]
    fn make_link(link: &Path, target: &Path) -> bool {
        std::process::Command::new("cmd")
            .arg("/c")
            .arg("mklink")
            .arg("/J")
            .arg(link)
            .arg(target)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    #[cfg(not(windows))]
    fn make_link(link: &Path, target: &Path) -> bool {
        std::os::unix::fs::symlink(target, link).is_ok()
    }

    #[test]
    fn check_contained_follows_symlink_targets() {
        let base = scratch_dir("base");
        let outside = scratch_dir("outside");
        let link = base.join("inside-link");

        if !make_link(&link, &outside) {
            eprintln!(
                "skipping check_contained_follows_symlink_targets: could not create a \
                 junction/symlink (needs Developer Mode or admin on this Windows host)"
            );
            let _ = std::fs::remove_dir_all(&base);
            let _ = std::fs::remove_dir_all(&outside);
            return;
        }

        // A path lexically inside `base` but through the link resolves outside it, so
        // both an existing and a not-yet-created target must be refused.
        let err = check_contained(&base, "inside-link").unwrap_err();
        assert!(err.contains("refused"), "got: {err}");
        let err = check_contained(&base, "inside-link/pack.md").unwrap_err();
        assert!(err.contains("refused"), "got: {err}");

        // A plain in-base path is still accepted.
        assert!(check_contained(&base, "plain.md").is_ok());

        let _ = std::fs::remove_dir_all(&link);
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn finish_task_builds_finish_argv() {
        let (argv, _t) = build_argv(
            "c3_finish_task",
            &json!({ "status": "done", "message": "feat: x" }),
        )
        .unwrap();
        assert_eq!(argv[0], "finish");
        assert!(argv
            .windows(2)
            .any(|w| w[0] == "--message" && w[1] == "feat: x"));
        assert!(argv
            .windows(2)
            .any(|w| w[0] == "--status" && w[1] == "done"));
        // (0.2.5, S1) no snapshot unless asked
        assert!(!argv.iter().any(|a| a == "--snapshot"), "{argv:?}");
        let (argv, _t) = build_argv(
            "c3_finish_task",
            &json!({ "status": "done", "message": "feat: x", "snapshot": true }),
        )
        .unwrap();
        assert!(argv.iter().any(|a| a == "--snapshot"), "{argv:?}");
        let (argv, _t) =
            build_argv("c3_fail_task", &json!({ "status": "b", "snapshot": true })).unwrap();
        assert!(argv.iter().any(|a| a == "--snapshot"), "{argv:?}");
    }

    // (0.2.5) `allow_secret` maps to one `--allow-secret <path>` per entry; a path that leaves the
    // working directory, or a value that is not an array of strings, is refused.
    #[test]
    fn finish_task_passes_allow_secret_paths() {
        let (argv, _t) = build_argv(
            "c3_finish_task",
            &json!({ "status": "done", "message": "m",
                "allow_secret": ["crates/a.rs", "tests/fixtures/key.txt"] }),
        )
        .unwrap();
        let pairs: Vec<&str> = argv
            .windows(2)
            .filter(|w| w[0] == "--allow-secret")
            .map(|w| w[1].as_str())
            .collect();
        assert_eq!(pairs, vec!["crates/a.rs", "tests/fixtures/key.txt"]);
        let (argv, _t) = build_argv(
            "c3_finish_task",
            &json!({ "status": "done", "message": "m" }),
        )
        .unwrap();
        assert!(!argv.iter().any(|a| a == "--allow-secret"), "{argv:?}");
        assert!(!argv.iter().any(|a| a == "--skip-checks"), "{argv:?}");
        let (argv, _t) = build_argv(
            "c3_finish_task",
            &json!({ "status": "done", "message": "m", "skip_checks": true }),
        )
        .unwrap();
        assert!(argv.iter().any(|a| a == "--skip-checks"), "{argv:?}");
        for bad in [
            json!(["../outside.rs"]),
            json!([if cfg!(windows) { "C:\\x.rs" } else { "/x.rs" }]),
            json!("crates/a.rs"),
            json!(["ok.rs", 3]),
        ] {
            assert!(
                build_argv(
                    "c3_finish_task",
                    &json!({ "status": "done", "message": "m", "allow_secret": bad }),
                )
                .is_err(),
                "{bad} was accepted"
            );
        }
    }

    // (0.3.1) what is staged beyond the tracked files is named by the caller
    #[test]
    fn finish_task_passes_the_untracked_choice() {
        let argv = |extra: Value| {
            let mut a = json!({ "status": "done", "message": "m" });
            a.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            build_argv("c3_finish_task", &a).map(|(argv, _)| argv)
        };
        let plain = argv(json!({})).unwrap();
        for flag in ["--add", "--include-untracked", "--staged-only"] {
            assert!(!plain.iter().any(|a| a == flag), "{plain:?}");
        }
        let named = argv(json!({ "add": ["src/new.rs", "b.txt"] })).unwrap();
        let paths: Vec<&str> = named
            .windows(2)
            .filter(|w| w[0] == "--add")
            .map(|w| w[1].as_str())
            .collect();
        assert_eq!(paths, ["src/new.rs", "b.txt"]);
        let all = argv(json!({ "include_untracked": true })).unwrap();
        assert!(all.iter().any(|a| a == "--include-untracked"), "{all:?}");
        let index = argv(json!({ "staged_only": true })).unwrap();
        assert!(index.iter().any(|a| a == "--staged-only"), "{index:?}");
        assert!(argv(json!({ "add": ["../outside.rs"] })).is_err());
        assert!(argv(json!({ "add": "src/new.rs" })).is_err());
    }

    #[test]
    fn finish_task_requires_status_and_message() {
        assert!(build_argv("c3_finish_task", &json!({ "status": "done" })).is_err());
        assert!(build_argv("c3_finish_task", &json!({ "message": "m" })).is_err());
    }

    #[test]
    fn fail_task_builds_fail_argv() {
        let (argv, _t) = build_argv("c3_fail_task", &json!({ "status": "blocked" })).unwrap();
        assert_eq!(argv[0], "fail");
        assert!(argv
            .windows(2)
            .any(|w| w[0] == "--status" && w[1] == "blocked"));
    }

    #[test]
    fn manifest_edit_maps_eck_argument_names() {
        let (argv, _t) = build_argv(
            "c3_manifest_edit",
            &json!({
                "file": "ROADMAP.md",
                "action": "append_to_section",
                "content": "- new item",
                "section_header": "## Backlog"
            }),
        )
        .unwrap();
        assert_eq!(argv[0], "manifest");
        assert!(argv
            .windows(2)
            .any(|w| w[0] == "--file" && w[1] == "ROADMAP.md"));
        assert!(argv
            .windows(2)
            .any(|w| w[0] == "--action" && w[1] == "append_to_section"));
        assert!(argv
            .windows(2)
            .any(|w| w[0] == "--content" && w[1] == "- new item"));
        assert!(argv
            .windows(2)
            .any(|w| w[0] == "--section" && w[1] == "## Backlog"));
    }

    #[test]
    fn manifest_edit_maps_target_text_to_target() {
        let (argv, _t) = build_argv(
            "c3_manifest_edit",
            &json!({
                "file": "CONTEXT.md",
                "action": "replace_text",
                "content": "new",
                "target_text": "old"
            }),
        )
        .unwrap();
        assert!(argv.windows(2).any(|w| w[0] == "--target" && w[1] == "old"));
    }

    #[test]
    fn inside_c3_child_lists_only_readonly_tools_and_refuses_others() {
        let marked = Some(ChildContext::Marked);
        let list = handle_message_with_child(&req(1, "tools/list", json!({})), marked).unwrap();
        let tools = list["result"]["tools"].as_array().unwrap();
        let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names, CHILD_READ_ONLY_TOOLS);

        for refused_tool in [
            "c3_consult",
            "c3_panel",
            "c3_findings_status",
            "c3_rate",
            "c3_pack",
            "c3_explain",
            "c3_snapshot",
            "c3_finish_task",
            "c3_fail_task",
            "c3_manifest_edit",
            "c3_unknown",
        ] {
            let reply = handle_message_with_child(
                &req(
                    2,
                    "tools/call",
                    json!({ "name": refused_tool, "arguments": {} }),
                ),
                marked,
            )
            .unwrap();
            assert_eq!(reply["result"]["isError"], true, "{refused_tool}: {reply}");
            assert_eq!(
                reply["result"]["content"][0]["text"],
                "refused inside a C3 child (C3_CHILD is set)",
                "{refused_tool}: {reply}"
            );
        }

        // c3_status with wait=true is refused inside a C3 child.
        let wait_reply = handle_message_with_child(
            &req(
                3,
                "tools/call",
                json!({ "name": "c3_status", "arguments": { "task": "t", "wait": true } }),
            ),
            marked,
        )
        .unwrap();
        assert_eq!(wait_reply["result"]["isError"], true);
        assert_eq!(
            wait_reply["result"]["content"][0]["text"],
            "c3_status with wait=true is refused inside a C3 child (C3_CHILD is set)"
        );
    }

    // (0.2.16, W1-1) The reduced tool set does not depend on the environment alone: a server whose
    // working directory lies in a throwaway reviewer worktree (or below it) is a child too - and
    // names that reason - while a worktree the operator made by hand, and no mark, is not.
    #[test]
    fn a_server_in_a_throwaway_worktree_is_a_child_without_the_mark() {
        let base = std::env::temp_dir().join(format!(
            "c3-mcp-wt-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let wt = base.join("c3-kimi-wt-00000000000000000000000000000000");
        let hand = base.join("x");
        for d in [&wt, &hand] {
            std::fs::create_dir_all(d.join("sub")).unwrap();
            std::fs::write(d.join(".git"), "gitdir: elsewhere\n").unwrap();
        }
        assert_eq!(child_context_from(false, Some(&hand)), None);
        assert_eq!(child_context_from(false, Some(&hand.join("sub"))), None);
        assert_eq!(child_context_from(false, None), None);
        assert_eq!(
            child_context_from(true, Some(&hand)),
            Some(ChildContext::Marked)
        );
        for cwd in [wt.clone(), wt.join("sub")] {
            assert_eq!(
                child_context_from(false, Some(&cwd)),
                Some(ChildContext::ThrowawayWorktree),
                "{}",
                cwd.display()
            );
        }

        let ctx = Some(ChildContext::ThrowawayWorktree);
        let list = handle_message_with_child(&req(1, "tools/list", json!({})), ctx).unwrap();
        let names: Vec<&str> = list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, CHILD_READ_ONLY_TOOLS);
        for refused_tool in [
            "c3_panel",
            "c3_consult",
            "c3_finish_task",
            "c3_manifest_edit",
            "c3_work",
        ] {
            let reply = handle_message_with_child(
                &req(
                    2,
                    "tools/call",
                    json!({ "name": refused_tool, "arguments": {} }),
                ),
                ctx,
            )
            .unwrap();
            assert_eq!(reply["result"]["isError"], true, "{refused_tool}: {reply}");
            assert_eq!(
                reply["result"]["content"][0]["text"],
                "refused inside a C3 child (the working directory is inside a throwaway reviewer worktree)",
                "{refused_tool}: {reply}"
            );
        }
        // outside a child every tool is listed
        let list = handle_message_with_child(&req(3, "tools/list", json!({})), None).unwrap();
        assert!(list["result"]["tools"].as_array().unwrap().len() > CHILD_READ_ONLY_TOOLS.len());

        // c3-work-wt-<32hex> is ALSO recognized as ThrowawayWorktree (worker child cannot call c3_work)
        let worker_wt = base.join(format!("c3-work-wt-{}", "1".repeat(32)));
        std::fs::create_dir_all(worker_wt.join("sub")).unwrap();
        std::fs::write(worker_wt.join(".git"), "gitdir: elsewhere\n").unwrap();
        assert_eq!(
            child_context_from(false, Some(&worker_wt)),
            Some(ChildContext::ThrowawayWorktree)
        );
        let reply = handle_message_with_child(
            &req(
                4,
                "tools/call",
                json!({ "name": "c3_work", "arguments": { "task": "t", "action": "status" } }),
            ),
            Some(ChildContext::ThrowawayWorktree),
        )
        .unwrap();
        assert_eq!(reply["result"]["isError"], true);

        // c3_work builds CLI flags safely and rejects invalid discard reasons / path escapes
        let (argv, _t) = build_argv(
            "c3_work",
            &json!({
                "task": "w1",
                "action": "run",
                "brief": "b.md",
                "provider": "ZAI-claude",
                "isolate": true,
                "check": "cargo test",
                "max_self_fix": 2,
                "detach": true
            }),
        )
        .unwrap();
        assert!(argv.contains(&"--isolate".to_string()));
        assert!(argv.contains(&"--check".to_string()));
        assert!(argv.contains(&"--max-self-fix".to_string()));
        assert!(argv.contains(&"--detach".to_string()));
        assert!(build_argv(
            "c3_work",
            &json!({ "task": "w1", "action": "discard", "discard_reason": "invalid" })
        )
        .is_err());
        let mark = json!({ "task": "w1", "action": "mark", "id": "01", "mark": "corrected", "reason": "a test was missing" });
        let (m_argv, _) = build_argv("c3_work", &mark).unwrap();
        assert!(m_argv.windows(2).any(|w| w == ["--mark", "corrected"]));
        assert!(m_argv
            .windows(2)
            .any(|w| w == ["--reason", "a test was missing"]));
        assert!(m_argv.windows(2).any(|w| w == ["--id", "01"]));
        for (key, value) in [("mark", "great"), ("reason", ""), ("id", "")] {
            let mut bad = mark.clone();
            bad[key] = value.into();
            assert!(build_argv("c3_work", &bad).is_err(), "{key}");
        }
        assert!(build_argv(
            "c3_work",
            &json!({ "task": "w1", "action": "run", "brief": "../escape.md", "provider": "p" })
        )
        .is_err());
        let (f_argv, _) = build_argv(
            "c3_findings_status",
            &json!({ "task": "w1", "id": "F01-1", "status": "verified", "evidence": "ok", "odc": "none", "same_as": "none" })
        )
        .unwrap();
        assert!(f_argv.windows(2).any(|w| w == ["--odc", "none"]));
        assert!(f_argv.windows(2).any(|w| w == ["--same-as", "none"]));
        // (arena) a judged severity alone, or with a status; a bad one or neither is refused
        let (s_argv, _) = build_argv(
            "c3_findings_status",
            &json!({ "task": "w1", "id": "F01-1", "severity": "Major", "evidence": "ran it" }),
        )
        .unwrap();
        assert!(s_argv.windows(2).any(|w| w == ["--severity", "major"]));
        assert!(!s_argv.contains(&"--status".to_string()));
        let (s_argv, _) = build_argv(
            "c3_findings_status",
            &json!({ "task": "w1", "id": "F01-1", "status": "verified", "severity": "blocker", "evidence": "ran it" }),
        )
        .unwrap();
        assert!(s_argv.windows(2).any(|w| w == ["--status", "verified"]));
        assert!(s_argv.windows(2).any(|w| w == ["--severity", "blocker"]));
        assert!(build_argv(
            "c3_findings_status",
            &json!({ "task": "w1", "id": "F01-1", "severity": "huge", "evidence": "x" })
        )
        .is_err());
        assert!(build_argv(
            "c3_findings_status",
            &json!({ "task": "w1", "id": "F01-1" })
        )
        .is_err());
        // the plugin-compatible run refuses a severity as the command does
        let sev = json!({ "task": "w1", "id": "F01-1", "severity": "major", "evidence": "x" });
        assert_eq!(
            findings_severity(&sev, true).unwrap_err(),
            crate::findings_tool::SEVERITY_IN_PLUGIN_MODE
        );
        assert_eq!(
            findings_severity(&sev, false).unwrap().as_deref(),
            Some("major")
        );
        assert_eq!(findings_severity(&json!({}), true).unwrap(), None);
        let _ = std::fs::remove_dir_all(&base);
    }
}

//! The worker-engine seam (work mode v1.1, `docs/work-mode.md`): a work run may drive the
//! `claude`, `codex` or `muse` engine. The record, the detach/status/wait lifecycle and the
//! quota alarm in [`super`] are engine-agnostic; this module owns the three things that differ
//! per engine — the child argv (first launch and quota resume), how the prompt reaches the child
//! (claude/codex on stdin, muse through a `--prompt-file`), the summary read out of the child's
//! event stream (`report.md`, turns, tool calls, usage), the usage-limit classification, and the
//! child session id a resume continues.
//!
//! Each engine reuses the review adapter's own parsers so a worker and a reviewer read one event
//! stream the same way: claude [`crate::engines::claude`], codex [`crate::engines::codex`], muse
//! [`crate::engines::muse`].

use std::collections::BTreeMap;

use c3_core::engine::PromptDelivery;
use chrono::{DateTime, Utc};
use serde_json::Value;

use super::record::summarize_events;
use crate::engines::stream::record;
use crate::engines::vibe::WorkerExport;

/// The engines a work run may drive (the roster entry's `engine`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerEngine {
    Claude,
    Codex,
    Muse,
    Vibe,
    Zcode,
    Mcode,
    Mimo,
    Qwen,
    Kimi,
    Grok,
    Agy,
}

/// The engines a worker entry may run on, for the refusal wording.
pub const WORKER_ENGINE_LIST: &str =
    "claude, codex, muse, vibe, zcode, mcode, mimo, qwen, kimi, grok or agy";

impl WorkerEngine {
    /// The engine of a roster entry's `engine` string, or `None` when it is not a worker engine.
    pub fn parse(engine: &str) -> Option<WorkerEngine> {
        match engine {
            "claude" => Some(WorkerEngine::Claude),
            "codex" => Some(WorkerEngine::Codex),
            "muse" => Some(WorkerEngine::Muse),
            "vibe" => Some(WorkerEngine::Vibe),
            "zcode" => Some(WorkerEngine::Zcode),
            "mcode" => Some(WorkerEngine::Mcode),
            "mimo" => Some(WorkerEngine::Mimo),
            "qwen" => Some(WorkerEngine::Qwen),
            "kimi" => Some(WorkerEngine::Kimi),
            "grok" => Some(WorkerEngine::Grok),
            "agy" => Some(WorkerEngine::Agy),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            WorkerEngine::Claude => "claude",
            WorkerEngine::Codex => "codex",
            WorkerEngine::Muse => "muse",
            WorkerEngine::Vibe => "vibe",
            WorkerEngine::Zcode => "zcode",
            WorkerEngine::Mcode => "mcode",
            WorkerEngine::Mimo => "mimo",
            WorkerEngine::Qwen => "qwen",
            WorkerEngine::Kimi => "kimi",
            WorkerEngine::Grok => "grok",
            WorkerEngine::Agy => "agy",
        }
    }

    /// Machine-readable launch requirement matching actual `c3 work` admission policy:
    /// - `"none"` for `claude` and `codex`
    /// - `"unrestricted"` for `muse` (always requires `--unrestricted`, even under `--isolate`)
    /// - `"isolate_or_unrestricted"` for sandboxless CLI engines (`vibe`, `zcode`, `mcode`, `mimo`,
    ///   `qwen`, `kimi`, `grok`, `agy`)
    pub fn launch_requirement(&self) -> &'static str {
        match self {
            WorkerEngine::Claude | WorkerEngine::Codex => "none",
            WorkerEngine::Muse => "unrestricted",
            WorkerEngine::Vibe
            | WorkerEngine::Zcode
            | WorkerEngine::Mcode
            | WorkerEngine::Mimo
            | WorkerEngine::Qwen
            | WorkerEngine::Kimi
            | WorkerEngine::Grok
            | WorkerEngine::Agy => "isolate_or_unrestricted",
        }
    }

    /// Whether this engine lacks an enforced repository write sandbox and therefore requires
    /// `--isolate` (or explicit `--unrestricted`) to run as a worker.
    pub fn requires_isolation_or_unrestricted(&self) -> bool {
        self.launch_requirement() == "isolate_or_unrestricted"
    }

    /// How the prompt reaches the child.
    pub fn prompt_delivery(&self) -> PromptDelivery {
        match self {
            WorkerEngine::Claude
            | WorkerEngine::Codex
            | WorkerEngine::Mcode
            | WorkerEngine::Mimo
            | WorkerEngine::Qwen
            | WorkerEngine::Agy => PromptDelivery::Stdin,
            WorkerEngine::Muse
            | WorkerEngine::Vibe
            | WorkerEngine::Zcode
            | WorkerEngine::Kimi
            | WorkerEngine::Grok => PromptDelivery::PromptFile,
        }
    }
}

// --------------------------------------------------------------------------- the argv

/// (codex) `exec --sandbox workspace-write --color never --json -C <root> -m <model>
/// [-c model_reasoning_effort="<e>"] [resume <thread>] -`. Mirrors [`c3_core::engine`]'s review
/// `plan_codex` (the effort is the same `-c model_reasoning_effort` TOML string) minus the
/// reviewer-only `-o`/`--output-schema`/`model_provider`, plus the worker's write sandbox and
/// `-C <repo root>`. The prompt travels on stdin (`-`); on a resume `thread` is the first launch's
/// codex thread id.
pub fn codex_work_args(
    model: &str,
    effort: Option<&str>,
    repo_root: &str,
    resume_thread: Option<&str>,
) -> Vec<String> {
    let mut a: Vec<String> = [
        "exec",
        "--sandbox",
        "workspace-write",
        "--color",
        "never",
        "--json",
        "-c",
        "features.multi_agent=false",
        "-c",
        "agents.enabled=false",
        "-C",
        repo_root,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if !model.trim().is_empty() {
        a.push("-m".into());
        a.push(model.to_string());
    }
    if let Some(e) = effort.filter(|e| !e.trim().is_empty()) {
        a.push("-c".into());
        a.push(format!(
            "model_reasoning_effort={}",
            c3_core::engine::toml_basic_string(e)
        ));
    }
    if let Some(thread) = resume_thread.filter(|t| !t.trim().is_empty()) {
        a.push("resume".into());
        a.push(thread.to_string());
    }
    a.push("-".into());
    a
}

/// (muse) `exec --json --prompt-file <file> --model <id> [--reasoning-effort <e>]
/// --workspace <root> --approval-mode never --trust-workspace --disable-sandbox
/// --session-id <uuid>`. The review `plan_muse` disables write/shell (a reviewer never edits);
/// a worker does the opposite — writes and the shell are left ON, approvals are withheld
/// (`--approval-mode never`), the workspace's rules are trusted, and the shell sandbox is
/// disabled (its Windows enforcement needs an elevated setup that is not present, so an enabled
/// sandbox fails every `cargo`/`dir`). The session id is minted up front (as for claude), so a
/// resume continues it with the SAME `--session-id` and only a new `--prompt-file`.
pub fn muse_work_args(
    model: &str,
    effort: Option<&str>,
    repo_root: &str,
    prompt_file: &str,
    session_id: &str,
) -> Vec<String> {
    let mut a: Vec<String> = [
        "exec",
        "--json",
        "--prompt-file",
        prompt_file,
        "--model",
        model,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if let Some(e) = effort.filter(|e| !e.trim().is_empty()) {
        a.push("--reasoning-effort".into());
        a.push(e.to_string());
    }
    a.push("--workspace".into());
    a.push(repo_root.to_string());
    a.push("--approval-mode".into());
    a.push("never".into());
    a.push("--trust-workspace".into());
    a.push("--disable-sandbox".into());
    a.push("--session-id".into());
    a.push(session_id.to_string());
    a
}

/// (vibe) `--prompt-file <f> --output streaming --approval-policy auto-approve --output-dir <dir>`
/// plus model/thinking/max-turns on new turns, or `--resume <thread>` on resume.
pub fn vibe_work_args(
    model: &str,
    effort: Option<&str>,
    prompt_file: &str,
    output_dir: &str,
    max_turns: i64,
    resume_thread: Option<&str>,
) -> Vec<String> {
    let mut a = vec![
        "--prompt-file".to_string(),
        prompt_file.to_string(),
        "--output".to_string(),
        "streaming".to_string(),
        "--approval-policy".to_string(),
        "auto-approve".to_string(),
        "--output-dir".to_string(),
        output_dir.to_string(),
    ];
    if let Some(t) = resume_thread.filter(|t| !t.trim().is_empty()) {
        a.push("--resume".to_string());
        a.push(t.to_string());
    } else {
        if !model.trim().is_empty() {
            a.push("--model".to_string());
            a.push(model.to_string());
        }
        if let Some(e) = effort.filter(|e| !e.trim().is_empty()) {
            a.push("--thinking".to_string());
            a.push(e.to_string());
        }
        if max_turns > 0 {
            a.push("--max-turns".to_string());
            a.push(max_turns.to_string());
        }
    }
    a
}

/// (zcode) `--no-color --no-browser --output-format stream-json --cwd <dir> [--resume <t>] -p <pointer>`.
pub fn zcode_work_args(
    work_dir: &str,
    prompt_file: &str,
    resume_thread: Option<&str>,
) -> Vec<String> {
    let resume = resume_thread.is_some_and(|t| !t.trim().is_empty());
    let pointer = c3_core::engine::kimi_pointer_prompt(prompt_file, resume);
    let mut a = vec![
        "--no-color".to_string(),
        "--no-browser".to_string(),
        "--output-format".to_string(),
        "stream-json".to_string(),
        "--cwd".to_string(),
        work_dir.to_string(),
    ];
    if let Some(t) = resume_thread.filter(|t| !t.trim().is_empty()) {
        a.push("--resume".to_string());
        a.push(t.to_string());
    }
    a.push("-p".to_string());
    a.push(pointer);
    a
}

/// Ephemeral YAML config for an isolated/unrestricted `mcode` coding worker: workspace read/write/bash
/// enabled, while sub-agents (`delegation`, `mavis`), `webSearch`, `askUser`, and external skills
/// remain off.
pub fn render_mcode_worker_yaml(has_minimax_api_key: bool, model: &str) -> String {
    let mut yaml = String::new();
    if has_minimax_api_key {
        yaml.push_str(
            "minimaxModelSource: minimax_api_key\n\
             minimax_api:\n  \
               apiKey: \"${MINIMAX_API_KEY}\"\n  \
               baseURL: \"https://api.minimax.io/anthropic\"\n",
        );
        yaml.push_str(&crate::engines::mcode::mcode_model_yaml(model));
    }
    yaml.push_str(
        "agents:\n  \
           default:\n    \
             persona:\n      \
               enabled: false\n    \
             tools: [read, edit, write, bash, grep, glob]\n    \
             skills: []\n    \
             features:\n      \
               mavis: false\n      \
               delegation: false\n      \
               webSearch: false\n\
         memory:\n  \
           enabled: false\n  \
           proactive: false\n\
         askUser:\n  \
           enabled: false\n\
         skills:\n  \
           external:\n    \
             enabled: false\n\
         skillEvolve:\n  \
           enabled: false\n",
    );
    yaml
}

/// (mcode) `exec --model <minimax/model or verbatim> [--effort <e>] [--session <t>] --cwd <dir>
/// --config <cfg> --permission auto --no-ptc --output-format stream-json --input -`.
pub fn mcode_work_args(
    model: &str,
    effort: Option<&str>,
    work_dir: &str,
    cfg_path: &str,
    resume_thread: Option<&str>,
) -> Vec<String> {
    let model_arg = if model.contains('/') || model.trim().is_empty() {
        model.to_string()
    } else {
        format!("minimax/{model}")
    };
    let mut a = vec!["exec".to_string()];
    if !model_arg.is_empty() {
        a.push("--model".to_string());
        a.push(model_arg);
    }
    if let Some(e) = effort.filter(|e| !e.trim().is_empty()) {
        a.push("--effort".to_string());
        a.push(e.to_string());
    }
    if let Some(t) = resume_thread.filter(|t| !t.trim().is_empty()) {
        a.push("--session".to_string());
        a.push(t.to_string());
    }
    a.extend(
        [
            "--cwd",
            work_dir,
            "--config",
            cfg_path,
            "--permission",
            "auto",
            "--no-ptc",
            "--output-format",
            "stream-json",
            "--input",
            "-",
        ]
        .into_iter()
        .map(String::from),
    );
    a
}

/// Permission JSON for an isolated/unrestricted `mimo` coding worker: edit/write/bash allowed inside
/// the workspace while external directories, web tools, sub-agents (`task`), skills, and MCP gateway
/// calls remain denied.
pub const MIMO_WORKER_PERMISSION: &str = r#"{"*":"deny","read":{"*":"allow","*.env":"deny","*.env.*":"deny","*.env.example":"allow"},"glob":"allow","grep":"allow","edit":"allow","write":"allow","apply_patch":"allow","bash":"allow","exec":"allow","external_directory":"deny","webfetch":"deny","websearch":"deny","actor":"deny","task":"deny","skill":"deny","mcp_tool_search":"deny","mcp_tool_use":"deny"}"#;

/// (mimo) `--print-logs --log-level WARN run --format json --title c3-work-<id>
/// -m c3-mimo/<model> [--variant <e>] [-s <t>]`.
pub fn mimo_work_args(
    model: &str,
    effort: Option<&str>,
    run_id: &str,
    resume_thread: Option<&str>,
) -> Vec<String> {
    let mut a = vec![
        "--print-logs".to_string(),
        "--log-level".to_string(),
        "WARN".to_string(),
        "run".to_string(),
        "--format".to_string(),
        "json".to_string(),
        "--title".to_string(),
        format!("c3-work-{run_id}"),
        "-m".to_string(),
        format!(
            "{}/{}",
            c3_core::engine::SubprocessEngine::MIMO_PROVIDER_ID,
            model
        ),
    ];
    if resume_thread.is_none_or(|t| t.trim().is_empty()) {
        if let Some(e) = effort.filter(|e| !e.trim().is_empty()) {
            a.push("--variant".to_string());
            a.push(e.to_string());
        }
    }
    if let Some(t) = resume_thread.filter(|t| !t.trim().is_empty()) {
        a.push("-s".to_string());
        a.push(t.to_string());
    }
    a
}

/// The write tools a qwen worker gets beside the four read tools.
pub const QWEN_WORKER_WRITE_TOOLS: [&str; 3] = ["write_file", "edit", "run_shell_command"];

/// (qwen) `-o stream-json --safe-mode --approval-mode default --exclude-tools <the network, agent,
/// skill, memory, scheduling and MCP tools> --allowed-tools write_file,edit,run_shell_command
/// --allowed-mcp-server-names none -m <model> [--resume <t>]`. MEASURED on 0.31.0: C3 leaves every
/// folder untrusted (nothing of the repository is loaded as configuration), and there the CLI turns
/// `yolo` and `auto-edit` back to `default`; what lets the three tools run without a person is the
/// allow list. The level goes into C3's settings layer ([`crate::engines::qwen::worker_runtime`]),
/// not into the command line.
pub fn qwen_work_args(model: &str, resume_thread: Option<&str>) -> Vec<String> {
    let excluded = c3_core::engine::SubprocessEngine::QWEN_EXCLUDED_TOOLS.join(",");
    let allowed = QWEN_WORKER_WRITE_TOOLS.join(",");
    let mut a: Vec<String> = [
        "-o",
        "stream-json",
        "--safe-mode",
        "--approval-mode",
        "default",
        "--exclude-tools",
        excluded.as_str(),
        "--allowed-tools",
        allowed.as_str(),
        "--allowed-mcp-server-names",
        "none",
        "-m",
        model,
    ]
    .into_iter()
    .map(String::from)
    .collect();
    if let Some(t) = resume_thread.filter(|t| !t.trim().is_empty()) {
        a.push("--resume".to_string());
        a.push(t.to_string());
    }
    a
}

/// (kimi) `-p <pointer> --output-format stream-json -m <model> [-S <t>]`.
pub fn kimi_work_args(model: &str, prompt_file: &str, resume_thread: Option<&str>) -> Vec<String> {
    let resume = resume_thread.is_some_and(|t| !t.trim().is_empty());
    let pointer = c3_core::engine::kimi_pointer_prompt(prompt_file, resume);
    let mut a = vec![
        "-p".to_string(),
        pointer,
        "--output-format".to_string(),
        "stream-json".to_string(),
        "-m".to_string(),
        model.to_string(),
    ];
    if let Some(t) = resume_thread.filter(|t| !t.trim().is_empty()) {
        a.push("-S".to_string());
        a.push(t.to_string());
    }
    a
}

/// (grok) `--prompt-file <f> --output-format streaming-json -m <model> [--reasoning-effort <e>]
/// --disable-web-search --disallowed-tools use_tool,search_tool --permission-mode dontAsk
/// --no-subagents [--max-turns <n>] [--resume <t>]`.
pub fn grok_work_args(
    model: &str,
    effort: Option<&str>,
    prompt_file: &str,
    max_turns: i64,
    resume_thread: Option<&str>,
) -> Vec<String> {
    let mut a = vec![
        "--prompt-file".to_string(),
        prompt_file.to_string(),
        "--output-format".to_string(),
        "streaming-json".to_string(),
        "-m".to_string(),
        model.to_string(),
    ];
    if let Some(e) = effort.filter(|e| !e.trim().is_empty()) {
        a.push("--reasoning-effort".to_string());
        a.push(e.to_string());
    }
    a.extend(
        [
            "--disable-web-search",
            "--disallowed-tools",
            "use_tool,search_tool",
            "--permission-mode",
            "dontAsk",
            "--no-subagents",
        ]
        .into_iter()
        .map(String::from),
    );
    if max_turns > 0 {
        a.push("--max-turns".to_string());
        a.push(max_turns.to_string());
    }
    if let Some(t) = resume_thread.filter(|t| !t.trim().is_empty()) {
        a.push("--resume".to_string());
        a.push(t.to_string());
    }
    a
}

/// (agy) `-p= --input-format stream-json --output-format stream-json --model <model>
/// --print-timeout 0 --sandbox --disable-slash-commands [--conversation <t>] [--effort <e>]`.
pub fn agy_work_args(
    model: &str,
    effort: Option<&str>,
    resume_thread: Option<&str>,
) -> Vec<String> {
    let mut a = vec![
        "-p=".to_string(),
        "--input-format".to_string(),
        "stream-json".to_string(),
        "--output-format".to_string(),
        "stream-json".to_string(),
        "--model".to_string(),
        model.to_string(),
        "--print-timeout".to_string(),
        "0".to_string(),
        "--sandbox".to_string(),
        "--disable-slash-commands".to_string(),
    ];
    if let Some(t) = resume_thread.filter(|t| !t.trim().is_empty()) {
        a.push("--conversation".to_string());
        a.push(t.to_string());
    }
    if let Some(e) = effort.filter(|e| !e.trim().is_empty() && !agy_id_carries_level(model)) {
        a.push("--effort".to_string());
        a.push(e.to_string());
    }
    a
}

/// Whether an agy model id carries its effort level (`gemini-4-neon-xhigh`): agy refuses `--effort`
/// beside it.
pub fn agy_id_carries_level(model: &str) -> bool {
    model.rsplit_once('-').is_some_and(|(_, last)| {
        ["minimal", "low", "medium", "high", "xhigh", "max"]
            .iter()
            .any(|l| last.eq_ignore_ascii_case(l))
    })
}

fn set_or_replace_flag(argv: &mut Vec<String>, flag: &str, val: &str) {
    if let Some(pos) = argv.iter().position(|a| a == flag) {
        if pos + 1 < argv.len() {
            argv[pos + 1] = val.to_string();
            return;
        }
    }
    argv.push(flag.to_string());
    argv.push(val.to_string());
}

fn strip_flag_pair(argv: &mut Vec<String>, flag: &str) {
    let mut out = Vec::with_capacity(argv.len());
    let mut i = 0;
    while i < argv.len() {
        if argv[i] == flag && i + 1 < argv.len() {
            i += 2;
        } else {
            out.push(argv[i].clone());
            i += 1;
        }
    }
    *argv = out;
}

/// Turn a stored first-launch argv into its quota/self-fix resume argv for `engine`.
pub fn resume_args(
    engine: WorkerEngine,
    argv: &[String],
    session_id: &str,
    resume_prompt_file: &str,
) -> Option<Vec<String>> {
    match engine {
        WorkerEngine::Claude => {
            let mut out = Vec::with_capacity(argv.len());
            let mut i = 0;
            let mut swapped = false;
            while i < argv.len() {
                if argv[i] == "--session-id" && i + 1 < argv.len() {
                    out.push("--resume".to_string());
                    out.push(session_id.to_string());
                    i += 2;
                    swapped = true;
                } else {
                    out.push(argv[i].clone());
                    i += 1;
                }
            }
            swapped.then_some(out)
        }
        WorkerEngine::Codex => {
            if session_id.trim().is_empty() {
                return None;
            }
            let mut base: Vec<String> = argv.to_vec();
            let had_dash = base.last().map(|s| s == "-").unwrap_or(false);
            if had_dash {
                base.pop();
            }
            if base.iter().any(|a| a == "resume") {
                base.push("-".into());
                return Some(base);
            }
            base.push("resume".into());
            base.push(session_id.to_string());
            base.push("-".into());
            Some(base)
        }
        WorkerEngine::Muse => {
            if !argv.iter().any(|a| a == "--session-id") {
                return None;
            }
            let mut out = Vec::with_capacity(argv.len());
            let mut i = 0;
            while i < argv.len() {
                if argv[i] == "--prompt-file" && i + 1 < argv.len() {
                    out.push("--prompt-file".to_string());
                    out.push(resume_prompt_file.to_string());
                    i += 2;
                } else {
                    out.push(argv[i].clone());
                    i += 1;
                }
            }
            Some(out)
        }
        WorkerEngine::Vibe => {
            if session_id.trim().is_empty() {
                return None;
            }
            let mut out = argv.to_vec();
            strip_flag_pair(&mut out, "--model");
            strip_flag_pair(&mut out, "--thinking");
            set_or_replace_flag(&mut out, "--prompt-file", resume_prompt_file);
            set_or_replace_flag(&mut out, "--resume", session_id);
            Some(out)
        }
        WorkerEngine::Zcode => {
            if session_id.trim().is_empty() {
                return None;
            }
            let mut base = argv.to_vec();
            strip_flag_pair(&mut base, "-p");
            strip_flag_pair(&mut base, "--resume");
            base.push("--resume".into());
            base.push(session_id.to_string());
            base.push("-p".into());
            base.push(c3_core::engine::kimi_pointer_prompt(
                resume_prompt_file,
                true,
            ));
            Some(base)
        }
        WorkerEngine::Mcode => {
            if session_id.trim().is_empty() {
                return None;
            }
            let mut out = Vec::with_capacity(argv.len() + 2);
            let mut i = 0;
            let mut inserted = false;
            while i < argv.len() {
                if argv[i] == "--session" && i + 1 < argv.len() {
                    out.push("--session".into());
                    out.push(session_id.to_string());
                    i += 2;
                    inserted = true;
                } else if argv[i] == "--cwd" && !inserted {
                    out.push("--session".into());
                    out.push(session_id.to_string());
                    out.push(argv[i].clone());
                    i += 1;
                    inserted = true;
                } else {
                    out.push(argv[i].clone());
                    i += 1;
                }
            }
            if !inserted {
                set_or_replace_flag(&mut out, "--session", session_id);
            }
            Some(out)
        }
        WorkerEngine::Mimo => {
            if session_id.trim().is_empty() {
                return None;
            }
            let mut out = argv.to_vec();
            strip_flag_pair(&mut out, "--variant");
            set_or_replace_flag(&mut out, "-s", session_id);
            Some(out)
        }
        WorkerEngine::Qwen => {
            if session_id.trim().is_empty() {
                return None;
            }
            let mut out = argv.to_vec();
            set_or_replace_flag(&mut out, "--resume", session_id);
            Some(out)
        }
        WorkerEngine::Kimi => {
            if session_id.trim().is_empty() {
                return None;
            }
            let mut out = argv.to_vec();
            set_or_replace_flag(
                &mut out,
                "-p",
                &c3_core::engine::kimi_pointer_prompt(resume_prompt_file, true),
            );
            set_or_replace_flag(&mut out, "-S", session_id);
            Some(out)
        }
        WorkerEngine::Grok => {
            if session_id.trim().is_empty() {
                return None;
            }
            let mut out = argv.to_vec();
            set_or_replace_flag(&mut out, "--prompt-file", resume_prompt_file);
            set_or_replace_flag(&mut out, "--resume", session_id);
            Some(out)
        }
        WorkerEngine::Agy => {
            if session_id.trim().is_empty() {
                return None;
            }
            let mut out = argv.to_vec();
            set_or_replace_flag(&mut out, "--conversation", session_id);
            Some(out)
        }
    }
}

// --------------------------------------------------------------------------- the summary

/// What a work run reads out of its child's event stream (engine-agnostic shape; the git diff
/// and `files_changed` are computed by [`super`] from git, not here).
#[derive(Debug, Clone, Default)]
pub struct WorkSummary {
    /// The final report text (`report.md`).
    pub report: String,
    pub turns: Option<i64>,
    pub tool_calls: BTreeMap<String, i64>,
    pub usage: Option<Value>,
}

fn count_map(label: &str, count: usize) -> BTreeMap<String, i64> {
    let mut m = BTreeMap::new();
    if count > 0 {
        m.insert(label.to_string(), count as i64);
    }
    m
}

/// Summarize the whole event stream of `engine` into a [`WorkSummary`].
pub fn summarize(engine: WorkerEngine, events_text: &str) -> WorkSummary {
    match engine {
        WorkerEngine::Claude => {
            let s = summarize_events(events_text);
            let report = if !s.result_text.trim().is_empty() {
                s.result_text
            } else {
                s.last_assistant_text
            };
            WorkSummary {
                report,
                turns: s
                    .num_turns
                    .or((s.assistant_count > 0).then_some(s.assistant_count)),
                tool_calls: s.tool_calls,
                usage: s.usage,
            }
        }
        WorkerEngine::Codex => summarize_codex(events_text),
        WorkerEngine::Muse => summarize_muse(events_text),
        WorkerEngine::Vibe => {
            let ev = crate::engines::vibe::read_vibe_events(events_text, true);
            let report = if !ev.final_text.trim().is_empty() {
                ev.final_text
            } else if !ev.text.trim().is_empty() {
                ev.text
            } else {
                crate::engines::vibe::vibe_salvage(events_text).unwrap_or_default()
            };
            WorkSummary {
                report,
                turns: (ev.records > 0).then_some(1),
                tool_calls: count_map("vibe_effect", ev.effects.max(ev.tool_calls)),
                usage: None,
            }
        }
        WorkerEngine::Zcode => {
            let ev = crate::engines::zcode::read_zcode_events(events_text, true);
            let report = ev
                .result_response
                .filter(|s| !s.trim().is_empty())
                .or_else(|| (!ev.final_text.trim().is_empty()).then_some(ev.final_text))
                .or_else(|| (!ev.text.trim().is_empty()).then_some(ev.text))
                .or_else(|| crate::engines::zcode::zcode_salvage(events_text))
                .unwrap_or_default();
            WorkSummary {
                report,
                turns: (ev.records > 0).then_some(1),
                tool_calls: count_map("tool_call", ev.tool_calls),
                usage: ev.usage.map(usage_to_value),
            }
        }
        WorkerEngine::Mcode => {
            let ev = crate::engines::mcode::read_mcode_events(events_text, true);
            let report = ev
                .result_output
                .filter(|s| !s.trim().is_empty())
                .or_else(|| (!ev.final_text.trim().is_empty()).then_some(ev.final_text))
                .or_else(|| (!ev.text.trim().is_empty()).then_some(ev.text))
                .or_else(|| crate::engines::mcode::mcode_salvage(events_text))
                .unwrap_or_default();
            WorkSummary {
                report,
                turns: (ev.records > 0).then_some(1),
                tool_calls: count_map("tool_call", ev.tool_calls),
                usage: ev.usage.map(usage_to_value),
            }
        }
        WorkerEngine::Mimo => {
            let ev = crate::engines::mimo::read_mimo_events(events_text, true);
            let report = if !ev.final_text.trim().is_empty() {
                ev.final_text
            } else if !ev.text.trim().is_empty() {
                ev.text
            } else {
                crate::engines::mimo::mimo_salvage(events_text).unwrap_or_default()
            };
            let mut tool_calls = BTreeMap::new();
            for t in &ev.tools {
                *tool_calls.entry(t.clone()).or_insert(0) += 1;
            }
            if tool_calls.is_empty() && ev.tool_calls > 0 {
                tool_calls.insert("tool_call".to_string(), ev.tool_calls as i64);
            }
            WorkSummary {
                report,
                turns: (ev.records > 0).then_some(1),
                tool_calls,
                usage: ev.usage.map(usage_to_value),
            }
        }
        WorkerEngine::Qwen => {
            let ev = read_qwen_worker(events_text, true);
            let report = [&ev.result_text, &ev.final_text, &ev.text]
                .into_iter()
                .find(|t| !t.trim().is_empty())
                .cloned()
                .unwrap_or_default();
            let mut tool_calls = BTreeMap::new();
            for t in &ev.tools {
                *tool_calls.entry(t.clone()).or_insert(0) += 1;
            }
            WorkSummary {
                report,
                turns: (ev.records > 0).then_some(1),
                tool_calls,
                usage: ev.usage.map(usage_to_value),
            }
        }
        WorkerEngine::Kimi => {
            let ev = crate::engines::kimi::read_kimi_events(events_text, true);
            let report = if !ev.final_text.trim().is_empty() {
                ev.final_text
            } else if !ev.text.trim().is_empty() {
                ev.text
            } else {
                crate::engines::kimi::kimi_salvage(events_text).unwrap_or_default()
            };
            WorkSummary {
                report,
                turns: (ev.records > 0).then_some(1),
                tool_calls: count_map("tool_call", ev.tool_calls),
                usage: None,
            }
        }
        WorkerEngine::Grok => {
            let ev = crate::engines::grok::read_grok_events(events_text, true);
            let report = if !ev.final_text.trim().is_empty() {
                ev.final_text
            } else if !ev.text.trim().is_empty() {
                ev.text
            } else {
                crate::engines::grok::grok_salvage(events_text).unwrap_or_default()
            };
            WorkSummary {
                report,
                turns: (ev.records > 0).then_some(1),
                tool_calls: count_map("tool_call", ev.tool_calls),
                usage: ev.usage.map(usage_to_value),
            }
        }
        WorkerEngine::Agy => {
            let ev = crate::engines::agy::read_agy_events(events_text, true);
            let report = if ev.has_structured && !ev.structured_json.trim().is_empty() {
                ev.structured_json
            } else if !ev.response.trim().is_empty() {
                ev.response
            } else {
                crate::engines::agy::agy_salvage(events_text).unwrap_or_default()
            };
            let mut tool_calls: BTreeMap<String, i64> = BTreeMap::new();
            for name in ev.tool_names {
                let key = if name.trim().is_empty() {
                    "tool_call".to_string()
                } else {
                    name
                };
                *tool_calls.entry(key).or_insert(0) += 1;
            }
            WorkSummary {
                report,
                turns: (ev.result_count > 0).then_some(ev.result_count as i64),
                tool_calls,
                usage: ev.usage.map(usage_to_value),
            }
        }
    }
}

/// A qwen worker's stream. The reader's init guard is a reviewer's (four read tools, plan mode): its
/// verdict says nothing about a worker and is not looked at.
fn read_qwen_worker(events_text: &str, cut_allowed: bool) -> crate::engines::qwen::QwenEvents {
    crate::engines::qwen::read_qwen_events(events_text, "", cut_allowed)
}

fn summarize_codex(events_text: &str) -> WorkSummary {
    let mut report = String::new();
    let mut turns = 0i64;
    let mut tool_calls: BTreeMap<String, i64> = BTreeMap::new();
    for line in events_text.split(['\r', '\n']) {
        let Some(obj) = record(line) else {
            continue;
        };
        let ty = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if ty == "turn.completed" {
            turns += 1;
        }
        if ty == "item.started" {
            if let Some(item) = obj.get("item") {
                let it = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if matches!(it, "command_execution" | "mcp_tool_call" | "web_search") {
                    *tool_calls.entry(it.to_string()).or_insert(0) += 1;
                }
            }
        }
        if ty == "item.completed" {
            if let Some(item) = obj.get("item") {
                if item.get("type").and_then(|v| v.as_str()) == Some("agent_message") {
                    if let Some(tx) = item.get("text").and_then(|v| v.as_str()) {
                        if !tx.trim().is_empty() {
                            report = tx.to_string();
                        }
                    }
                }
            }
        }
    }
    if report.trim().is_empty() {
        report = crate::engines::codex::salvage_partial(events_text).unwrap_or_default();
    }
    WorkSummary {
        report,
        turns: (turns > 0).then_some(turns),
        tool_calls,
        usage: crate::engines::codex::parse_usage(events_text).map(usage_to_value),
    }
}

fn summarize_muse(events_text: &str) -> WorkSummary {
    let ev = crate::engines::muse::read_muse_events(events_text, true);
    let report = if ev.terminal == "completed" && !ev.text.trim().is_empty() {
        ev.text.clone()
    } else {
        crate::engines::muse::muse_salvage(events_text).unwrap_or_else(|| ev.text.clone())
    };
    // tool calls: each `task.lifecycle.proposed` of a `tool.*` kind, by kind; `run.usage` carries
    // the model-call count (the nearest thing to a turn count) and the token usage.
    let mut tool_calls: BTreeMap<String, i64> = BTreeMap::new();
    let mut turns: Option<i64> = None;
    let mut usage: Option<Value> = None;
    for line in events_text.split(['\r', '\n']) {
        // (F33-5) a record is what the final reader takes for one (a colour code or a BOM in front)
        let Some(obj) = record(line) else {
            continue;
        };
        let p_type = obj
            .get("payload_type")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let payload = obj.get("payload");
        if p_type == "task.lifecycle.proposed" {
            let kind = payload
                .and_then(|p| p.get("event"))
                .and_then(|e| e.get("task_kind"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if let Some(name) = kind.strip_prefix("tool.") {
                *tool_calls.entry(name.to_string()).or_insert(0) += 1;
            }
        } else if p_type == "run.usage" {
            if let Some(p) = payload {
                turns = p.get("calls").and_then(|v| v.as_i64()).or(turns);
                usage = muse_usage_to_value(p);
            }
        }
    }
    WorkSummary {
        report,
        turns,
        tool_calls,
        usage,
    }
}

fn usage_to_value(u: c3_core::ledger::Usage) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("input_tokens".into(), Value::from(u.input_tokens));
    m.insert(
        "cached_input_tokens".into(),
        Value::from(u.cached_input_tokens),
    );
    m.insert("output_tokens".into(), Value::from(u.output_tokens));
    m.insert(
        "reasoning_output_tokens".into(),
        Value::from(u.reasoning_output_tokens),
    );
    Value::Object(m)
}

/// Sum the token columns of a muse `run.usage` payload's `models` array into a usage object.
fn muse_usage_to_value(payload: &Value) -> Option<Value> {
    let models = payload.get("models").and_then(|v| v.as_array())?;
    let mut input = 0i64;
    let mut cached = 0i64;
    let mut output = 0i64;
    let mut reasoning = 0i64;
    for m in models {
        input += m.get("input_tokens").and_then(|v| v.as_i64()).unwrap_or(0);
        cached += m.get("cached_tokens").and_then(|v| v.as_i64()).unwrap_or(0);
        output += m.get("output_tokens").and_then(|v| v.as_i64()).unwrap_or(0);
        reasoning += m
            .get("reasoning_tokens")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
    }
    let mut map = serde_json::Map::new();
    map.insert("input_tokens".into(), Value::from(input));
    map.insert("cached_tokens".into(), Value::from(cached));
    map.insert("output_tokens".into(), Value::from(output));
    map.insert("reasoning_tokens".into(), Value::from(reasoning));
    Some(Value::Object(map))
}

// --------------------------------------------------------------------------- the quota evidence

/// The usage-limit wording codex/muse report in their event stream or stderr (the review engines
/// classify the same text through [`c3_core::health::provider_failure_class`]).
const WORK_QUOTA_RE: &str = r"(?i)usage limit|rate limit|rate-limit|quota|too many requests|429";

/// The usage-limit evidence of a finished attempt: the limit wording (`""` when none) and the
/// reset instant when the engine named one. claude reuses the review engine's `quota_evidence`
/// (one wording, one regex for a worker and a reviewer); codex/muse match [`WORK_QUOTA_RE`] on
/// the stream's error text and stderr (reset time: a 10–13 digit epoch in the text, else unknown
/// so [`super`] falls back to the quota window).
pub fn quota_evidence(
    engine: WorkerEngine,
    events_text: &str,
    stderr_text: &str,
    export: Option<&WorkerExport>,
) -> (String, Option<DateTime<Utc>>) {
    let stderr_lines: Vec<String> = stderr_text
        .split('\n')
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    match engine {
        WorkerEngine::Claude => {
            let ev = crate::engines::claude::read_claude_events(events_text, true);
            crate::engines::claude::quota_evidence(&ev, &stderr_lines)
        }
        WorkerEngine::Codex => {
            let err = crate::engines::codex::parse_error(events_text);
            text_quota(&err, &stderr_lines)
        }
        WorkerEngine::Muse => {
            let ev = crate::engines::muse::read_muse_events(events_text, true);
            let err = if ev.error.is_empty() {
                ev.reason
            } else {
                ev.error
            };
            text_quota(&err, &stderr_lines)
        }
        WorkerEngine::Vibe => {
            let ev = crate::engines::vibe::read_vibe_events(events_text, true);
            let (text, reset) = text_quota(&ev.error, &stderr_lines);
            match export {
                // the export may be the only one to name the limit
                Some(Ok(e)) if text.is_empty() => text_quota(&e.error, &[]),
                _ => (text, reset),
            }
        }
        WorkerEngine::Zcode => {
            let ev = crate::engines::zcode::read_zcode_events(events_text, true);
            text_quota(&ev.error, &stderr_lines)
        }
        WorkerEngine::Mcode => {
            let ev = crate::engines::mcode::read_mcode_events(events_text, true);
            text_quota(&ev.error, &stderr_lines)
        }
        WorkerEngine::Mimo => {
            let ev = crate::engines::mimo::read_mimo_events(events_text, true);
            let err = ev.error.map(|e| e.message).unwrap_or_default();
            text_quota(&err, &stderr_lines)
        }
        WorkerEngine::Qwen => {
            let ev = read_qwen_worker(events_text, true);
            let (text, reset) = text_quota(&ev.error, &stderr_lines);
            if text.is_empty() || reset.is_some() {
                return (text, reset);
            }
            // the plan names the reset as a date and a UTC time ("... will reset at 12-26 16:00:00
            // UTC"), read as a reviewer's failure is
            let at = c3_core::health::retry_after_ref(&text, Utc::now().fixed_offset());
            (text, at.map(|t| t.with_timezone(&Utc)))
        }
        WorkerEngine::Kimi => {
            let ev = crate::engines::kimi::read_kimi_events(events_text, true);
            text_quota(&ev.error, &stderr_lines)
        }
        WorkerEngine::Grok => {
            let ev = crate::engines::grok::read_grok_events(events_text, true);
            text_quota(&ev.error, &stderr_lines)
        }
        WorkerEngine::Agy => {
            let ev = crate::engines::agy::read_agy_events(events_text, true);
            text_quota(&ev.error, &stderr_lines)
        }
    }
}

fn text_quota(err_text: &str, stderr_lines: &[String]) -> (String, Option<DateTime<Utc>>) {
    let re = regex::Regex::new(WORK_QUOTA_RE).expect("valid regex");
    let hit = if !err_text.is_empty() && re.is_match(err_text) {
        Some(err_text.to_string())
    } else {
        stderr_lines.iter().find(|l| re.is_match(l)).cloned()
    };
    let text = match hit {
        Some(t) => format!("usage limit: {}", c3_core::one_line(&t)),
        None => return (String::new(), None),
    };
    // A reset time, when the wording carries a 10–13 digit epoch (seconds or millis).
    let reset = regex::Regex::new(r"\b([0-9]{10,13})\b")
        .ok()
        .and_then(|r| r.captures(&text))
        .and_then(|c| c.get(1).map(|m| m.as_str().to_string()))
        .and_then(|digits| {
            let n: i64 = digits.parse().ok()?;
            let secs = if digits.len() >= 13 { n / 1000 } else { n };
            DateTime::<Utc>::from_timestamp(secs, 0)
        });
    (text, reset)
}

// --------------------------------------------------------------------------- the terminal outcome

/// (0.2.4, F89-8) The engine's terminal verdict read from its finished stream, independent of the
/// process exit code: a run is `done` only when the engine emitted its SUCCESSFUL terminal event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Terminal {
    /// The engine's successful terminal event (claude `result` with `is_error:false`; codex a
    /// `turn.completed`/`agent_message` with no failure; muse a `completed` terminal).
    Success,
    /// The engine's error terminal (claude `result` with `is_error:true`; codex a `turn.failed`
    /// or a parsed error; muse a non-`completed` terminal or an error).
    Error,
    /// No terminal event at all (an empty/truncated stream): completion evidence is missing.
    None,
}

/// What a finished attempt's stream (and Vibe's export) says about its end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub outcome: Terminal,
    /// Why it is no success, where the engine's record says more than that; `""` otherwise.
    pub reason: String,
}

impl From<Terminal> for Verdict {
    fn from(outcome: Terminal) -> Verdict {
        Verdict {
            outcome,
            reason: String::new(),
        }
    }
}

/// The [`Verdict`] of an attempt. `cut_allowed`: whether the last record may be cut - an attempt that
/// was stopped or exited non-zero; one that exited 0 is read strictly, as the consult path reads it
/// (F33-1 of release-0.2.24). `export`: what the turn's `export.json` was, for Vibe alone. A damaged
/// line fails no attempt that has its engine's own end record; the caller names it
/// ([`crate::engines::stream::damaged_lines`]).
pub fn verdict(
    engine: WorkerEngine,
    events_text: &str,
    cut_allowed: bool,
    export: Option<&WorkerExport>,
) -> Verdict {
    let failed = |reason: String| Verdict {
        outcome: Terminal::Error,
        reason,
    };
    match engine {
        WorkerEngine::Vibe => {
            let ev = crate::engines::vibe::read_vibe_events(events_text, cut_allowed);
            match crate::engines::vibe::vibe_worker_verdict(&ev, export) {
                Ok(true) => Terminal::Success.into(),
                Ok(false) => Terminal::None.into(),
                Err(why) => failed(why),
            }
        }
        WorkerEngine::Grok => {
            let ev = crate::engines::grok::read_grok_events(events_text, cut_allowed);
            if !ev.error.is_empty() {
                Terminal::Error.into()
            } else if !ev.has_end {
                Terminal::None.into()
            } else if ev.stop_reason.is_empty() || ev.stop_reason == "end_turn" {
                Terminal::Success.into()
            } else {
                failed(format!(
                    "grok ended the turn with the stop reason '{}', not 'end_turn'",
                    c3_core::one_line(&ev.stop_reason)
                ))
            }
        }
        _ => terminal_outcome(engine, events_text, cut_allowed).into(),
    }
}

/// The terminal verdict of `engine`'s event stream (F89-8): success requires the engine's own
/// successful terminal event, an error terminal is a failure, and an empty stream is `None`. The
/// engines whose end says more are judged in [`verdict`].
fn terminal_outcome(engine: WorkerEngine, events_text: &str, cut_allowed: bool) -> Terminal {
    match engine {
        WorkerEngine::Claude => {
            let s = summarize_events(events_text);
            if !s.has_result {
                Terminal::None
            } else if s.result_ok {
                // (0.2.4, F91-4) affirmative: is_error present and false, subtype success/absent.
                Terminal::Success
            } else {
                Terminal::Error
            }
        }
        WorkerEngine::Codex => {
            if !crate::engines::codex::parse_error(events_text).is_empty() {
                return Terminal::Error;
            }
            let mut saw_completed = false;
            for line in events_text.split(['\r', '\n']) {
                let Some(obj) = record(line) else {
                    continue;
                };
                // (0.2.4, F91-4) Only the successful turn terminal (`turn.completed`) counts as
                // success; an `agent_message` item alone is NOT a completion (it is used for report
                // extraction in `summarize_codex`, kept separate from classification here).
                match obj.get("type").and_then(|v| v.as_str()).unwrap_or("") {
                    "turn.failed" => return Terminal::Error,
                    "turn.completed" => saw_completed = true,
                    _ => {}
                }
            }
            if saw_completed {
                Terminal::Success
            } else {
                Terminal::None
            }
        }
        WorkerEngine::Muse => {
            let ev = crate::engines::muse::read_muse_events(events_text, cut_allowed);
            if ev.terminal == "completed" {
                Terminal::Success
            } else if !ev.error.is_empty() || !ev.terminal.is_empty() {
                Terminal::Error
            } else {
                Terminal::None
            }
        }
        WorkerEngine::Vibe | WorkerEngine::Grok => {
            verdict(engine, events_text, cut_allowed, None).outcome
        }
        WorkerEngine::Zcode => {
            let ev = crate::engines::zcode::read_zcode_events(events_text, cut_allowed);
            if !ev.error.is_empty()
                || (!ev.turn_result_type.is_empty() && ev.turn_result_type != "success")
            {
                Terminal::Error
            } else if !ev.turn_result_type.is_empty() || ev.result_response.is_some() {
                Terminal::Success
            } else {
                Terminal::None
            }
        }
        WorkerEngine::Mcode => {
            let ev = crate::engines::mcode::read_mcode_events(events_text, cut_allowed);
            if !ev.error.is_empty() || (!ev.exec_status.is_empty() && ev.exec_status != "succeeded")
            {
                Terminal::Error
            } else if ev.exec_status == "succeeded" || ev.result_output.is_some() {
                Terminal::Success
            } else {
                Terminal::None
            }
        }
        WorkerEngine::Mimo => {
            let ev = crate::engines::mimo::read_mimo_events(events_text, cut_allowed);
            if ev.error.is_some() {
                Terminal::Error
            } else if ev.completed {
                Terminal::Success
            } else {
                Terminal::None
            }
        }
        WorkerEngine::Qwen => {
            // the last `result` event is the verdict; none (a killed turn) is no completion
            let ev = read_qwen_worker(events_text, cut_allowed);
            if !ev.completed {
                Terminal::None
            } else if ev.result_is_error || ev.result_subtype != "success" || !ev.error.is_empty() {
                Terminal::Error
            } else {
                Terminal::Success
            }
        }
        WorkerEngine::Kimi => {
            let ev = crate::engines::kimi::read_kimi_events(events_text, cut_allowed);
            if !ev.error.is_empty() {
                Terminal::Error
            } else if ev.has_end {
                Terminal::Success
            } else {
                Terminal::None
            }
        }
        WorkerEngine::Agy => {
            let ev = crate::engines::agy::read_agy_events(events_text, cut_allowed);
            if !ev.has_result {
                Terminal::None
            } else if ev.status == "success" && ev.error.is_empty() {
                Terminal::Success
            } else {
                Terminal::Error
            }
        }
    }
}

// --------------------------------------------------------------------------- the session id

/// The child session id a resume continues, read from the finished event stream.
pub fn session_from_events(engine: WorkerEngine, events_text: &str) -> String {
    match engine {
        WorkerEngine::Codex => crate::engines::codex::parse_thread_id(events_text),
        WorkerEngine::Claude | WorkerEngine::Muse => String::new(),
        WorkerEngine::Vibe => crate::engines::vibe::read_vibe_events(events_text, true).session,
        WorkerEngine::Zcode => crate::engines::zcode::read_zcode_events(events_text, true).session,
        WorkerEngine::Mcode => crate::engines::mcode::read_mcode_events(events_text, true).session,
        WorkerEngine::Mimo => crate::engines::mimo::read_mimo_events(events_text, true).session,
        WorkerEngine::Qwen => read_qwen_worker(events_text, true).session,
        WorkerEngine::Kimi => crate::engines::kimi::read_kimi_events(events_text, true).session,
        WorkerEngine::Grok => crate::engines::grok::read_grok_events(events_text, true).session,
        WorkerEngine::Agy => {
            let ev = crate::engines::agy::read_agy_events(events_text, true);
            if !ev.thread.trim().is_empty() {
                ev.thread
            } else {
                ev.init_thread
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_first_and_resume_argv() {
        let a = codex_work_args("gpt-6.1-sol", Some("high"), "C:\\repo", None);
        assert_eq!(
            a.join(" "),
            "exec --sandbox workspace-write --color never --json -c features.multi_agent=false -c agents.enabled=false -C C:\\repo -m gpt-6.1-sol -c model_reasoning_effort=\"high\" -"
        );
        // no effort -> no -c model_reasoning_effort; still keeps subagent -c flags and trailing stdin `-`
        let b = codex_work_args("gpt-6.1-sol", None, "/r", None);
        assert_eq!(
            b.join(" "),
            "exec --sandbox workspace-write --color never --json -c features.multi_agent=false -c agents.enabled=false -C /r -m gpt-6.1-sol -"
        );
        // resume: `resume <thread>` before the trailing `-`, every other flag kept
        let r = resume_args(WorkerEngine::Codex, &a, "th-9", "").unwrap();
        assert!(
            r.join(" ")
                .ends_with("model_reasoning_effort=\"high\" resume th-9 -"),
            "{r:?}"
        );
        // a codex run that never named a thread cannot resume
        assert!(resume_args(WorkerEngine::Codex, &a, "", "").is_none());
    }

    #[test]
    fn muse_first_and_resume_argv() {
        let a = muse_work_args(
            "muse-spark-1.3-contributor",
            Some("medium"),
            "/r",
            "/r/.collab/t/work/01/brief.md",
            "sess-1",
        );
        assert_eq!(
            a.join(" "),
            "exec --json --prompt-file /r/.collab/t/work/01/brief.md --model muse-spark-1.3-contributor --reasoning-effort medium --workspace /r --approval-mode never --trust-workspace --disable-sandbox --session-id sess-1"
        );
        // resume keeps --session-id, points --prompt-file at the resume prompt
        let r = resume_args(
            WorkerEngine::Muse,
            &a,
            "sess-1",
            "/r/.collab/t/work/01/.resume-prompt.md",
        )
        .unwrap();
        assert!(r.iter().any(|x| x == "--session-id"), "{r:?}");
        assert!(
            r.windows(2).any(
                |w| w[0] == "--prompt-file" && w[1] == "/r/.collab/t/work/01/.resume-prompt.md"
            ),
            "{r:?}"
        );
        assert!(!r.iter().any(|x| x.ends_with("brief.md")), "{r:?}");
    }

    #[test]
    fn claude_resume_swaps_the_session_flag() {
        let argv: Vec<String> = ["-p", "--model", "glm-5.3", "--session-id", "s1"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let r = resume_args(WorkerEngine::Claude, &argv, "s1", "").unwrap();
        assert_eq!(r.join(" "), "-p --model glm-5.3 --resume s1");
    }

    #[test]
    fn codex_summary_reads_report_tools_and_turns() {
        let s = concat!(
            r#"{"type":"thread.started","thread_id":"11111111-2222-3333-4444-555555555555"}"#,
            "\n",
            r#"{"type":"item.started","item":{"id":"c1","type":"command_execution","command":"cargo test"}}"#,
            "\n",
            r#"{"type":"item.completed","item":{"id":"a1","type":"agent_message","text":"done; 3 passed"}}"#,
            "\n",
            r#"{"type":"turn.completed","usage":{"input_tokens":10,"output_tokens":5}}"#,
            "\n"
        );
        let sum = summarize(WorkerEngine::Codex, s);
        assert_eq!(sum.report, "done; 3 passed");
        assert_eq!(sum.turns, Some(1));
        assert_eq!(sum.tool_calls.get("command_execution"), Some(&1));
        assert_eq!(sum.usage.unwrap()["input_tokens"], 10);
        assert_eq!(
            session_from_events(WorkerEngine::Codex, s),
            "11111111-2222-3333-4444-555555555555"
        );
    }

    /// (0.2.4, F89-8) The terminal verdict is read from the stream, not the exit code: a successful
    /// result is `Success`, an error result is `Error`, an empty stream is `None`.
    #[test]
    fn terminal_outcome_reads_the_stream() {
        let ok = r#"{"type":"result","subtype":"success","is_error":false,"result":"done"}"#;
        assert_eq!(
            terminal_outcome(WorkerEngine::Claude, ok, false),
            Terminal::Success
        );
        let err = r#"{"type":"result","subtype":"error","is_error":true,"result":"boom"}"#;
        assert_eq!(
            terminal_outcome(WorkerEngine::Claude, err, false),
            Terminal::Error
        );
        // (F91-4) a result MISSING is_error is not success
        let bare = r#"{"type":"result","result":"done"}"#;
        assert_eq!(
            terminal_outcome(WorkerEngine::Claude, bare, false),
            Terminal::Error
        );
        assert_eq!(
            terminal_outcome(WorkerEngine::Claude, "{\"type\":\"system\"}", false),
            Terminal::None
        );
        // (F91-4) codex: an agent_message item alone is NOT success; turn.completed is
        let msg = r#"{"type":"item.completed","item":{"type":"agent_message","text":"ok"}}"#;
        assert_eq!(
            terminal_outcome(WorkerEngine::Codex, msg, false),
            Terminal::None
        );
        let done = r#"{"type":"turn.completed","usage":{}}"#;
        assert_eq!(
            terminal_outcome(WorkerEngine::Codex, done, false),
            Terminal::Success
        );
        assert_eq!(
            terminal_outcome(WorkerEngine::Codex, "", false),
            Terminal::None
        );
    }

    /// (@994) Grok ends a turn for other reasons than its own word: only `end_turn` (or an end that
    /// names none) is done, and the reason is told.
    #[test]
    fn a_grok_worker_is_done_only_on_end_turn() {
        let v = |end: &str| verdict(WorkerEngine::Grok, end, false, None);
        for ok in [
            r#"{"type":"end","stopReason":"end_turn"}"#,
            r#"{"type":"end"}"#,
        ] {
            assert_eq!(v(ok).outcome, Terminal::Success, "{ok}");
        }
        let cut = v(r#"{"type":"end","stopReason":"max_turn_requests"}"#);
        assert_eq!(cut.outcome, Terminal::Error);
        assert!(cut.reason.contains("max_turn_requests"), "{}", cut.reason);
        assert_eq!(v("").outcome, Terminal::None);
    }

    /// (@944) The codex records behind a colour code or a BOM are read like clean ones.
    #[test]
    fn a_prefixed_codex_stream_is_read_whole() {
        let id = "11111111-2222-3333-4444-555555555555";
        for prefix in ["\x1b[39m", "\u{feff}"] {
            let s = format!(
                "{prefix}{{\"type\":\"thread.started\",\"thread_id\":\"{id}\"}}\n{prefix}{{\"type\":\"item.started\",\"item\":{{\"id\":\"c1\",\"type\":\"command_execution\"}}}}\n{prefix}{{\"type\":\"item.completed\",\"item\":{{\"id\":\"a1\",\"type\":\"agent_message\",\"text\":\"ok\"}}}}\n{prefix}{{\"type\":\"turn.completed\",\"usage\":{{\"input_tokens\":7}}}}\n"
            );
            let c = WorkerEngine::Codex;
            assert_eq!(terminal_outcome(c, &s, false), Terminal::Success);
            assert_eq!(session_from_events(c, &s), id);
            let sum = summarize(c, &s);
            assert_eq!((sum.report.as_str(), sum.turns), ("ok", Some(1)));
            assert_eq!(sum.tool_calls["command_execution"], 1);
            assert_eq!(sum.usage.unwrap()["input_tokens"], 7);
            let kept = crate::consult::secondary::read_codex_salvage(&s);
            assert_eq!((kept.items.len(), kept.tools.len()), (1, 1));
            let failed = format!(
                "{prefix}{{\"type\":\"turn.failed\",\"error\":{{\"message\":\"usage limit\"}}}}\n"
            );
            assert_eq!(terminal_outcome(c, &failed, false), Terminal::Error);
            assert!(!quota_evidence(c, &failed, "", None).0.is_empty());
        }
    }

    // (F33-5) A Muse record with a colour code or a BOM in front counts as the final reader reads it.
    #[test]
    fn f33_5_the_muse_summary_reads_a_prefixed_record() {
        let tool = r#"{"payload_type":"task.lifecycle.proposed","payload":{"event":{"task_kind":"tool.read_file"}}}"#;
        for prefix in ["\x1b[39m", "\u{feff}"] {
            let s = summarize(WorkerEngine::Muse, &format!("{prefix}{tool}\n"));
            assert_eq!(s.tool_calls.get("read_file"), Some(&1), "{prefix:?}");
        }
    }

    #[test]
    fn codex_and_muse_quota_wording() {
        let codex = r#"{"type":"turn.failed","error":{"message":"You've hit your usage limit."}}"#;
        let (text, _) = quota_evidence(WorkerEngine::Codex, codex, "", None);
        assert!(text.contains("usage limit"), "{text}");
        // no quota wording -> empty
        let clean = r#"{"type":"turn.completed","usage":{}}"#;
        assert!(quota_evidence(WorkerEngine::Codex, clean, "", None)
            .0
            .is_empty());
        // reset epoch in the text is parsed
        let (_, reset) = text_quota("usage limit; resets at 4102444800", &[]);
        assert!(reset.is_some());
    }

    /// A qwen worker's stream: the reviewer's init guard has no say, the last `result` is the
    /// verdict, and the plan's own reset wording gives the time to resume at.
    #[test]
    fn a_qwen_workers_stream() {
        let sid = "0b51a2c3-1111-4222-8333-944455566677";
        let head = format!(
            "{{\"type\":\"system\",\"subtype\":\"init\",\"session_id\":\"{sid}\",\"tools\":[\"write_file\"],\"mcp_servers\":[],\"model\":\"m\",\"permission_mode\":\"default\"}}\n{{\"type\":\"assistant\",\"session_id\":\"{sid}\",\"message\":{{\"content\":[{{\"type\":\"tool_use\",\"id\":\"c1\",\"name\":\"write_file\",\"input\":{{}}}}],\"usage\":{{\"input_tokens\":7,\"output_tokens\":3}}}}}}\n"
        );
        let q = WorkerEngine::Qwen;
        assert_eq!(terminal_outcome(q, &head, true), Terminal::None);
        assert_eq!(session_from_events(q, &head), sid);
        let ok = format!(
            "{head}{{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"result\":\"done\"}}\n"
        );
        assert_eq!(terminal_outcome(q, &ok, false), Terminal::Success);
        let s = summarize(q, &ok);
        assert_eq!((s.report.as_str(), s.tool_calls["write_file"]), ("done", 1));
        assert_eq!(s.usage.unwrap()["input_tokens"], 7);
        assert!(quota_evidence(q, &ok, "", None).0.is_empty());

        let at = Utc::now() + chrono::Duration::days(3);
        let named = at.format("%m-%d %H:%M:00");
        let bad = format!(
            "{head}{{\"type\":\"result\",\"subtype\":\"error_during_execution\",\"is_error\":true,\"error\":{{\"message\":\"[API Error: 429 the token-plan quota is exhausted. The quota will reset at {named} UTC.]\"}}}}\n"
        );
        assert_eq!(terminal_outcome(q, &bad, false), Terminal::Error);
        let (text, reset) = quota_evidence(q, &bad, "", None);
        assert!(text.contains("quota"), "{text}");
        let off = (reset.expect("a reset time") - at).num_seconds().abs();
        assert!(off < 60, "{off}");
        // a later attempt's success is the verdict of the whole record
        let after = format!("{bad}{ok}");
        assert_eq!(terminal_outcome(q, &after, false), Terminal::Success);
        // and an earlier attempt's success is not a later one's that did not finish
        let sep = "{\"type\":\"c3\",\"subtype\":\"resume\",\"n\":1}\n";
        let cut = format!("{ok}{sep}{head}");
        assert_eq!(terminal_outcome(q, &cut, true), Terminal::None);
        let s = summarize(q, &cut);
        assert_eq!((s.report.as_str(), s.tool_calls["write_file"]), ("", 2));
        let bad_then_cut = format!("{bad}{sep}{head}");
        assert!(quota_evidence(q, &bad_then_cut, "", None).0.is_empty());
    }

    #[test]
    fn all_eleven_worker_engines_parse_and_build_argv() {
        for name in [
            "claude", "codex", "muse", "vibe", "zcode", "mcode", "mimo", "qwen", "kimi", "grok",
            "agy",
        ] {
            let eng = WorkerEngine::parse(name).unwrap();
            assert_eq!(eng.as_str(), name);
        }
        assert!(WorkerEngine::parse("http").is_none());

        let va = vibe_work_args(
            "devstral",
            Some("high"),
            "/p/brief.md",
            "/p/.vibe-out",
            30,
            None,
        );
        assert!(va.contains(&"auto-approve".to_string()));
        assert!(!va.contains(&"--enabled-tools".to_string()));
        let vr = resume_args(WorkerEngine::Vibe, &va, "sid-v", "/p/res.md").unwrap();
        assert!(!vr.contains(&"--model".to_string()));
        assert!(vr.contains(&"--resume".to_string()));

        let za = zcode_work_args("/wt", "/p/brief.md", None);
        assert!(za.contains(&"--cwd".to_string()));
        assert!(!za.contains(&"--mode".to_string()));
        let zr = resume_args(WorkerEngine::Zcode, &za, "sid-z", "/p/res.md").unwrap();
        assert!(zr.contains(&"--resume".to_string()));

        let ma = mcode_work_args("MiniMax-M4", Some("high"), "/wt", "/cfg.yaml", None);
        assert!(ma.contains(&"minimax/MiniMax-M4".to_string()));
        assert!(ma.contains(&"--permission".to_string()));
        let mr = resume_args(WorkerEngine::Mcode, &ma, "mvs_1", "/p/res.md").unwrap();
        assert!(mr.contains(&"--session".to_string()));

        let mia = mimo_work_args("mimo-v2.6-pro", Some("high"), "01-run", None);
        assert!(mia.contains(&"--variant".to_string()));
        let mir = resume_args(WorkerEngine::Mimo, &mia, "ses_1", "/p/res.md").unwrap();
        assert!(!mir.contains(&"--variant".to_string()));
        assert!(mir.contains(&"-s".to_string()));

        let qa = qwen_work_args("qwen4-max", None);
        assert!(!qa.contains(&"--resume".to_string()));
        let excluded = &qa[qa.iter().position(|a| a == "--exclude-tools").unwrap() + 1];
        for t in QWEN_WORKER_WRITE_TOOLS {
            assert!(!excluded.split(',').any(|x| x == t), "{t} must stay usable");
        }
        for t in ["web_fetch", "agent", "skill", "save_memory"] {
            assert!(excluded.split(',').any(|x| x == t), "{t} must be excluded");
        }
        assert!(resume_args(WorkerEngine::Qwen, &qa, "", "").is_none());
        let qr = resume_args(WorkerEngine::Qwen, &qa, "s-1", "").unwrap();
        assert_eq!(qr[qr.len() - 2..], ["--resume", "s-1"]);
        assert_eq!(resume_args(WorkerEngine::Qwen, &qr, "s-1", ""), Some(qr));

        let ka = kimi_work_args("k3.1-pro", "/p/brief.md", None);
        let kr = resume_args(WorkerEngine::Kimi, &ka, "sess_k", "/p/res.md").unwrap();
        assert!(kr.contains(&"-S".to_string()));

        let ga = grok_work_args("grok-4.7", Some("high"), "/p/brief.md", 20, None);
        assert!(!ga.contains(&"--tools".to_string()));
        let gr = resume_args(WorkerEngine::Grok, &ga, "g-1", "/p/res.md").unwrap();
        assert!(gr.contains(&"--resume".to_string()));

        let aa = agy_work_args("gemini-4", Some("high"), None);
        assert!(aa.contains(&"--sandbox".to_string()));
        assert!(aa.contains(&"--effort".to_string()));
        for id in ["gemini-4-neon-xhigh", "claude-opus-5-5-high"] {
            let with_level = agy_work_args(id, Some("high"), None);
            assert!(!with_level.contains(&"--effort".to_string()), "{id}");
        }
        let ar = resume_args(WorkerEngine::Agy, &aa, "c-1", "/p/res.md").unwrap();
        assert!(ar.contains(&"--conversation".to_string()));
    }
}
